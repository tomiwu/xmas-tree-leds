//! The routes of the mock server. They do not use the network: tests call them directly.

use std::path::Path;

use tiny_http::Method;
use tree_core::testing::FakeStore;
use tree_core::{
    EFFECTS, Engine, PixelPos, Reply, Rgb, SpiralParams, Status, command::ParseError,
    spiral_positions,
};

use crate::sink::LastFrameSink;

const INDEX_HTML: &str = include_str!("../../../web/index.html");
const APP_CSS: &str = include_str!("../../../web/app.css");
const APP_JS: &str = include_str!("../../../web/app.js");
const PHONE_TEST_HTML: &str = include_str!("phone-test.html");
const PREVIEW_HTML: &str = include_str!("../../../web/preview.html");
const PREVIEW_JS: &str = include_str!("../../../web/preview.js");

/// The folder with the WASM files. `scripts/wasm-size.sh` builds them.
const PKG_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/wasm-pkg");

const HTML: &str = "text/html; charset=utf-8";
const CSS: &str = "text/css; charset=utf-8";
const JS: &str = "text/javascript; charset=utf-8";
const JSON: &str = "application/json";
const BINARY: &str = "application/octet-stream";
const WASM: &str = "application/wasm";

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

    fn not_found() -> Self {
        Self::new(404, JSON, r#"{"error":"not found"}"#)
    }

    fn bad_command(error: ParseError) -> Self {
        Self::new(400, JSON, format!(r#"{{"error":"{error:?}"}}"#))
    }

    /// The answer for a body that is too long or that is not UTF-8 text.
    pub fn bad_body() -> Self {
        Self::new(400, JSON, r#"{"error":"BadBody"}"#)
    }
}

/// Return the model tree positions. A bad model gives no positions.
fn tree_positions() -> Vec<PixelPos> {
    spiral_positions(&TREE).map_or_else(|_| Vec::new(), |p| p.to_vec())
}

fn hex(c: Rgb) -> String {
    format!("{:02x}{:02x}{:02x}", c.r, c.g, c.b)
}

fn effect_names() -> String {
    let names: Vec<String> = EFFECTS.iter().map(|e| format!("\"{}\"", e.name)).collect();
    names.join(",")
}

/// Write the state as JSON. It has the effect list so that the page can show it.
fn state_json(status: &Status, pixels: usize, now_ms: u64) -> String {
    format!(
        concat!(
            r#"{{"on":{},"effect":"{}","brightness":{},"speed":{},"#,
            r#""color_a":"{}","color_b":"{}","scanning":{},"#,
            r#""effects":[{}],"pixels":{},"time_ms":{}}}"#
        ),
        status.on,
        status.effect,
        status.brightness,
        status.speed,
        hex(status.color_a),
        hex(status.color_b),
        status.scanning,
        effect_names(),
        pixels,
        now_ms,
    )
}

/// Return the content type of a WASM package file. Other names give `None`.
fn pkg_type(name: &str) -> Option<&'static str> {
    match name {
        "tree_web.js" => Some(JS),
        "tree_web_bg.wasm" => Some(WASM),
        _ => None,
    }
}

/// Answer for `/pkg/<name>`. Only the two known names are read from `dir`.
fn read_pkg(dir: &Path, path: &str) -> Answer {
    let name = path.trim_start_matches("/pkg/");
    pkg_type(name)
        .and_then(|kind| Some((kind, std::fs::read(dir.join(name)).ok()?)))
        .map_or_else(Answer::not_found, |(kind, body)| {
            Answer::new(200, kind, body)
        })
}

/// The engine and the routes.
pub struct App {
    engine: Engine<LastFrameSink, FakeStore>,
    now_ms: u64,
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}

impl App {
    /// Make an app with the model tree and an empty store.
    pub fn new() -> Self {
        let engine = Engine::new(
            LastFrameSink::default(),
            FakeStore::default(),
            &tree_positions(),
        );
        Self { engine, now_ms: 0 }
    }

    /// Answer one request. `now_ms` is the time since the start of the server.
    /// The engine renders one frame first, so each answer has a fresh frame.
    pub fn handle(&mut self, now_ms: u64, method: &Method, url: &str, body: &str) -> Answer {
        self.engine.tick(now_ms);
        self.now_ms = now_ms;
        let path = url.split('?').next().unwrap_or(url);
        self.route(method, path, body)
    }

    fn route(&mut self, method: &Method, path: &str, body: &str) -> Answer {
        match (method, path) {
            (Method::Get, "/") => Answer::new(200, HTML, INDEX_HTML),
            (Method::Get, "/app.css") => Answer::new(200, CSS, APP_CSS),
            (Method::Get, "/app.js") => Answer::new(200, JS, APP_JS),
            (Method::Get, path) => self.route_extra(method, path, body),
            _ => self.route_api(method, path, body),
        }
    }

    fn route_extra(&mut self, method: &Method, path: &str, body: &str) -> Answer {
        match path {
            "/phone-test" => Answer::new(200, HTML, PHONE_TEST_HTML),
            "/preview" => Answer::new(200, HTML, PREVIEW_HTML),
            "/preview.js" => Answer::new(200, JS, PREVIEW_JS),
            _ if path.starts_with("/pkg/") => read_pkg(Path::new(PKG_DIR), path),
            _ => self.route_api(method, path, body),
        }
    }

    fn route_api(&mut self, method: &Method, path: &str, body: &str) -> Answer {
        match (method, path) {
            (Method::Get, "/api/state") => self.state(),
            (Method::Post, "/api/cmd") => self.command(body),
            (Method::Get, "/api/frame") => self.frame(),
            _ => Answer::not_found(),
        }
    }

    fn state(&self) -> Answer {
        let pixels = self.engine.sink().frame().pixels().len();
        Answer::new(
            200,
            JSON,
            state_json(&self.engine.status(), pixels, self.now_ms),
        )
    }

    fn command(&mut self, body: &str) -> Answer {
        match self.engine.execute_line(body) {
            Ok(Reply::Done | Reply::Status(_)) => self.state(),
            Err(error) => Answer::bad_command(error),
        }
    }

    /// Return the colours as bytes: red, green and blue for each pixel.
    fn frame(&self) -> Answer {
        let pixels = self.engine.sink().frame().pixels();
        let bytes: Vec<u8> = pixels.iter().flat_map(|c| [c.r, c.g, c.b]).collect();
        Answer::new(200, BINARY, bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T0: u64 = 100_000;

    fn get(app: &mut App, path: &str) -> Answer {
        app.handle(T0, &Method::Get, path, "")
    }

    fn post(app: &mut App, path: &str, body: &str) -> Answer {
        app.handle(T0, &Method::Post, path, body)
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
    fn pkg_serves_only_the_two_known_files() {
        let dir = std::env::temp_dir().join(format!("mock-pkg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("tree_web_bg.wasm"), b"wasm").unwrap();
        std::fs::write(dir.join("secret.txt"), b"no").unwrap();
        let wasm = read_pkg(&dir, "/pkg/tree_web_bg.wasm");
        assert_eq!((wasm.status, wasm.content_type), (200, WASM));
        assert_eq!(wasm.body, b"wasm");
        assert_eq!(read_pkg(&dir, "/pkg/tree_web.js").status, 404);
        assert_eq!(read_pkg(&dir, "/pkg/secret.txt").status, 404);
        assert_eq!(read_pkg(&dir, "/pkg/../secret.txt").status, 404);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(get(&mut App::new(), "/pkg/other").status, 404);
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
