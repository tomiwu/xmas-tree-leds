//! Where and how the text effects show the text: the mode, the place, the
//! travel direction, the front angle and the surface.
//!
//! The layout is a small `Copy` value. The tree saves it in flash as one record.

use crate::ports::{KvStore, StoreError};
use crate::storage::{LAYOUT_LEN, decode_layout, encode_layout};

/// The key of the saved layout in the store.
pub const LAYOUT_KEY: &str = "layout";

/// The smallest and the largest sideways offset of the text, in millimetres.
pub const X_MIN_MM: i16 = -1000;
pub const X_MAX_MM: i16 = 1000;

/// The smallest and the largest vertical offset of the text, in millimetres.
pub const Z_MIN_MM: i16 = -600;
pub const Z_MAX_MM: i16 = 2400;

/// An angle in whole degrees is kept below this value.
pub const TURN_DEG: u16 = 360;

/// How the text effects show the text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextMode {
    /// One letter at a time, written like with a pen.
    Letters,
    /// The whole text travels across the tree.
    Scroll,
}

impl TextMode {
    pub const ALL: [(&str, Self); 2] = [("letters", Self::Letters), ("scroll", Self::Scroll)];
}

/// The surface that carries the text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface {
    /// The text is on the front of the tree. The back is dark.
    Front,
    /// The text goes around the tree. No side is dark.
    Around,
}

impl Surface {
    pub const ALL: [(&str, Self); 2] = [("front", Self::Front), ("around", Self::Around)];
}

/// Return the value of the name in a table of names, or `None`.
pub fn by_name<T: Copy>(table: &[(&str, T)], name: &str) -> Option<T> {
    table
        .iter()
        .find(|entry| entry.0 == name)
        .map(|entry| entry.1)
}

/// Return the name of the value in a table of names.
pub fn name_of<T: Copy + PartialEq>(table: &[(&'static str, T)], value: T) -> &'static str {
    table
        .iter()
        .find(|entry| entry.1 == value)
        .map_or("", |entry| entry.0)
}

/// One change of the layout, as a command gives it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutChange {
    Mode(TextMode),
    Surface(Surface),
    /// Turn the letters with the travel direction.
    Spin(bool),
    /// The offset from the default place: sideways and up, in millimetres.
    Pos(i16, i16),
    /// The travel direction in degrees. See `docs/text.md`.
    Dir(u16),
    /// The angle of the front side in degrees.
    Front(u16),
}

/// The settings of the place and the motion of the text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    pub mode: TextMode,
    pub surface: Surface,
    pub spin: bool,
    pub x_mm: i16,
    pub z_mm: i16,
    pub dir_deg: u16,
    pub front_deg: u16,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            mode: TextMode::Letters,
            surface: Surface::Front,
            spin: false,
            x_mm: 0,
            z_mm: 0,
            dir_deg: 0,
            front_deg: 0,
        }
    }
}

impl Layout {
    /// Return the layout with one change.
    pub fn with(self, change: LayoutChange) -> Self {
        match change {
            LayoutChange::Mode(mode) => Self { mode, ..self },
            LayoutChange::Surface(surface) => Self { surface, ..self },
            LayoutChange::Spin(spin) => Self { spin, ..self },
            other => self.placed(other),
        }
    }

    /// Return the layout with a change of the place or of the angles. Another change gives the same layout.
    fn placed(self, change: LayoutChange) -> Self {
        match change {
            LayoutChange::Pos(x_mm, z_mm) => Self { x_mm, z_mm, ..self },
            LayoutChange::Dir(dir_deg) => Self { dir_deg, ..self },
            LayoutChange::Front(front_deg) => Self { front_deg, ..self },
            _ => self,
        }
    }

    /// Return `true` when every field is in its range.
    pub fn is_valid(&self) -> bool {
        (X_MIN_MM..=X_MAX_MM).contains(&self.x_mm)
            && (Z_MIN_MM..=Z_MAX_MM).contains(&self.z_mm)
            && self.dir_deg < TURN_DEG
            && self.front_deg < TURN_DEG
    }
}

/// Read the saved layout. A missing or damaged record gives the default layout.
pub fn load_layout<K: KvStore>(store: &K) -> Layout {
    let mut buf = [0u8; LAYOUT_LEN];
    store
        .get(LAYOUT_KEY, &mut buf)
        .and_then(|len| buf.get(..len))
        .and_then(|bytes| decode_layout(bytes).ok())
        .unwrap_or_default()
}

/// Save the layout.
pub fn save_layout<K: KvStore>(store: &mut K, layout: &Layout) -> Result<(), StoreError> {
    let mut buf = [0u8; LAYOUT_LEN];
    let len = encode_layout(layout, &mut buf).map_err(|_| StoreError::Io)?;
    store.set(LAYOUT_KEY, &buf[..len])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_layout_is_the_letters_on_the_front() {
        let layout = Layout::default();
        assert_eq!(layout.mode, TextMode::Letters);
        assert_eq!(layout.surface, Surface::Front);
        assert!(!layout.spin);
        assert_eq!((layout.x_mm, layout.z_mm), (0, 0));
        assert_eq!((layout.dir_deg, layout.front_deg), (0, 0));
        assert!(layout.is_valid());
    }

    #[test]
    fn each_change_sets_only_its_fields() {
        let base = Layout::default();
        let changed = [
            (
                LayoutChange::Mode(TextMode::Scroll),
                Layout {
                    mode: TextMode::Scroll,
                    ..base
                },
            ),
            (
                LayoutChange::Surface(Surface::Around),
                Layout {
                    surface: Surface::Around,
                    ..base
                },
            ),
            (LayoutChange::Spin(true), Layout { spin: true, ..base }),
            (
                LayoutChange::Pos(5, -6),
                Layout {
                    x_mm: 5,
                    z_mm: -6,
                    ..base
                },
            ),
            (
                LayoutChange::Dir(90),
                Layout {
                    dir_deg: 90,
                    ..base
                },
            ),
            (
                LayoutChange::Front(180),
                Layout {
                    front_deg: 180,
                    ..base
                },
            ),
        ];
        for (change, expected) in changed {
            assert_eq!(base.with(change), expected, "{change:?}");
        }
    }

    #[test]
    fn a_change_of_the_mode_does_not_move_the_text() {
        let layout = Layout::default();
        assert_eq!(layout.placed(LayoutChange::Spin(true)), layout);
    }

    #[test]
    fn the_range_check_covers_every_limit() {
        let ok = Layout::default();
        assert!(
            Layout {
                x_mm: X_MAX_MM,
                z_mm: Z_MIN_MM,
                ..ok
            }
            .is_valid()
        );
        assert!(
            Layout {
                x_mm: X_MIN_MM,
                z_mm: Z_MAX_MM,
                ..ok
            }
            .is_valid()
        );
        assert!(
            !Layout {
                x_mm: X_MAX_MM + 1,
                ..ok
            }
            .is_valid()
        );
        assert!(
            !Layout {
                x_mm: X_MIN_MM - 1,
                ..ok
            }
            .is_valid()
        );
        assert!(
            !Layout {
                z_mm: Z_MAX_MM + 1,
                ..ok
            }
            .is_valid()
        );
        assert!(
            !Layout {
                z_mm: Z_MIN_MM - 1,
                ..ok
            }
            .is_valid()
        );
        assert!(
            !Layout {
                dir_deg: TURN_DEG,
                ..ok
            }
            .is_valid()
        );
        assert!(
            !Layout {
                front_deg: TURN_DEG,
                ..ok
            }
            .is_valid()
        );
    }

    #[test]
    fn the_name_tables_work_both_ways() {
        for (name, mode) in TextMode::ALL {
            assert_eq!(by_name(&TextMode::ALL, name), Some(mode));
            assert_eq!(name_of(&TextMode::ALL, mode), name);
        }
        for (name, surface) in Surface::ALL {
            assert_eq!(by_name(&Surface::ALL, name), Some(surface));
            assert_eq!(name_of(&Surface::ALL, surface), name);
        }
        assert_eq!(by_name(&Surface::ALL, "side"), None);
    }
}
