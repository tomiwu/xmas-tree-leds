//! CORS and private network headers for the browser game (Klawe Melodie).
//!
//! Only the pages of the allowed origins can read the answers of `/api/cmd` and
//! `/api/state`. The token check of `auth` does not change.

/// The origins that can use the API from a browser.
pub const ALLOWED_ORIGINS: [&str; 3] = [
    "https://tomiwu.github.io",
    "http://localhost",
    "http://127.0.0.1",
];

/// The paths that get the CORS headers.
const CORS_PATHS: [&str; 2] = ["/api/cmd", "/api/state"];

/// The time in seconds that a browser can keep the answer of a preflight.
pub const MAX_AGE: &str = "600";

/// The request headers that the CORS logic reads.
#[derive(Clone, Copy, Debug, Default)]
pub struct CorsRequest<'a> {
    /// The `Origin` header.
    pub origin: Option<&'a str>,
    /// `true` when the request has `Access-Control-Request-Private-Network: true`.
    pub private_network: bool,
    /// `true` when the method is OPTIONS.
    pub preflight: bool,
}

/// The CORS headers of one answer. A field with `None` is not sent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CorsHeaders<'a> {
    /// The value of `Access-Control-Allow-Origin`.
    pub allow_origin: Option<&'a str>,
    /// `true` when the answer has `Vary: Origin`.
    pub vary: bool,
    /// `true` when the answer has the preflight headers (methods, headers, max age).
    pub preflight: bool,
    /// `true` when the answer has `Access-Control-Allow-Private-Network: true`.
    pub private_network: bool,
}

/// Return `true` when the origin is allowed. A localhost origin can have any port.
pub fn is_allowed(origin: &str) -> bool {
    ALLOWED_ORIGINS.iter().any(|allowed| {
        origin == *allowed
            || (allowed.starts_with("http://")
                && origin
                    .strip_prefix(allowed)
                    .is_some_and(|rest| rest.starts_with(':') && is_port(&rest[1..])))
    })
}

/// Return `true` when the text is a port number.
fn is_port(text: &str) -> bool {
    !text.is_empty() && text.len() <= 5 && text.bytes().all(|b| b.is_ascii_digit())
}

/// Return the path without the query string.
fn bare(path: &str) -> &str {
    path.split('?').next().unwrap_or_default()
}

/// Return `true` when the request is a preflight for a CORS path.
pub fn is_preflight(request: &CorsRequest<'_>, path: &str) -> bool {
    request.preflight && CORS_PATHS.contains(&bare(path))
}

/// Return the CORS headers for one request and its path.
pub fn headers<'a>(request: &CorsRequest<'a>, path: &str) -> CorsHeaders<'a> {
    let origin = request.origin.filter(|origin| is_allowed(origin));
    let Some(origin) = origin.filter(|_| CORS_PATHS.contains(&bare(path))) else {
        return CorsHeaders::default();
    };
    let preflight = is_preflight(request, path);
    CorsHeaders {
        allow_origin: Some(origin),
        vary: true,
        preflight,
        private_network: preflight && request.private_network,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(origin: &'static str) -> CorsRequest<'static> {
        CorsRequest {
            origin: Some(origin),
            ..CorsRequest::default()
        }
    }

    #[test]
    fn the_allowed_origins_are_the_game_and_localhost() {
        assert!(is_allowed("https://tomiwu.github.io"));
        assert!(is_allowed("http://localhost"));
        assert!(is_allowed("http://localhost:5173"));
        assert!(is_allowed("http://127.0.0.1:8080"));
    }

    #[test]
    fn other_origins_are_denied() {
        for origin in [
            "https://evil.example",
            "http://tomiwu.github.io",
            "https://tomiwu.github.io.evil.example",
            "https://tomiwu.github.io:443",
            "http://localhost:abc",
            "http://localhost:",
            "http://localhost.evil.example",
            "null",
            "",
        ] {
            assert!(!is_allowed(origin), "{origin}");
        }
    }

    #[test]
    fn an_actual_request_from_an_allowed_origin_gets_the_origin_and_vary() {
        for path in ["/api/cmd", "/api/state", "/api/state?x=1"] {
            let h = headers(&request("https://tomiwu.github.io"), path);
            assert_eq!(h.allow_origin, Some("https://tomiwu.github.io"));
            assert!(h.vary);
            assert!(!h.preflight && !h.private_network);
        }
    }

    #[test]
    fn a_denied_origin_a_missing_origin_and_another_path_get_no_cors_header() {
        assert_eq!(
            headers(&request("https://evil.example"), "/api/cmd"),
            CorsHeaders::default()
        );
        assert_eq!(
            headers(&CorsRequest::default(), "/api/cmd"),
            CorsHeaders::default()
        );
        assert_eq!(
            headers(&request("https://tomiwu.github.io"), "/api/map"),
            CorsHeaders::default()
        );
    }

    #[test]
    fn a_preflight_from_an_allowed_origin_gets_the_preflight_headers() {
        let pre = CorsRequest {
            preflight: true,
            ..request("http://localhost:5173")
        };
        let h = headers(&pre, "/api/cmd");
        assert_eq!(h.allow_origin, Some("http://localhost:5173"));
        assert!(h.preflight && h.vary);
        assert!(!h.private_network);
        assert!(is_preflight(&pre, "/api/cmd"));
        assert!(!is_preflight(&pre, "/api/map"));
        assert!(!is_preflight(&request("http://localhost"), "/api/cmd"));
    }

    #[test]
    fn a_preflight_with_the_private_network_request_gets_the_allow_header() {
        let pre = CorsRequest {
            preflight: true,
            private_network: true,
            ..request("https://tomiwu.github.io")
        };
        assert!(headers(&pre, "/api/cmd").private_network);
        // An actual request never gets the private network header.
        let actual = CorsRequest {
            private_network: true,
            ..request("https://tomiwu.github.io")
        };
        assert!(!headers(&actual, "/api/cmd").private_network);
    }

    #[test]
    fn a_preflight_from_a_denied_origin_gets_no_cors_header() {
        let pre = CorsRequest {
            preflight: true,
            private_network: true,
            ..request("https://evil.example")
        };
        assert_eq!(headers(&pre, "/api/cmd"), CorsHeaders::default());
        assert!(is_preflight(&pre, "/api/state"));
    }
}
