//! The saved pixel positions (the map). The boot code and the HTTP routes use these functions.
//!
//! The `KvStore` holds the map as one record from `storage`. A missing or damaged
//! record gives the computed spiral.

use crate::buf::{Bounded, ByteBuf, ByteOps};
use crate::frame::{MAX_PIXELS, PixelPos};
use crate::ports::{KvStore, StoreError};
use crate::spiral::{Positions, SpiralParams, spiral_positions};
use crate::storage::decode_positions;

/// The key of the saved map in the `KvStore`.
pub const MAP_KEY: &str = "map";

/// The longest map record in bytes. A record for `MAX_PIXELS` pixels has 6152
/// bytes, thus this limit holds a map for each allowed pixel count.
pub const MAP_MAX: usize = 8200;

/// The tree shape for the computed positions until the mapping scan runs (PRD D6).
/// Lengths are in millimetres. `count` is set from the `Config`.
const DEFAULT_TREE: SpiralParams = SpiralParams {
    count: 500,
    height: 3000.0,
    base_diameter: 1000.0,
    top_diameter: 0.0,
    turn_spacing: 250.0,
};

/// An error from a map upload.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MapError {
    /// The record has more than `MAP_MAX` bytes.
    TooLong,
    /// The record is damaged: the CRC, the version or the size is wrong.
    Invalid,
    /// The record has not the same number of positions as the pixel count.
    WrongCount,
    /// The store could not save the record.
    Store(StoreError),
}

/// Return the computed spiral for `count` pixels. A count below 2 gives no positions.
pub fn default_positions(count: u16) -> Positions {
    let params = SpiralParams {
        count: usize::from(count),
        ..DEFAULT_TREE
    };
    spiral_positions(&params).unwrap_or_default()
}

/// Check a map record. Return its positions when the record is not damaged
/// and has `count` positions.
pub fn parse_map(bytes: &[u8], count: u16) -> Result<Positions, MapError> {
    if bytes.len() > MAP_MAX {
        return Err(MapError::TooLong);
    }
    // Decode into the result. A second table of `MAX_PIXELS` positions (6 KB)
    // does not fit well on the stack of the HTTP task.
    let mut out = Positions::filled(MAX_PIXELS, PixelPos::default()).unwrap_or_default();
    let found = decode_positions(bytes, &mut out).map_err(|_| MapError::Invalid)?;
    if found != usize::from(count) {
        return Err(MapError::WrongCount);
    }
    out.truncate(found);
    Ok(out)
}

/// Return the saved positions. A missing or damaged map, or a map with another
/// number of positions, gives the computed spiral.
pub fn load_positions<K: KvStore>(store: &K, count: u16) -> Positions {
    // With the feature `alloc`, the buffer is on the heap (issue #70: the main task has a small stack).
    let mut buf = ByteBuf::zeroed(MAP_MAX);
    store
        .get(MAP_KEY, &mut buf)
        .and_then(|len| buf.get(..len))
        .and_then(|bytes| parse_map(bytes, count).ok())
        .unwrap_or_else(|| default_positions(count))
}

/// Check a map record, then save it. The store does not change when the check fails.
pub fn save_map<K: KvStore>(
    store: &mut K,
    bytes: &[u8],
    count: u16,
) -> Result<Positions, MapError> {
    let positions = parse_map(bytes, count)?;
    store.set(MAP_KEY, bytes).map_err(MapError::Store)?;
    Ok(positions)
}

/// Delete the saved map.
pub fn clear_map<K: KvStore>(store: &mut K) -> Result<(), StoreError> {
    store.remove(MAP_KEY)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::{encode_positions, positions_len};
    use crate::testing::FakeStore;
    use std::vec::Vec;

    fn record(count: usize) -> Vec<u8> {
        let positions: Vec<PixelPos> = (0..count as i16)
            .map(|i| PixelPos::new(i, -i, 2 * i))
            .collect();
        let mut buf = std::vec![0u8; positions_len(count)];
        encode_positions(&positions, &mut buf).unwrap();
        buf
    }

    fn store_with(bytes: &[u8]) -> FakeStore {
        let mut store = FakeStore::default();
        store.entries.insert(MAP_KEY.into(), bytes.to_vec());
        store
    }

    #[test]
    fn default_positions_have_one_position_for_each_pixel() {
        assert_eq!(default_positions(500).len(), 500);
        assert_eq!(default_positions(2).len(), 2);
    }

    #[test]
    fn default_positions_for_a_bad_count_are_empty() {
        assert!(default_positions(0).is_empty());
        assert!(default_positions(1).is_empty());
    }

    #[test]
    fn an_empty_store_gives_the_spiral() {
        let positions = load_positions(&FakeStore::default(), 50);
        assert_eq!(positions, default_positions(50));
    }

    #[test]
    fn a_saved_map_is_loaded() {
        let positions = load_positions(&store_with(&record(5)), 5);
        assert_eq!(positions.len(), 5);
        assert_eq!(positions[3], PixelPos::new(3, -3, 6));
    }

    #[test]
    fn a_damaged_map_gives_the_spiral() {
        let mut bytes = record(5);
        bytes[4] ^= 1;
        assert_eq!(load_positions(&store_with(&bytes), 5), default_positions(5));
        assert_eq!(
            load_positions(&store_with(&[1, 2, 3]), 5),
            default_positions(5)
        );
    }

    #[test]
    fn a_map_with_another_count_gives_the_spiral() {
        assert_eq!(
            load_positions(&store_with(&record(5)), 6),
            default_positions(6)
        );
    }

    #[test]
    fn a_map_that_is_too_long_for_the_buffer_gives_the_spiral() {
        let long = std::vec![0u8; MAP_MAX + 1];
        assert_eq!(load_positions(&store_with(&long), 5), default_positions(5));
    }

    #[test]
    fn parse_map_errors() {
        assert_eq!(parse_map(&record(5), 4), Err(MapError::WrongCount));
        assert_eq!(parse_map(&[0; 10], 5), Err(MapError::Invalid));
        let long = std::vec![0u8; MAP_MAX + 1];
        assert_eq!(parse_map(&long, 5), Err(MapError::TooLong));
    }

    /// The record that `web/app.js` makes from a map file. `web/app.test.mjs` has the same bytes.
    const PAGE_RECORD: [u8; 20] = [
        0xd0, 0x01, 0x02, 0x00, 0x01, 0x00, 0xfe, 0xff, 0x03, 0x00, 0x2c, 0x01, 0x70, 0xfe, 0xf4,
        0x01, 0xf9, 0x8c, 0xd6, 0xec,
    ];

    #[test]
    fn a_record_from_the_page_is_accepted() {
        let positions = parse_map(&PAGE_RECORD, 2).unwrap();
        assert_eq!(positions[0], PixelPos::new(1, -2, 3));
        assert_eq!(positions[1], PixelPos::new(300, -400, 500));
        assert_eq!(record_of(&positions), PAGE_RECORD);
    }

    fn record_of(positions: &[PixelPos]) -> Vec<u8> {
        let mut buf = std::vec![0u8; positions_len(positions.len())];
        encode_positions(positions, &mut buf).unwrap();
        buf
    }

    #[test]
    fn the_largest_map_fits_the_limit() {
        const { assert!(MAP_MAX >= 8200) };
        const { assert!(positions_len(MAX_PIXELS) <= MAP_MAX) };
        let count = MAX_PIXELS as u16;
        assert_eq!(
            parse_map(&record(MAX_PIXELS), count).unwrap().len(),
            MAX_PIXELS
        );
    }

    #[test]
    fn a_record_above_the_limit_is_too_long() {
        let long = std::vec![0u8; MAP_MAX + 1];
        assert_eq!(parse_map(&long, 5), Err(MapError::TooLong));
    }

    #[test]
    fn a_map_of_1024_pixels_makes_a_round_trip_through_the_store() {
        let mut store = FakeStore::default();
        let bytes = record(MAX_PIXELS);
        let count = MAX_PIXELS as u16;
        let saved = save_map(&mut store, &bytes, count).unwrap();
        assert_eq!(saved.len(), MAX_PIXELS);
        let loaded = load_positions(&store, count);
        assert_eq!(loaded, saved);
        assert_eq!(loaded[1023], PixelPos::new(1023, -1023, 2046));
    }

    #[test]
    fn a_map_of_750_pixels_is_loaded() {
        let loaded = load_positions(&store_with(&record(750)), 750);
        assert_eq!(loaded.len(), 750);
        assert_eq!(loaded[749], PixelPos::new(749, -749, 1498));
    }

    #[test]
    fn save_map_stores_a_good_record() {
        let mut store = FakeStore::default();
        let bytes = record(4);
        let positions = save_map(&mut store, &bytes, 4).unwrap();
        assert_eq!(positions.len(), 4);
        assert_eq!(store.entries[MAP_KEY], bytes);
    }

    #[test]
    fn save_map_does_not_store_a_bad_record() {
        let mut store = FakeStore::default();
        let mut bytes = record(4);
        bytes[3] ^= 1;
        assert_eq!(save_map(&mut store, &bytes, 4), Err(MapError::Invalid));
        assert_eq!(
            save_map(&mut store, &record(4), 3),
            Err(MapError::WrongCount)
        );
        assert!(store.entries.is_empty());
    }

    #[test]
    fn save_map_returns_the_store_error() {
        let mut store = FakeStore {
            fail: true,
            ..FakeStore::default()
        };
        assert_eq!(
            save_map(&mut store, &record(4), 4),
            Err(MapError::Store(StoreError::Io))
        );
    }

    #[test]
    fn clear_map_removes_the_record() {
        let mut store = store_with(&record(4));
        assert_eq!(clear_map(&mut store), Ok(()));
        assert!(store.entries.is_empty());
        assert_eq!(clear_map(&mut store), Ok(()));
        store.fail = true;
        assert_eq!(clear_map(&mut store), Err(StoreError::Io));
    }
}
