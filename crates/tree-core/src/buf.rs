//! Bounded buffers for pixel data.
//!
//! Without the feature `alloc`, a buffer is a `heapless::Vec` and lives inside its
//! owner. With the feature `alloc`, a buffer is an `alloc::vec::Vec` and lives on the
//! heap. The owner then stays small, and moving it is cheap. The firmware uses the
//! feature. The main task has a small stack (issue #70).

use crate::frame::MAX_PIXELS;
use crate::map::MAP_MAX;

/// A buffer of at most `MAX_PIXELS` items.
#[cfg(feature = "alloc")]
pub type Buf<T> = alloc::vec::Vec<T>;

/// A buffer of at most `MAX_PIXELS` items.
#[cfg(not(feature = "alloc"))]
pub type Buf<T> = heapless::Vec<T, MAX_PIXELS>;

/// The operations that need a bound check. `Extend` and `Deref` need no help.
pub trait Bounded<T: Clone>: Sized {
    /// Make a buffer with `len` copies of `value`. Return `None` when `len` is above `MAX_PIXELS`.
    fn filled(len: usize, value: T) -> Option<Self>;

    /// Add an item. Return the item when the buffer is full.
    fn push_bounded(&mut self, item: T) -> Result<(), T>;
}

#[cfg(feature = "alloc")]
impl<T: Clone> Bounded<T> for Buf<T> {
    fn filled(len: usize, value: T) -> Option<Self> {
        (len <= MAX_PIXELS).then(|| alloc::vec![value; len])
    }

    fn push_bounded(&mut self, item: T) -> Result<(), T> {
        if self.len() >= MAX_PIXELS {
            return Err(item);
        }
        self.push(item);
        Ok(())
    }
}

#[cfg(not(feature = "alloc"))]
impl<T: Clone> Bounded<T> for Buf<T> {
    fn filled(len: usize, value: T) -> Option<Self> {
        let mut buf = Self::new();
        buf.resize(len, value).ok()?;
        Some(buf)
    }

    fn push_bounded(&mut self, item: T) -> Result<(), T> {
        self.push(item)
    }
}

/// A buffer of at most `MAP_MAX` bytes. It holds a map record or an HTTP answer.
#[cfg(feature = "alloc")]
pub type ByteBuf = alloc::vec::Vec<u8>;

/// A buffer of at most `MAP_MAX` bytes. It holds a map record or an HTTP answer.
#[cfg(not(feature = "alloc"))]
pub type ByteBuf = heapless::Vec<u8, MAP_MAX>;

/// The operations of `ByteBuf` that need a bound check.
pub trait ByteOps: Sized {
    /// Make a buffer with `len` zero bytes. A `len` above `MAP_MAX` gives `MAP_MAX` bytes.
    fn zeroed(len: usize) -> Self;

    /// Change the length to `len` and set all bytes to zero. A `len` above `MAP_MAX` gives `MAP_MAX` bytes.
    fn reset_zeroed(&mut self, len: usize);

    /// Add bytes. Return `false` and change nothing when the bytes do not fit.
    fn add_bytes(&mut self, bytes: &[u8]) -> bool;
}

#[cfg(feature = "alloc")]
impl ByteOps for ByteBuf {
    fn zeroed(len: usize) -> Self {
        alloc::vec![0; len.min(MAP_MAX)]
    }

    fn reset_zeroed(&mut self, len: usize) {
        self.clear();
        self.resize(len.min(MAP_MAX), 0);
    }

    fn add_bytes(&mut self, bytes: &[u8]) -> bool {
        let fits = self.len() + bytes.len() <= MAP_MAX;
        if fits {
            self.extend_from_slice(bytes);
        }
        fits
    }
}

#[cfg(not(feature = "alloc"))]
impl ByteOps for ByteBuf {
    fn zeroed(len: usize) -> Self {
        let mut buf = Self::new();
        buf.reset_zeroed(len);
        buf
    }

    fn reset_zeroed(&mut self, len: usize) {
        self.clear();
        self.resize_default(len.min(MAP_MAX)).ok();
    }

    fn add_bytes(&mut self, bytes: &[u8]) -> bool {
        self.extend_from_slice(bytes).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filled_makes_the_length_and_checks_the_bound() {
        let buf = Buf::filled(3, 7u8).unwrap();
        assert_eq!(buf.as_slice(), [7, 7, 7]);
        assert!(Buf::filled(MAX_PIXELS, 0u8).is_some());
        assert!(Buf::filled(MAX_PIXELS + 1, 0u8).is_none());
    }

    #[test]
    fn push_stops_at_the_bound() {
        let mut buf = Buf::<u8>::default();
        for _ in 0..MAX_PIXELS {
            assert_eq!(buf.push_bounded(1), Ok(()));
        }
        assert_eq!(buf.push_bounded(2), Err(2));
        assert_eq!(buf.len(), MAX_PIXELS);
    }

    #[test]
    fn zeroed_bytes_have_the_length_and_the_bound() {
        assert_eq!(ByteBuf::zeroed(3).as_slice(), [0, 0, 0]);
        assert_eq!(ByteBuf::zeroed(MAP_MAX + 1).len(), MAP_MAX);
    }

    #[test]
    fn reset_zeroed_clears_old_bytes() {
        let mut buf = ByteBuf::zeroed(2);
        assert!(buf.add_bytes(&[9]));
        buf.reset_zeroed(4);
        assert_eq!(buf.as_slice(), [0, 0, 0, 0]);
        buf.reset_zeroed(MAP_MAX + 1);
        assert_eq!(buf.len(), MAP_MAX);
    }

    #[test]
    fn add_bytes_stops_at_the_bound() {
        let mut buf = ByteBuf::zeroed(0);
        assert!(buf.add_bytes(&[1; MAP_MAX]));
        assert!(!buf.add_bytes(&[2]));
        assert_eq!(buf.len(), MAP_MAX);
    }
}
