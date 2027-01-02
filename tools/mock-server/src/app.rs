//! The routes of the mock server. They do not use the network: tests call them directly.

use std::path::Path;

use tiny_http::Method;
use tree_core::api::{self, Body, Buffer, Page, Request, Response};
use tree_core::auth::{AuthError, Authorization};
use tree_core::testing::FakeStore;
use tree_core::{Engine, PixelPos, PixelSink, SpiralParams, spiral_positions};

const INDEX_HTML: &str = include_str!("../../../web/index.html");
const APP_CSS: &str = include_str!("../../../web/app.css");
const APP_JS: &str = include_str!("../../../web/app.js");
const PHONE_TEST_HTML: &str = include_str!("phone-test.html");
const PREVIEW_HTML: &str = include_str!("../../../web/preview.html");
const PREVIEW_JS: &str = include_str!("../../../web/preview.js");
const MAPPING_HTML: &str = include_str!("../../../web/mapping.html");
const MAPPING_JS: &str = include_str!("../../../web/mapping.js");
const WIZARD_JS: &str = include_str!("../../../web/wizard.js");

/// The folder with the WASM files. `scripts/wasm-size.sh` builds them.
const PKG_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/wasm-pkg");

const HTML: &str = "text/html; charset=utf-8";
const JSON: &str = "application/json";

/// The model tree: 500 pixels on a cone of 2 m height. Lengths are in millimetres.
const TREE: SpiralParams = SpiralParams {
    count: 500,
    height: 2000.0,
    base_diameter: 1200.0,
    top_diameter: 0.0,
    turn_spacing: 250.0,
};

/// One answer of the server.
#[derive(Debug, PartialEq, Eq)]
pub struct Answer {
    pub status: u16,
    pub content_type: &'static str,
    pub body: Vec<u8>,
}

impl Answer {
    fn new(status: u16, content_type: &'static str, body: impl Into<Vec<u8>>) -> Self {
        Self {
            status,
            content_type,
            body: body.into(),
        }
    }

    /// The answer for a body that is too long or that is not UTF-8 text.
    pub fn bad_body() -> Self {
        Self::from(Response::bad_body())
    }
}

/// The text of each page file, in the order of `Page::ALL`.
/// The WASM package files are not text: they have `None`.
const PAGE_TEXTS: [Option<&str>; Page::ALL.len()] = [
    Some(INDEX_HTML),
    Some(APP_CSS),
    Some(APP_JS),
    Some(MAPPING_HTML),
    Some(MAPPING_JS),
    Some(WIZARD_JS),
    Some(PREVIEW_HTML),
    Some(PREVIEW_JS),
    None,
    None,
];

fn page_text(page: Page) -> Option<&'static str> {
    PAGE_TEXTS[page as usize]
}

/// Answer for a page file. A WASM package file comes from `dir`.
fn page_answer(page: Page, dir: &Path) -> Answer {
    match page_text(page) {
        Some(text) => Answer::new(200, page.content_type(), text),
        None => read_pkg(dir, page),
    }
}

impl From<Response<'_>> for Answer {
    fn from(response: Response<'_>) -> Self {
        match response.body {
            Body::Page(page) => page_answer(page, Path::new(PKG_DIR)),
            Body::Bytes(bytes) => Self::new(response.status, response.content_type, bytes),
        }
    }
}

/// The mock server does not use the pixel output: the API reads the frame from the engine.
struct NoSink;

impl PixelSink for NoSink {
    fn write_frame(&mut self, _: &tree_core::Frame) {}
}

/// Return the model tree positions. A bad model gives no positions.
fn tree_positions() -> Vec<PixelPos> {
    spiral_positions(&TREE).map_or_else(|_| Vec::new(), |p| p.to_vec())
}

fn api_method(method: &Method) -> api::Method {
    match method {
        Method::Get => api::Method::Get,
        Method::Post => api::Method::Post,
        Method::Delete => api::Method::Delete,
        _ => api::Method::Other,
    }
}

/// Answer for a file of the WASM package. The file is in `dir`. A missing file gives 404.
fn read_pkg(dir: &Path, page: Page) -> Answer {
    let name = page.path().trim_start_matches("/pkg/");
    std::fs::read(dir.join(name)).map_or_else(
        |_| Answer::new(404, JSON, r#"{"error":"not found"}"#),
        |body| Answer::new(200, page.content_type(), body),
    )
}

/// The page that only this server has. It is not in `tree_core::api`.
fn extra_answer(method: &Method, path: &str) -> Option<Answer> {
    (*method == Method::Get && path == "/phone-test")
        .then(|| Answer::new(200, HTML, PHONE_TEST_HTML))
}

/// Write a log line for a request that the token check denies.
fn log_denied(engine: &Engine<NoSink, FakeStore>, request: &Request<'_>) {
    let decision = api::authorize(engine, request.method, request.path, request.authorization);
    if decision.is_denied() {
        let mut line = String::new();
        // Writing to a `String` cannot fail.
        decision
            .write_log(&mut line, request.method, request.path)
            .ok();
        eprintln!("{line}");
    }
}

/// The engine and the routes.
pub struct App {
    engine: Engine<NoSink, FakeStore>,
    buffer: Buffer,
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}

impl App {
    /// Make an app with the model tree and an empty store.
    pub fn new() -> Self {
        let mut engine = Engine::new(NoSink, FakeStore::default(), &tree_positions());
        // The mock tree has no saved show. It starts on, so the preview shows the effect.
        let _ = engine.execute_line("on");
        Self {
            engine,
            buffer: Buffer::default(),
        }
    }

    /// Set the state of the remote link. Tests use it. The real link is in the firmware.
    #[cfg(test)]
    pub fn set_remote_state(&mut self, state: tree_core::RemoteState) {
        self.engine.set_remote_state(state);
    }

    /// Make an app that needs the API token. An empty text means no token.
    pub fn with_token(token: &str) -> Result<Self, AuthError> {
        let mut app = Self::new();
        app.engine.set_default_token(token)?;
        Ok(app)
    }

    /// Answer one request. `now_ms` is the time since the start of the server.
    /// The engine renders one frame first, so each answer has a fresh frame.
    /// The routes are in `tree_core::api`. This server adds `/phone-test`, the preview, the mapping page and `/pkg`.
    #[cfg(test)]
    pub fn handle(&mut self, now_ms: u64, method: &Method, url: &str, body: &[u8]) -> Answer {
        self.handle_with(now_ms, method, url, body, None)
    }

    /// Like `handle`, with the value of the `Authorization` header.
    /// A denied request writes one log line. The line has no token.
    pub fn handle_with(
        &mut self,
        now_ms: u64,
        method: &Method,
        url: &str,
        body: &[u8],
        authorization: Option<&str>,
    ) -> Answer {
        self.engine.tick(now_ms);
        if let Some(answer) = extra_answer(method, url.split('?').next().unwrap_or_default()) {
            return answer;
        }
        let request = Request {
            method: api_method(method),
            path: url,
            body,
            authorization: authorization.map(Authorization),
        };
        log_denied(&self.engine, &request);
        api::handle(&mut self.engine, &request, &mut self.buffer).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tree_core::{EFFECTS, RemoteState};

    const CSS: &str = "text/css; charset=utf-8";
    const JS: &str = "text/javascript; charset=utf-8";
    const BINARY: &str = "application/octet-stream";
    const T0: u64 = 100_000;

    fn get(app: &mut App, path: &str) -> Answer {
        app.handle(T0, &Method::Get, path, b"")
    }

    fn post(app: &mut App, path: &str, body: &str) -> Answer {
        app.handle(T0, &Method::Post, path, body.as_bytes())
    }

    fn text(answer: &Answer) -> &str {
        std::str::from_utf8(&answer.body).unwrap()
    }

    #[test]
    fn map_routes_save_and_delete_the_positions() {
        let mut app = App::new();
        let map = get(&mut app, "/api/map");
        assert_eq!((map.status, map.content_type), (200, BINARY));
        let saved = app.handle(T0, &Method::Post, "/api/map", &map.body);
        assert_eq!(saved.status, 200);
        let cleared = app.handle(T0, &Method::Delete, "/api/map", b"");
        assert_eq!(cleared.status, 200);
        let bad = app.handle(T0, &Method::Post, "/api/map", b"junk");
        assert_eq!(bad.status, 400);
    }

    fn call_with(app: &mut App, path: &str, header: Option<&str>) -> Answer {
        app.handle_with(T0, &Method::Post, path, b"speed 70", header)
    }

    #[test]
    fn token_unset_lets_the_bot_pass() {
        let mut app = App::with_token("").unwrap();
        assert_eq!(call_with(&mut app, "/api/cmd", None).status, 200);
    }

    #[test]
    fn token_set_checks_the_header() {
        let mut app = App::with_token("s3cret-token-1").unwrap();
        assert_eq!(call_with(&mut app, "/api/cmd", None).status, 401);
        let wrong = Some("Bearer wrong-token-99");
        assert_eq!(call_with(&mut app, "/api/cmd", wrong).status, 401);
        let right = Some("Bearer s3cret-token-1");
        assert_eq!(call_with(&mut app, "/api/cmd", right).status, 200);
        assert_eq!(get(&mut app, "/api/state").status, 200);
    }

    #[test]
    fn a_bad_token_is_an_error() {
        assert_eq!(App::with_token("short").err(), Some(AuthError::Invalid));
    }

    #[test]
    fn model_tree_has_500_positions() {
        assert_eq!(tree_positions().len(), 500);
    }

    #[test]
    fn index_page_is_html() {
        let answer = get(&mut App::new(), "/");
        assert_eq!((answer.status, answer.content_type), (200, HTML));
        assert!(text(&answer).contains("<html"));
    }

    #[test]
    fn page_files_are_served_with_their_types() {
        let mut app = App::new();
        let css = get(&mut app, "/app.css");
        assert_eq!((css.status, css.content_type), (200, CSS));
        assert!(text(&css).contains(":root"));
        let js = get(&mut app, "/app.js");
        assert_eq!((js.status, js.content_type), (200, JS));
        assert!(text(&js).contains("/api/cmd"));
    }

    #[test]
    fn page_loads_its_files_and_the_state() {
        let mut app = App::new();
        let page = get(&mut app, "/");
        assert!(text(&page).contains(r#"href="/app.css""#));
        assert!(text(&page).contains(r#"src="/app.js""#));
        let script = get(&mut app, "/app.js");
        assert!(text(&script).contains("/api/state"));
        assert!(text(&script).contains("state.effects"));
    }

    #[test]
    fn page_works_offline() {
        let mut app = App::new();
        for path in ["/", "/app.css", "/app.js"] {
            let answer = get(&mut app, path);
            for word in ["http://", "https://", "//cdn", "@import"] {
                assert!(!text(&answer).contains(word), "{path} has {word}");
            }
        }
    }

    #[test]
    fn page_has_the_controls_of_the_issue() {
        let page = get(&mut App::new(), "/");
        for id in [
            "power",
            "effects",
            "brightness",
            "speed",
            "color-a",
            "color-b",
            "status",
            "ssid",
            "password",
            "pixel-count",
            "order",
            "ota-file",
        ] {
            assert!(text(&page).contains(&format!(r#"id="{id}""#)), "{id}");
        }
    }

    #[test]
    fn page_posts_the_firmware_to_the_ota_route() {
        let app_js = get(&mut App::new(), "/app.js");
        assert!(text(&app_js).contains("/api/ota"));
        let answer = post(&mut App::new(), "/api/ota", "firmware");
        assert_eq!(answer.status, 501);
        assert_eq!(text(&answer), r#"{"error":"NotSupported"}"#);
    }

    #[test]
    fn page_files_are_at_most_40_kb() {
        let mut app = App::new();
        let total: usize = ["/", "/app.css", "/app.js"]
            .iter()
            .map(|path| get(&mut app, path).body.len())
            .sum();
        assert!(total <= 40 * 1024, "{total} bytes");
    }

    #[test]
    fn phone_test_page_checks_the_camera_api() {
        let answer = get(&mut App::new(), "/phone-test");
        assert_eq!((answer.status, answer.content_type), (200, HTML));
        for word in ["getUserMedia", "isSecureContext", "capture"] {
            assert!(text(&answer).contains(word), "{word}");
        }
    }

    #[test]
    fn state_lists_all_effects() {
        let answer = get(&mut App::new(), "/api/state");
        assert_eq!((answer.status, answer.content_type), (200, JSON));
        for effect in EFFECTS.iter() {
            assert!(text(&answer).contains(&format!("\"{}\"", effect.name)));
        }
        assert!(text(&answer).contains(r#""on":true"#));
        assert!(text(&answer).contains(r#""pixels":500"#));
    }

    #[test]
    fn command_changes_the_state() {
        let mut app = App::new();
        let answer = post(&mut app, "/api/cmd", "brightness 40");
        assert_eq!(answer.status, 200);
        assert!(text(&answer).contains(r#""brightness":40"#));
        assert!(text(&post(&mut app, "/api/cmd", "color a 00ff10")).contains("00ff10"));
        assert!(text(&post(&mut app, "/api/cmd", "off")).contains(r#""on":false"#));
        assert!(text(&post(&mut app, "/api/cmd", "status")).contains(r#""on":false"#));
    }

    #[test]
    fn bad_command_gives_400() {
        let answer = post(&mut App::new(), "/api/cmd", "effect nothing");
        assert_eq!((answer.status, answer.content_type), (400, JSON));
        assert_eq!(text(&answer), r#"{"error":"UnknownEffect"}"#);
        assert_eq!(post(&mut App::new(), "/api/cmd", "").status, 400);
    }

    #[test]
    fn frame_has_three_bytes_for_each_pixel() {
        let mut app = App::new();
        post(&mut app, "/api/cmd", "effect solid");
        post(&mut app, "/api/cmd", "color a ff0000");
        let answer = get(&mut app, "/api/frame");
        assert_eq!((answer.status, answer.content_type), (200, BINARY));
        assert_eq!(answer.body.len(), 1500);
        // The power limiter lowers the red value. Green and blue stay zero.
        let first = &answer.body[..3];
        assert!(first[0] > 0 && first[1] == 0 && first[2] == 0);
    }

    #[test]
    fn off_gives_a_black_frame() {
        let mut app = App::new();
        post(&mut app, "/api/cmd", "off");
        assert!(get(&mut app, "/api/frame").body.iter().all(|&b| b == 0));
    }

    #[test]
    fn query_string_is_ignored() {
        assert_eq!(get(&mut App::new(), "/api/state?x=1").status, 200);
    }

    #[test]
    fn bad_body_answer_is_json() {
        let answer = Answer::bad_body();
        assert_eq!((answer.status, answer.content_type), (400, JSON));
        assert_eq!(answer.body, br#"{"error":"BadBody"}"#);
    }

    #[test]
    fn unknown_route_and_wrong_method_give_404() {
        let mut app = App::new();
        assert_eq!(get(&mut app, "/nothing").status, 404);
        assert_eq!(get(&mut app, "/api/cmd").status, 404);
        assert_eq!(post(&mut app, "/api/state", "").status, 404);
    }

    #[test]
    fn other_methods_give_404() {
        let mut app = App::new();
        let answer = app.handle(T0, &Method::Put, "/api/state", b"");
        assert_eq!(answer.status, 404);
    }

    #[test]
    fn the_mock_server_sets_the_remote_state() {
        let mut app = App::new();
        assert!(text(&get(&mut app, "/api/state")).contains(r#""remote":"off""#));
        post(&mut app, "/api/remote-url", "wss://relay.test/ws/board");
        post(&mut app, "/api/remote-key", &"ab".repeat(32));
        assert!(text(&get(&mut app, "/api/state")).contains(r#""remote":"offline""#));
        app.set_remote_state(RemoteState::Connected);
        assert!(text(&get(&mut app, "/api/state")).contains(r#""remote":"connected""#));
    }

    #[test]
    fn state_has_the_time() {
        let answer = get(&mut App::new(), "/api/state");
        assert!(text(&answer).contains(&format!(r#""time_ms":{T0}"#)));
    }

    #[test]
    fn preview_page_and_script_are_served() {
        let mut app = App::new();
        let page = get(&mut app, "/preview");
        assert_eq!((page.status, page.content_type), (200, HTML));
        assert!(text(&page).contains("/preview.js"));
        let script = get(&mut app, "/preview.js");
        assert_eq!((script.status, script.content_type), (200, JS));
        assert!(text(&script).contains("/api/map"));
    }

    #[test]
    fn mapping_page_and_script_are_served() {
        let mut app = App::new();
        let page = get(&mut app, "/mapping");
        assert_eq!((page.status, page.content_type), (200, HTML));
        assert!(text(&page).contains(r#"accept="video/*" capture"#));
        let script = get(&mut app, "/mapping.js");
        assert_eq!((script.status, script.content_type), (200, JS));
        assert!(text(&script).contains("requestVideoFrameCallback"));
        let wizard = get(&mut app, "/wizard.js");
        assert_eq!((wizard.status, wizard.content_type), (200, JS));
        assert!(text(&wizard).contains("/api/map"));
    }

    #[test]
    fn pkg_files_come_from_the_folder() {
        let dir = std::env::temp_dir().join(format!("mock-pkg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("tree_web_bg.wasm"), b"wasm").unwrap();
        let wasm = page_answer(Page::Wasm, &dir);
        assert_eq!((wasm.status, wasm.content_type), (200, "application/wasm"));
        assert_eq!(wasm.body, b"wasm");
        assert_eq!(page_answer(Page::WasmJs, &dir).status, 404);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn pkg_serves_only_the_known_paths() {
        let mut app = App::new();
        assert_eq!(get(&mut app, "/pkg/other").status, 404);
        assert_eq!(get(&mut app, "/pkg/../secret.txt").status, 404);
    }

    /// The preview must draw the frame that the controller sends. The test uses
    /// the same commands and the same time for both.
    #[test]
    fn preview_frame_equals_api_frame() {
        for commands in [
            vec![],
            vec!["effect rainbow_height", "brightness 60"],
            vec!["effect sparkle", "speed 80", "color a 00ff10"],
            vec!["effect rotating_plane", "color b 0000ff"],
        ] {
            let mut app = App::new();
            let mut preview = tree_web::Preview::new(&[], 500);
            for line in &commands {
                post(&mut app, "/api/cmd", line);
                assert!(preview.run(line));
            }
            preview.tick(T0 as f64);
            assert_eq!(preview.frame_bytes(), get(&mut app, "/api/frame").body);
        }
    }

    #[test]
    fn preview_with_a_saved_map_equals_api_frame() {
        let positions = tree_positions();
        let mut map = vec![0u8; tree_core::positions_len(positions.len())];
        tree_core::encode_positions(&positions, &mut map).unwrap();
        let mut preview = tree_web::Preview::new(&map, positions.len());
        preview.tick(T0 as f64);
        let mut app = App::new();
        assert_eq!(preview.frame_bytes(), get(&mut app, "/api/frame").body);
    }
}
