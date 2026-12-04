//! The optional API token for the bot.
//!
//! When a token is set, each request that changes something needs the header
//! `Authorization: Bearer <token>`. These are all requests with a method other
//! than GET on a path under `/api/`. GET requests stay open.
//!
//! The token has two sources. The build can give a default token. The page can
//! save a token in the store. The saved token wins. The code never writes the
//! token or the header in a log line, and `Debug` hides them.

use core::fmt::{self, Debug, Write};

use crate::api::Method;
use crate::ports::{KvStore, StoreError};

/// The store key of the token that the page saved.
pub const TOKEN_KEY: &str = "api_token";

/// The shortest token in bytes.
pub const TOKEN_MIN: usize = 8;

/// The longest token in bytes.
pub const TOKEN_MAX: usize = 64;

/// The path prefix that a token protects (for methods other than GET).
const API_PREFIX: &str = "/api/";

/// An error when the code sets a token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuthError {
    /// The token is too short, too long, or has a character that is not visible ASCII.
    Invalid,
    /// The store did not save the token.
    Store(StoreError),
}

impl From<StoreError> for AuthError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

/// Compare two byte strings. The time depends on the length of `expected` only.
/// It does not depend on the position of the first difference.
pub fn ct_eq(expected: &[u8], given: &[u8]) -> bool {
    let mut diff = u8::from(expected.len() != given.len());
    for (index, byte) in expected.iter().enumerate() {
        diff |= byte ^ given.get(index).copied().unwrap_or(0);
    }
    core::hint::black_box(diff) == 0
}

/// A token. `Debug` does not show the text.
#[derive(Clone, PartialEq, Eq)]
pub struct Token(heapless::String<TOKEN_MAX>);

impl Debug for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Token(<hidden>)")
    }
}

impl Token {
    /// Make a token from visible ASCII characters. The length is `TOKEN_MIN` to `TOKEN_MAX`.
    pub fn new(text: &str) -> Result<Self, AuthError> {
        let valid = text.len() >= TOKEN_MIN && text.bytes().all(|b| b.is_ascii_graphic());
        heapless::String::try_from(text)
            .ok()
            .filter(|_| valid)
            .map(Self)
            .ok_or(AuthError::Invalid)
    }

    fn matches(&self, given: &str) -> bool {
        ct_eq(self.0.as_bytes(), given.as_bytes())
    }
}

/// The value of the `Authorization` header. `Debug` does not show the text.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Authorization<'a>(pub &'a str);

impl Debug for Authorization<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Authorization(<hidden>)")
    }
}

impl Authorization<'_> {
    /// Return the token after the scheme `Bearer`. The scheme is not case sensitive.
    fn bearer(&self) -> Option<&str> {
        let (scheme, token) = self.0.split_once(' ')?;
        scheme.eq_ignore_ascii_case("bearer").then_some(token)
    }
}

/// The result of the token check for one request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    /// The request does not need a token, or the token is correct.
    Allowed,
    /// The request needs a token and has none.
    Missing,
    /// The request has a token and it is wrong.
    Wrong,
}

impl Decision {
    /// Return `true` when the handler must answer with 401.
    pub const fn is_denied(self) -> bool {
        !matches!(self, Self::Allowed)
    }

    const fn reason(self) -> &'static str {
        match self {
            Self::Allowed => "allowed",
            Self::Missing => "denied, no token",
            Self::Wrong => "denied, wrong token",
        }
    }

    /// Write a log line for the request. The line has the method, the path
    /// without the query string, and the result. It never has the token.
    pub fn write_log(self, w: &mut impl Write, method: Method, path: &str) -> fmt::Result {
        let path = path.split('?').next().unwrap_or_default();
        write!(w, "api: {method:?} {path} {}", self.reason())
    }
}

/// Return `true` when a token protects this request.
fn is_protected(method: Method, path: &str) -> bool {
    method != Method::Get && path.starts_with(API_PREFIX)
}

/// The tokens of the controller.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Auth {
    default: Option<Token>,
    saved: Option<Token>,
}

impl Auth {
    /// Load the saved token. A missing or damaged record gives no saved token.
    pub fn load(store: &impl KvStore) -> Self {
        let mut buf = [0u8; TOKEN_MAX];
        let saved = store
            .get(TOKEN_KEY, &mut buf)
            .and_then(|len| buf.get(..len))
            .and_then(|bytes| core::str::from_utf8(bytes).ok())
            .and_then(|text| Token::new(text).ok());
        Self {
            default: None,
            saved,
        }
    }

    /// Set the token of the build. An empty text means no token.
    pub fn set_default(&mut self, text: &str) -> Result<(), AuthError> {
        self.default = optional_token(text)?;
        Ok(())
    }

    /// Save the token of the page. An empty text deletes the saved token.
    pub fn set_saved(&mut self, store: &mut impl KvStore, text: &str) -> Result<(), AuthError> {
        let token = optional_token(text)?;
        match &token {
            Some(_) => store.set(TOKEN_KEY, text.as_bytes())?,
            None => store.remove(TOKEN_KEY)?,
        }
        self.saved = token;
        Ok(())
    }

    /// Return `true` when a request must have a token.
    pub fn is_set(&self) -> bool {
        self.saved.is_some() || self.default.is_some()
    }

    /// Check one request. `header` is the `Authorization` header, if any.
    pub fn check(&self, method: Method, path: &str, header: Option<Authorization<'_>>) -> Decision {
        let path = path.split('?').next().unwrap_or_default();
        let Some(token) = self.saved.as_ref().or(self.default.as_ref()) else {
            return Decision::Allowed;
        };
        if !is_protected(method, path) {
            return Decision::Allowed;
        }
        match header.as_ref().and_then(Authorization::bearer) {
            None => Decision::Missing,
            Some(given) if token.matches(given) => Decision::Allowed,
            Some(_) => Decision::Wrong,
        }
    }
}

/// An empty text gives no token.
fn optional_token(text: &str) -> Result<Option<Token>, AuthError> {
    if text.is_empty() {
        return Ok(None);
    }
    Token::new(text).map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeStore;
    use std::string::String;

    const SECRET: &str = "s3cret-token-1";
    const WRONG: &str = "wrong-token-99";

    fn auth_with(text: &str) -> Auth {
        let mut auth = Auth::default();
        auth.set_default(text).unwrap();
        auth
    }

    fn header(value: &str) -> Option<Authorization<'_>> {
        Some(Authorization(value))
    }

    #[test]
    fn equal_bytes_match() {
        assert!(ct_eq(b"abc", b"abc"));
        assert!(ct_eq(b"", b""));
    }

    #[test]
    fn different_bytes_do_not_match() {
        assert!(!ct_eq(b"abc", b"abd"));
        assert!(!ct_eq(b"abc", b"ab"));
        assert!(!ct_eq(b"abc", b"abcd"));
        assert!(!ct_eq(b"ab\0", b"ab"));
    }

    #[test]
    fn token_must_be_visible_ascii_of_the_right_length() {
        assert!(Token::new(SECRET).is_ok());
        assert!(Token::new(&"x".repeat(TOKEN_MAX)).is_ok());
        for bad in ["short", "has space 1", "tab\tchar12", "zażółć-token", ""] {
            assert_eq!(Token::new(bad), Err(AuthError::Invalid), "{bad}");
        }
        let long = "x".repeat(TOKEN_MAX + 1);
        assert_eq!(Token::new(&long), Err(AuthError::Invalid));
    }

    #[test]
    fn token_unset_allows_everything() {
        let auth = Auth::default();
        assert!(!auth.is_set());
        for method in [Method::Get, Method::Post, Method::Delete] {
            assert_eq!(auth.check(method, "/api/cmd", None), Decision::Allowed);
        }
    }

    #[test]
    fn no_token_in_the_request_is_denied() {
        let auth = auth_with(SECRET);
        assert!(auth.is_set());
        let decision = auth.check(Method::Post, "/api/cmd", None);
        assert_eq!(decision, Decision::Missing);
        assert!(decision.is_denied());
        let other_scheme = header("Basic czNjcmV0LXRva2VuLTE=");
        assert_eq!(
            auth.check(Method::Post, "/api/cmd", other_scheme),
            Decision::Missing
        );
        assert_eq!(
            auth.check(Method::Post, "/api/cmd", header("Bearer")),
            Decision::Missing
        );
    }

    #[test]
    fn wrong_token_is_denied() {
        let auth = auth_with(SECRET);
        let bad = std::format!("Bearer {WRONG}");
        let decision = auth.check(Method::Post, "/api/cmd", header(&bad));
        assert_eq!(decision, Decision::Wrong);
        assert!(decision.is_denied());
        let prefix = std::format!("Bearer {}", &SECRET[..SECRET.len() - 1]);
        let decision = auth.check(Method::Post, "/api/cmd", header(&prefix));
        assert_eq!(decision, Decision::Wrong);
    }

    #[test]
    fn right_token_is_allowed() {
        let auth = auth_with(SECRET);
        for scheme in ["Bearer", "bearer", "BEARER"] {
            let value = std::format!("{scheme} {SECRET}");
            let decision = auth.check(Method::Post, "/api/cmd", header(&value));
            assert_eq!(decision, Decision::Allowed, "{scheme}");
            assert!(!decision.is_denied());
        }
    }

    #[test]
    fn reads_and_pages_stay_open() {
        let auth = auth_with(SECRET);
        for path in ["/api/state", "/api/frame", "/api/map", "/", "/app.js"] {
            assert_eq!(auth.check(Method::Get, path, None), Decision::Allowed);
        }
        assert_eq!(auth.check(Method::Post, "/", None), Decision::Allowed);
    }

    #[test]
    fn every_change_under_api_needs_the_token() {
        let auth = auth_with(SECRET);
        for (method, path) in [
            (Method::Post, "/api/cmd"),
            (Method::Post, "/api/map"),
            (Method::Delete, "/api/map"),
            (Method::Post, "/api/ota"),
            (Method::Post, "/api/token"),
            (Method::Other, "/api/state"),
            (Method::Post, "/api/cmd?x=1"),
        ] {
            let decision = auth.check(method, path, None);
            assert_eq!(decision, Decision::Missing, "{method:?} {path}");
        }
    }

    #[test]
    fn a_query_string_does_not_open_a_route() {
        let auth = auth_with(SECRET);
        let path = std::format!("/api/cmd?token={SECRET}");
        assert_eq!(auth.check(Method::Post, &path, None), Decision::Missing);
    }

    #[test]
    fn saved_token_wins_over_the_default() {
        let mut store = FakeStore::default();
        let mut auth = auth_with(SECRET);
        auth.set_saved(&mut store, WRONG).unwrap();
        let old = std::format!("Bearer {SECRET}");
        let new = std::format!("Bearer {WRONG}");
        assert_eq!(
            auth.check(Method::Post, "/api/cmd", header(&old)),
            Decision::Wrong
        );
        assert_eq!(
            auth.check(Method::Post, "/api/cmd", header(&new)),
            Decision::Allowed
        );
    }

    #[test]
    fn saved_token_survives_a_restart() {
        let mut store = FakeStore::default();
        Auth::default().set_saved(&mut store, SECRET).unwrap();
        assert!(Auth::load(&store).is_set());
    }

    #[test]
    fn empty_text_deletes_the_saved_token() {
        let mut store = FakeStore::default();
        let mut auth = Auth::default();
        auth.set_saved(&mut store, SECRET).unwrap();
        auth.set_saved(&mut store, "").unwrap();
        assert!(!auth.is_set());
        assert!(store.entries.is_empty());
    }

    #[test]
    fn empty_text_removes_the_default() {
        let mut auth = auth_with(SECRET);
        auth.set_default("").unwrap();
        assert!(!auth.is_set());
        assert_eq!(auth.set_default("short"), Err(AuthError::Invalid));
    }

    #[test]
    fn a_bad_token_is_not_saved() {
        let mut store = FakeStore::default();
        let mut auth = Auth::default();
        assert_eq!(auth.set_saved(&mut store, "short"), Err(AuthError::Invalid));
        assert!(store.entries.is_empty());
        assert!(!auth.is_set());
    }

    #[test]
    fn a_store_error_keeps_the_old_token() {
        let mut store = FakeStore::default();
        let mut auth = Auth::default();
        auth.set_saved(&mut store, SECRET).unwrap();
        store.fail = true;
        let result = auth.set_saved(&mut store, WRONG);
        assert_eq!(result, Err(AuthError::Store(StoreError::Io)));
        let old = std::format!("Bearer {SECRET}");
        let decision = auth.check(Method::Post, "/api/cmd", header(&old));
        assert_eq!(decision, Decision::Allowed);
    }

    #[test]
    fn a_damaged_saved_token_gives_no_token() {
        let mut store = FakeStore::default();
        store.entries.insert(TOKEN_KEY.into(), std::vec![0xff; 10]);
        assert!(!Auth::load(&store).is_set());
        store.entries.insert(TOKEN_KEY.into(), b"short".to_vec());
        assert!(!Auth::load(&store).is_set());
    }

    /// Capture the log lines for all kinds of request. The token must not be in them.
    #[test]
    fn the_token_never_appears_in_the_log() {
        let auth = auth_with(SECRET);
        let right = std::format!("Bearer {SECRET}");
        let wrong = std::format!("Bearer {WRONG}");
        let path = std::format!("/api/cmd?token={SECRET}&t={WRONG}");
        let mut log = String::new();
        for value in [None, header(&right), header(&wrong)] {
            let decision = auth.check(Method::Post, &path, value);
            decision.write_log(&mut log, Method::Post, &path).unwrap();
            log.push('\n');
        }
        assert!(log.contains("api: Post /api/cmd denied, no token"));
        assert!(log.contains("api: Post /api/cmd allowed"));
        assert!(log.contains("api: Post /api/cmd denied, wrong token"));
        for secret in [SECRET, WRONG, "Bearer"] {
            assert!(!log.contains(secret), "{secret}");
        }
    }

    #[test]
    fn debug_output_hides_the_token() {
        let auth = auth_with(SECRET);
        let value = std::format!("Bearer {SECRET}");
        let text = std::format!("{auth:?} {:?}", header(&value));
        assert!(!text.contains(SECRET));
        assert!(text.contains("Token(<hidden>)"));
        assert!(text.contains("Authorization(<hidden>)"));
    }
}
