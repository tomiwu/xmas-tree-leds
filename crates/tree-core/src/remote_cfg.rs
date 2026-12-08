//! The settings of the remote link: the relay URL and the shared key.
//!
//! The store keeps the URL as text and the key as 32 raw bytes. The page and
//! the bot set them with `POST /api/remote-url` and `POST /api/remote-key`.
//! An empty text deletes the setting. The code never writes the key to a log
//! line, and `Debug` of a key hides it.

use heapless::String;

use crate::ports::{KvStore, StoreError};
use crate::remote::RemoteKey;

/// The store key of the relay URL.
pub const URL_KEY: &str = "remote_url";

/// The store key of the shared key (32 bytes).
pub const KEY_KEY: &str = "remote_key";

/// The longest URL in bytes.
pub const URL_MAX: usize = 128;

/// The length of a key as hex characters.
pub const KEY_HEX_LEN: usize = 64;

/// The text that each URL must start with.
const SCHEME: &str = "wss://";

/// An error when the code sets the URL or the key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoteCfgError {
    /// The URL or the key does not follow the rules.
    Invalid,
    /// The store did not save the value.
    Store(StoreError),
}

impl From<StoreError> for RemoteCfgError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

/// Return `true` for a URL that starts with `wss://`, has a host, and has only visible ASCII.
fn is_valid_url(text: &str) -> bool {
    let host = text.strip_prefix(SCHEME).unwrap_or_default();
    text.len() <= URL_MAX && !host.is_empty() && text.bytes().all(|b| b.is_ascii_graphic())
}

/// Convert one hex character (either case) to its value.
const fn nibble(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

/// Decode 64 hex characters to 32 bytes.
fn decode_key(text: &str) -> Option<[u8; 32]> {
    let (pairs, _) = text.as_bytes().as_chunks::<2>();
    let mut out = [0u8; 32];
    if text.len() != KEY_HEX_LEN {
        return None;
    }
    for (byte, [high, low]) in out.iter_mut().zip(pairs) {
        *byte = nibble(*high)? << 4 | nibble(*low)?;
    }
    Some(out)
}

/// Save the new value, or delete the setting when `value` is empty.
fn save(store: &mut impl KvStore, key: &str, value: &[u8]) -> Result<(), RemoteCfgError> {
    match value.is_empty() {
        true => Ok(store.remove(key)?),
        false => Ok(store.set(key, value)?),
    }
}

/// Save the relay URL. An empty text deletes it.
pub fn set_url(store: &mut impl KvStore, text: &str) -> Result<(), RemoteCfgError> {
    if !text.is_empty() && !is_valid_url(text) {
        return Err(RemoteCfgError::Invalid);
    }
    save(store, URL_KEY, text.as_bytes())
}

/// Save the shared key from 64 hex characters. An empty text deletes it.
pub fn set_key(store: &mut impl KvStore, text: &str) -> Result<(), RemoteCfgError> {
    if text.is_empty() {
        return save(store, KEY_KEY, &[]);
    }
    let bytes = decode_key(text).ok_or(RemoteCfgError::Invalid)?;
    save(store, KEY_KEY, &bytes)
}

/// Read the relay URL. A missing or damaged record gives `None`.
pub fn load_url(store: &impl KvStore) -> Option<String<URL_MAX>> {
    let mut buf = [0u8; URL_MAX];
    let length = store.get(URL_KEY, &mut buf)?;
    let text = core::str::from_utf8(buf.get(..length)?).ok()?;
    is_valid_url(text).then(|| String::try_from(text).ok())?
}

/// Read the shared key. A missing or damaged record gives `None`.
pub fn load_key(store: &impl KvStore) -> Option<RemoteKey> {
    let mut buf = [0u8; 33];
    let length = store.get(KEY_KEY, &mut buf)?;
    let bytes = <[u8; 32]>::try_from(buf.get(..length)?).ok()?;
    Some(RemoteKey::new(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeStore;

    const HEX: &str = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";

    #[test]
    fn a_good_url_is_saved_and_loaded() {
        let mut store = FakeStore::default();
        set_url(&mut store, "wss://example.test/ws/board").unwrap();
        assert_eq!(load_url(&store).unwrap(), "wss://example.test/ws/board");
    }

    #[test]
    fn a_bad_url_is_refused() {
        let mut store = FakeStore::default();
        let long = std::format!("wss://{}", "a".repeat(URL_MAX));
        for text in [
            "ws://example.test",
            "wss://",
            "https://a.test",
            "wss://a b",
            &long,
        ] {
            assert_eq!(set_url(&mut store, text), Err(RemoteCfgError::Invalid));
        }
        assert!(store.entries.is_empty());
    }

    #[test]
    fn an_empty_url_deletes_it() {
        let mut store = FakeStore::default();
        set_url(&mut store, "wss://a.test").unwrap();
        set_url(&mut store, "").unwrap();
        assert!(load_url(&store).is_none());
    }

    #[test]
    fn a_damaged_url_record_gives_none() {
        let mut store = FakeStore::default();
        store.set(URL_KEY, &[0xff, 0xfe]).unwrap();
        assert!(load_url(&store).is_none());
        store.set(URL_KEY, b"http://a.test").unwrap();
        assert!(load_url(&store).is_none());
    }

    #[test]
    fn a_key_is_saved_as_32_bytes() {
        let mut store = FakeStore::default();
        set_key(&mut store, HEX).unwrap();
        assert_eq!(
            store.entries[KEY_KEY],
            (0..32).collect::<std::vec::Vec<u8>>()
        );
        assert!(load_key(&store).is_some());
        set_key(&mut store, &HEX.to_uppercase()).unwrap();
        assert!(load_key(&store).is_some());
    }

    #[test]
    fn a_bad_key_is_refused() {
        let mut store = FakeStore::default();
        let long = std::format!("{HEX}00");
        let not_hex = HEX.replace('0', "g");
        for text in ["abcd", &long, &not_hex, &HEX[1..]] {
            assert_eq!(set_key(&mut store, text), Err(RemoteCfgError::Invalid));
        }
        assert!(store.entries.is_empty());
    }

    #[test]
    fn an_empty_key_deletes_it() {
        let mut store = FakeStore::default();
        set_key(&mut store, HEX).unwrap();
        set_key(&mut store, "").unwrap();
        assert!(load_key(&store).is_none());
    }

    #[test]
    fn a_damaged_key_record_gives_none() {
        let mut store = FakeStore::default();
        store.set(KEY_KEY, &[1; 31]).unwrap();
        assert!(load_key(&store).is_none());
    }

    #[test]
    fn a_store_error_is_reported() {
        let mut store = FakeStore {
            fail: true,
            ..FakeStore::default()
        };
        let error = Err(RemoteCfgError::Store(StoreError::Io));
        assert_eq!(set_url(&mut store, "wss://a.test"), error);
        assert_eq!(set_key(&mut store, HEX), error);
        assert_eq!(set_key(&mut store, ""), error);
    }
}
