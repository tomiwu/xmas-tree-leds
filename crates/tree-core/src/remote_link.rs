//! The remote link: a state machine for the WebSocket client of the board.
//!
//! The firmware gives a `RemoteLink` (the WebSocket client). The tests give a fake.
//! The caller runs `Remote::step` in a loop. Each step handles at most one event
//! of the link. The step connects, reports, and reconnects with a backoff.
//!
//! Each text frame from the relay is one signed envelope (see `remote`). The board
//! answers each envelope with one status frame. It also sends a status frame each
//! `HEARTBEAT_MS`. The code never writes a key, a MAC or a URL to a log line.

use core::fmt::{self, Display, Write};

use crate::api::Buffer;
use crate::command::ParseError;
use crate::engine::{Engine, Status, hex};
use crate::ports::{KvStore, PixelSink};
use crate::remote::{CounterStore, KeyRing, RemoteError, open_envelope};
use crate::remote_state::RemoteState;

/// The first wait before a new connect, in milliseconds.
pub const BACKOFF_MIN_MS: u64 = 2_000;

/// The longest wait before a new connect, in milliseconds.
pub const BACKOFF_MAX_MS: u64 = 300_000;

/// A connection that lasts this long (milliseconds) sets the backoff back to the minimum.
pub const GOOD_MS: u64 = 60_000;

/// The time between two status frames when no envelope comes, in milliseconds.
pub const HEARTBEAT_MS: u64 = 60_000;

/// The time between two WebSocket pings, in milliseconds. The client sends them.
pub const PING_MS: u64 = 30_000;

/// The board closes the link when it sees no frame for this time, in milliseconds.
pub const PONG_TIMEOUT_MS: u64 = 90_000;

/// The last backoff step. `BACKOFF_MIN_MS << 8` is above the maximum.
const BACKOFF_LAST_STEP: u8 = 8;

/// The commands that the relay may send. Other commands change the hardware
/// set-up (pixel count, Wi-Fi, scan) and are refused.
pub const ALLOWED: [&str; 19] = [
    "on",
    "off",
    "effect",
    "brightness",
    "speed",
    "color",
    "scale",
    "seed",
    "palette",
    "auto",
    "status",
    "prog",
    "text",
    "textmode",
    "textsurface",
    "textspin",
    "textpos",
    "textdir",
    "textfront",
];

/// Return `true` when the relay may send this command.
pub fn is_allowed(command: &str) -> bool {
    let word = command.split(' ').next().unwrap_or_default();
    ALLOWED.contains(&word)
}

/// The link failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LinkError;

/// An event of the link.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkEvent<'a> {
    /// The WebSocket is open.
    Connected,
    /// One text frame. A frame that is too long or not UTF-8 text gives an empty text.
    Text(&'a str),
    /// The relay answered a ping.
    Pong,
    /// The WebSocket is closed.
    Closed,
}

/// The WebSocket client. The firmware has the real one.
pub trait RemoteLink {
    /// Start to connect to `url`. The event `Connected` comes later.
    fn connect(&mut self, url: &str) -> Result<(), LinkError>;

    /// Send one text frame.
    fn send_text(&mut self, text: &str) -> Result<(), LinkError>;

    /// Return the next event. The firmware may wait a short time for it.
    fn poll(&mut self) -> Option<LinkEvent<'_>>;

    /// Close the connection. It is not an error to close a closed link.
    fn close(&mut self);
}

/// The target of the commands. The `Engine` is the real one.
pub trait Target {
    /// Run one command line.
    fn run(&mut self, line: &str) -> Result<(), ParseError>;

    /// Return the state for the status frame.
    fn status(&self) -> Status;

    /// Write the state of the link. The page shows it.
    fn set_remote_state(&mut self, state: RemoteState);
}

impl<S: PixelSink, K: KvStore> Target for Engine<S, K> {
    fn run(&mut self, line: &str) -> Result<(), ParseError> {
        self.execute_line(line).map(drop)
    }

    fn status(&self) -> Status {
        Engine::status(self)
    }

    fn set_remote_state(&mut self, state: RemoteState) {
        Engine::set_remote_state(self, state);
    }
}

/// The waits between two connects: 2 s, 4 s, 8 s, up to 300 s.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Backoff {
    step: u8,
}

impl Backoff {
    /// The wait of the current step without the random part.
    pub fn base_ms(&self) -> u64 {
        (BACKOFF_MIN_MS << self.step).min(BACKOFF_MAX_MS)
    }

    /// Return the wait for this try and go to the next step. The wait has a
    /// random part of 0 to 25 percent. `rand` is a random number.
    pub fn next_ms(&mut self, rand: u32) -> u64 {
        let base = self.base_ms();
        self.step = (self.step + 1).min(BACKOFF_LAST_STEP);
        base + base * u64::from(rand % 26) / 100
    }

    /// Go back to the first step.
    pub fn reset(&mut self) {
        self.step = 0;
    }
}

/// The result of one envelope.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The command ran.
    Accepted,
    /// The relay may not send this command.
    NotAllowed,
    /// The envelope is wrong.
    Envelope(RemoteError),
    /// The parser refused the command.
    Command(ParseError),
}

const fn envelope_name(error: RemoteError) -> &'static str {
    match error {
        RemoteError::BadFormat | RemoteError::BadVersion | RemoteError::CommandTooLong => {
            "bad_format"
        }
        RemoteError::UnknownKey => "unknown_key",
        RemoteError::BadMac => "bad_mac",
        RemoteError::Replay => "replay",
        RemoteError::StoreFailed => "store_failed",
    }
}

impl Display for Outcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Accepted => f.write_str("ok"),
            Self::NotAllowed => f.write_str("not_allowed"),
            Self::Envelope(error) => f.write_str(envelope_name(*error)),
            Self::Command(error) => write!(f, "{error:?}"),
        }
    }
}

/// Write the status frame as JSON. It has no key and no Wi-Fi data.
pub fn write_status(
    w: &mut impl Write,
    seq: u64,
    result: Outcome,
    status: &Status,
    uptime_s: u64,
    fw: &str,
) -> fmt::Result {
    write!(
        w,
        concat!(
            r#"{{"t":"status","seq":{},"result":"{}","effect":"{}","brightness":{},"speed":{},"#,
            r#""scale_mm":{},"seed":{},"palette":"{}","color_a":"{}","color_b":"{}","#,
            r#""prog":"{}","on":{},"uptime_s":{},"fw":"{}"}}"#
        ),
        seq,
        result,
        status.effect,
        status.brightness,
        status.speed,
        status.scale_mm,
        status.seed,
        status.palette,
        hex(status.color_a),
        hex(status.color_b),
        status.program,
        status.on,
        uptime_s,
        fw,
    )
}

/// Open one envelope and run its command.
fn process(
    line: &str,
    keys: &KeyRing,
    counters: &mut CounterStore<impl KvStore>,
    target: &mut impl Target,
) -> Outcome {
    open_envelope(line, keys, counters)
        .map_err(Outcome::Envelope)
        .and_then(|envelope| run_allowed(envelope.command, target))
        .err()
        .unwrap_or(Outcome::Accepted)
}

fn run_allowed(command: &str, target: &mut impl Target) -> Result<(), Outcome> {
    if !is_allowed(command) {
        return Err(Outcome::NotAllowed);
    }
    target.run(command).map_err(Outcome::Command)
}

/// What the caller knows at each step.
#[derive(Clone, Copy, Debug)]
pub struct Inputs<'a> {
    /// The milliseconds since the start of the controller.
    pub now_ms: u64,
    /// A random number for the backoff.
    pub rand: u32,
    /// The station is connected to a Wi-Fi (not the hotspot).
    pub online: bool,
    /// The relay URL, when it is set.
    pub url: Option<&'a str>,
    /// The key, when it is set.
    pub keys: Option<&'a KeyRing>,
}

impl<'a> Inputs<'a> {
    /// Return the URL and the keys when the link may run.
    fn ready(&self) -> Option<(&'a str, &'a KeyRing)> {
        self.online.then_some((self.url?, self.keys?))
    }
}

#[derive(Clone, Copy, Debug)]
struct Active {
    /// The time of the event `Connected`. `None` means the connect is not done.
    connected_at: Option<u64>,
    /// The time of the last frame from the relay (or of the connect).
    alive_at: u64,
    /// The time of the last status frame.
    status_at: u64,
}

impl Active {
    /// The state for the page: `connected` after the event `Connected`.
    fn remote_state(&self) -> RemoteState {
        self.connected_at
            .map_or(RemoteState::Connecting, |_| RemoteState::Connected)
    }
}

/// The state for the page when the link is idle: `off` without a URL or a key.
fn idle_state(input: &Inputs<'_>) -> RemoteState {
    if input.url.is_none() || input.keys.is_none() {
        RemoteState::Off
    } else {
        RemoteState::Offline
    }
}

#[derive(Clone, Copy, Debug)]
enum State {
    Idle,
    Waiting { until_ms: u64 },
    Active(Active),
}

/// One event, after the code opened the envelope.
enum Incoming {
    Connected,
    Pong,
    Closed,
    Text(Outcome),
}

/// The remote link. It owns the WebSocket client and the counter store.
pub struct Remote<L, K> {
    link: L,
    counters: CounterStore<K>,
    state: State,
    backoff: Backoff,
    out: Buffer,
    fw: &'static str,
    /// The fingerprint of the URL of the last step. A change closes the link.
    url_id: u64,
    /// The state that the last step gave to the target. `None` before the first step.
    shown: Option<RemoteState>,
}

/// Return a 64-bit FNV-1a hash of the text. The link keeps only this hash of the URL.
fn fingerprint(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

impl<L: RemoteLink, K: KvStore> Remote<L, K> {
    /// Make the link. `fw` names the firmware build (for the status frame).
    pub fn new(link: L, counters: CounterStore<K>, fw: &'static str) -> Self {
        Self {
            link,
            counters,
            state: State::Idle,
            backoff: Backoff::default(),
            out: Buffer::default(),
            fw,
            url_id: 0,
            shown: None,
        }
    }

    /// Do one step. The link runs only when `Inputs::ready` gives a value.
    pub fn step(&mut self, input: &Inputs<'_>, target: &mut impl Target) {
        match input.ready() {
            Some((url, keys)) => {
                self.follow(url);
                self.advance(input, url, keys, target);
            }
            None => self.stop(),
        }
        self.publish(input, target);
    }

    /// The state of the link for the page.
    fn remote_state(&self, input: &Inputs<'_>) -> RemoteState {
        match self.state {
            State::Active(active) => active.remote_state(),
            State::Waiting { .. } => RemoteState::Offline,
            State::Idle => idle_state(input),
        }
    }

    /// Give the state to the target when it changes.
    fn publish(&mut self, input: &Inputs<'_>, target: &mut impl Target) {
        let state = self.remote_state(input);
        if self.shown != Some(state) {
            self.shown = Some(state);
            target.set_remote_state(state);
        }
    }

    /// A new URL closes the link. The next connect uses the new URL at once.
    fn follow(&mut self, url: &str) {
        let id = fingerprint(url);
        if id != self.url_id {
            self.stop();
            self.url_id = id;
        }
    }

    fn advance(&mut self, input: &Inputs<'_>, url: &str, keys: &KeyRing, target: &mut impl Target) {
        match self.state {
            State::Active(active) => self.run(input, active, keys, target),
            State::Waiting { until_ms } if input.now_ms < until_ms => {}
            _ => self.connect(input, url),
        }
    }

    /// Close the link and wait. A new start connects at once.
    fn stop(&mut self) {
        if !matches!(self.state, State::Idle) {
            self.link.close();
            self.state = State::Idle;
            self.backoff.reset();
        }
    }

    fn connect(&mut self, input: &Inputs<'_>, url: &str) {
        log::info!("remote: connecting");
        match self.link.connect(url) {
            Ok(()) => {
                self.state = State::Active(Active {
                    connected_at: None,
                    alive_at: input.now_ms,
                    status_at: input.now_ms,
                });
            }
            Err(LinkError) => self.fail(input, None),
        }
    }

    /// Close the link and wait for the backoff time.
    fn fail(&mut self, input: &Inputs<'_>, connected_at: Option<u64>) {
        let lasted = connected_at.map_or(0, |at| input.now_ms.saturating_sub(at));
        if lasted >= GOOD_MS {
            self.backoff.reset();
        }
        let wait = self.backoff.next_ms(input.rand);
        self.link.close();
        self.state = State::Waiting {
            until_ms: input.now_ms + wait,
        };
        log::warn!("remote: disconnected, retry in {} s", wait / 1000);
    }

    fn next_event(&mut self, keys: &KeyRing, target: &mut impl Target) -> Option<Incoming> {
        Some(match self.link.poll()? {
            LinkEvent::Connected => Incoming::Connected,
            LinkEvent::Pong => Incoming::Pong,
            LinkEvent::Closed => Incoming::Closed,
            LinkEvent::Text(line) => {
                Incoming::Text(process(line, keys, &mut self.counters, target))
            }
        })
    }

    fn run(
        &mut self,
        input: &Inputs<'_>,
        active: Active,
        keys: &KeyRing,
        target: &mut impl Target,
    ) {
        let active = match self.next_event(keys, target) {
            None => active,
            Some(Incoming::Closed) => return self.fail(input, active.connected_at),
            Some(event) => self.accept(input, active, event, target),
        };
        self.check_timers(input, active, target);
    }

    fn accept(
        &mut self,
        input: &Inputs<'_>,
        mut active: Active,
        event: Incoming,
        target: &impl Target,
    ) -> Active {
        active.alive_at = input.now_ms;
        match event {
            Incoming::Connected => {
                log::info!("remote: connected");
                active.connected_at = Some(input.now_ms);
                self.report(input, &mut active, Outcome::Accepted, target);
            }
            Incoming::Text(outcome) => self.report(input, &mut active, outcome, target),
            Incoming::Pong | Incoming::Closed => {}
        }
        active
    }

    fn check_timers(&mut self, input: &Inputs<'_>, mut active: Active, target: &impl Target) {
        if input.now_ms.saturating_sub(active.alive_at) >= PONG_TIMEOUT_MS {
            return self.fail(input, active.connected_at);
        }
        let quiet = input.now_ms.saturating_sub(active.status_at) >= HEARTBEAT_MS;
        if quiet && active.connected_at.is_some() {
            self.report(input, &mut active, Outcome::Accepted, target);
        }
        self.state = State::Active(active);
    }

    /// Send one status frame. A send error does not matter: the pong timeout closes a dead link.
    fn report(
        &mut self,
        input: &Inputs<'_>,
        active: &mut Active,
        outcome: Outcome,
        target: &impl Target,
    ) {
        active.status_at = input.now_ms;
        let seq = self.counters.last();
        if outcome != Outcome::Accepted {
            log::warn!("remote: envelope {seq} rejected: {outcome}");
        }
        self.out.clear();
        let uptime_s = input.now_ms / 1000;
        let written = write_status(
            &mut self.out,
            seq,
            outcome,
            &target.status(),
            uptime_s,
            self.fw,
        );
        if let (Ok(()), Ok(text)) = (written, core::str::from_utf8(self.out.as_slice())) {
            self.link.send_text(text).ok();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::string::String;
    use std::vec::Vec;

    use super::*;
    use crate::frame::PixelPos;
    use crate::remote::{KEY_ID, RemoteKey, seal_envelope};
    use crate::testing::{FakeSink, FakeStore};

    const SECRET: [u8; 32] = [0x5a; 32];
    const URL: &str = "wss://relay.test/ws/board";

    enum Ev {
        Connected,
        Text(String),
        Pong,
        Closed,
    }

    #[derive(Default)]
    struct FakeLink {
        urls: Vec<String>,
        sent: Vec<String>,
        events: VecDeque<Ev>,
        closes: usize,
        refuse: bool,
        current: String,
    }

    impl RemoteLink for FakeLink {
        fn connect(&mut self, url: &str) -> Result<(), LinkError> {
            self.urls.push(url.into());
            (!self.refuse).then_some(()).ok_or(LinkError)
        }

        fn send_text(&mut self, text: &str) -> Result<(), LinkError> {
            self.sent.push(text.into());
            Ok(())
        }

        fn poll(&mut self) -> Option<LinkEvent<'_>> {
            Some(match self.events.pop_front()? {
                Ev::Connected => LinkEvent::Connected,
                Ev::Pong => LinkEvent::Pong,
                Ev::Closed => LinkEvent::Closed,
                Ev::Text(text) => {
                    self.current = text;
                    LinkEvent::Text(&self.current)
                }
            })
        }

        fn close(&mut self) {
            self.closes += 1;
        }
    }

    struct Rig {
        remote: Remote<FakeLink, FakeStore>,
        engine: Engine<FakeSink, FakeStore>,
        keys: KeyRing,
        online: bool,
        has_url: bool,
        has_key: bool,
        url: &'static str,
        counter: u64,
    }

    impl Rig {
        fn new() -> Self {
            let positions = [PixelPos::new(0, 0, 0), PixelPos::new(0, 0, 500)];
            let remote = Remote::new(
                FakeLink::default(),
                CounterStore::new(FakeStore::default()),
                "abc1234",
            );
            Self {
                remote,
                engine: {
                    let mut engine =
                        Engine::new(FakeSink::default(), FakeStore::default(), &positions);
                    engine.execute_line("on").unwrap();
                    engine
                },
                keys: KeyRing::new(KEY_ID, RemoteKey::new(SECRET)),
                online: true,
                has_url: true,
                has_key: true,
                url: URL,
                counter: 0,
            }
        }

        fn step(&mut self, now_ms: u64, rand: u32) {
            let input = Inputs {
                now_ms,
                rand,
                online: self.online,
                url: self.has_url.then_some(self.url),
                keys: self.has_key.then_some(&self.keys),
            };
            self.remote.step(&input, &mut self.engine);
        }

        fn push(&mut self, event: Ev) {
            self.remote.link.events.push_back(event);
        }

        fn connect(&mut self, now_ms: u64) {
            self.step(now_ms, 0);
            self.push(Ev::Connected);
            self.step(now_ms, 0);
        }

        fn envelope(&mut self, command: &str) -> String {
            self.counter += 1;
            let mut out = [0u8; 320];
            let len = seal_envelope(KEY_ID, self.counter, command, &SECRET, &mut out).unwrap();
            String::from(core::str::from_utf8(&out[..len]).unwrap())
        }

        fn send(&mut self, command: &str, now_ms: u64) -> String {
            let line = self.envelope(command);
            self.send_line(line, now_ms)
        }

        fn send_line(&mut self, line: String, now_ms: u64) -> String {
            self.push(Ev::Text(line));
            self.step(now_ms, 0);
            self.remote.link.sent.last().unwrap().clone()
        }

        fn wait_ms(&self) -> u64 {
            match self.remote.state {
                State::Waiting { until_ms } => until_ms,
                _ => panic!("the link does not wait"),
            }
        }
    }

    #[test]
    fn the_link_does_not_connect_without_a_condition() {
        for (online, url, key) in [
            (false, true, true),
            (true, false, true),
            (true, true, false),
        ] {
            let mut rig = Rig::new();
            (rig.online, rig.has_url, rig.has_key) = (online, url, key);
            rig.step(0, 0);
            rig.step(10_000, 0);
            assert!(rig.remote.link.urls.is_empty());
        }
    }

    #[test]
    fn the_link_connects_and_reports_the_state() {
        let mut rig = Rig::new();
        rig.connect(1_000);
        assert_eq!(rig.remote.link.urls, [URL]);
        let frame = rig.remote.link.sent[0].clone();
        assert_eq!(
            frame,
            std::format!(
                concat!(
                    r#"{{"t":"status","seq":0,"result":"ok","effect":"{}","brightness":100,"#,
                    r#""speed":70,"scale_mm":1000,"seed":0,"palette":"custom","#,
                    r#""color_a":"ffffff","color_b":"000000","prog":"none","on":true,"#,
                    r#""uptime_s":1,"fw":"abc1234"}}"#
                ),
                crate::effect::EFFECTS[0].name
            )
        );
    }

    #[test]
    fn a_good_command_runs_and_the_status_follows() {
        let mut rig = Rig::new();
        rig.connect(0);
        let frame = rig.send("brightness 60", 5_000);
        assert!(frame.contains(r#""seq":1,"result":"ok""#));
        assert!(frame.contains(r#""brightness":60"#));
        assert_eq!(rig.engine.status().brightness, 60);
    }

    #[test]
    fn a_command_with_an_allowed_name_but_a_bad_argument_gives_the_parser_error() {
        let mut rig = Rig::new();
        rig.connect(0);
        let frame = rig.send("effect nope", 1_000);
        assert!(frame.contains(r#""result":"UnknownEffect""#));
    }

    #[test]
    fn a_command_that_is_not_allowed_is_refused() {
        let mut rig = Rig::new();
        rig.connect(0);
        let pixels = rig.engine.config().pixel_count;
        for command in ["pixels 10", "forget wifi", "scan start", "game snake start"] {
            let frame = rig.send(command, 1_000);
            assert!(frame.contains(r#""result":"not_allowed""#), "{command}");
        }
        assert_eq!(rig.engine.config().pixel_count, pixels);
        assert!(!rig.engine.take_restart_request());
    }

    #[test]
    fn all_allowed_commands_pass_the_list() {
        for word in ALLOWED {
            assert!(is_allowed(&std::format!("{word} 1")));
        }
        assert!(!is_allowed("order grb"));
        assert!(!is_allowed(""));
    }

    #[test]
    fn a_new_url_closes_the_link_and_connects_to_it_at_once() {
        let mut rig = Rig::new();
        rig.connect(0);
        rig.step(1_000, 0);
        assert_eq!(rig.remote.link.closes, 0);
        rig.url = "wss://other.test/ws/board";
        rig.step(2_000, 0);
        assert_eq!(rig.remote.link.closes, 1);
        assert_eq!(rig.remote.link.urls, [URL, "wss://other.test/ws/board"]);
    }

    #[test]
    fn a_bad_envelope_gives_its_reason_and_does_not_run() {
        let mut rig = Rig::new();
        rig.connect(0);
        let good = rig.envelope("off");
        let tampered = good.replace("off", "on");
        let unknown = good.replacen("v1 1", "v1 2", 1);
        let cases = [
            (tampered, "bad_mac"),
            (String::from("junk"), "bad_format"),
            (unknown, "unknown_key"),
        ];
        for (line, reason) in cases {
            let frame = rig.send_line(line, 1_000);
            assert!(
                frame.contains(&std::format!(r#""result":"{reason}""#)),
                "{reason}"
            );
        }
        assert!(rig.engine.status().on);
        rig.send_line(good.clone(), 2_000);
        let frame = rig.send_line(good, 3_000);
        assert!(frame.contains(r#""result":"replay""#));
    }

    #[test]
    fn the_status_frame_has_no_secret() {
        let mut rig = Rig::new();
        rig.connect(0);
        let frame = rig.send("on", 1_000);
        let key_hex: String = SECRET.iter().map(|b| std::format!("{b:02x}")).collect();
        assert!(!frame.contains(&key_hex) && !frame.contains("relay.test"));
    }

    #[test]
    fn a_heartbeat_comes_each_60_seconds() {
        let mut rig = Rig::new();
        rig.connect(0);
        for now in [30_000, 59_000] {
            rig.push(Ev::Pong);
            rig.step(now, 0);
        }
        assert_eq!(rig.remote.link.sent.len(), 1);
        rig.push(Ev::Pong);
        rig.step(60_000, 0);
        assert_eq!(rig.remote.link.sent.len(), 2);
        assert!(rig.remote.link.sent[1].contains(r#""uptime_s":60"#));
        rig.push(Ev::Pong);
        rig.step(90_000, 0);
        assert_eq!(rig.remote.link.sent.len(), 2);
    }

    #[test]
    fn the_wait_grows_from_2_s_to_300_s() {
        let mut rig = Rig::new();
        rig.remote.link.refuse = true;
        let mut now = 0;
        let mut waits = Vec::new();
        for _ in 0..11 {
            rig.step(now, 0);
            waits.push(rig.wait_ms() - now);
            now = rig.wait_ms();
        }
        let seconds: Vec<u64> = waits.iter().map(|ms| ms / 1000).collect();
        assert_eq!(seconds, [2, 4, 8, 16, 32, 64, 128, 256, 300, 300, 300]);
        assert_eq!(rig.remote.link.urls.len(), 11);
    }

    #[test]
    fn the_wait_has_a_random_part_of_at_most_25_percent() {
        let mut backoff = Backoff::default();
        assert_eq!(backoff.next_ms(25), 2_500);
        assert_eq!(backoff.next_ms(26), 4_000);
        assert_eq!(backoff.next_ms(13), 8_000 + 1_040);
    }

    #[test]
    fn the_link_does_not_connect_before_the_wait_ends() {
        let mut rig = Rig::new();
        rig.remote.link.refuse = true;
        rig.step(0, 0);
        rig.step(1_999, 0);
        assert_eq!(rig.remote.link.urls.len(), 1);
        rig.step(2_000, 0);
        assert_eq!(rig.remote.link.urls.len(), 2);
    }

    fn drop_after(rig: &mut Rig, connected_ms: u64) -> u64 {
        rig.connect(0);
        rig.push(Ev::Closed);
        rig.step(connected_ms, 0);
        rig.wait_ms() - connected_ms
    }

    #[test]
    fn a_good_connection_sets_the_wait_back_to_2_s() {
        let mut rig = Rig::new();
        for _ in 0..3 {
            rig.remote.backoff.next_ms(0);
        }
        assert_eq!(drop_after(&mut rig, 60_000), 2_000);
    }

    #[test]
    fn a_short_connection_does_not_set_the_wait_back() {
        let mut rig = Rig::new();
        rig.remote.backoff.next_ms(0);
        assert_eq!(drop_after(&mut rig, 59_999), 4_000);
    }

    #[test]
    fn the_link_reconnects_after_the_close_at_24_hours() {
        let mut rig = Rig::new();
        rig.connect(0);
        let day = 24 * 3_600_000;
        for now in (30_000..day).step_by(30_000) {
            rig.push(Ev::Pong);
            rig.step(now, 0);
        }
        assert_eq!(rig.remote.link.urls.len(), 1);
        rig.push(Ev::Closed);
        rig.step(day, 0);
        rig.step(day + 2_000, 0);
        assert_eq!(rig.remote.link.urls.len(), 2);
        assert_eq!(rig.remote.link.closes, 1);
    }

    #[test]
    fn no_frame_for_90_seconds_closes_the_link() {
        let mut rig = Rig::new();
        rig.connect(0);
        rig.step(89_999, 0);
        assert_eq!(rig.remote.link.closes, 0);
        rig.step(90_000, 0);
        assert_eq!(rig.remote.link.closes, 1);
        assert_eq!(rig.wait_ms(), 92_000);
    }

    fn shown(rig: &Rig) -> RemoteState {
        rig.engine.status().remote
    }

    #[test]
    fn the_state_is_off_without_a_url_or_a_key() {
        for (url, key) in [(false, true), (true, false)] {
            let mut rig = Rig::new();
            (rig.has_url, rig.has_key) = (url, key);
            rig.step(0, 0);
            assert_eq!(shown(&rig), RemoteState::Off);
        }
    }

    #[test]
    fn the_state_is_offline_on_the_hotspot() {
        let mut rig = Rig::new();
        rig.online = false;
        rig.step(0, 0);
        assert_eq!(shown(&rig), RemoteState::Offline);
    }

    #[test]
    fn the_state_follows_the_connection() {
        let mut rig = Rig::new();
        rig.step(0, 0);
        assert_eq!(shown(&rig), RemoteState::Connecting);
        rig.push(Ev::Connected);
        rig.step(0, 0);
        assert_eq!(shown(&rig), RemoteState::Connected);
        rig.push(Ev::Closed);
        rig.step(1_000, 0);
        assert_eq!(shown(&rig), RemoteState::Offline);
        rig.step(100_000, 0);
        assert_eq!(shown(&rig), RemoteState::Connecting);
    }

    #[test]
    fn a_closed_link_shows_offline_after_the_wi_fi_leaves() {
        let mut rig = Rig::new();
        rig.connect(0);
        rig.online = false;
        rig.step(1_000, 0);
        assert_eq!(shown(&rig), RemoteState::Offline);
        (rig.has_url, rig.has_key) = (false, false);
        rig.step(2_000, 0);
        assert_eq!(shown(&rig), RemoteState::Off);
    }

    #[test]
    fn a_connect_that_does_not_finish_closes_the_link() {
        let mut rig = Rig::new();
        rig.step(0, 0);
        rig.step(90_000, 0);
        assert_eq!(rig.remote.link.closes, 1);
        assert_eq!(rig.remote.link.sent.len(), 0);
    }

    #[test]
    fn leaving_the_wi_fi_closes_the_link_and_a_return_connects_at_once() {
        let mut rig = Rig::new();
        rig.connect(0);
        rig.online = false;
        rig.step(1_000, 0);
        rig.step(2_000, 0);
        assert_eq!(rig.remote.link.closes, 1);
        rig.online = true;
        rig.step(3_000, 0);
        assert_eq!(rig.remote.link.urls.len(), 2);
    }

    #[test]
    fn an_outcome_has_its_name() {
        let names = [
            (Outcome::Accepted, "ok"),
            (Outcome::Envelope(RemoteError::Replay), "replay"),
            (Outcome::Envelope(RemoteError::BadVersion), "bad_format"),
            (Outcome::Envelope(RemoteError::CommandTooLong), "bad_format"),
            (Outcome::Envelope(RemoteError::StoreFailed), "store_failed"),
            (Outcome::Command(ParseError::OutOfRange), "OutOfRange"),
        ];
        for (outcome, name) in names {
            assert_eq!(std::format!("{outcome}"), name);
        }
    }

    #[test]
    fn the_relay_may_set_the_text() {
        assert!(is_allowed("text Wesołych Świąt"));
        assert!(!is_allowed("texts"));
        for line in [
            "textmode scroll",
            "textsurface around",
            "textspin on",
            "textpos -100 200",
            "textdir 90",
            "textfront 180",
        ] {
            assert!(is_allowed(line), "{line}");
        }
    }
}
