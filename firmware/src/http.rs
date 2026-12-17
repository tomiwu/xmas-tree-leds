//! The HTTP server and mDNS. The routes are in `tree_core::api`. This file
//! only connects them to `EspHttpServer`.

use std::sync::{Arc, Mutex, PoisonError};

use esp_idf_svc::http::Method as HttpMethod;
use esp_idf_svc::http::server::{Configuration, EspHttpConnection, EspHttpServer, Request};
use esp_idf_svc::io::{EspIOError, Write};
use esp_idf_svc::mdns::EspMdns;
use esp_idf_svc::sys::EspError;
use tree_core::Engine;
use tree_core::api::{
    self, Body, Buffer, MAX_UPLOAD, Method, OTA_PATH, Page, Request as ApiRequest, Response,
    read_body,
};
use tree_core::auth::Authorization;
use tree_core::cors::{self, CorsHeaders, CorsRequest, MAX_AGE};

use crate::captive;
use crate::nvs::NvsStore;
use crate::ota::{self, SharedOta};
use crate::pixels::RmtPixels;

/// The gzip copy of a file that `build.rs` made in `OUT_DIR`.
macro_rules! gz {
    ($name:literal) => {
        include_bytes!(concat!(env!("OUT_DIR"), "/", $name, ".gz"))
    };
}

/// The API token from `.env` at build time (see `build.rs`). Empty means no token.
/// The token that the page saves in flash has priority over it.
pub const DEFAULT_API_TOKEN: &str = env!("CHOINKA_DEFAULT_API_TOKEN");

/// The mDNS name. The page is at `http://choinka.local`.
const HOSTNAME: &str = "choinka";
const HTTP_PORT: u16 = 80;
/// The stack of one HTTP task in bytes. The request body, the response buffer
/// and the position table of a map upload (8 KB each at most) are on the heap.
const HTTP_STACK: usize = 24576;

/// The engine that the render task and the HTTP handlers share.
pub type SharedEngine = Arc<Mutex<Engine<RmtPixels, NvsStore>>>;

fn page_gz(page: Page) -> &'static [u8] {
    match page {
        Page::Index => gz!("index.html"),
        Page::Css => gz!("app.css"),
        Page::Js => gz!("app.js"),
        Page::Mapping => gz!("mapping.html"),
        Page::MappingJs => gz!("mapping.js"),
        Page::WizardJs => gz!("wizard.js"),
        Page::Preview => gz!("preview.html"),
        Page::PreviewJs => gz!("preview.js"),
        Page::WasmJs => gz!("tree_web.js"),
        Page::Wasm => gz!("tree_web_bg.wasm"),
    }
}

fn api_method(method: HttpMethod) -> Method {
    match method {
        HttpMethod::Get => Method::Get,
        HttpMethod::Post => Method::Post,
        HttpMethod::Delete => Method::Delete,
        _ => Method::Other,
    }
}

/// Send a CORS preflight answer: 204 with no body and the CORS headers.
fn send_preflight(
    request: Request<&mut EspHttpConnection<'_>>,
    cors: &CorsHeaders<'_>,
) -> Result<(), EspIOError> {
    let mut headers = std::vec![("Cache-Control", "no-store")];
    add_cors(&mut headers, cors);
    let mut writer = request.into_response(204, None, &headers)?;
    writer.write_all(b"")
}

/// Add the CORS headers that `cors` asks for.
fn add_cors<'a>(headers: &mut Vec<(&'a str, &'a str)>, cors: &CorsHeaders<'a>) {
    if let Some(origin) = cors.allow_origin {
        headers.push(("Access-Control-Allow-Origin", origin));
    }
    if cors.vary {
        headers.push(("Vary", "Origin"));
    }
    if cors.preflight {
        headers.push(("Access-Control-Allow-Methods", "POST, GET, OPTIONS"));
        headers.push((
            "Access-Control-Allow-Headers",
            "Content-Type, Authorization",
        ));
        headers.push(("Access-Control-Max-Age", MAX_AGE));
    }
    if cors.private_network {
        headers.push(("Access-Control-Allow-Private-Network", "true"));
    }
}

/// The CORS headers of the request, as owned text. The request is moved when the answer is sent.
struct CorsInput {
    origin: Option<String>,
    private_network: bool,
    preflight: bool,
}

impl CorsInput {
    /// Read the CORS headers of the request.
    fn read(request: &Request<&mut EspHttpConnection<'_>>) -> Self {
        Self {
            origin: request.header("Origin").map(str::to_string),
            private_network: request
                .header("Access-Control-Request-Private-Network")
                .is_some_and(|value| value.eq_ignore_ascii_case("true")),
            preflight: request.method() == HttpMethod::Options,
        }
    }

    /// Return the CORS headers of the answer for `path`.
    fn headers(&self, path: &str) -> CorsHeaders<'_> {
        let request = CorsRequest {
            origin: self.origin.as_deref(),
            private_network: self.private_network,
            preflight: self.preflight,
        };
        cors::headers(&request, path)
    }

    fn is_preflight(&self) -> bool {
        self.preflight
    }
}

/// Send the response. A page is sent as gzip.
fn send(
    request: Request<&mut EspHttpConnection<'_>>,
    response: &Response<'_>,
    cors: &CorsHeaders<'_>,
) -> Result<(), EspIOError> {
    let (bytes, is_page) = match response.body {
        Body::Page(page) => (page_gz(page), true),
        Body::Bytes(bytes) => (bytes, false),
    };
    let mut headers = std::vec![
        ("Content-Type", response.content_type),
        ("Cache-Control", "no-store"),
    ];
    if is_page {
        headers.push(("Content-Encoding", "gzip"));
    }
    add_cors(&mut headers, cors);
    let mut writer = request.into_response(response.status, None, &headers)?;
    writer.write_all(bytes)
}

/// Send a redirect to the page. The captive portal uses it for an unknown path.
fn send_redirect(
    request: Request<&mut EspHttpConnection<'_>>,
    location: &str,
) -> Result<(), EspIOError> {
    let headers = [("Location", location), ("Cache-Control", "no-store")];
    let mut writer = request.into_response(302, None, &headers)?;
    writer.write_all(b"")
}

/// Stream the body of the request to the other app slot. The body is too large for a buffer.
fn serve_ota(
    ota: &SharedOta,
    mut request: Request<&mut EspHttpConnection<'_>>,
) -> Result<(), EspIOError> {
    let result = ota::upload(ota, |buf| request.read(buf));
    send(request, &Response::ota(result), &CorsHeaders::default())
}

/// Check the token. A denied request gets one log line. The line has no token.
fn is_denied(
    engine: &SharedEngine,
    method: Method,
    path: &str,
    authorization: Option<&str>,
) -> bool {
    let decision = {
        let engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
        api::authorize(&engine, method, path, authorization.map(Authorization))
    };
    if decision.is_denied() {
        let mut line = String::new();
        // Writing to a `String` cannot fail.
        decision.write_log(&mut line, method, path).ok();
        log::warn!("{line}");
    }
    decision.is_denied()
}

/// Answer one request with `tree_core::api::handle`.
fn serve(
    engine: &SharedEngine,
    ota: &SharedOta,
    mut request: Request<&mut EspHttpConnection<'_>>,
) -> Result<(), EspIOError> {
    let method = api_method(request.method());
    let path = request.uri().to_string();
    let authorization = request.header("Authorization").map(str::to_string);
    let input = CorsInput::read(&request);
    let cors = input.headers(&path);
    if input.is_preflight() {
        return send_preflight(request, &cors);
    }
    if is_denied(engine, method, &path, authorization.as_deref()) {
        return send(request, &Response::unauthorized(), &cors);
    }
    if method == Method::Post && path.split('?').next() == Some(OTA_PATH) {
        return serve_ota(ota, request);
    }
    // The body lives on the heap: a map upload is 8 KB and the stack of the HTTP task is small.
    let mut body = vec![0u8; MAX_UPLOAD + 1];
    let Ok(length) = read_body(|buf| request.read(buf), &mut body) else {
        return send(request, &Response::bad_body(), &cors);
    };
    let mut out = Buffer::default();
    let response = {
        let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
        let api_request = ApiRequest {
            method,
            path: &path,
            body: &body[..length],
            authorization: authorization.as_deref().map(Authorization),
        };
        api::handle(&mut engine, &api_request, &mut out)
    };
    let redirect = api::captive_redirect(method, &path, response.status)
        .filter(|_| captive::is_active(engine));
    match redirect {
        Some(location) => send_redirect(request, location),
        None => send(request, &response, &cors),
    }
}

/// Start the HTTP server on port 80. The server uses one wildcard route for
/// each method. `tree_core::api::handle` finds the route and gives 404 for
/// an unknown path.
pub fn start_server(
    engine: &SharedEngine,
    ota: &SharedOta,
) -> Result<EspHttpServer<'static>, EspError> {
    let config = Configuration {
        http_port: HTTP_PORT,
        stack_size: HTTP_STACK,
        uri_match_wildcard: true,
        lru_purge_enable: true,
        ..Default::default()
    };
    // `new` gives `EspIOError`. It holds the `EspError` of ESP-IDF.
    let mut server = EspHttpServer::new(&config).map_err(|error| error.0)?;
    for method in [
        HttpMethod::Get,
        HttpMethod::Post,
        HttpMethod::Delete,
        HttpMethod::Options,
    ] {
        let engine = Arc::clone(engine);
        let ota = Arc::clone(ota);
        server.fn_handler("/*", method, move |request| serve(&engine, &ota, request))?;
    }
    Ok(server)
}

/// Start mDNS. The name is `choinka.local`. Keep the returned value alive.
pub fn start_mdns() -> Result<EspMdns, EspError> {
    let mut mdns = EspMdns::take()?;
    mdns.set_hostname(HOSTNAME)?;
    mdns.set_instance_name("Choinka")?;
    mdns.add_service(None, "_http", "_tcp", HTTP_PORT, &[])?;
    Ok(mdns)
}
