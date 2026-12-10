//! The `text` and `text_rainbow` effects: a text that scrolls across the front
//! of the tree.
//!
//! The effect is a pure function of the position, the time and the parameters.
//! The front plane is the plane of a viewer who stands on the -Y side and looks
//! towards +Y (like the camera of the 3D preview): X goes to the right and Z
//! goes up. A pixel reads the bitmap of the text at its X and Z. The text moves
//! from the right to the left, thus it is read from the left to the right.
//! A pixel on the back side stays dark, and a pixel at the side edge fades.
//!
//! Size: one cell of the bitmap is `scale / 7` millimetres. The default scale
//! of 1000 gives a cell of 143 mm. This is about twice the distance of two pixels
//! on the real tree, and a capital letter is 1000 mm high.
//!
//! Speed: the text moves `speed * 20` columns each second at most. The number of
//! passes in the 100 s time wrap is a whole number, thus the text does not jump
//! when the time wraps. Speed 0 holds the start of the text at the left edge.

use crate::color::{Hsv, Rgb, hsv_to_rgb};
use crate::effect::{Params, blend, fract};
use crate::font::{ADVANCE, GLYPH_H, glyph, is_lit};
use crate::speed::WRAP_SECONDS;
use crate::vec3::Vec3;

/// A cell of the bitmap is the `scale` divided by this number.
const CELLS_PER_SCALE: f32 = 7.0;

/// The smallest cell in millimetres.
const MIN_CELL_MM: f32 = 10.0;

/// The bottom of the glyph box, in millimetres above the base.
const BOTTOM_MM: f32 = 100.0;

/// The half width of the tree at the base, in millimetres. The text starts
/// and ends outside of this width.
const HALF_WIDTH_MM: f32 = 700.0;

/// The columns each second at speed 1.
const COLUMNS_PER_SPEED: f32 = 20.0;

/// A pixel with a Y value below minus this is fully in front. A pixel above
/// plus this is on the back side. The values between fade.
const FADE_MM: f32 = 75.0;

/// The largest distance from the origin, in cells, that `coverage` reads.
const LIMIT: f32 = 1.0e6;

/// The ink is stronger by this factor, so a thin stroke does not vanish between
/// two pixels.
const BOLD: f32 = 1.6;

/// The hue step from one letter to the next letter, in turns.
const RAINBOW_STEP: f32 = 0.11;

/// Return the part of the glyph box, 0 or 1, for one cell of the text.
fn cell(text: &str, col: i32, row: i32) -> f32 {
    let (Ok(col), Ok(row)) = (usize::try_from(col), usize::try_from(row)) else {
        return 0.0;
    };
    let lit = text
        .chars()
        .nth(col / ADVANCE)
        .is_some_and(|c| is_lit(glyph(c), col % ADVANCE, row));
    f32::from(u8::from(lit))
}

/// Return the ink at the place `u`, `v` (in cells) by a bilinear mix of the 4
/// cells around it. A cell has its centre at its middle.
fn coverage(text: &str, u: f32, v: f32) -> f32 {
    // A place far outside of the text has no ink. The limit keeps the cell
    // numbers away from the end of the integer range.
    let (u, v) = (u.clamp(-LIMIT, LIMIT) - 0.5, v.clamp(-LIMIT, LIMIT) - 0.5);
    let (col, row) = (libm::floorf(u), libm::floorf(v));
    let (fu, fv) = (u - col, v - row);
    let (col, row) = (col as i32, row as i32);
    let line = |row: i32| cell(text, col, row) * (1.0 - fu) + cell(text, col + 1, row) * fu;
    line(row) * (1.0 - fv) + line(row + 1) * fv
}

/// Make the edge of the ink sharper. The input and the output are 0 to 1.
fn smooth(k: f32) -> f32 {
    let k = k.clamp(0.0, 1.0);
    k * k * (3.0 - 2.0 * k)
}

/// Return 1 for a pixel on the front, 0 for a pixel on the back and a value
/// between for a pixel at the side edge.
fn facing(y: f32) -> f32 {
    (0.5 - y / (2.0 * FADE_MM)).clamp(0.0, 1.0)
}

/// Return how far the text moved, in columns, at the time `t`. `period` is the
/// columns of one pass. `rest` is the shift for speed 0.
fn scroll(t: f32, speed: f32, period: f32, rest: f32) -> f32 {
    if speed <= 0.0 {
        return rest;
    }
    let passes = libm::roundf(speed * WRAP_SECONDS * COLUMNS_PER_SPEED / period).max(1.0);
    fract(t * passes / WRAP_SECONDS) * period
}

/// Return the colour of the ink at the text column `u`.
fn ink(params: &Params, rainbow: bool, u: f32) -> Rgb {
    if !rainbow {
        return params.color_a;
    }
    let letter = libm::floorf(u.max(0.0) / ADVANCE as f32);
    hsv_to_rgb(Hsv::new(fract(letter * RAINBOW_STEP), 1.0, 1.0))
}

/// Return the light of one pixel.
fn text_light(pos: Vec3, t: f32, params: &Params, rainbow: bool) -> Rgb {
    let cell_mm = (params.scale / CELLS_PER_SCALE).max(MIN_CELL_MM);
    let line = params.text.as_str();
    let half = HALF_WIDTH_MM / cell_mm;
    let period = (line.chars().count() * ADVANCE) as f32 + 2.0 * half;
    let u = pos.x / cell_mm - half + scroll(t, params.speed, period, 2.0 * half);
    let v = (BOTTOM_MM + GLYPH_H as f32 * cell_mm - pos.z) / cell_mm;
    let k = smooth(coverage(line, u, v) * BOLD) * facing(pos.y);
    blend(params.color_b, ink(params, rainbow, u), k)
}

/// Scroll the text of `params.text` across the front of the tree. The text has
/// colour A. The background has colour B. The `scale` sets the size and the
/// speed sets the pace. The seed is not used.
pub fn text(pos: Vec3, t: f32, params: &Params) -> Rgb {
    text_light(pos, t, params, false)
}

/// Like `text`, but each letter has its own hue. Colour A is not used.
pub fn text_rainbow(pos: Vec3, t: f32, params: &Params) -> Rgb {
    text_light(pos, t, params, true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::Text;
    use std::vec::Vec;

    const WHITE: Rgb = Rgb::new(255, 255, 255);
    const BLUE: Rgb = Rgb::new(0, 0, 90);

    fn params(text: &str, speed: f32) -> Params {
        Params {
            speed,
            color_a: WHITE,
            color_b: BLUE,
            scale: 1000.0,
            seed: 0,
            text: Text::new(text).expect("test text is valid"),
        }
    }

    /// A step of 25 mm is finer than the distance of the pixels on the tree.
    fn grid() -> impl Iterator<Item = (f32, f32)> {
        (-28..=28).flat_map(|i| (0..=70).map(move |j| (i as f32 * 25.0, j as f32 * 25.0)))
    }

    /// The (x, z) places of the front plane that show ink, and the sum of x.
    fn lit(params: &Params, t: f32) -> Vec<(f32, f32)> {
        grid()
            .filter(|&(x, z)| text(Vec3::new(x, -100.0, z), t, params) == WHITE)
            .collect()
    }

    fn mean_x(places: &[(f32, f32)]) -> f32 {
        places.iter().map(|p| p.0).sum::<f32>() / places.len() as f32
    }

    #[test]
    fn the_background_has_colour_b_and_the_ink_has_colour_a() {
        let p = params("I", 0.25);
        let lit = lit(&p, 4.0);
        assert!(!lit.is_empty());
        assert_eq!(text(Vec3::new(0.0, -100.0, 3000.0), 4.0, &p), BLUE);
    }

    #[test]
    fn the_back_side_is_dark() {
        let p = params("Wesołych Świąt", 0.25);
        for t in [0.0, 3.0, 9.5, 50.0] {
            for (x, z) in grid() {
                assert_eq!(text(Vec3::new(x, 100.0, z), t, &p), BLUE);
            }
        }
    }

    #[test]
    fn the_side_edge_is_dimmer_than_the_front() {
        let p = params("W", 0.0);
        let (x, z) = lit(&p, 0.0)[0];
        let front = text(Vec3::new(x, -200.0, z), 0.0, &p);
        let side = text(Vec3::new(x, -20.0, z), 0.0, &p);
        assert_eq!(front, WHITE);
        assert!(side.r < front.r && side.r > BLUE.r);
    }

    #[test]
    fn the_text_moves_to_the_left() {
        let p = params("Wesołych Świąt", 0.25);
        let before = lit(&p, 5.0);
        let after = lit(&p, 6.0);
        assert!(!before.is_empty() && !after.is_empty());
        assert_ne!(before, after);
        // The pace is 5 columns each second. The light moves the other letters
        // in, thus compare one stroke: the lowest lit place in each frame.
        let shift = |places: &[(f32, f32)]| places.iter().map(|p| p.0).fold(f32::MAX, f32::min);
        assert!(shift(&after) <= shift(&before) + 25.0);
    }

    #[test]
    fn one_letter_crosses_the_tree_from_right_to_left() {
        let p = params("I", 0.25);
        // One pass takes about 3 s: 100 s divided by the 32 passes.
        let mut last = f32::MAX;
        for step in 1..14 {
            let places = lit(&p, step as f32 * 0.2);
            if places.is_empty() {
                continue;
            }
            let x = mean_x(&places);
            assert!(x < last, "step {step}: {x} is not left of {last}");
            last = x;
        }
        assert!(last < f32::MAX);
    }

    #[test]
    fn speed_zero_holds_the_start_of_the_text_at_the_left_edge() {
        let p = params("Wesołych", 0.0);
        let a = lit(&p, 0.0);
        assert!(!a.is_empty());
        assert_eq!(a, lit(&p, 37.0));
        assert!(mean_x(&a) < 0.0);
    }

    #[test]
    fn the_effect_does_not_jump_when_the_time_wraps() {
        for speed in [0.1, 0.25, 0.7, 1.0] {
            let p = params("Wesołych Świąt", speed);
            for (x, z) in grid().step_by(37) {
                let pos = Vec3::new(x, -100.0, z);
                assert_eq!(text(pos, 0.0, &p), text(pos, WRAP_SECONDS, &p));
            }
        }
    }

    #[test]
    fn a_polish_letter_looks_different_from_its_base_letter() {
        let plain = lit(&params("l", 0.0), 0.0);
        let stroke = lit(&params("ł", 0.0), 0.0);
        assert_ne!(plain, stroke);
        let dot = lit(&params("Ś", 0.0), 0.0);
        let bare = lit(&params("S", 0.0), 0.0);
        let top = |places: &[(f32, f32)]| places.iter().map(|p| p.1).fold(0.0, f32::max);
        assert!(top(&dot) > top(&bare));
    }

    #[test]
    fn a_larger_scale_gives_a_larger_letter() {
        let small = lit(&params("H", 0.0), 0.0);
        let big_params = Params {
            scale: 1400.0,
            ..params("H", 0.0)
        };
        let big = lit(&big_params, 0.0);
        let height = |places: &[(f32, f32)]| {
            let zs = places.iter().map(|p| p.1);
            zs.clone().fold(0.0, f32::max) - zs.fold(f32::MAX, f32::min)
        };
        assert!(height(&big) > height(&small));
    }

    #[test]
    fn the_text_is_the_text_of_the_params() {
        assert_ne!(lit(&params("A", 0.0), 0.0), lit(&params("B", 0.0), 0.0));
        let default = Params {
            speed: 0.0,
            ..Params::default()
        };
        assert_eq!(default.text.as_str(), "Wesołych Świąt");
        assert!(!lit(&default, 0.0).is_empty());
    }

    #[test]
    fn the_rainbow_gives_each_letter_its_own_colour() {
        let p = params("AB", 0.0);
        let mut colours: Vec<Rgb> = Vec::new();
        for (x, z) in grid() {
            let c = text_rainbow(Vec3::new(x, -100.0, z), 0.0, &p);
            if c != BLUE && !colours.contains(&c) {
                colours.push(c);
            }
        }
        assert!(colours.len() >= 2, "letters share a colour");
        // Colour A is not used.
        assert!(!colours.contains(&WHITE));
    }

    #[test]
    fn the_rainbow_keeps_one_hue_inside_a_letter() {
        let p = params("I", 0.0);
        let c = text_rainbow(Vec3::new(-300.0, -100.0, 600.0), 0.0, &p);
        let d = text_rainbow(Vec3::new(-300.0, -100.0, 900.0), 0.0, &p);
        assert_ne!(c, BLUE);
        assert_eq!(c, d);
    }

    #[test]
    fn the_output_is_the_same_each_time() {
        let p = params("Wesołych Świąt", 0.4);
        let pos = Vec3::new(-120.0, -300.0, 650.0);
        assert_eq!(text(pos, 12.3, &p), text(pos, 12.3, &p));
    }

    #[test]
    fn a_tiny_scale_and_odd_values_do_not_break_the_effect() {
        let p = Params {
            scale: 0.0,
            ..params("W", 1.0)
        };
        let _ = text(Vec3::new(0.0, -100.0, 500.0), 1.0, &p);
        let p = Params {
            speed: f32::MAX,
            ..params("W", 1.0)
        };
        let _ = text(Vec3::new(f32::MAX, -100.0, -5.0), 1e9, &p);
    }
}
