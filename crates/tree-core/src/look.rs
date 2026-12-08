//! The look of the built-in effects: the pattern scale, the seed and the palette.
//! The tree saves the look in its own record, so a new layout cannot break the `Config`.

use crate::color::Rgb;
use crate::ports::{KvStore, StoreError};
use crate::storage::{LOOK_LEN, decode_look, encode_look};

/// The key of the saved `Look` in the `KvStore`.
pub const LOOK_KEY: &str = "look";

/// The smallest pattern scale in millimetres.
pub const SCALE_MIN_MM: u16 = 50;

/// The largest pattern scale in millimetres.
pub const SCALE_MAX_MM: u16 = 10_000;

/// The default pattern scale in millimetres. It is the scale of `Params::default()`.
pub const SCALE_DEFAULT_MM: u16 = 1000;

/// The name of the state in which `color a` and `color b` set the colours.
pub const CUSTOM: &str = "custom";

/// A named pair of colours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    /// The name that the command language uses.
    pub name: &'static str,
    pub color_a: Rgb,
    pub color_b: Rgb,
}

/// All built-in palettes. The command `palette <name>` uses the names.
pub static PALETTES: [Palette; 5] = [
    Palette {
        name: "classic",
        color_a: Rgb::new(0xff, 0x00, 0x00),
        color_b: Rgb::new(0x00, 0xff, 0x00),
    },
    Palette {
        name: "warm",
        color_a: Rgb::new(0xff, 0xb0, 0x40),
        color_b: Rgb::new(0xff, 0x30, 0x00),
    },
    Palette {
        name: "ice",
        color_a: Rgb::new(0xa0, 0xd0, 0xff),
        color_b: Rgb::new(0xff, 0xff, 0xff),
    },
    Palette {
        name: "gold",
        color_a: Rgb::new(0xff, 0xd0, 0x00),
        color_b: Rgb::new(0xff, 0x40, 0x00),
    },
    Palette {
        name: "candy",
        color_a: Rgb::new(0xff, 0x00, 0x40),
        color_b: Rgb::new(0xff, 0xff, 0xff),
    },
];

/// Return the palette with this name, if it exists. `custom` is not a palette.
pub fn find_palette(name: &str) -> Option<&'static Palette> {
    PALETTES.iter().find(|palette| palette.name == name)
}

/// The look of the effects. The tree saves it in flash.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    /// The length of the spatial pattern in millimetres.
    pub scale_mm: u16,
    /// The seed of the random effects.
    pub seed: u32,
    /// The palette. `None` means `custom`.
    pub palette: Option<&'static Palette>,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            scale_mm: SCALE_DEFAULT_MM,
            seed: 0,
            palette: None,
        }
    }
}

impl Look {
    /// Return the name of the palette, or `custom`.
    pub fn palette_name(&self) -> &'static str {
        self.palette.map_or(CUSTOM, |palette| palette.name)
    }
}

/// Read the saved `Look`. A missing or damaged record gives the default.
pub fn load_look<K: KvStore>(store: &K) -> Look {
    let mut buf = [0u8; LOOK_LEN];
    store
        .get(LOOK_KEY, &mut buf)
        .and_then(|len| buf.get(..len))
        .and_then(|bytes| decode_look(bytes).ok())
        .unwrap_or_default()
}

/// Save the `Look`.
pub fn save_look<K: KvStore>(store: &mut K, look: &Look) -> Result<(), StoreError> {
    let mut buf = [0u8; LOOK_LEN];
    let len = encode_look(look, &mut buf).map_err(|_| StoreError::Io)?;
    store.set(LOOK_KEY, &buf[..len])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeStore;

    fn sample() -> Look {
        Look {
            scale_mm: 500,
            seed: 4_294_967_295,
            palette: find_palette("gold"),
        }
    }

    #[test]
    fn the_palette_table_has_the_colours_of_the_issue() {
        let ice = find_palette("ice").unwrap();
        assert_eq!(ice.color_a, Rgb::new(0xa0, 0xd0, 0xff));
        assert_eq!(ice.color_b, Rgb::WHITE);
        assert_eq!(PALETTES.len(), 5);
        assert!(find_palette(CUSTOM).is_none());
        assert!(find_palette("nope").is_none());
    }

    #[test]
    fn the_default_look_matches_the_default_params() {
        let look = Look::default();
        assert_eq!(f32::from(look.scale_mm), crate::Params::default().scale);
        assert_eq!(look.seed, crate::Params::default().seed);
        assert_eq!(look.palette_name(), CUSTOM);
    }

    #[test]
    fn the_look_round_trips_through_the_store() {
        let mut store = FakeStore::default();
        save_look(&mut store, &sample()).unwrap();
        assert_eq!(load_look(&store), sample());
    }

    #[test]
    fn a_missing_record_gives_the_default() {
        assert_eq!(load_look(&FakeStore::default()), Look::default());
    }

    #[test]
    fn a_damaged_record_gives_the_default() {
        let mut store = FakeStore::default();
        save_look(&mut store, &sample()).unwrap();
        store.entries.get_mut(LOOK_KEY).unwrap()[3] ^= 0x01;
        assert_eq!(load_look(&store), Look::default());
    }

    #[test]
    fn a_record_with_a_wrong_length_gives_the_default() {
        let mut store = FakeStore::default();
        store.set(LOOK_KEY, &[1, 2, 3]).unwrap();
        assert_eq!(load_look(&store), Look::default());
    }
}
