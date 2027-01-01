//! The HTTP API. The firmware and `mock-server` share this code.
//!
//! The host program reads the request from the network and calls `handle`. It
//! sends the `Response` back. The host program also supplies the page files,
//! because the firmware sends them as gzip and `mock-server` sends them as text.
//!
//! Routes:
//!
//! | Method | Path | Answer |
//! |--------|------|--------|
//! | GET | `/`, `/app.css`, `/app.js` | A page file (`Body::Page`). |
//! | GET | `/mapping`, `/preview` and the scripts that they load | A page file. |
//! | GET | `/pkg/tree_web.js`, `/pkg/tree_web_bg.wasm` | The WASM package of the preview and the mapping page. |
//! | GET | `/api/state` | The state as JSON. |
//! | POST | `/api/cmd` | Do the command in the body. The answer is the state. |
//! | GET | `/api/frame` | The colours as bytes: red, green and blue for each pixel. |
//! | GET | `/api/map` | The pixel positions as a binary record (see `storage`). |
//! | POST | `/api/map` | Save the binary record in the body. The CRC is checked first. |
//! | DELETE | `/api/map` | Delete the saved map. The tree uses the computed spiral. |
//! | POST | `/api/token` | Save the API token in the body. An empty body deletes it. |
//! | POST | `/api/remote-url` | Save the relay URL (`wss://...`) in the body. An empty body deletes it. |
//! | POST | `/api/remote-key` | Save the shared key (64 hex characters) in the body. An empty body deletes it. |
//! | POST | `/api/ota` | The firmware does not take this route in `handle`: it streams the body (see `ota`). The answer here is 501. |

use core::fmt::{self, Write};

use crate::auth::{AuthError, Authorization, Decision};
use crate::buf::{ByteBuf, ByteOps};
use crate::command::ParseError;
use crate::dns::PORTAL_URL;
use crate::effect::EFFECTS;
use crate::engine::{Engine, Reply, hex};
use crate::game::GameKind;
use crate::layout::{Surface, TextMode, name_of};
use crate::map::{MAP_MAX, MapError};
use crate::ota::OtaError;
use crate::ports::{KvStore, PixelSink};
use crate::prog::{ProgError, SOURCE_MAX};
use crate::prog_run::{IdHex, ProgStatus};
use crate::remote_cfg::RemoteCfgError;
use crate::storage::{StorageError, encode_positions};

/// The path of the firmware update. The host program streams this body to `ota::receive`.
pub const OTA_PATH: &str = "/api/ota";

/// The longest command body in bytes. A command is one short line. The
/// longest is `prog set <source>` with a source of `SOURCE_MAX` bytes.
pub const MAX_BODY: usize = SOURCE_MAX + 64;

/// The longest request body in bytes. A map upload is the longest body.
pub const MAX_UPLOAD: usize = MAP_MAX;

/// The size of the response buffer. The largest answers are a frame of
/// `MAX_PIXELS` pixels and a map of `MAP_MAX` bytes.
pub const RESPONSE_MAX: usize = MAP_MAX;

const JSON: &str = "application/json";
const BINARY: &str = "application/octet-stream";
const HTML: &str = "text/html; charset=utf-8";
const CSS: &str = "text/css; charset=utf-8";
const JS: &str = "text/javascript; charset=utf-8";
const WASM: &str = "application/wasm";
const TEXT: &str = "text/plain; charset=utf-8";

/// The HTTP method of a request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
    Delete,
    /// Any other method. No route uses it.
    Other,
}

/// One request. `path` can have a query string. The handler ignores it.
#[derive(Clone, Copy, Debug)]
pub struct Request<'a> {
    pub method: Method,
    pub path: &'a str,
    pub body: &'a [u8],
    /// The `Authorization` header, if the request has one.
    pub authorization: Option<Authorization<'a>>,
}

/// A file of the control page, the mapping page, the preview or the WASM package.
/// The host program has the bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Index,
    Css,
    Js,
    Mapping,
    MappingJs,
    WizardJs,
    Preview,
    PreviewJs,
    WasmJs,
    Wasm,
}

impl Page {
    /// All page files. Each one has a route.
    pub const ALL: [Self; 10] = [
        Self::Index,
        Self::Css,
        Self::Js,
        Self::Mapping,
        Self::MappingJs,
        Self::WizardJs,
        Self::Preview,
        Self::PreviewJs,
        Self::WasmJs,
        Self::Wasm,
    ];

    /// Return the path of the file.
    pub const fn path(self) -> &'static str {
        FILES[self as usize].0
    }

    /// Return the `Content-Type` of the file.
    pub const fn content_type(self) -> &'static str {
        FILES[self as usize].1
    }
}

/// The path and the `Content-Type` of each page file, in the order of the enum `Page`.
const FILES: [(&str, &str); Page::ALL.len()] = [
    ("/", HTML),
    ("/app.css", CSS),
    ("/app.js", JS),
    ("/mapping", HTML),
    ("/mapping.js", JS),
    ("/wizard.js", JS),
    ("/preview", HTML),
    ("/preview.js", JS),
    ("/pkg/tree_web.js", JS),
    ("/pkg/tree_web_bg.wasm", WASM),
];

/// A buffer for the body of one response. It does not allocate.
#[derive(Debug, Default)]
pub struct Buffer {
    bytes: ByteBuf,
}

impl Buffer {
    /// Return the bytes that the handler wrote.
    pub fn as_slice(&self) -> &[u8] {
        &self.bytes
    }

    pub(crate) fn clear(&mut self) {
        self.bytes.clear();
    }

    /// Let `write` fill the whole buffer. It returns the number of bytes that it wrote.
    fn fill(
        &mut self,
        write: impl FnOnce(&mut [u8]) -> Result<usize, StorageError>,
    ) -> fmt::Result {
        self.bytes.reset_zeroed(RESPONSE_MAX);
        let length = write(&mut self.bytes).map_err(|_| fmt::Error)?;
        self.bytes.truncate(length);
        Ok(())
    }

    fn push(&mut self, bytes: &[u8]) -> fmt::Result {
        self.bytes.add_bytes(bytes).then_some(()).ok_or(fmt::Error)
    }
}

impl fmt::Write for Buffer {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.push(text.as_bytes())
    }
}

/// The body of a response.
#[derive(Debug, PartialEq, Eq)]
pub enum Body<'a> {
    /// The host program sends this page file.
    Page(Page),
    /// The host program sends these bytes.
    Bytes(&'a [u8]),
}

/// The answer to one request.
#[derive(Debug, PartialEq, Eq)]
pub struct Response<'a> {
    pub status: u16,
    pub content_type: &'static str,
    pub body: Body<'a>,
}

impl<'a> Response<'a> {
    fn page(page: Page) -> Self {
        Self {
            status: 200,
            content_type: page.content_type(),
            body: Body::Page(page),
        }
    }

    fn bytes(status: u16, content_type: &'static str, bytes: &'a [u8]) -> Self {
        Self {
            status,
            content_type,
            body: Body::Bytes(bytes),
        }
    }

    fn not_found() -> Self {
        Self::bytes(404, JSON, br#"{"error":"not found"}"#)
    }

    fn internal() -> Self {
        Self::bytes(500, JSON, br#"{"error":"buffer full"}"#)
    }

    fn ok() -> Self {
        Self::bytes(200, JSON, br#"{"ok":true}"#)
    }

    fn store_failed() -> Self {
        Self::bytes(500, JSON, br#"{"error":"StoreFailed"}"#)
    }

    fn map_error(error: MapError) -> Self {
        match error {
            MapError::TooLong => Self::bytes(413, JSON, br#"{"error":"TooLong"}"#),
            MapError::Invalid => Self::bytes(400, JSON, br#"{"error":"BadMap"}"#),
            MapError::WrongCount => Self::bytes(400, JSON, br#"{"error":"WrongCount"}"#),
            MapError::Store(_) => Self::store_failed(),
        }
    }

    /// The answer for a firmware update: `Ok` means that the firmware restarts soon.
    pub fn ota(result: Result<(), OtaError>) -> Self {
        match result {
            Ok(()) => Self::bytes(200, JSON, br#"{"ok":true,"restart":true}"#),
            Err(error) => Self::bytes(error.status(), JSON, error.json()),
        }
    }

    /// The answer for a request without the right token.
    pub fn unauthorized() -> Self {
        Self::bytes(401, JSON, br#"{"error":"Unauthorized"}"#)
    }

    fn token_saved(protected: bool) -> Self {
        if protected {
            Self::bytes(200, JSON, br#"{"ok":true,"protected":true}"#)
        } else {
            Self::bytes(200, JSON, br#"{"ok":true,"protected":false}"#)
        }
    }

    fn token_error(error: AuthError) -> Self {
        match error {
            AuthError::Invalid => Self::bytes(400, JSON, br#"{"error":"BadToken"}"#),
            AuthError::Store(_) => Self::store_failed(),
        }
    }

    fn not_supported() -> Self {
        Self::bytes(501, JSON, br#"{"error":"NotSupported"}"#)
    }

    /// The answer for a body that is too long or that is not UTF-8 text.
    pub fn bad_body() -> Self {
        Self::bytes(400, JSON, br#"{"error":"BadBody"}"#)
    }
}

/// Make the response from the text that the handler wrote in `out`.
/// A write error means that the buffer is full.
fn reply<'a>(
    status: u16,
    content_type: &'static str,
    written: fmt::Result,
    out: &'a Buffer,
) -> Response<'a> {
    match written {
        Ok(()) => Response::bytes(status, content_type, out.as_slice()),
        Err(fmt::Error) => Response::internal(),
    }
}

/// A text for the inside of a JSON string. The text has no control character,
/// thus only the quote and the backslash need an escape.
struct JsonText<'a>(&'a str);

impl fmt::Display for JsonText<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for c in self.0.chars() {
            if matches!(c, '"' | '\\') {
                f.write_char('\\')?;
            }
            f.write_char(c)?;
        }
        Ok(())
    }
}

fn write_effects(w: &mut impl fmt::Write) -> fmt::Result {
    for (index, effect) in EFFECTS.iter().enumerate() {
        let separator = if index == 0 { "" } else { "," };
        write!(w, "{separator}\"{}\"", effect.name)?;
    }
    Ok(())
}

/// The program fields of `/api/state`. An id is empty when it is not set.
struct ProgJson(ProgStatus);

impl fmt::Display for ProgJson {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let p = self.0;
        write!(
            f,
            r#""prog":"{}","prog_id":"{}","prog_good":"{}","prog_failed":"{}","#,
            p.state.name(),
            IdHex(p.id),
            IdHex(p.good),
            IdHex(p.failed),
        )
    }
}

/// Write the state as JSON. It has the effect list so that the page can show it.
fn write_state<S: PixelSink, K: KvStore>(
    w: &mut impl fmt::Write,
    engine: &Engine<S, K>,
) -> fmt::Result {
    let status = &engine.shown_status();
    let config = engine.config();
    let pixels = engine.frame().pixels().len();
    let now_ms = engine.now_ms();
    let remote = engine.remote_flags();
    let network = engine.network();
    let boot = engine.boot_info();
    write!(
        w,
        concat!(
            r#"{{"on":{},"effect":"{}","brightness":{},"speed":{},"#,
            r#""color_a":"{}","color_b":"{}","scanning":{},"game":"{}","play":"{}","lives":{},"score":{},"#,
            r#""schedule":"{}","walls":"{}","effects":["#
        ),
        status.on,
        status.effect,
        status.brightness,
        status.speed,
        hex(status.color_a),
        hex(status.color_b),
        status.scanning,
        status.game,
        status.play.map_or("none", GameKind::name),
        status.lives,
        status.score,
        status.schedule,
        if status.walls { "on" } else { "off" },
    )?;
    write_effects(w)?;
    write!(
        w,
        concat!(
            r#"],"pixels":{},"order":"{}","data_khz":{},"current_ma":{},"#,
            r#""scale_mm":{},"seed":{},"palette":"{}","text":"{}","#,
            r#""textmode":"{}","textsurface":"{}","textspin":{},"textx":{},"textz":{},"textdir":{},"textfront":{},"#,
            r#""time_ms":{},"wifi":"{}","ip":"{}",{}"#,
            r#""remote_url_set":{},"remote_key_set":{},"remote":"{}","reset":"{}","boots":{}}}"#
        ),
        pixels,
        config.color_order.name(),
        config.data_speed.khz(),
        config.current_limit_ma,
        status.scale_mm,
        status.seed,
        status.palette,
        JsonText(status.text.as_str()),
        name_of(&TextMode::ALL, status.layout.mode),
        name_of(&Surface::ALL, status.layout.surface),
        status.layout.spin,
        status.layout.x_mm,
        status.layout.z_mm,
        status.layout.dir_deg,
        status.layout.front_deg,
        now_ms,
        network.wifi.name(),
        network.ip,
        ProgJson(status.program),
        remote.0,
        remote.1,
        status.remote,
        boot.reset,
        boot.boots,
    )
}

fn state<'a, S: PixelSink, K: KvStore>(engine: &Engine<S, K>, out: &'a mut Buffer) -> Response<'a> {
    let written = write_state(out, engine);
    reply(200, JSON, written, out)
}

fn frame<'a, S: PixelSink, K: KvStore>(engine: &Engine<S, K>, out: &'a mut Buffer) -> Response<'a> {
    let pixels = engine.frame().pixels();
    let written = pixels.iter().try_for_each(|c| out.push(&[c.r, c.g, c.b]));
    reply(200, BINARY, written, out)
}

fn map_get<'a, S: PixelSink, K: KvStore>(
    engine: &Engine<S, K>,
    out: &'a mut Buffer,
) -> Response<'a> {
    let written = out.fill(|bytes| encode_positions(engine.positions(), bytes));
    reply(200, BINARY, written, out)
}

fn map_post<S: PixelSink, K: KvStore>(engine: &mut Engine<S, K>, body: &[u8]) -> Response<'static> {
    match engine.save_map(body) {
        Ok(()) => Response::ok(),
        Err(error) => Response::map_error(error),
    }
}

fn map_delete<S: PixelSink, K: KvStore>(engine: &mut Engine<S, K>) -> Response<'static> {
    match engine.clear_map() {
        Ok(()) => Response::ok(),
        Err(_) => Response::store_failed(),
    }
}

/// A command that is wrong gives 400. A change that the store cannot save gives 500.
fn bad_command(error: ParseError, out: &mut Buffer) -> Response<'_> {
    let status = if error == ParseError::StoreFailed {
        500
    } else {
        400
    };
    let written = match error {
        ParseError::Program(e) => write_prog_error(out, e),
        _ => write!(out, r#"{{"error":"{error:?}"}}"#),
    };
    reply(status, JSON, written, out)
}

/// A compile error with its kind and its place.
fn write_prog_error(out: &mut Buffer, e: ProgError) -> fmt::Result {
    write!(
        out,
        r#"{{"error":"Program","kind":"{:?}","line":{},"col":{}}}"#,
        e.kind, e.line, e.col
    )
}

/// The source of the saved program as text, or 404.
fn prog_get<'a, S: PixelSink, K: KvStore>(
    engine: &Engine<S, K>,
    out: &'a mut Buffer,
) -> Response<'a> {
    let found = out.fill(|bytes| {
        engine
            .program_source(bytes)
            .ok_or(StorageError::BufferTooSmall)
    });
    match found {
        Ok(()) => Response::bytes(200, TEXT, out.as_slice()),
        Err(_) => Response::bytes(404, JSON, br#"{"error":"NoProgram"}"#),
    }
}

/// Return the command line. A long body or a body that is not UTF-8 gives `None`.
/// The handler does not cut a long command.
fn command_line(body: &[u8]) -> Option<&str> {
    core::str::from_utf8(body)
        .ok()
        .filter(|line| line.len() <= MAX_BODY)
}

fn command<'a, S: PixelSink, K: KvStore>(
    engine: &mut Engine<S, K>,
    body: &[u8],
    out: &'a mut Buffer,
) -> Response<'a> {
    let Some(line) = command_line(body) else {
        return Response::bad_body();
    };
    match engine.execute_line(line) {
        Ok(Reply::Done | Reply::Status(_)) => state(engine, out),
        Err(error) => bad_command(error, out),
    }
}

fn token_post<S: PixelSink, K: KvStore>(
    engine: &mut Engine<S, K>,
    body: &[u8],
) -> Response<'static> {
    let Some(text) = command_line(body) else {
        return Response::bad_body();
    };
    match engine.set_token(text.trim()) {
        Ok(()) => Response::token_saved(engine.auth().is_set()),
        Err(error) => Response::token_error(error),
    }
}

/// Save the URL or the key of the remote link. The answer never has the value.
fn remote_post<S: PixelSink, K: KvStore>(
    engine: &mut Engine<S, K>,
    body: &[u8],
    set: fn(&mut Engine<S, K>, &str) -> Result<(), RemoteCfgError>,
    invalid: &'static [u8],
) -> Response<'static> {
    let Some(text) = command_line(body) else {
        return Response::bad_body();
    };
    match set(engine, text.trim()) {
        Ok(()) => Response::ok(),
        Err(RemoteCfgError::Invalid) => Response::bytes(400, JSON, invalid),
        Err(RemoteCfgError::Store(_)) => Response::store_failed(),
    }
}

fn page_for(method: Method, path: &str) -> Option<Page> {
    if method != Method::Get {
        return None;
    }
    Page::ALL.into_iter().find(|page| page.path() == path)
}

fn map_api<'a, S: PixelSink, K: KvStore>(
    engine: &mut Engine<S, K>,
    request: &Request<'_>,
    out: &'a mut Buffer,
) -> Response<'a> {
    match request.method {
        Method::Get => map_get(engine, out),
        Method::Post => map_post(engine, request.body),
        Method::Delete => map_delete(engine),
        Method::Other => Response::not_found(),
    }
}

/// The answer for a route that `api` does not know. The firmware update has its own
/// route: the firmware streams its body before `handle` runs.
fn other(method: Method, path: &str) -> Response<'static> {
    if method == Method::Post && path == OTA_PATH {
        return Response::not_supported();
    }
    Response::not_found()
}

/// The routes that only read the state.
fn read_api<'a, S: PixelSink, K: KvStore>(
    engine: &Engine<S, K>,
    method: Method,
    path: &str,
    out: &'a mut Buffer,
) -> Response<'a> {
    match (method, path) {
        (Method::Get, "/api/state") => state(engine, out),
        (Method::Get, "/api/frame") => frame(engine, out),
        (Method::Get, "/api/prog") => prog_get(engine, out),
        _ => other(method, path),
    }
}

fn api<'a, S: PixelSink, K: KvStore>(
    engine: &mut Engine<S, K>,
    request: &Request<'_>,
    path: &str,
    out: &'a mut Buffer,
) -> Response<'a> {
    match (request.method, path) {
        (Method::Post, "/api/cmd") => command(engine, request.body, out),
        (Method::Post, "/api/token") => token_post(engine, request.body),
        (_, "/api/map") => map_api(engine, request, out),
        _ => remote_api(engine, request, path, out),
    }
}

/// The routes of the remote link settings.
fn remote_api<'a, S: PixelSink, K: KvStore>(
    engine: &mut Engine<S, K>,
    request: &Request<'_>,
    path: &str,
    out: &'a mut Buffer,
) -> Response<'a> {
    match (request.method, path) {
        (Method::Post, "/api/remote-url") => remote_post(
            engine,
            request.body,
            Engine::set_remote_url,
            br#"{"error":"BadRemoteUrl"}"#,
        ),
        (Method::Post, "/api/remote-key") => remote_post(
            engine,
            request.body,
            Engine::set_remote_key,
            br#"{"error":"BadRemoteKey"}"#,
        ),
        _ => read_api(engine, request.method, path, out),
    }
}

/// Check the token of a request. The firmware calls this before it streams a
/// firmware update, because `handle` does not see that body.
pub fn authorize<S: PixelSink, K: KvStore>(
    engine: &Engine<S, K>,
    method: Method,
    path: &str,
    authorization: Option<Authorization<'_>>,
) -> Decision {
    engine.auth().check(method, path, authorization)
}

/// Answer one request. The handler does not render: the caller ticks the
/// engine. `out` holds the body of a JSON or binary answer.
pub fn handle<'a, S: PixelSink, K: KvStore>(
    engine: &mut Engine<S, K>,
    request: &Request<'_>,
    out: &'a mut Buffer,
) -> Response<'a> {
    out.clear();
    let path = request.path.split('?').next().unwrap_or_default();
    let decision = authorize(engine, request.method, path, request.authorization);
    if decision.is_denied() {
        return Response::unauthorized();
    }
    match page_for(request.method, path) {
        Some(page) => Response::page(page),
        None => api(engine, request, path, out),
    }
}

/// Return the page address for a captive portal redirect, or `None`.
///
/// A phone asks for a page of its own choice to test the network (for example
/// `/generate_204`). In hotspot mode with the captive portal on, the firmware
/// answers an unknown page (`status` 404) with a redirect to this address.
/// The paths of the API are not redirected, so a client sees the error.
pub fn captive_redirect(method: Method, path: &str, status: u16) -> Option<&'static str> {
    let unknown_page = status == 404 && method == Method::Get && !path.starts_with("/api/");
    unknown_page.then_some(PORTAL_URL)
}

/// Read a request body into `buf`. `read` is the read function of the server.
/// The loop stops when `buf` is full or when `read` gives 0 bytes.
/// Return the number of bytes in `buf`.
pub fn read_body<E>(
    mut read: impl FnMut(&mut [u8]) -> Result<usize, E>,
    buf: &mut [u8],
) -> Result<usize, E> {
    let mut filled = 0;
    while filled < buf.len() {
        let count = read(&mut buf[filled..])?;
        if count == 0 {
            break;
        }
        filled += count;
    }
    Ok(filled)
}

#[cfg(test)]
mod page_routes;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::frame::{MAX_PIXELS, PixelPos};
    use crate::net::WifiState;
    use crate::net_info::NetInfo;
    use crate::remote_state::RemoteState;
    use crate::storage::{encode_positions, positions_len};
    use crate::testing::{FakeSink, FakeStore};
    use std::string::String;
    use std::vec::Vec;

    const T0: u64 = 100_000;

    fn engine() -> Engine<FakeSink, FakeStore> {
        let positions = [
            PixelPos::new(0, 0, 0),
            PixelPos::new(0, 0, 500),
            PixelPos::new(0, 0, 900),
        ];
        let mut engine = Engine::new(FakeSink::default(), FakeStore::default(), &positions);
        let config = Config {
            pixel_count: 3,
            ..Config::default()
        };
        engine.set_config(config).unwrap();
        engine.execute_line("on").unwrap();
        engine
    }

    fn call(
        engine: &mut Engine<FakeSink, FakeStore>,
        method: Method,
        path: &str,
        body: &[u8],
    ) -> (u16, &'static str, Result<Page, Vec<u8>>) {
        let mut out = Buffer::default();
        let request = Request {
            method,
            path,
            body,
            authorization: None,
        };
        let response = handle(engine, &request, &mut out);
        let body = match response.body {
            Body::Page(page) => Ok(page),
            Body::Bytes(bytes) => Err(bytes.to_vec()),
        };
        (response.status, response.content_type, body)
    }

    fn text(body: Result<Page, Vec<u8>>) -> String {
        String::from_utf8(body.unwrap_err()).unwrap()
    }

    fn get(engine: &mut Engine<FakeSink, FakeStore>, path: &str) -> (u16, &'static str, String) {
        let (status, content_type, body) = call(engine, Method::Get, path, b"");
        (status, content_type, text(body))
    }

    fn post(engine: &mut Engine<FakeSink, FakeStore>, body: &str) -> (u16, String) {
        let (status, _, body) = call(engine, Method::Post, "/api/cmd", body.as_bytes());
        (status, text(body))
    }

    #[test]
    fn page_routes_give_their_files() {
        let mut engine = engine();
        for (path, page, content_type) in [
            ("/", Page::Index, HTML),
            ("/app.css", Page::Css, CSS),
            ("/app.js", Page::Js, JS),
            ("/mapping", Page::Mapping, HTML),
            ("/mapping.js", Page::MappingJs, JS),
            ("/wizard.js", Page::WizardJs, JS),
            ("/preview", Page::Preview, HTML),
            ("/preview.js", Page::PreviewJs, JS),
            ("/pkg/tree_web.js", Page::WasmJs, JS),
            ("/pkg/tree_web_bg.wasm", Page::Wasm, WASM),
        ] {
            let answer = call(&mut engine, Method::Get, path, b"");
            assert_eq!(answer, (200, content_type, Ok(page)), "{path}");
        }
    }

    #[test]
    fn state_is_json_with_the_effect_list() {
        let (status, content_type, body) = get(&mut engine(), "/api/state");
        assert_eq!((status, content_type), (200, JSON));
        let names: Vec<String> = EFFECTS
            .iter()
            .map(|e| std::format!("\"{}\"", e.name))
            .collect();
        let expected = std::format!(
            concat!(
                r#"{{"on":true,"effect":"{}","brightness":100,"speed":70,"#,
                r#""color_a":"ffffff","color_b":"000000","scanning":false,"#,
                r#""game":"off","play":"none","lives":0,"score":0,"schedule":"none","walls":"off","#,
                r#""effects":[{}],"pixels":3,"order":"rgb","data_khz":800,"#,
                r#""current_ma":2000,"scale_mm":1000,"seed":0,"palette":"custom","#,
                r#""text":"Wesołych Świąt 🎄","textmode":"letters","textsurface":"front","#,
                r#""textspin":false,"textx":0,"textz":0,"textdir":0,"textfront":0,"time_ms":0,"wifi":"none","ip":"","#,
                r#""prog":"none","prog_id":"","prog_good":"","prog_failed":"","#,
                r#""remote_url_set":false,"remote_key_set":false,"remote":"off","reset":"unknown","boots":0}}"#
            ),
            EFFECTS[0].name,
            names.join(","),
        );
        assert_eq!(body, expected);
    }

    #[test]
    fn game_commands_change_the_game_in_the_state() {
        let mut engine = engine();
        let (status, body) = post(&mut engine, "game snake start");
        assert_eq!(status, 200);
        assert!(body.contains(r#""game":"playing","play":"snake","lives":0,"score":0"#));
        assert!(
            post(&mut engine, "game snake left")
                .1
                .contains(r#""game":"playing""#)
        );
        assert!(
            post(&mut engine, "game snake stop")
                .1
                .contains(r#""game":"off""#)
        );
        assert_eq!(post(&mut engine, "game snake jump").0, 400);
    }

    #[test]
    fn breakout_commands_show_the_play_and_the_lives_in_the_state() {
        let mut engine = engine();
        assert_eq!(post(&mut engine, "pixels 750").0, 200);
        let (status, body) = post(&mut engine, "game breakout start");
        assert_eq!(status, 200);
        assert!(body.contains(r#""game":"playing","play":"breakout","lives":3,"score":0"#));
        assert_eq!(post(&mut engine, "game breakout left").0, 200);
        assert_eq!(post(&mut engine, "game breakout release").0, 200);
        assert_eq!(post(&mut engine, "game breakout jump").0, 400);
        assert_eq!(post(&mut engine, "game breakout left now").0, 400);
        let (_, body) = post(&mut engine, "game breakout stop");
        assert!(body.contains(r#""game":"off","play":"none","lives":0"#));
    }

    #[test]
    fn the_walls_command_keeps_the_game_and_shows_in_the_state() {
        let mut engine = engine();
        post(&mut engine, "game snake start");
        let (status, body) = post(&mut engine, "game snake walls on");
        assert_eq!(status, 200);
        assert!(body.contains(r#""game":"playing""#));
        assert!(body.contains(r#""walls":"on""#));
        let (status, body) = post(&mut engine, "game snake walls off");
        assert_eq!(status, 200);
        assert!(body.contains(r#""game":"playing""#));
        assert!(body.contains(r#""walls":"off""#));
        assert_eq!(post(&mut engine, "game snake walls maybe").0, 400);
        assert_eq!(post(&mut engine, "game snake walls").0, 400);
    }

    #[test]
    fn the_look_commands_change_the_state() {
        let mut engine = engine();
        let (status, body) = post(&mut engine, "scale 500");
        assert_eq!(status, 200);
        assert!(body.contains(r#""scale_mm":500,"seed":0,"palette":"custom""#));
        let (_, body) = post(&mut engine, "seed 4294967295");
        assert!(body.contains(r#""seed":4294967295"#));
        let (_, body) = post(&mut engine, "palette ice");
        assert!(body.contains(r#""color_a":"a0d0ff","color_b":"ffffff""#));
        assert!(body.contains(r#""palette":"ice""#));
        let (_, body) = post(&mut engine, "color a ff0000");
        assert!(body.contains(r#""palette":"custom""#));
    }

    #[test]
    fn bad_look_commands_give_400_with_the_error() {
        let mut engine = engine();
        for (line, error) in [
            ("scale 49", "OutOfRange"),
            ("scale x", "BadNumber"),
            ("seed 4294967296", "OutOfRange"),
            ("palette rainbow", "UnknownPalette"),
        ] {
            let (status, body) = post(&mut engine, line);
            assert_eq!(status, 400, "{line}");
            assert!(body.contains(error), "{line}");
        }
    }

    #[test]
    fn the_state_shows_the_schedule() {
        let mut engine = engine();
        let (status, body) = post(&mut engine, "schedule on 18:00 off 23:30");
        assert_eq!(status, 200);
        assert!(body.contains(r#""schedule":"18:00-23:30/no-time""#));
        let (status, body) = post(&mut engine, "schedule on 25:00 off 23:30");
        assert_eq!((status, body.as_str()), (400, r#"{"error":"BadTime"}"#));
        assert!(
            post(&mut engine, "schedule clear")
                .1
                .contains(r#""schedule":"none""#)
        );
    }

    #[test]
    fn command_changes_the_state() {
        let mut engine = engine();
        let (status, body) = post(&mut engine, "brightness 40");
        assert_eq!(status, 200);
        assert!(body.contains(r#""brightness":40"#));
        assert!(post(&mut engine, "color a 00ff10").1.contains("00ff10"));
        assert!(post(&mut engine, "off").1.contains(r#""on":false"#));
        assert!(post(&mut engine, "status").1.contains(r#""on":false"#));
        assert!(get(&mut engine, "/api/state").2.contains(r#""on":false"#));
    }

    #[test]
    fn setting_commands_change_the_state() {
        let mut engine = engine();
        let (status, body) = post(&mut engine, "pixels 7");
        assert_eq!(status, 200);
        assert!(body.contains(r#""pixels":7"#));
        for line in ["order bgr", "data 400", "current 3000"] {
            post(&mut engine, line);
        }
        let (_, _, body) = get(&mut engine, "/api/state");
        assert!(body.contains(r#""order":"bgr","data_khz":400,"current_ma":3000"#));
    }

    #[test]
    fn a_setting_that_does_not_save_gives_500() {
        let mut engine = engine();
        engine.store_mut().fail = true;
        let (status, body) = post(&mut engine, "order grb");
        assert_eq!((status, body.as_str()), (500, r#"{"error":"StoreFailed"}"#));
    }

    #[test]
    fn bad_command_gives_400() {
        let mut engine = engine();
        let (status, body) = post(&mut engine, "effect nothing");
        assert_eq!(
            (status, body.as_str()),
            (400, r#"{"error":"UnknownEffect"}"#)
        );
        assert_eq!(post(&mut engine, "").0, 400);
    }

    #[test]
    fn long_body_and_bad_text_give_bad_body() {
        let mut engine = engine();
        let long = std::format!("speed 30{}", " ".repeat(MAX_BODY));
        let (status, body) = post(&mut engine, &long);
        assert_eq!((status, body.as_str()), (400, r#"{"error":"BadBody"}"#));
        let exact = std::format!("speed 30{}", " ".repeat(MAX_BODY - 8));
        assert!(post(&mut engine, &exact).1.contains(r#""speed":30"#));
        let (status, _, body) = call(&mut engine, Method::Post, "/api/cmd", &[0xff, 0xfe]);
        assert_eq!(
            (status, text(body).as_str()),
            (400, r#"{"error":"BadBody"}"#)
        );
    }

    #[test]
    fn bad_body_response_is_json() {
        let response = Response::bad_body();
        assert_eq!((response.status, response.content_type), (400, JSON));
        assert_eq!(response.body, Body::Bytes(br#"{"error":"BadBody"}"#));
    }

    #[test]
    fn frame_has_three_bytes_for_each_pixel() {
        let mut engine = engine();
        post(&mut engine, "effect solid");
        post(&mut engine, "color a ff0000");
        engine.tick(T0);
        let (status, content_type, body) = call(&mut engine, Method::Get, "/api/frame", b"");
        assert_eq!((status, content_type), (200, BINARY));
        assert_eq!(body.unwrap_err(), [255, 0, 0].repeat(3));
    }

    #[test]
    fn off_gives_a_black_frame() {
        let mut engine = engine();
        post(&mut engine, "off");
        engine.tick(T0);
        let body = call(&mut engine, Method::Get, "/api/frame", b"").2;
        assert_eq!(body.unwrap_err(), [0; 9]);
    }

    #[test]
    fn the_largest_frame_fits_the_buffer() {
        let mut engine = engine();
        let config = Config {
            pixel_count: MAX_PIXELS as u16,
            ..Config::default()
        };
        engine.set_config(config).unwrap();
        engine.execute_line("on").unwrap();
        let body = call(&mut engine, Method::Get, "/api/frame", b"").2;
        assert_eq!(body.unwrap_err().len(), MAX_PIXELS * 3);
    }

    fn map_record(count: usize) -> Vec<u8> {
        let positions: Vec<PixelPos> = (0..count as i16).map(|i| PixelPos::new(i, 2, 3)).collect();
        let mut buf = std::vec![0u8; positions_len(count)];
        encode_positions(&positions, &mut buf).unwrap();
        buf
    }

    fn map_call(
        engine: &mut Engine<FakeSink, FakeStore>,
        method: Method,
        body: &[u8],
    ) -> (u16, Vec<u8>) {
        let (status, _, body) = call(engine, method, "/api/map", body);
        (status, body.unwrap_err())
    }

    #[test]
    fn get_map_gives_the_binary_record() {
        let mut engine = engine();
        let (status, content_type, body) = call(&mut engine, Method::Get, "/api/map", b"");
        assert_eq!((status, content_type), (200, BINARY));
        let mut expected = std::vec![0u8; positions_len(3)];
        encode_positions(engine.positions(), &mut expected).unwrap();
        assert_eq!(body.unwrap_err(), expected);
    }

    #[test]
    fn post_map_saves_the_record_and_get_map_gives_it_back() {
        let mut engine = engine();
        let record = map_record(3);
        let (status, body) = map_call(&mut engine, Method::Post, &record);
        assert_eq!((status, body.as_slice()), (200, &br#"{"ok":true}"#[..]));
        assert_eq!(map_call(&mut engine, Method::Get, b""), (200, record));
    }

    #[test]
    fn post_map_rejects_bad_records() {
        let mut engine = engine();
        let mut damaged = map_record(3);
        damaged[4] ^= 1;
        let cases = [
            (damaged, 400, r#"{"error":"BadMap"}"#),
            (map_record(2), 400, r#"{"error":"WrongCount"}"#),
            (std::vec![0; MAP_MAX + 1], 413, r#"{"error":"TooLong"}"#),
        ];
        for (body, status, text) in cases {
            let answer = map_call(&mut engine, Method::Post, &body);
            assert_eq!(answer, (status, text.as_bytes().to_vec()));
        }
        assert!(engine.store_mut().entries.is_empty());
    }

    #[test]
    fn a_map_for_750_pixels_is_imported_and_read_back() {
        let mut engine = engine();
        let config = Config {
            pixel_count: 750,
            ..Config::default()
        };
        engine.set_config(config).unwrap();
        engine.execute_line("on").unwrap();
        let record = map_record(750);
        let (status, body) = map_call(&mut engine, Method::Post, &record);
        assert_eq!((status, body.as_slice()), (200, &br#"{"ok":true}"#[..]));
        assert_eq!(map_call(&mut engine, Method::Get, b""), (200, record));
    }

    #[test]
    fn a_store_error_gives_500() {
        let mut engine = engine();
        engine.store_mut().fail = true;
        let answer = map_call(&mut engine, Method::Post, &map_record(3));
        assert_eq!(answer, (500, br#"{"error":"StoreFailed"}"#.to_vec()));
        let answer = map_call(&mut engine, Method::Delete, b"");
        assert_eq!(answer, (500, br#"{"error":"StoreFailed"}"#.to_vec()));
    }

    #[test]
    fn delete_map_restores_the_spiral() {
        let mut engine = engine();
        map_call(&mut engine, Method::Post, &map_record(3));
        let (status, _) = map_call(&mut engine, Method::Delete, b"");
        assert_eq!(status, 200);
        assert_eq!(engine.positions(), crate::default_positions(3).as_slice());
        assert!(engine.store_mut().entries.is_empty());
    }

    #[test]
    fn the_largest_map_fits_the_response_buffer() {
        let mut engine = engine();
        let config = Config {
            pixel_count: 680,
            ..Config::default()
        };
        engine.set_config(config).unwrap();
        engine.execute_line("on").unwrap();
        engine.clear_map().unwrap();
        let (status, body) = map_call(&mut engine, Method::Get, b"");
        assert_eq!((status, body.len()), (200, positions_len(680)));
        assert_eq!(map_call(&mut engine, Method::Post, &body).0, 200);
    }

    #[test]
    fn the_largest_map_fits_the_buffer() {
        let mut engine = engine();
        let config = Config {
            pixel_count: MAX_PIXELS as u16,
            ..Config::default()
        };
        engine.set_config(config).unwrap();
        engine.execute_line("on").unwrap();
        engine.clear_map().unwrap();
        let (status, body) = map_call(&mut engine, Method::Get, b"");
        assert_eq!((status, body.len()), (200, positions_len(MAX_PIXELS)));
    }

    #[test]
    fn ota_in_the_handler_is_not_supported() {
        let (status, _, body) = call(&mut engine(), Method::Post, "/api/ota", b"x");
        assert_eq!(
            (status, text(body).as_str()),
            (501, r#"{"error":"NotSupported"}"#)
        );
        assert_eq!(get(&mut engine(), "/api/ota").0, 404);
    }

    #[test]
    fn ota_answers() {
        let ok = Response::ota(Ok(()));
        assert_eq!((ok.status, ok.content_type), (200, JSON));
        assert_eq!(ok.body, Body::Bytes(br#"{"ok":true,"restart":true}"#));
        let error = Response::ota(Err(OtaError::TooLarge));
        assert_eq!((error.status, error.content_type), (413, JSON));
        assert_eq!(error.body, Body::Bytes(br#"{"error":"TooLarge"}"#));
    }

    #[test]
    fn query_string_is_ignored() {
        assert_eq!(get(&mut engine(), "/api/state?x=1").0, 200);
        let answer = call(&mut engine(), Method::Get, "/?v=2", b"");
        assert_eq!(answer.2, Ok(Page::Index));
    }

    #[test]
    fn an_unknown_page_gets_a_redirect_to_the_portal() {
        for path in ["/generate_204", "/hotspot-detect.html", "/x?y=1", "/api"] {
            assert_eq!(
                captive_redirect(Method::Get, path, 404),
                Some(PORTAL_URL),
                "{path}"
            );
        }
    }

    #[test]
    fn only_an_unknown_page_gets_a_redirect() {
        assert_eq!(captive_redirect(Method::Get, "/", 200), None);
        assert_eq!(captive_redirect(Method::Post, "/x", 404), None);
        assert_eq!(captive_redirect(Method::Get, "/api/cmd", 404), None);
    }

    #[test]
    fn unknown_route_and_wrong_method_give_404() {
        let mut engine = engine();
        let (status, content_type, body) = get(&mut engine, "/missing");
        assert_eq!((status, content_type), (404, JSON));
        assert_eq!(body, r#"{"error":"not found"}"#);
        assert_eq!(get(&mut engine, "/api/cmd").0, 404);
        for (method, path) in [
            (Method::Other, "/api/map"),
            (Method::Post, "/api/state"),
            (Method::Post, "/"),
            (Method::Other, "/api/frame"),
            (Method::Other, "/"),
        ] {
            assert_eq!(call(&mut engine, method, path, b"").0, 404, "{path}");
        }
    }

    #[test]
    fn a_full_buffer_gives_500() {
        let mut out = Buffer::default();
        let response = reply(200, JSON, Err(fmt::Error), &out);
        assert_eq!(response.status, 500);
        assert_eq!(response.body, Body::Bytes(br#"{"error":"buffer full"}"#));
        assert!(out.push(&[0; RESPONSE_MAX]).is_ok());
        assert!(out.write_str("x").is_err());
    }

    struct Failing;

    impl fmt::Write for Failing {
        fn write_str(&mut self, _: &str) -> fmt::Result {
            Err(fmt::Error)
        }
    }

    #[test]
    fn write_errors_are_returned() {
        assert!(write_state(&mut Failing, &engine()).is_err());
        assert!(write_effects(&mut Failing).is_err());
    }

    #[test]
    fn handle_clears_the_buffer_of_the_last_answer() {
        let mut engine = engine();
        let mut out = Buffer::default();
        let request = |path| Request {
            method: Method::Get,
            path,
            body: b"",
            authorization: None,
        };
        handle(&mut engine, &request("/api/frame"), &mut out);
        let response = handle(&mut engine, &request("/api/state"), &mut out);
        let Body::Bytes(bytes) = response.body else {
            panic!("the state is not a page");
        };
        assert!(bytes.starts_with(b"{\"on\""));
    }

    const TOKEN: &str = "s3cret-token-1";

    fn call_with(
        engine: &mut Engine<FakeSink, FakeStore>,
        method: Method,
        path: &str,
        header: Option<&str>,
    ) -> (u16, String) {
        let mut out = Buffer::default();
        let request = Request {
            method,
            path,
            body: b"speed 40",
            authorization: header.map(Authorization),
        };
        let response = handle(engine, &request, &mut out);
        let Body::Bytes(bytes) = response.body else {
            return (response.status, String::new());
        };
        (response.status, String::from_utf8(bytes.to_vec()).unwrap())
    }

    fn engine_with_token() -> Engine<FakeSink, FakeStore> {
        let mut engine = engine();
        engine.set_default_token(TOKEN).unwrap();
        engine
    }

    #[test]
    fn token_unset_lets_a_command_pass() {
        let mut engine = engine();
        let (status, body) = call_with(&mut engine, Method::Post, "/api/cmd", None);
        assert_eq!(status, 200);
        assert!(body.contains(r#""speed":40"#));
    }

    #[test]
    fn no_token_gives_401_and_does_not_run_the_command() {
        let mut engine = engine_with_token();
        let answer = call_with(&mut engine, Method::Post, "/api/cmd", None);
        assert_eq!(answer, (401, String::from(r#"{"error":"Unauthorized"}"#)));
        assert_eq!(engine.status().speed, 70);
    }

    #[test]
    fn wrong_token_gives_401() {
        let mut engine = engine_with_token();
        let header = Some("Bearer wrong-token-99");
        assert_eq!(
            call_with(&mut engine, Method::Post, "/api/cmd", header).0,
            401
        );
        assert_eq!(
            call_with(&mut engine, Method::Delete, "/api/map", header).0,
            401
        );
        assert_eq!(engine.status().speed, 70);
    }

    #[test]
    fn right_token_runs_the_command() {
        let mut engine = engine_with_token();
        let header = Some("Bearer s3cret-token-1");
        let (status, body) = call_with(&mut engine, Method::Post, "/api/cmd", header);
        assert_eq!(status, 200);
        assert!(body.contains(r#""speed":40"#));
    }

    #[test]
    fn get_state_and_pages_stay_open_with_a_token() {
        let mut engine = engine_with_token();
        assert_eq!(
            call_with(&mut engine, Method::Get, "/api/state", None).0,
            200
        );
        assert_eq!(
            call_with(&mut engine, Method::Get, "/api/frame", None).0,
            200
        );
        assert_eq!(call_with(&mut engine, Method::Get, "/", None).0, 200);
    }

    #[test]
    fn authorize_protects_the_ota_route() {
        let engine = engine_with_token();
        let header = Some(Authorization("Bearer s3cret-token-1"));
        let denied = authorize(&engine, Method::Post, OTA_PATH, None);
        assert!(denied.is_denied());
        assert!(!authorize(&engine, Method::Post, OTA_PATH, header).is_denied());
    }

    #[test]
    fn the_page_sets_the_token_and_then_the_token_is_needed() {
        let mut engine = engine();
        let saved = call(&mut engine, Method::Post, "/api/token", TOKEN.as_bytes());
        assert_eq!(saved.0, 200);
        assert_eq!(text(saved.2), r#"{"ok":true,"protected":true}"#);
        assert_eq!(
            call_with(&mut engine, Method::Post, "/api/cmd", None).0,
            401
        );
        let header = Some("Bearer s3cret-token-1");
        let (status, _) = call_with(&mut engine, Method::Post, "/api/token", header);
        assert_eq!(status, 400);
        let (status, _) = call_with(&mut engine, Method::Post, "/api/token", None);
        assert_eq!(status, 401);
    }

    #[test]
    fn an_empty_body_clears_the_token() {
        let mut engine = engine();
        post_token(&mut engine, TOKEN);
        let mut out = Buffer::default();
        let request = Request {
            method: Method::Post,
            path: "/api/token",
            body: b"\n",
            authorization: Some(Authorization("Bearer s3cret-token-1")),
        };
        let response = handle(&mut engine, &request, &mut out);
        assert_eq!(
            response.body,
            Body::Bytes(br#"{"ok":true,"protected":false}"#)
        );
        assert_eq!(
            call_with(&mut engine, Method::Post, "/api/cmd", None).0,
            200
        );
    }

    fn post_token(engine: &mut Engine<FakeSink, FakeStore>, token: &str) -> u16 {
        call(engine, Method::Post, "/api/token", token.as_bytes()).0
    }

    #[test]
    fn a_bad_token_body_gives_400() {
        let mut engine = engine();
        let (status, _, body) = call(&mut engine, Method::Post, "/api/token", b"short");
        assert_eq!(
            (status, text(body).as_str()),
            (400, r#"{"error":"BadToken"}"#)
        );
        assert_eq!(post_token(&mut engine, "has a space in it"), 400);
        let (status, _, body) = call(&mut engine, Method::Post, "/api/token", &[0xff, 0xfe]);
        assert_eq!(
            (status, text(body).as_str()),
            (400, r#"{"error":"BadBody"}"#)
        );
        assert!(!engine.auth().is_set());
    }

    const KEY_HEX: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";

    fn post_to(engine: &mut Engine<FakeSink, FakeStore>, path: &str, body: &str) -> (u16, String) {
        let (status, _, body) = call(engine, Method::Post, path, body.as_bytes());
        (status, text(body))
    }

    #[test]
    fn the_remote_settings_show_only_flags_in_the_state() {
        let mut engine = engine();
        assert!(
            get(&mut engine, "/api/state")
                .2
                .contains(r#""remote_url_set":false,"remote_key_set":false,"remote":"off","#)
        );
        let url = post_to(&mut engine, "/api/remote-url", "wss://relay.test/ws/board");
        assert_eq!(url, (200, String::from(r#"{"ok":true}"#)));
        assert_eq!(post_to(&mut engine, "/api/remote-key", KEY_HEX).0, 200);
        let state = get(&mut engine, "/api/state").2;
        assert!(
            state.contains(r#""remote_url_set":true,"remote_key_set":true,"remote":"offline","#)
        );
        assert!(!state.contains("relay.test") && !state.contains(KEY_HEX));
    }

    #[test]
    fn the_state_has_the_remote_field_with_each_value() {
        let mut engine = engine();
        post_to(&mut engine, "/api/remote-url", "wss://relay.test/ws/board");
        post_to(&mut engine, "/api/remote-key", KEY_HEX);
        for (state, name) in [
            (RemoteState::Off, "offline"),
            (RemoteState::Connecting, "connecting"),
            (RemoteState::Connected, "connected"),
            (RemoteState::Offline, "offline"),
        ] {
            engine.set_remote_state(state);
            let body = get(&mut engine, "/api/state").2;
            assert!(body.contains(&std::format!(
                r#""remote":"{name}","reset":"unknown","boots":0}}"#
            )));
        }
        post_to(&mut engine, "/api/remote-key", "");
        let body = get(&mut engine, "/api/state").2;
        assert!(body.ends_with(r#""remote":"off","reset":"unknown","boots":0}"#));
        engine.set_remote_state(RemoteState::Connected);
        assert!(
            get(&mut engine, "/api/state")
                .2
                .ends_with(r#""remote":"off","reset":"unknown","boots":0}"#)
        );
        let Ok(Reply::Status(status)) = engine.execute_line("status") else {
            panic!("no status");
        };
        assert_eq!(status.remote, RemoteState::Off);
    }

    #[test]
    fn an_empty_body_deletes_the_remote_settings() {
        let mut engine = engine();
        post_to(&mut engine, "/api/remote-url", "wss://relay.test");
        post_to(&mut engine, "/api/remote-key", KEY_HEX);
        assert_eq!(post_to(&mut engine, "/api/remote-url", "").0, 200);
        assert_eq!(post_to(&mut engine, "/api/remote-key", "").0, 200);
        assert_eq!(engine.remote_flags(), (false, false));
    }

    #[test]
    fn a_bad_remote_value_gives_400_and_a_long_body_gives_400() {
        let mut engine = engine();
        let url = post_to(&mut engine, "/api/remote-url", "http://relay.test");
        assert_eq!(url, (400, String::from(r#"{"error":"BadRemoteUrl"}"#)));
        let key = post_to(&mut engine, "/api/remote-key", "abcd");
        assert_eq!(key, (400, String::from(r#"{"error":"BadRemoteKey"}"#)));
        let long = "a".repeat(MAX_BODY + 1);
        assert_eq!(post_to(&mut engine, "/api/remote-key", &long).0, 400);
        assert_eq!(engine.remote_flags(), (false, false));
    }

    #[test]
    fn a_store_error_on_a_remote_setting_gives_500() {
        let mut engine = engine();
        engine.store_mut().fail = true;
        assert_eq!(
            post_to(&mut engine, "/api/remote-url", "wss://relay.test").0,
            500
        );
    }

    #[test]
    fn the_remote_routes_need_the_token() {
        let mut engine = engine_with_token();
        for path in ["/api/remote-url", "/api/remote-key"] {
            let (status, _) = call_with(&mut engine, Method::Post, path, None);
            assert_eq!(status, 401);
        }
        let header = Some("Bearer s3cret-token-1");
        let (status, _) = call_with(&mut engine, Method::Post, "/api/remote-url", header);
        assert_eq!(status, 400);
        assert_eq!(engine.remote_flags(), (false, false));
    }

    #[test]
    fn a_store_error_on_the_token_gives_500() {
        let mut engine = engine();
        engine.store_mut().fail = true;
        let (status, _, body) = call(&mut engine, Method::Post, "/api/token", TOKEN.as_bytes());
        assert_eq!(
            (status, text(body).as_str()),
            (500, r#"{"error":"StoreFailed"}"#)
        );
        assert!(!engine.auth().is_set());
    }

    #[test]
    fn the_saved_token_is_used_after_a_restart() {
        let mut engine = engine();
        post_token(&mut engine, TOKEN);
        let store = FakeStore {
            entries: engine.store_mut().entries.clone(),
            fail: false,
        };
        let mut booted = Engine::from_store(FakeSink::default(), store);
        assert_eq!(
            call_with(&mut booted, Method::Post, "/api/cmd", None).0,
            401
        );
    }

    #[test]
    fn the_request_debug_text_hides_the_header() {
        let request = Request {
            method: Method::Post,
            path: "/api/cmd",
            body: b"",
            authorization: Some(Authorization("Bearer s3cret-token-1")),
        };
        assert!(!std::format!("{request:?}").contains("s3cret"));
    }

    #[test]
    fn unauthorized_answer_is_json() {
        let response = Response::unauthorized();
        assert_eq!((response.status, response.content_type), (401, JSON));
    }

    #[test]
    fn page_content_types() {
        assert_eq!(Page::Index.content_type(), HTML);
        assert_eq!(Page::Css.content_type(), CSS);
        assert_eq!(Page::Js.content_type(), JS);
        assert_eq!(Page::Wasm.content_type(), WASM);
    }

    #[test]
    fn read_body_reads_until_the_end() {
        let mut chunks = [&b"ab"[..], b"cde", b""].into_iter();
        let mut buf = [0u8; 16];
        let read = |out: &mut [u8]| -> Result<usize, ()> {
            let chunk = chunks.next().unwrap_or_default();
            out[..chunk.len()].copy_from_slice(chunk);
            Ok(chunk.len())
        };
        assert_eq!(read_body(read, &mut buf), Ok(5));
        assert_eq!(&buf[..5], b"abcde");
    }

    #[test]
    fn read_body_stops_when_the_buffer_is_full() {
        let mut buf = [0u8; 4];
        let read = |out: &mut [u8]| -> Result<usize, ()> {
            out.fill(b'x');
            Ok(out.len())
        };
        assert_eq!(read_body(read, &mut buf), Ok(4));
        assert_eq!(&buf, b"xxxx");
    }

    #[test]
    fn read_body_returns_the_read_error() {
        let mut buf = [0u8; 4];
        let result = read_body(|_: &mut [u8]| Err::<usize, _>("closed"), &mut buf);
        assert_eq!(result, Err("closed"));
    }

    #[test]
    fn the_state_shows_the_wifi_state_and_the_station_address() {
        let mut engine = engine();
        let state = get(&mut engine, "/api/state").2;
        assert!(state.contains(r#""wifi":"none","ip":"","#));
        let ip = Some([192, 168, 7, 21]);
        for (wifi, name, shown) in [
            (WifiState::Connecting { since_ms: 5 }, "connecting", ""),
            (WifiState::Connected, "connected", "192.168.7.21"),
            (WifiState::Hotspot { retry_at_ms: 9 }, "hotspot", ""),
        ] {
            engine.set_network(NetInfo::new(wifi, ip));
            let state = get(&mut engine, "/api/state").2;
            let expected = std::format!(r#""wifi":"{name}","ip":"{shown}","#);
            assert!(state.contains(&expected), "{state}");
        }
    }

    #[test]
    fn the_wifi_command_answers_without_the_password() {
        let mut engine = engine();
        let (status, body) = post(&mut engine, "wifi IoT very-secret-1");
        assert_eq!(status, 200);
        assert!(body.contains(r#""effect""#) && !body.contains("very-secret-1"));
        assert!(engine.take_restart_request());
        let (status, body) = post(
            &mut engine,
            "wifi IoT very-secret-1-but-a-very-long-text-that-is-more-than-sixty-three-bytes",
        );
        assert_eq!(status, 400);
        assert_eq!(body, r#"{"error":"BadPassword"}"#);
        let (status, body) = post(&mut engine, "wifi");
        assert_eq!(
            (status, body.as_str()),
            (400, r#"{"error":"MissingArgument"}"#)
        );
    }

    const PROG: &str = "var t\nfunction beforeRender(d) { t = time(0.1) }\nfunction render3D(i, x, y, z) { hsv(z + t, 1, 1) }";

    #[test]
    fn prog_set_through_the_api_shows_the_program_in_the_state() {
        let mut engine = engine();
        let (status, body) = post(&mut engine, &std::format!("prog set {PROG}"));
        assert_eq!(status, 200);
        assert!(body.contains(r#""prog":"pending","prog_id":""#), "{body}");
        let (status, content_type, source) = get(&mut engine, "/api/prog");
        assert_eq!((status, content_type, source.as_str()), (200, TEXT, PROG));
        post(&mut engine, "prog clear");
        let (status, _, body) = get(&mut engine, "/api/prog");
        assert_eq!((status, body.as_str()), (404, r#"{"error":"NoProgram"}"#));
    }

    #[test]
    fn a_compile_error_gives_the_kind_and_the_place() {
        let (status, body) = post(&mut engine(), "prog set function render3D() {\n  hsv(1)\n}");
        assert_eq!(status, 400);
        assert_eq!(
            body,
            r#"{"error":"Program","kind":"WrongArgCount","line":2,"col":3}"#
        );
        let (status, body) = post(&mut engine(), "prog run");
        assert_eq!((status, body.as_str()), (400, r#"{"error":"NoProgram"}"#));
    }

    #[test]
    fn a_program_of_the_largest_size_fits_in_one_command() {
        let filler = " ".repeat(SOURCE_MAX - PROG.len());
        let (status, _) = post(&mut engine(), &std::format!("prog set {PROG}{filler}"));
        assert_eq!(status, 200);
        let (status, body) = post(&mut engine(), &std::format!("prog set {PROG}{filler} "));
        assert_eq!(status, 400);
        assert!(body.contains("TooLong"), "{body}");
    }

    #[test]
    fn the_text_command_changes_the_text_in_the_state() {
        let mut engine = engine();
        let (status, body) = post(&mut engine, "text Wesołych Świąt 2026");
        assert_eq!(status, 200);
        assert!(body.contains(r#""text":"Wesołych Świąt 2026""#));
        let (_, body) = post(&mut engine, r#"text say "hi" \ you"#);
        assert!(body.contains(r#""text":"say \"hi\" \\ you""#));
    }

    #[test]
    fn a_bad_text_gives_400_with_the_error() {
        let mut engine = engine();
        let long = std::format!("text {}", "x".repeat(65));
        for (line, error) in [
            ("text", "MissingArgument"),
            ("text   ", "MissingArgument"),
            (long.as_str(), "BadText"),
            ("text a\u{7}b", "BadText"),
        ] {
            let (status, body) = post(&mut engine, line);
            assert_eq!(status, 400, "{line}");
            assert!(body.contains(error), "{line}");
        }
    }
}
