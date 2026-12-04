//! The routes of the mock server. They do not use the network: tests call them directly.

use tiny_http::Method;
use tree_core::api::{self, Body, Buffer, Page, Request, Response};
use tree_core::testing::FakeStore;
use tree_core::{Engine, PixelPos, PixelSink, SpiralParams, spiral_positions};

const INDEX_HTML: &str = include_str!("../../../web/index.html");
const APP_CSS: &str = include_str!("../../../web/app.css");
const APP_JS: &str = include_str!("../../../web/app.js");
const PHONE_TEST_HTML: &str = include_str!("phone-test.html");

const HTML: &str = "text/html; charset=utf-8";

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

/// Return the text of a page file.
fn page_text(page: Page) -> &'static str {
    match page {
        Page::Index => INDEX_HTML,
        Page::Css => APP_CSS,
        Page::Js => APP_JS,
    }
}

impl From<Response<'_>> for Answer {
    fn from(response: Response<'_>) -> Self {
        let body = match response.body {
            Body::Page(page) => page_text(page).as_bytes().to_vec(),
            Body::Bytes(bytes) => bytes.to_vec(),
        };
        Self::new(response.status, response.content_type, body)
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
        _ => api::Method::Other,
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
        let engine = Engine::new(NoSink, FakeStore::default(), &tree_positions());
        Self {
            engine,
            buffer: Buffer::default(),
        }
    }

    /// Answer one request. `now_ms` is the time since the start of the server.
    /// The engine renders one frame first, so each answer has a fresh frame.
    /// The routes are in `tree_core::api`. This server adds `/phone-test`.
    pub fn handle(&mut self, now_ms: u64, method: &Method, url: &str, body: &[u8]) -> Answer {
        self.engine.tick(now_ms);
        if (method, url.split('?').next()) == (&Method::Get, Some("/phone-test")) {
            return Answer::new(200, HTML, PHONE_TEST_HTML);
        }
        let request = Request {
            method: api_method(method),
            path: url,
            body,
        };
        api::handle(&mut self.engine, &request, &mut self.buffer).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tree_core::EFFECTS;

    const CSS: &str = "text/css; charset=utf-8";
    const JS: &str = "text/javascript; charset=utf-8";
    const JSON: &str = "application/json";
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
        ] {
            assert!(text(&page).contains(&format!(r#"id="{id}""#)), "{id}");
        }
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
}
