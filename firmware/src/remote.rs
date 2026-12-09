//! The remote link task. A separate task owns the WebSocket client. The logic
//! is in `tree_core::remote_link`. This file only connects it to ESP-IDF.

use std::str::Utf8Error;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Arc, PoisonError};
use std::time::{Duration, Instant};

use esp_idf_svc::io::EspIOError;
use esp_idf_svc::sys::{
    ESP_ERR_INVALID_ARG, ESP_ERR_NOT_FOUND, EspError, esp_crt_bundle_attach, esp_random,
};
use esp_idf_svc::ws::FrameType;
use esp_idf_svc::ws::client::{
    EspWebSocketClient, EspWebSocketClientConfig, WebSocketEvent, WebSocketEventType,
};
use tree_core::ParseError;
use tree_core::Status;
use tree_core::remote::{CounterStore, ENVELOPE_MAX, KEY_ID, KeyRing};
use tree_core::remote_cfg::{load_key, load_url};
use tree_core::remote_link::{Inputs, LinkError, LinkEvent, PING_MS, Remote, RemoteLink, Target};
use tree_core::remote_state::RemoteState;

use crate::http::SharedEngine;
use crate::nvs::NvsStore;

/// The stack of the remote task in bytes. The buffers are on the heap. A
/// `prog set` command compiles a program on this stack (parser nesting up to
/// `tree_core::prog::NEST_MAX`), thus it has 16 KB.
const STACK: usize = 16384;

/// The stack of the task of the WebSocket client. The TLS handshake needs it.
const CLIENT_STACK: usize = 8192;

/// The time between two steps of the remote task.
const TICK: Duration = Duration::from_millis(100);

/// The longest wait of the client for one send.
const SEND_TIMEOUT: Duration = Duration::from_secs(15);

/// The most events that wait for the remote task. The client drops more events,
/// so a flood of frames cannot fill the heap. The pong timeout closes a link
/// that lost its `Closed` event.
const QUEUE: usize = 8;

/// The time between two reads of the URL and the key from the store.
const RELOAD_MS: u64 = 1_000;

/// The git commit of the build (see `build.rs`).
const FW: &str = env!("CHOINKA_FW_COMMIT");

/// One event of the client, as owned data. The client task sends it to the remote task.
enum Event {
    Connected,
    Text(String),
    Pong,
    Closed,
}

/// Return `true` for an error of `esp-idf-svc` that is not a failure of the link.
/// The crate cannot name the events `BEGIN`, `HEADER_RECEIVED` and `FINISH` of
/// the WebSocket component, and it gives `ESP_ERR_INVALID_ARG` for them. It gives
/// `ESP_ERR_NOT_FOUND` for a frame with an op code that it does not know.
/// `BEGIN` comes when the client task starts. Before this check, it closed the
/// link on each attempt, so the board never stayed connected.
fn is_harmless(error: &EspIOError) -> bool {
    error.0 == EspError::from_infallible::<ESP_ERR_INVALID_ARG>()
        || error.0 == EspError::from_infallible::<ESP_ERR_NOT_FOUND>()
}

/// Turn an event of the client into an `Event`. Other events give `None`.
/// An error event (`ESP_FAIL`) closes the link. An event that the crate does
/// not know gives `None`.
/// A text that is too long gives an empty text. The envelope check refuses it.
/// A text in several chunks gives an empty text. A text with bytes that are not UTF-8 closes the link.
fn map_event(event: &Result<WebSocketEvent<'_>, EspIOError>) -> Option<Event> {
    let event = match event {
        Ok(event) => event,
        Err(error) if is_harmless(error) => return None,
        Err(_) => return Some(Event::Closed),
    };
    match &event.event_type {
        WebSocketEventType::Connected => Some(Event::Connected),
        WebSocketEventType::Pong => Some(Event::Pong),
        WebSocketEventType::Text(message) => Some(Event::Text(bounded(message.complete_str()))),
        WebSocketEventType::Disconnected | WebSocketEventType::Closed => Some(Event::Closed),
        _ => None,
    }
}

/// Copy a whole text message. Refuse a chunk, a bad UTF-8 text and a long text.
fn bounded(text: Option<Result<&str, Utf8Error>>) -> String {
    match text {
        Some(Ok(text)) if text.len() <= ENVELOPE_MAX => text.to_string(),
        _ => String::new(),
    }
}

/// The WebSocket client as a `RemoteLink`.
struct EspLink {
    client: Option<EspWebSocketClient<'static>>,
    events: Option<Receiver<Event>>,
    current: String,
}

impl EspLink {
    fn new() -> Self {
        Self {
            client: None,
            events: None,
            current: String::new(),
        }
    }
}

fn client_config() -> EspWebSocketClientConfig<'static> {
    EspWebSocketClientConfig {
        crt_bundle_attach: Some(esp_crt_bundle_attach),
        ping_interval_sec: Duration::from_millis(PING_MS),
        task_stack: CLIENT_STACK,
        disable_auto_reconnect: true,
        ..Default::default()
    }
}

fn start_client(
    url: &str,
    tx: SyncSender<Event>,
) -> Result<EspWebSocketClient<'static>, LinkError> {
    EspWebSocketClient::new(url, &client_config(), SEND_TIMEOUT, move |event| {
        if let Some(event) = map_event(event) {
            tx.try_send(event).ok();
        }
    })
    .map_err(|_| LinkError)
}

impl RemoteLink for EspLink {
    fn connect(&mut self, url: &str) -> Result<(), LinkError> {
        self.close();
        let (tx, rx) = sync_channel(QUEUE);
        self.client = Some(start_client(url, tx)?);
        self.events = Some(rx);
        Ok(())
    }

    fn send_text(&mut self, text: &str) -> Result<(), LinkError> {
        let client = self.client.as_mut().ok_or(LinkError)?;
        client
            .send(FrameType::Text(false), text.as_bytes())
            .map_err(|_| LinkError)
    }

    fn poll(&mut self) -> Option<LinkEvent<'_>> {
        let event = self.events.as_ref()?.try_recv().ok()?;
        Some(match event {
            Event::Connected => LinkEvent::Connected,
            Event::Pong => LinkEvent::Pong,
            Event::Closed => LinkEvent::Closed,
            Event::Text(text) => {
                self.current = text;
                LinkEvent::Text(&self.current)
            }
        })
    }

    fn close(&mut self) {
        self.client = None;
        self.events = None;
    }
}

/// The engine, behind its mutex. Each call holds the lock for a short time.
struct Shared(SharedEngine);

impl Target for Shared {
    fn run(&mut self, line: &str) -> Result<(), ParseError> {
        let mut engine = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        engine.execute_line(line).map(drop)
    }

    fn status(&self) -> Status {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .status()
    }

    fn set_remote_state(&mut self, state: RemoteState) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .set_remote_state(state);
    }
}

/// The URL and the key, as the remote task read them from the store.
struct Settings {
    store: NvsStore,
    url: Option<String>,
    keys: Option<KeyRing>,
    loaded_ms: Option<u64>,
}

impl Settings {
    fn new(store: NvsStore) -> Self {
        Self {
            store,
            url: None,
            keys: None,
            loaded_ms: None,
        }
    }

    /// Read the settings again each `RELOAD_MS` while the station is online.
    /// Offline, the task reads nothing (a flash read stops the cache).
    /// A return to the Wi-Fi reads them at once.
    fn refresh(&mut self, online: bool, now_ms: u64) {
        if !online {
            self.loaded_ms = None;
            return;
        }
        if self
            .loaded_ms
            .is_some_and(|at| now_ms.saturating_sub(at) < RELOAD_MS)
        {
            return;
        }
        self.url = load_url(&self.store).map(|url| url.as_str().to_string());
        self.keys = load_key(&self.store).map(|key| KeyRing::new(KEY_ID, key));
        self.loaded_ms = Some(now_ms);
    }
}

/// Run the remote task for ever. The task reads the URL and the key from the
/// store each second, so a change on the page applies soon.
fn run(
    engine: SharedEngine,
    settings: NvsStore,
    counters: NvsStore,
    online: &AtomicBool,
    clock: Instant,
) -> ! {
    let mut remote = Remote::new(EspLink::new(), CounterStore::new(counters), FW);
    let mut target = Shared(engine);
    let mut settings = Settings::new(settings);
    loop {
        let now_ms = clock.elapsed().as_millis() as u64;
        let online = online.load(Ordering::Relaxed);
        settings.refresh(online, now_ms);
        let input = Inputs {
            now_ms,
            // SAFETY: `esp_random` has no precondition.
            rand: unsafe { esp_random() },
            online,
            url: settings.url.as_deref(),
            keys: settings.keys.as_ref(),
        };
        remote.step(&input, &mut target);
        std::thread::sleep(TICK);
    }
}

/// Start the remote task. `online` is true while the station has a Wi-Fi.
/// A failed start gives a log line and the tree keeps working.
pub fn spawn(
    engine: SharedEngine,
    settings: NvsStore,
    counters: NvsStore,
    online: Arc<AtomicBool>,
    clock: Instant,
) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("remote".to_string())
        .stack_size(STACK)
        .spawn(move || run(engine, settings, counters, &online, clock))
        .map(drop)
}
