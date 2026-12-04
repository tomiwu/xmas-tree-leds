//! Fakes for the ports. Use them in tests on the host.

use core::cell::Cell;
use std::collections::HashMap;
use std::string::String;
use std::vec::Vec;

use crate::config::DataSpeed;
use crate::frame::Frame;
use crate::net::{Credentials, WifiControl};
use crate::order::ColorOrder;
use crate::ports::{Clock, KvStore, PixelSink, StoreError, WireSink};

/// A pixel sink that records all frames.
#[derive(Debug, Default)]
pub struct FakeSink {
    pub frames: Vec<Frame>,
    /// The last wire settings from `set_wire`.
    pub wire: Option<(ColorOrder, DataSpeed)>,
}

impl WireSink for FakeSink {
    fn set_wire(&mut self, order: ColorOrder, speed: DataSpeed) {
        self.wire = Some((order, speed));
    }
}

impl PixelSink for FakeSink {
    fn write_frame(&mut self, frame: &Frame) {
        self.frames.push(frame.clone());
    }
}

/// A key-value store in memory. Set `fail` to make `set` return an error.
#[derive(Debug, Default)]
pub struct FakeStore {
    pub entries: HashMap<String, Vec<u8>>,
    pub fail: bool,
}

impl KvStore for FakeStore {
    fn get(&self, key: &str, buf: &mut [u8]) -> Option<usize> {
        let value = self.entries.get(key)?;
        buf.get_mut(..value.len())?.copy_from_slice(value);
        Some(value.len())
    }

    fn set(&mut self, key: &str, value: &[u8]) -> Result<(), StoreError> {
        if self.fail {
            return Err(StoreError::Io);
        }
        self.entries.insert(key.into(), value.into());
        Ok(())
    }

    fn remove(&mut self, key: &str) -> Result<(), StoreError> {
        if self.fail {
            return Err(StoreError::Io);
        }
        self.entries.remove(key);
        Ok(())
    }
}

/// A clock that the test sets by hand.
#[derive(Debug, Default)]
pub struct FakeClock {
    now: Cell<u64>,
}

impl FakeClock {
    /// Move the time forward.
    pub fn advance(&self, ms: u64) {
        self.now.set(self.now.get() + ms);
    }
}

impl Clock for FakeClock {
    fn now_ms(&self) -> u64 {
        self.now.get()
    }
}

/// One call to a `FakeWifi`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WifiCall {
    Station(Credentials),
    Hotspot,
}

/// A Wi-Fi radio that records the calls. The test sets `connected` and `clients`.
#[derive(Debug, Default)]
pub struct FakeWifi {
    pub calls: Vec<WifiCall>,
    pub connected: bool,
    pub clients: usize,
}

impl WifiControl for FakeWifi {
    fn start_station(&mut self, credentials: &Credentials) {
        self.calls.push(WifiCall::Station(credentials.clone()));
    }

    fn start_hotspot(&mut self) {
        self.calls.push(WifiCall::Hotspot);
    }

    fn is_station_connected(&self) -> bool {
        self.connected
    }

    fn hotspot_client_count(&self) -> usize {
        self.clients
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn store_returns_saved_value() {
        let mut store = FakeStore::default();
        let mut buf = [0u8; 4];
        assert_eq!(store.get("k", &mut buf), None);
        store.set("k", &[1, 2, 3]).unwrap();
        assert_eq!(store.get("k", &mut buf), Some(3));
        assert_eq!(buf, [1, 2, 3, 0]);
        assert_eq!(store.get("k", &mut buf[..2]), None);
    }

    #[test]
    fn failing_store_returns_an_error() {
        let mut store = FakeStore {
            fail: true,
            ..FakeStore::default()
        };
        assert_eq!(store.set("k", &[1]), Err(StoreError::Io));
    }

    #[test]
    fn clock_advances() {
        let clock = FakeClock::default();
        clock.advance(40);
        clock.advance(2);
        assert_eq!(clock.now_ms(), 42);
    }

    #[test]
    fn sink_records_frames() {
        let mut sink = FakeSink::default();
        sink.write_frame(&Frame::new(2).unwrap());
        assert_eq!(sink.frames.len(), 1);
    }
}
