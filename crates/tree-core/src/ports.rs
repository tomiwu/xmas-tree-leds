//! Ports: traits that hide the hardware. The firmware has the real parts.
//! Tests have fakes (see the `testing` module).

use crate::frame::Frame;

/// An error from a `KvStore`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoreError {
    /// The store has no room for the value.
    Full,
    /// The store failed to write the value.
    Io,
}

/// The pixel output. The firmware sends the frame to the pixel string.
pub trait PixelSink {
    /// Send one frame to the pixels.
    fn write_frame(&mut self, frame: &Frame);
}

/// A key-value store. The firmware keeps the values in NVS flash.
pub trait KvStore {
    /// Copy the value of `key` into `buf`. Return its length, or `None` when
    /// the key is missing or `buf` is too small.
    fn get(&self, key: &str, buf: &mut [u8]) -> Option<usize>;

    /// Save the value of `key`.
    fn set(&mut self, key: &str, value: &[u8]) -> Result<(), StoreError>;
}

/// A clock. The caller reads it and passes the time to `Engine::tick`.
pub trait Clock {
    /// Return the milliseconds since the start of the controller.
    fn now_ms(&self) -> u64;
}
