//! The show that the tree had last: the effect, the speed, the brightness, the
//! power and the two colours. The tree saves it in flash a few seconds after the
//! last change and restores it at the boot. Thus a restart brings back the last
//! effect, and not the default solid white.

use crate::color::Rgb;
#[cfg(test)]
use crate::effect::EFFECTS;

use crate::ports::{KvStore, StoreError};
use crate::storage::{BOOT_LEN, SHOW_LEN, decode_boots, decode_show, encode_boots, encode_show};

/// The longest effect name that the show record holds.
pub const EFFECT_NAME_LEN: usize = 16;

/// The key of the saved `Show` in the `KvStore`.
pub const SHOW_KEY: &str = "show";

/// The key of the boot count in the `KvStore`.
pub const BOOT_KEY: &str = "boots";

/// The time in milliseconds that the show must stay the same before the tree saves it.
pub const SAVE_DELAY_MS: u64 = 5_000;

/// The longest time in milliseconds that a changed show waits for the save.
/// The `auto` playlist can change the effect faster than `SAVE_DELAY_MS`.
pub const SAVE_LATEST_MS: u64 = 30_000;

/// The show of the tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Show {
    /// The name of the effect. The name stays valid when the order of `EFFECTS` changes.
    pub effect: [u8; EFFECT_NAME_LEN],
    /// The length of the effect name in bytes.
    pub effect_len: u8,
    /// The speed in percent.
    pub speed: u8,
    /// The brightness in percent.
    pub brightness: u8,
    /// True when the tree is on.
    pub on: bool,
    /// True when a program of the program language runs.
    pub program: bool,
    pub color_a: Rgb,
    pub color_b: Rgb,
}

/// Read the saved `Show`. A missing or damaged record gives `None`.
pub fn load_show<K: KvStore>(store: &K) -> Option<Show> {
    let mut buf = [0u8; SHOW_LEN];
    store
        .get(SHOW_KEY, &mut buf)
        .and_then(|len| buf.get(..len))
        .and_then(|bytes| decode_show(bytes).ok())
}

/// Save the `Show`.
pub fn save_show<K: KvStore>(store: &mut K, show: &Show) -> Result<(), StoreError> {
    let mut buf = [0u8; SHOW_LEN];
    let len = encode_show(show, &mut buf).map_err(|_| StoreError::Io)?;
    store.set(SHOW_KEY, &buf[..len])
}

/// Count this boot: read the saved boot count, add one and save it.
/// A missing or damaged count starts at 0. Return the new count.
pub fn count_boot<K: KvStore>(store: &mut K) -> u32 {
    let mut buf = [0u8; BOOT_LEN];
    let before = store
        .get(BOOT_KEY, &mut buf)
        .and_then(|len| buf.get(..len))
        .and_then(|bytes| decode_boots(bytes).ok())
        .unwrap_or(0);
    let boots = before.saturating_add(1);
    if encode_boots(boots, &mut buf).is_ok() {
        let _ = store.set(BOOT_KEY, &buf[..BOOT_LEN]);
    }
    boots
}

/// Return the name of an effect as a fixed array and its length.
pub fn effect_name(name: &str) -> ([u8; EFFECT_NAME_LEN], u8) {
    let mut bytes = [0u8; EFFECT_NAME_LEN];
    let len = name.len().min(EFFECT_NAME_LEN);
    bytes[..len].copy_from_slice(&name.as_bytes()[..len]);
    (bytes, len as u8)
}

impl Show {
    /// The show of a tree that has no saved show: off, effect `solid`.
    pub fn boot_default() -> Self {
        let (effect, effect_len) = effect_name("solid");
        Self {
            effect,
            effect_len,
            speed: 70,
            brightness: 100,
            on: false,
            program: false,
            color_a: Rgb::WHITE,
            color_b: Rgb::BLACK,
        }
    }

    /// Return the name of the effect.
    pub fn effect_name(&self) -> &str {
        self.effect
            .get(..usize::from(self.effect_len))
            .and_then(|bytes| core::str::from_utf8(bytes).ok())
            .unwrap_or("")
    }
}

/// The delayed save of the show. It writes the flash only when the show changed
/// and stayed the same for `SAVE_DELAY_MS`, or when the change is `SAVE_LATEST_MS` old.
#[derive(Clone, Copy, Debug)]
pub struct ShowSaver {
    /// The show in flash, or the show at the boot when flash has no record.
    saved: Show,
    /// The show at the last check.
    seen: Show,
    /// The time of the last change of the show.
    changed_ms: u64,
    /// The time of the first change after the last save.
    dirty_since: Option<u64>,
    /// The time of the last failed save.
    failed_ms: Option<u64>,
}

impl ShowSaver {
    /// Start with the show that is in flash or at the boot.
    pub fn new(start: Show) -> Self {
        Self {
            saved: start,
            seen: start,
            changed_ms: 0,
            dirty_since: None,
            failed_ms: None,
        }
    }

    /// Check the show at `now_ms`. Return the show to save, if the save is due.
    pub fn poll(&mut self, current: Show, now_ms: u64) -> Option<Show> {
        if current == self.saved {
            self.seen = current;
            self.dirty_since = None;
            return None;
        }
        if current != self.seen {
            self.seen = current;
            self.changed_ms = now_ms;
        }
        if self
            .failed_ms
            .is_some_and(|at| now_ms.saturating_sub(at) < SAVE_DELAY_MS)
        {
            return None;
        }
        let since = *self.dirty_since.get_or_insert(now_ms);
        let quiet = now_ms.saturating_sub(self.changed_ms) >= SAVE_DELAY_MS;
        let late = now_ms.saturating_sub(since) >= SAVE_LATEST_MS;
        (quiet || late).then_some(current)
    }

    /// Return true when `show` is not the show in flash.
    pub fn differs_from_saved(&self, show: Show) -> bool {
        show != self.saved
    }

    /// Tell the saver that `show` is in flash now.
    pub fn mark_saved(&mut self, show: Show) {
        self.saved = show;
        self.dirty_since = None;
        self.failed_ms = None;
    }

    /// Tell the saver that the save at `now_ms` failed. The next try waits `SAVE_DELAY_MS`.
    pub fn mark_failed(&mut self, now_ms: u64) {
        self.failed_ms = Some(now_ms);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeStore;

    fn sample() -> Show {
        Show {
            effect: effect_name("fireworks").0,
            effect_len: effect_name("fireworks").1,
            program: false,
            speed: 38,
            brightness: 80,
            on: true,
            color_a: Rgb::new(0x5c, 0x07, 0x01),
            color_b: Rgb::new(1, 2, 3),
        }
    }

    #[test]
    fn the_show_round_trips_through_the_store() {
        let mut store = FakeStore::default();
        save_show(&mut store, &sample()).unwrap();
        assert_eq!(load_show(&store), Some(sample()));
        let off = Show {
            on: false,
            ..sample()
        };
        save_show(&mut store, &off).unwrap();
        assert_eq!(load_show(&store), Some(off));
    }

    #[test]
    fn a_missing_or_damaged_show_gives_none() {
        assert_eq!(load_show(&FakeStore::default()), None);
        let mut store = FakeStore::default();
        save_show(&mut store, &sample()).unwrap();
        store.entries.get_mut(SHOW_KEY).unwrap()[4] ^= 0x01;
        assert_eq!(load_show(&store), None);
        store.entries.insert(SHOW_KEY.into(), std::vec![1, 2, 3]);
        assert_eq!(load_show(&store), None);
    }

    #[test]
    fn a_show_with_a_wrong_value_gives_none() {
        for (at, value) in [(2, 0u8), (2, 17), (19, 101), (20, 101), (21, 4)] {
            let mut buf = [0u8; SHOW_LEN];
            encode_show(&sample(), &mut buf).unwrap();
            buf[at] = value;
            let crc = crate::storage::crc32(&buf[..SHOW_LEN - 4]).to_le_bytes();
            buf[SHOW_LEN - 4..].copy_from_slice(&crc);
            assert!(decode_show(&buf).is_err(), "{at}");
        }
        assert!(encode_show(&sample(), &mut [0u8; 3]).is_err());
    }

    #[test]
    fn the_boot_count_increases_and_a_damaged_count_starts_again() {
        let mut store = FakeStore::default();
        assert_eq!(count_boot(&mut store), 1);
        assert_eq!(count_boot(&mut store), 2);
        store.entries.get_mut(BOOT_KEY).unwrap()[3] ^= 0xFF;
        assert_eq!(count_boot(&mut store), 1);
        assert!(encode_boots(7, &mut [0u8; 2]).is_err());
    }

    #[test]
    fn the_effect_name_round_trips_for_each_effect() {
        for effect in EFFECTS.iter() {
            let (bytes, len) = effect_name(effect.name);
            let show = Show {
                effect: bytes,
                effect_len: len,
                ..sample()
            };
            assert_eq!(show.effect_name(), effect.name);
        }
        let broken = Show {
            effect_len: 200,
            ..sample()
        };
        assert_eq!(broken.effect_name(), "");
    }

    #[test]
    fn the_saver_waits_for_a_quiet_show_and_skips_an_unchanged_show() {
        let start = Show {
            effect: effect_name("solid").0,
            effect_len: effect_name("solid").1,
            ..sample()
        };
        let mut saver = ShowSaver::new(start);
        assert_eq!(saver.poll(start, 0), None);
        assert_eq!(saver.poll(sample(), 1_000), None);
        assert_eq!(saver.poll(sample(), 5_999), None);
        assert_eq!(saver.poll(sample(), 6_000), Some(sample()));
        saver.mark_saved(sample());
        assert_eq!(saver.poll(sample(), 60_000), None);
        // A change that goes back to the saved show writes nothing.
        assert_eq!(saver.poll(start, 61_000), None);
        assert_eq!(saver.poll(sample(), 62_000), None);
        assert_eq!(saver.poll(sample(), 90_000), None);
    }

    #[test]
    fn a_change_during_the_wait_starts_the_wait_again_but_not_past_the_limit() {
        let start = Show {
            effect: effect_name("solid").0,
            effect_len: effect_name("solid").1,
            ..sample()
        };
        let mut saver = ShowSaver::new(start);
        let mut now = 0;
        let mut saved = None;
        while now < 40_000 {
            let current = Show {
                effect: effect_name(EFFECTS[((now / 2_000) % 20) as usize + 1].name).0,
                ..sample()
            };
            if let Some(show) = saver.poll(current, now) {
                saved = Some((now, show));
                break;
            }
            now += 500;
        }
        let (at, _) = saved.expect("the limit saves the show");
        assert!(at <= SAVE_LATEST_MS + 500, "{at}");
    }
}
