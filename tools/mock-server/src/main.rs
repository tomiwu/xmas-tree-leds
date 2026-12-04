//! Host server that serves the control page with the real engine.
//!
//! Usage: `cargo run -p mock-server -- [--bind 0.0.0.0:8080]`
//!
//! Set the environment variable `CHOINKA_API_TOKEN` to ask for the API token.

mod app;

use std::io::Read;
use std::time::Instant;

use app::{Answer, App};
use tiny_http::{Header, Request, Response, Server};
use tree_core::api::MAX_UPLOAD;

const DEFAULT_BIND: &str = "127.0.0.1:8080";
const USAGE: &str = "usage: mock-server [--bind ADDRESS:PORT]";

/// Read the `--bind` option. The default address is the local machine only.
fn parse_bind(mut args: impl Iterator<Item = String>) -> Result<String, String> {
    match (args.next().as_deref(), args.next(), args.next()) {
        (None, _, _) => Ok(DEFAULT_BIND.to_string()),
        (Some("--bind"), Some(address), None) => Ok(address),
        _ => Err(USAGE.to_string()),
    }
}

fn start(bind: &str) -> Result<Server, String> {
    Server::http(bind).map_err(|error| format!("cannot listen on {bind}: {error}"))
}

fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name, value).expect("the header text is valid")
}

fn into_response(answer: Answer) -> Response<std::io::Cursor<Vec<u8>>> {
    Response::from_data(answer.body)
        .with_status_code(answer.status)
        .with_header(header("Content-Type", answer.content_type))
        .with_header(header("Cache-Control", "no-store"))
}

/// Read the request body. The handler rejects a body that is longer than
/// `MAX_UPLOAD`, thus the server reads one byte more and stops.
fn read_body(request: &mut Request) -> Option<Vec<u8>> {
    let mut body = Vec::new();
    let limit = MAX_UPLOAD as u64 + 1;
    request
        .as_reader()
        .take(limit)
        .read_to_end(&mut body)
        .ok()?;
    Some(body)
}

/// Return the value of the `Authorization` header.
fn authorization(request: &Request) -> Option<String> {
    request
        .headers()
        .iter()
        .find(|header| header.field.equiv("Authorization"))
        .map(|header| header.value.to_string())
}

fn answer_request(mut request: Request, app: &mut App, started: Instant) {
    let now_ms = started.elapsed().as_millis() as u64;
    let token = authorization(&request);
    let answer = match read_body(&mut request) {
        Some(body) => app.handle_with(
            now_ms,
            request.method(),
            request.url(),
            &body,
            token.as_deref(),
        ),
        None => Answer::bad_body(),
    };
    // The client can close the connection before the answer. This is not an error.
    let _ = request.respond(into_response(answer));
}

/// Answer requests until the server stops.
fn serve(server: &Server, app: &mut App) {
    let started = Instant::now();
    for request in server.incoming_requests() {
        answer_request(request, app, started);
    }
}

/// Make the app. A token in `token` is the API token. `None` means no token.
fn make_app(token: Option<String>) -> Result<App, String> {
    App::with_token(token.as_deref().unwrap_or_default())
        .map_err(|_| "CHOINKA_API_TOKEN must have 8 to 64 visible ASCII characters".to_string())
}

fn run(args: impl Iterator<Item = String>) -> Result<(), String> {
    let bind = parse_bind(args)?;
    let mut app = make_app(std::env::var("CHOINKA_API_TOKEN").ok())?;
    let server = start(&bind)?;
    println!("mock-server: open http://{}/", server.server_addr());
    serve(&server, &mut app);
    Ok(())
}

fn main() -> Result<(), String> {
    run(std::env::args().skip(1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::{SocketAddr, TcpListener, TcpStream};
    use std::sync::Arc;
    use std::thread;
    use std::time::Duration;
    use tree_core::api::MAX_BODY;

    fn args(list: &[&str]) -> impl Iterator<Item = String> {
        list.iter()
            .map(|s| s.to_string())
            .collect::<Vec<_>>()
            .into_iter()
    }

    /// Send one request over TCP. Return the status line number and the body.
    fn request(addr: SocketAddr, method: &str, path: &str, body: &str) -> (u16, Vec<u8>) {
        request_bytes(addr, method, path, body.as_bytes())
    }

    fn request_bytes(addr: SocketAddr, method: &str, path: &str, body: &[u8]) -> (u16, Vec<u8>) {
        request_with(addr, method, path, body, "")
    }

    /// `extra` is a header line with `\r\n` at the end, or empty text.
    fn request_with(
        addr: SocketAddr,
        method: &str,
        path: &str,
        body: &[u8],
        extra: &str,
    ) -> (u16, Vec<u8>) {
        let mut stream = TcpStream::connect(addr).unwrap();
        let head = format!(
            "{method} {path} HTTP/1.1\r\nHost: test\r\nConnection: close\r\n{extra}Content-Length: {}\r\n\r\n",
            body.len()
        );
        stream.write_all(head.as_bytes()).unwrap();
        stream.write_all(body).unwrap();
        let mut raw = Vec::new();
        stream.read_to_end(&mut raw).unwrap();
        let split = raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        let head = String::from_utf8_lossy(&raw[..split]).to_string();
        let status = head.split_whitespace().nth(1).unwrap().parse().unwrap();
        (status, raw[split + 4..].to_vec())
    }

    fn text(body: &[u8]) -> String {
        String::from_utf8_lossy(body).to_string()
    }

    #[test]
    fn bind_defaults_to_the_local_machine() {
        assert_eq!(parse_bind(args(&[])).unwrap(), "127.0.0.1:8080");
    }

    #[test]
    fn bind_option_sets_the_address() {
        let bind = parse_bind(args(&["--bind", "0.0.0.0:9000"]));
        assert_eq!(bind.unwrap(), "0.0.0.0:9000");
    }

    #[test]
    fn bad_arguments_give_the_usage() {
        for list in [&["--bind"][..], &["--port", "1"], &["--bind", "a", "b"]] {
            assert_eq!(parse_bind(args(list)), Err(USAGE.to_string()));
        }
    }

    #[test]
    fn start_fails_on_a_bad_address() {
        let error = start("not an address").err().unwrap();
        assert!(error.starts_with("cannot listen on not an address"));
    }

    #[test]
    fn run_fails_on_a_bad_option() {
        assert_eq!(run(args(&["--x"])), Err(USAGE.to_string()));
    }

    #[test]
    fn server_answers_every_route() {
        let server = Arc::new(start("127.0.0.1:0").unwrap());
        let addr = server.server_addr().to_ip().unwrap();
        let worker = Arc::clone(&server);
        let handle = thread::spawn(move || serve(&worker, &mut App::new()));

        let (status, body) = request(addr, "GET", "/", "");
        assert_eq!(status, 200);
        assert!(text(&body).contains("<html"));
        let (status, body) = request(addr, "GET", "/app.css", "");
        assert_eq!(status, 200);
        assert!(text(&body).contains(":root"));
        let (status, body) = request(addr, "GET", "/app.js", "");
        assert_eq!(status, 200);
        assert!(text(&body).contains("/api/cmd"));
        let (status, body) = request(addr, "GET", "/phone-test", "");
        assert_eq!(status, 200);
        assert!(text(&body).contains("getUserMedia"));
        let (status, body) = request(addr, "GET", "/api/state", "");
        assert_eq!(status, 200);
        assert!(text(&body).contains(r#""effects":["#));
        let (status, body) = request(addr, "POST", "/api/cmd", "speed 70");
        assert_eq!(status, 200);
        assert!(text(&body).contains(r#""speed":70"#));
        let (status, body) = request(addr, "POST", "/api/cmd", "bogus");
        assert_eq!(status, 400);
        assert!(text(&body).contains("UnknownCommand"));
        let (status, body) = request(addr, "GET", "/api/frame", "");
        assert_eq!((status, body.len()), (200, 1500));
        assert_eq!(request(addr, "GET", "/missing", "").0, 404);

        // The server does not cut a long command and run the first part.
        let long = format!("effect solid{}extra", " ".repeat(MAX_BODY));
        let (status, body) = request(addr, "POST", "/api/cmd", &long);
        assert_eq!(status, 400);
        assert!(text(&body).contains("BadBody"));
        let exact = format!("speed 30{}", " ".repeat(MAX_BODY - 8));
        assert!(text(&request(addr, "POST", "/api/cmd", &exact).1).contains(r#""speed":30"#));
        assert_eq!(
            request_bytes(addr, "POST", "/api/cmd", &[0xff, 0xfe]).0,
            400
        );

        server.unblock();
        handle.join().unwrap();
    }

    #[test]
    fn token_is_read_from_the_authorization_header() {
        let mut app = make_app(Some("s3cret-token-1".to_string())).unwrap();
        let server = Arc::new(start("127.0.0.1:0").unwrap());
        let addr = server.server_addr().to_ip().unwrap();
        let worker = Arc::clone(&server);
        let handle = thread::spawn(move || serve(&worker, &mut app));

        let post = |header: &str| request_with(addr, "POST", "/api/cmd", b"speed 70", header);
        assert_eq!(post("").0, 401);
        assert_eq!(post("Authorization: Bearer wrong-token-99\r\n").0, 401);
        let (status, body) = post("authorization: Bearer s3cret-token-1\r\n");
        assert_eq!(status, 200);
        assert!(text(&body).contains(r#""speed":70"#));
        assert_eq!(request(addr, "GET", "/api/state", "").0, 200);

        server.unblock();
        handle.join().unwrap();
    }

    #[test]
    fn make_app_checks_the_token() {
        assert!(make_app(None).is_ok());
        assert!(make_app(Some("s3cret-token-1".to_string())).is_ok());
        let error = make_app(Some("short".to_string())).err().unwrap();
        assert!(error.starts_with("CHOINKA_API_TOKEN must have"));
    }

    #[test]
    fn run_serves_on_the_given_address() {
        let free = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = free.local_addr().unwrap();
        drop(free);
        let option = addr.to_string();
        thread::spawn(move || run(args(&["--bind", &option])));
        let mut tries = 0;
        while TcpStream::connect(addr).is_err() && tries < 100 {
            thread::sleep(Duration::from_millis(50));
            tries += 1;
        }
        assert_eq!(request(addr, "GET", "/api/state", "").0, 200);
    }

    /// Issue 9: the page loads its script, and the script makes one button
    /// for each name in the `effects` list of `/api/state`.
    #[test]
    fn page_gets_all_effects_from_the_state() {
        let server = Arc::new(start("127.0.0.1:0").unwrap());
        let addr = server.server_addr().to_ip().unwrap();
        let worker = Arc::clone(&server);
        let handle = thread::spawn(move || serve(&worker, &mut App::new()));

        let page = text(&request(addr, "GET", "/", "").1);
        assert!(page.contains(r#"<script src="/app.js">"#));
        assert!(page.contains(r#"id="effects""#));
        let script = text(&request(addr, "GET", "/app.js", "").1);
        for word in [r#"fetch("/api/state")"#, "state.effects.map(", "effect "] {
            assert!(script.contains(word), "{word}");
        }
        let state = text(&request(addr, "GET", "/api/state", "").1);
        for effect in tree_core::EFFECTS.iter() {
            assert!(
                state.contains(&format!("\"{}\"", effect.name)),
                "{}",
                effect.name
            );
        }

        server.unblock();
        handle.join().unwrap();
    }
}
