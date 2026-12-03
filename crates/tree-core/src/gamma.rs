//! Gamma correction table.

use crate::color::Rgb;

/// The gamma exponent of the table.
pub const GAMMA: f32 = 2.2;

/// A table that maps a linear 8-bit value to a gamma-corrected 8-bit value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GammaTable {
    table: [u8; 256],
}

/// Return the gamma-corrected value for one input value.
fn gamma_entry(input: usize) -> u8 {
    let unit = input as f32 / 255.0;
    (libm::powf(unit, GAMMA) * 255.0 + 0.5) as u8
}

impl GammaTable {
    /// Compute the table for gamma 2.2.
    pub fn new() -> Self {
        let mut table = [0u8; 256];
        for (input, out) in table.iter_mut().enumerate() {
            *out = gamma_entry(input);
        }
        Self { table }
    }

    /// Correct one channel value.
    pub fn map(&self, value: u8) -> u8 {
        self.table[value as usize]
    }

    /// Correct all channels of a colour.
    pub fn apply(&self, c: Rgb) -> Rgb {
        Rgb::new(self.map(c.r), self.map(c.g), self.map(c.b))
    }
}

impl Default for GammaTable {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn end_points_are_fixed() {
        let t = GammaTable::new();
        assert_eq!(t.map(0), 0);
        assert_eq!(t.map(255), 255);
    }

    #[test]
    fn known_middle_values() {
        let t = GammaTable::new();
        assert_eq!(t.map(128), 56);
        assert_eq!(t.map(64), 12);
        assert_eq!(t.map(1), 0);
    }

    #[test]
    fn table_never_decreases() {
        let t = GammaTable::default();
        assert!((1..=255u8).all(|i| t.map(i) >= t.map(i - 1)));
    }

    #[test]
    fn apply_maps_each_channel() {
        let t = GammaTable::new();
        assert_eq!(t.apply(Rgb::new(255, 128, 0)), Rgb::new(255, 56, 0));
    }
}
