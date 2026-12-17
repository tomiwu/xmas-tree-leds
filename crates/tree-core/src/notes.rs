//! The `note` command: short fading bands of colour at a height of the tree.
//!
//! A piano game sends one `note` for each key. The notes live in RAM only.
//! They are drawn over the current effect and write nothing to the flash.

use crate::color::Rgb;
use crate::effect::blend;
use crate::frame::{Frame, PixelPos};

/// The number of notes that can fade at the same time.
pub const MAX_NOTES: usize = 8;

/// The fade time in milliseconds when the command gives none.
pub const DEFAULT_MS: u16 = 600;

/// The shortest fade time in milliseconds.
pub const MIN_MS: u16 = 50;

/// The longest fade time in milliseconds.
pub const MAX_MS: u16 = 10_000;

/// The band is fully bright up to this distance from its centre, as a part of the tree height.
const BAND_CORE: f32 = 0.035;

/// The band fades to nothing at this distance from its centre, as a part of the tree height.
const BAND_EDGE: f32 = 0.09;

/// A dark colour gets at least this value (the largest channel, 0 to 255). The hue stays.
const MIN_VALUE: u8 = 150;

/// One note from the `note` command. The numbers are checked by the parser.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Note {
    /// The height, 0.0 (bottom of the tree) to 1.0 (top).
    pub height: f32,
    /// The colour as the game sends it. The lift of a dark colour happens when the note starts.
    pub color: Rgb,
    /// The fade time in milliseconds.
    pub ms: u16,
    /// The strength, 0.0 to 1.0.
    pub strength: f32,
}

impl Default for Note {
    fn default() -> Self {
        Self {
            height: 0.5,
            color: Rgb::WHITE,
            ms: DEFAULT_MS,
            strength: 1.0,
        }
    }
}

/// One note that fades now.
#[derive(Clone, Copy, Debug)]
struct Active {
    height: f32,
    color: Rgb,
    start_ms: u64,
    ms: u16,
    strength: f32,
}

impl Active {
    /// Return the level of the note, from the strength at the start to 0 at the end.
    fn level(&self, now_ms: u64) -> f32 {
        let age = now_ms.saturating_sub(self.start_ms);
        let left = 1.0 - age as f32 / f32::from(self.ms);
        self.strength * left.max(0.0)
    }

    fn is_done(&self, now_ms: u64) -> bool {
        now_ms.saturating_sub(self.start_ms) >= u64::from(self.ms)
    }
}

/// The notes that fade now.
#[derive(Clone, Debug, Default)]
pub struct Notes {
    slots: [Option<Active>; MAX_NOTES],
}

/// Return the colour with a lifted value when it is dark. The hue and the saturation stay.
/// A black colour becomes grey.
pub fn lift(color: Rgb) -> Rgb {
    let top = color.r.max(color.g).max(color.b);
    if top == 0 {
        return Rgb::new(MIN_VALUE, MIN_VALUE, MIN_VALUE);
    }
    if top >= MIN_VALUE {
        return color;
    }
    let scale = f32::from(MIN_VALUE) / f32::from(top);
    let up = |c: u8| (f32::from(c) * scale + 0.5) as u8;
    Rgb::new(up(color.r), up(color.g), up(color.b))
}

/// Return the lowest and the highest `z` of the positions. No position gives (0, 0).
fn z_range(positions: &[PixelPos]) -> (f32, f32) {
    let mut low = f32::MAX;
    let mut high = f32::MIN;
    for pos in positions {
        low = low.min(f32::from(pos.z));
        high = high.max(f32::from(pos.z));
    }
    (low, high)
}

/// Return the weight of a band at the distance `d` (a part of the tree height) from its centre.
fn band_weight(d: f32) -> f32 {
    let t = ((BAND_EDGE - d) / (BAND_EDGE - BAND_CORE)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Notes {
    /// Start a note at the time `now_ms`. A full list replaces the note that started first.
    pub fn add(&mut self, note: Note, now_ms: u64) {
        let active = Active {
            height: note.height.clamp(0.0, 1.0),
            color: lift(note.color),
            start_ms: now_ms,
            ms: note.ms.clamp(MIN_MS, MAX_MS),
            strength: note.strength.clamp(0.0, 1.0),
        };
        let slot = self.free_slot(now_ms).unwrap_or_else(|| self.oldest());
        self.slots[slot] = Some(active);
    }

    /// Return the index of a free slot. A note that ended is free.
    fn free_slot(&self, now_ms: u64) -> Option<usize> {
        self.slots
            .iter()
            .position(|slot| slot.is_none_or(|note| note.is_done(now_ms)))
    }

    /// Return the index of the note that started first.
    fn oldest(&self) -> usize {
        let mut best = 0;
        for (index, slot) in self.slots.iter().enumerate() {
            if slot.map(|n| n.start_ms) < self.slots[best].map(|n| n.start_ms) {
                best = index;
            }
        }
        best
    }

    /// Return `true` when no note fades at `now_ms`.
    pub fn is_idle(&self, now_ms: u64) -> bool {
        self.slots
            .iter()
            .all(|slot| slot.is_none_or(|note| note.is_done(now_ms)))
    }

    /// Draw the notes over the frame. The height of a pixel is its part of the tree height.
    pub fn draw(&self, frame: &mut Frame, positions: &[PixelPos], now_ms: u64) {
        if self.is_idle(now_ms) {
            return;
        }
        let (low, high) = z_range(positions);
        let span = (high - low).max(1.0);
        for (pixel, pos) in frame.pixels_mut().iter_mut().zip(positions) {
            let h = (f32::from(pos.z) - low) / span;
            *pixel = self.paint(*pixel, h, now_ms);
        }
    }

    /// Return the colour of one pixel after all notes.
    fn paint(&self, base: Rgb, h: f32, now_ms: u64) -> Rgb {
        let mut color = base;
        for note in self.slots.iter().flatten() {
            let k = band_weight((h - note.height).abs()) * note.level(now_ms);
            color = blend(color, note.color, k);
        }
        color
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(height: f32) -> Note {
        Note {
            height,
            color: Rgb::new(255, 0, 0),
            ..Note::default()
        }
    }

    fn count(notes: &Notes, now_ms: u64) -> usize {
        notes
            .slots
            .iter()
            .flatten()
            .filter(|n| !n.is_done(now_ms))
            .count()
    }

    #[test]
    fn a_note_fades_from_its_strength_to_zero() {
        let mut notes = Notes::default();
        notes.add(note(0.5), 1000);
        let active = notes.slots[0].unwrap();
        assert_eq!(active.level(1000), 1.0);
        assert!((active.level(1300) - 0.5).abs() < 0.01);
        assert_eq!(active.level(1600), 0.0);
        assert!(notes.is_idle(1600));
        assert!(!notes.is_idle(1599));
    }

    #[test]
    fn the_strength_scales_the_level() {
        let mut notes = Notes::default();
        notes.add(
            Note {
                strength: 0.4,
                ..note(0.5)
            },
            0,
        );
        assert!((notes.slots[0].unwrap().level(0) - 0.4).abs() < 0.001);
    }

    #[test]
    fn eight_notes_fit_and_the_ninth_replaces_the_oldest() {
        let mut notes = Notes::default();
        for i in 0..MAX_NOTES {
            notes.add(note(i as f32 / 10.0), 100 + i as u64);
        }
        assert_eq!(count(&notes, 200), MAX_NOTES);
        notes.add(note(0.95), 200);
        assert_eq!(count(&notes, 200), MAX_NOTES);
        assert!(notes.slots.iter().flatten().any(|n| n.height == 0.95));
        assert!(!notes.slots.iter().flatten().any(|n| n.height == 0.0));
    }

    #[test]
    fn a_note_that_ended_frees_its_slot_before_the_oldest_goes() {
        let mut notes = Notes::default();
        for i in 0..MAX_NOTES {
            // Fade time 1000 ms. The notes start at 0, 100, ... 700.
            notes.add(
                Note {
                    ms: 1000,
                    ..note(i as f32 / 10.0)
                },
                i as u64 * 100,
            );
        }
        // At 1050 the first note (start 0) ended, and the second (start 100) fades.
        notes.add(note(0.95), 1050);
        assert!(notes.slots.iter().flatten().any(|n| n.height == 0.1));
        assert!(!notes.slots.iter().flatten().any(|n| n.height == 0.0));
        assert_eq!(count(&notes, 1050), MAX_NOTES);
    }

    #[test]
    fn a_dark_colour_is_lifted_and_keeps_its_hue() {
        // Black key colour #37474F.
        let lifted = lift(Rgb::new(0x37, 0x47, 0x4f));
        assert_eq!(lifted.b, MIN_VALUE);
        assert!(lifted.r < lifted.g && lifted.g < lifted.b);
        let ratio = |c: Rgb| f32::from(c.r) / f32::from(c.b);
        assert!((ratio(lifted) - ratio(Rgb::new(0x37, 0x47, 0x4f))).abs() < 0.02);
    }

    #[test]
    fn a_bright_colour_does_not_change_and_black_becomes_grey() {
        assert_eq!(lift(Rgb::new(255, 0, 0)), Rgb::new(255, 0, 0));
        assert_eq!(lift(Rgb::new(150, 10, 10)), Rgb::new(150, 10, 10));
        assert_eq!(lift(Rgb::BLACK), Rgb::new(MIN_VALUE, MIN_VALUE, MIN_VALUE));
    }

    #[test]
    fn the_band_is_full_at_its_centre_and_zero_far_away() {
        assert_eq!(band_weight(0.0), 1.0);
        assert_eq!(band_weight(BAND_CORE), 1.0);
        assert_eq!(band_weight(BAND_EDGE), 0.0);
        assert_eq!(band_weight(0.5), 0.0);
        let middle = band_weight((BAND_CORE + BAND_EDGE) / 2.0);
        assert!((middle - 0.5).abs() < 0.01);
    }

    fn positions() -> [PixelPos; 5] {
        [
            PixelPos::new(0, 0, 0),
            PixelPos::new(0, 0, 750),
            PixelPos::new(0, 0, 1500),
            PixelPos::new(0, 0, 2250),
            PixelPos::new(0, 0, 3000),
        ]
    }

    #[test]
    fn a_note_lights_the_band_at_its_height_only() {
        let pos = positions();
        let mut frame = Frame::new(5).unwrap();
        let mut notes = Notes::default();
        notes.add(
            Note {
                color: Rgb::new(0, 0, 255),
                ..note(0.5)
            },
            0,
        );
        notes.draw(&mut frame, &pos, 0);
        let pixels = frame.pixels();
        assert_eq!(pixels[2], Rgb::new(0, 0, 255));
        assert_eq!(pixels[0], Rgb::BLACK);
        assert_eq!(pixels[4], Rgb::BLACK);
        assert_eq!(pixels[1], Rgb::BLACK);
    }

    #[test]
    fn height_zero_is_the_bottom_and_one_is_the_top() {
        let pos = positions();
        for (height, index) in [(0.0, 0), (1.0, 4)] {
            let mut frame = Frame::new(5).unwrap();
            let mut notes = Notes::default();
            notes.add(note(height), 0);
            notes.draw(&mut frame, &pos, 0);
            assert_eq!(frame.pixels()[index], Rgb::new(255, 0, 0));
        }
    }

    #[test]
    fn a_faded_note_draws_nothing() {
        let pos = positions();
        let mut frame = Frame::new(5).unwrap();
        let mut notes = Notes::default();
        notes.add(note(0.5), 0);
        notes.draw(&mut frame, &pos, 600);
        assert!(frame.pixels().iter().all(|p| *p == Rgb::BLACK));
    }

    #[test]
    fn the_range_of_no_position_is_zero() {
        assert_eq!(z_range(&[]), (f32::MAX, f32::MIN));
    }
}
