//! Bounded buffers for pixel data.
//!
//! Without the feature `alloc`, a buffer is a `heapless::Vec` and lives inside its
//! owner. With the feature `alloc`, a buffer is an `alloc::vec::Vec` and lives on the
//! heap. The owner then stays small, and moving it is cheap. The firmware uses the
//! feature. The main task has a small stack (issue #70).

use crate::frame::MAX_PIXELS;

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
}
