//! The text of the text effects: a short UTF-8 string in a fixed buffer.
//!
//! `Params` is `Copy`, thus the text lives in an array and not in a `String`.

use core::fmt;

use crate::ports::{KvStore, StoreError};
use crate::storage::{TEXT_LEN, decode_text, encode_text};

/// The key of the saved text in the store.
pub const TEXT_KEY: &str = "text";

/// The longest text in bytes. A Polish letter takes 2 bytes.
pub const TEXT_MAX: usize = 64;

/// The text of a new tree.
pub const DEFAULT_TEXT: &str = "Wesołych Świąt 🎄";

/// An error from `Text::new`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextError {
    /// The text has no character.
    Empty,
    /// The text has more than `TEXT_MAX` bytes.
    TooLong,
    /// The text has a control character, for example a line break.
    Control,
}

/// A text of 1 to `TEXT_MAX` bytes with no control character.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Text {
    bytes: [u8; TEXT_MAX],
    len: u8,
}

impl Text {
    /// Make a text. The text must not be empty, must have at most `TEXT_MAX`
    /// bytes and must have no control character.
    pub fn new(text: &str) -> Result<Self, TextError> {
        if text.is_empty() {
            return Err(TextError::Empty);
        }
        if text.len() > TEXT_MAX {
            return Err(TextError::TooLong);
        }
        if text.chars().any(char::is_control) {
            return Err(TextError::Control);
        }
        let mut bytes = [0; TEXT_MAX];
        bytes[..text.len()].copy_from_slice(text.as_bytes());
        Ok(Self {
            bytes,
            len: text.len() as u8,
        })
    }

    /// Return the text.
    pub fn as_str(&self) -> &str {
        self.bytes
            .get(..usize::from(self.len))
            .and_then(|bytes| core::str::from_utf8(bytes).ok())
            .unwrap_or_default()
    }
}

/// Read the saved text. A missing or damaged record gives the default text.
pub fn load_text<K: KvStore>(store: &K) -> Text {
    let mut buf = [0u8; TEXT_LEN];
    store
        .get(TEXT_KEY, &mut buf)
        .and_then(|len| buf.get(..len))
        .and_then(|bytes| decode_text(bytes).ok())
        .unwrap_or_default()
}

/// Save the text.
pub fn save_text<K: KvStore>(store: &mut K, text: &Text) -> Result<(), StoreError> {
    let mut buf = [0u8; TEXT_LEN];
    let len = encode_text(text, &mut buf).map_err(|_| StoreError::Io)?;
    store.set(TEXT_KEY, &buf[..len])
}

impl Default for Text {
    fn default() -> Self {
        Self::new(DEFAULT_TEXT).unwrap_or(Self {
            bytes: [0; TEXT_MAX],
            len: 0,
        })
    }
}

impl fmt::Debug for Text {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Text({:?})", self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::format;

    #[test]
    fn a_text_keeps_its_characters() {
        let text = Text::new("Wesołych Świąt").unwrap();
        assert_eq!(text.as_str(), "Wesołych Świąt");
        assert_eq!(Text::new("A").unwrap().as_str(), "A");
    }

    #[test]
    fn the_default_text_is_the_greeting() {
        assert_eq!(Text::default().as_str(), DEFAULT_TEXT);
        assert_eq!(
            format!("{:?}", Text::default()),
            "Text(\"Wesołych Świąt 🎄\")"
        );
    }

    #[test]
    fn a_wrong_text_gives_an_error() {
        assert_eq!(Text::new(""), Err(TextError::Empty));
        assert_eq!(
            Text::new(&"a".repeat(TEXT_MAX + 1)),
            Err(TextError::TooLong)
        );
        assert_eq!(Text::new("a\nb"), Err(TextError::Control));
        assert_eq!(Text::new("a\tb"), Err(TextError::Control));
    }

    #[test]
    fn the_longest_text_fits_with_two_byte_letters() {
        let text = "ł".repeat(TEXT_MAX / 2);
        assert_eq!(Text::new(&text).unwrap().as_str(), text);
        assert!(Text::new(&"ł".repeat(TEXT_MAX / 2 + 1)).is_err());
    }

    #[test]
    fn a_short_text_does_not_show_the_old_bytes() {
        let long = Text::new("long text").unwrap();
        let short = Text::new("ab").unwrap();
        assert_ne!(long, short);
        assert_eq!(short.as_str(), "ab");
    }
}
