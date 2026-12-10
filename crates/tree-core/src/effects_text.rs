//! The `text` and `text_rainbow` effects: the tree writes a text, one big
//! capital letter at a time, on its front.
//!
//! The effect is a pure function of the position, the time and the parameters.
//! The front is the half with a Y value below 0 (the -Y side, where the viewer
//! stands). X goes to the right and Z goes up. A pixel on the back is always
//! dark, without a dim edge. A pixel on the front shows colour B, or the ink of
//! the letter.
//!
//! One item of the text takes one slot of time. A letter first draws in: the
//! pen goes along the strokes of the stroke font and the pixels near the drawn
//! part light up. Then the letter holds. Then the tree is dark for a short time.
//! A space gives a longer dark pause. After the last item the tree is dark for
//! a longer time and the text starts again.
//!
//! Size: the `scale` is the height of a capital letter in millimetres. The
//! default 1000 gives a letter of 1 m, which is the largest size that fits the
//! width of the tree at the front. The stroke is 19 percent of the height.
//!
//! Pace: the times are for the speed 0.25 (slider 70). A higher speed makes them
//! shorter. The number of runs of the text in 100 s is a whole number, thus the
//! effect does not jump when the effect time wraps. Speed 0 holds the first item
//! fully drawn.

use crate::color::{Hsv, Rgb, hsv_to_rgb};
use crate::effect::{Params, blend, fract};
use crate::font::{Item, Items};
use crate::speed::WRAP_SECONDS;
use crate::strokes::{CAP_H, GLYPH_W, distance, glyph, length};
use crate::vec3::Vec3;

/// The speed for which the times below are right. It is the speed of the slider position 70.
const PACE_SPEED: f32 = 0.25;

/// The time to draw one letter in, in seconds.
const WRITE_S: f32 = 0.9;

/// The time that a drawn letter holds, in seconds.
const HOLD_S: f32 = 1.0;

/// The dark time after a letter, in seconds.
const BLANK_S: f32 = 0.3;

/// The pause for a space, in seconds.
const WORD_S: f32 = 0.8;

/// The dark time after the last item, in seconds.
const END_S: f32 = 2.0;

/// The bottom of the capital letters, in millimetres above the base.
const BASE_MM: f32 = 100.0;

/// The width of the stroke as a part of the height of a capital letter.
const STROKE: f32 = 0.19;

/// The width of the soft edge of the stroke, in lattice units. It is a bit
/// below the distance of two pixels, so a pixel at the edge gets a part of the light.
const EDGE: f32 = 1.2;

/// The hue step from one letter to the next letter, in turns.
const RAINBOW_STEP: f32 = 0.11;

/// The smallest height of a capital letter, in millimetres.
const MIN_HEIGHT_MM: f32 = 10.0;

/// Return the seconds that one item takes.
fn slot(item: Item) -> f32 {
    match item {
        Item::Letter(_) => WRITE_S + HOLD_S + BLANK_S,
        Item::Gap => WORD_S,
    }
}

/// Return the seconds of one run of the text, with the pause at the end.
fn run_seconds(items: Items) -> f32 {
    items.map(slot).sum::<f32>() + END_S
}

/// Return the time inside the run, in seconds, for the effect time `t`.
fn phase(t: f32, speed: f32, run: f32) -> f32 {
    if speed <= 0.0 {
        return WRITE_S;
    }
    let runs = libm::roundf(speed / PACE_SPEED * WRAP_SECONDS / run).max(1.0);
    fract(t * runs / WRAP_SECONDS) * run
}

/// Return the item at the time `phase`, the number of letters before it and
/// the time since its start. `None` means the pause at the end.
fn locate(items: Items, phase: f32) -> Option<(Item, usize, f32)> {
    let (mut start, mut letters) = (0.0, 0);
    for item in items {
        let end = start + slot(item);
        if phase < end {
            return Some((item, letters, phase - start));
        }
        start = end;
        letters += usize::from(matches!(item, Item::Letter(_)));
    }
    None
}

/// Return how much of the letter is lit at the lattice place `x`, `y`: 0 to 1.
/// `time` is the time since the start of the letter.
fn letter_cover(c: char, x: f32, y: f32, time: f32) -> f32 {
    let Some(strokes) = glyph(c) else {
        return 0.0;
    };
    if time >= WRITE_S + HOLD_S {
        return 0.0;
    }
    let drawn = (time / WRITE_S).clamp(0.0, 1.0) * length(strokes);
    let near = distance(strokes, x, y, drawn);
    ((STROKE * CAP_H / 2.0 - near) / EDGE + 0.5).clamp(0.0, 1.0)
}

/// Return the colour of the ink of the letter with the number `letters`.
fn ink(params: &Params, rainbow: bool, letters: usize) -> Rgb {
    if !rainbow {
        return params.color_a;
    }
    hsv_to_rgb(Hsv::new(fract(letters as f32 * RAINBOW_STEP), 1.0, 1.0))
}

/// Return the light of one pixel.
fn text_light(pos: Vec3, t: f32, params: &Params, rainbow: bool) -> Rgb {
    if pos.y >= 0.0 {
        return Rgb::BLACK;
    }
    let items = Items::new(params.text.as_str());
    let run = run_seconds(items.clone());
    let located = locate(items, phase(t, params.speed, run));
    let Some((Item::Letter(c), letters, time)) = located else {
        return params.color_b;
    };
    let unit = params.scale.max(MIN_HEIGHT_MM) / CAP_H;
    let x = pos.x / unit + GLYPH_W / 2.0;
    let y = (pos.z - BASE_MM) / unit;
    let cover = letter_cover(c, x, y, time);
    blend(params.color_b, ink(params, rainbow, letters), cover)
}

/// Write the text of `params.text`, one capital letter at a time, with colour A
/// on colour B. The `scale` is the height of a letter in millimetres. The seed
/// is not used.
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
    use crate::speed::speed_from_percent;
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
        (-28..=28).flat_map(|i| (0..=72).map(move |j| (i as f32 * 25.0, j as f32 * 25.0)))
    }

    /// The places of the front plane with full ink.
    fn lit(params: &Params, t: f32) -> Vec<(i32, i32)> {
        grid()
            .filter(|&(x, z)| text(Vec3::new(x, -100.0, z), t, params) == WHITE)
            .map(|(x, z)| (x as i32, z as i32))
            .collect()
    }

    /// The effect time at which the item with the number `item` has been
    /// `seconds` on. The text has `run` seconds at the pace speed, and the
    /// effect fits a whole number of runs in 100 s, so the time is a bit shorter.
    fn at(params: &Params, item_start: f32, seconds: f32) -> f32 {
        let run = run_seconds(Items::new(params.text.as_str()));
        let runs = libm::roundf(WRAP_SECONDS / run).max(1.0);
        (item_start + seconds) * (WRAP_SECONDS / runs) / run
    }

    fn mean(values: impl Iterator<Item = i32>) -> f32 {
        let all: Vec<i32> = values.collect();
        all.iter().sum::<i32>() as f32 / all.len() as f32
    }

    #[test]
    fn the_pace_speed_is_the_default_speed() {
        assert_eq!(speed_from_percent(70), PACE_SPEED);
    }

    #[test]
    fn the_back_is_fully_dark_at_any_time() {
        let p = params("Wesołych Świąt", 0.25);
        for t in [0.0, 1.4, 3.0, 9.5, 50.0, 99.0] {
            for (x, z) in grid().step_by(7) {
                assert_eq!(text(Vec3::new(x, 0.0, z), t, &p), Rgb::BLACK);
                assert_eq!(text(Vec3::new(x, 300.0, z), t, &p), Rgb::BLACK);
                assert_eq!(text_rainbow(Vec3::new(x, 1.0, z), t, &p), Rgb::BLACK);
            }
        }
    }

    #[test]
    fn the_front_edge_is_sharp() {
        let p = params("I", 0.0);
        let (x, z) = lit(&p, 0.0)[0];
        let at_y = |y: f32| text(Vec3::new(x as f32, y, z as f32), 0.0, &p);
        assert_eq!(at_y(-0.5), WHITE);
        assert_eq!(at_y(-300.0), WHITE);
        assert_eq!(at_y(0.0), Rgb::BLACK);
    }

    #[test]
    fn the_front_without_ink_shows_colour_b() {
        let p = params("I", 0.25);
        assert_eq!(
            text(Vec3::new(500.0, -100.0, 1500.0), at(&p, 0.0, 1.4), &p),
            BLUE
        );
        let end_pause = at(&p, 2.2, 1.0);
        assert!(lit(&p, end_pause).is_empty());
        assert_eq!(text(Vec3::new(0.0, -100.0, 600.0), end_pause, &p), BLUE);
    }

    #[test]
    fn a_letter_is_centred_and_big() {
        let places = lit(&params("H", 0.0), 0.0);
        assert!(mean(places.iter().map(|p| p.0)).abs() < 30.0);
        let (low, high) = places
            .iter()
            .fold((i32::MAX, i32::MIN), |(l, h), p| (l.min(p.1), h.max(p.1)));
        assert!(low <= 150 && high >= 1050, "{low}..{high}");
        let (left, right) = places
            .iter()
            .fold((i32::MAX, i32::MIN), |(l, h), p| (l.min(p.0), h.max(p.0)));
        assert!(right - left >= 700, "{left}..{right}");
    }

    #[test]
    fn the_stroke_is_thick() {
        let places = lit(&params("I", 0.0), 0.0);
        let at_middle: Vec<i32> = places.iter().filter(|p| p.1 == 600).map(|p| p.0).collect();
        let width = at_middle.iter().max().unwrap() - at_middle.iter().min().unwrap();
        assert!((100..=200).contains(&width), "{width}");
    }

    #[test]
    fn the_letter_draws_in_with_the_pen() {
        let p = params("L", 0.25);
        let early = lit(&p, at(&p, 0.0, 0.2));
        let middle = lit(&p, at(&p, 0.0, 0.5));
        let late = lit(&p, at(&p, 0.0, 0.85));
        let held = lit(&p, at(&p, 0.0, 1.4));
        assert!(!early.is_empty());
        for (small, big) in [(&early, &middle), (&middle, &late), (&late, &held)] {
            assert!(small.len() < big.len());
            assert!(small.iter().all(|place| big.contains(place)));
        }
        // The pen goes up the stem first. At the start the foot is not there.
        assert!(early.iter().all(|place| place.0 < -100 || place.1 > 300));
        assert!(held.iter().any(|place| place.0 > 200 && place.1 < 200));
    }

    #[test]
    fn the_letter_holds_still_and_then_goes_dark() {
        let p = params("A", 0.25);
        let a = lit(&p, at(&p, 0.0, 1.0));
        let b = lit(&p, at(&p, 0.0, 1.7));
        assert!(!a.is_empty());
        assert_eq!(a, b);
        assert!(lit(&p, at(&p, 0.0, 2.05)).is_empty());
        assert!(lit(&p, at(&p, 0.0, 3.0)).is_empty());
    }

    #[test]
    fn one_letter_shows_at_a_time_in_the_order_of_the_text() {
        let p = params("AB", 0.25);
        let first = lit(&p, at(&p, 0.0, 1.4));
        let second = lit(&p, at(&p, 2.2, 1.4));
        assert_eq!(first, lit(&params("A", 0.0), 0.0));
        assert_eq!(second, lit(&params("B", 0.0), 0.0));
        assert_ne!(first, second);
    }

    #[test]
    fn a_space_gives_a_dark_pause_and_the_text_goes_on() {
        let p = params("A B", 0.25);
        assert!(lit(&p, at(&p, 2.2, 0.4)).is_empty());
        assert_eq!(lit(&p, at(&p, 3.0, 1.4)), lit(&params("B", 0.0), 0.0));
    }

    #[test]
    fn the_text_starts_again_after_the_pause_at_the_end() {
        let p = params("A", 0.25);
        let first = lit(&p, at(&p, 0.0, 1.4));
        let run = run_seconds(Items::new("A"));
        assert!(!first.is_empty());
        assert!(lit(&p, at(&p, 2.2, 1.0)).is_empty());
        assert_eq!(first, lit(&p, at(&p, run, 1.4)));
    }

    #[test]
    fn the_letters_are_capital_letters() {
        for (small, capital) in [("a", "A"), ("ś", "Ś"), ("ł", "Ł"), ("ż", "Ż"), ("ą", "Ą")]
        {
            assert_eq!(
                lit(&params(small, 0.0), 0.0),
                lit(&params(capital, 0.0), 0.0)
            );
        }
    }

    #[test]
    fn the_polish_marks_show_above_and_below_the_letter() {
        let top = |s: &str| lit(&params(s, 0.0), 0.0).iter().map(|p| p.1).max().unwrap();
        let bottom = |s: &str| lit(&params(s, 0.0), 0.0).iter().map(|p| p.1).min().unwrap();
        assert!(top("Ć") > top("C") + 100);
        assert!(top("Ż") > top("Z") + 100);
        assert!(bottom("Ę") < bottom("E"));
        assert_ne!(lit(&params("Ł", 0.0), 0.0), lit(&params("L", 0.0), 0.0));
    }

    #[test]
    fn speed_zero_holds_the_first_letter_drawn() {
        let p = params("Hej", 0.0);
        let a = lit(&p, 0.0);
        assert_eq!(a, lit(&p, 41.0));
        assert_eq!(a, lit(&params("H", 0.0), 0.0));
    }

    #[test]
    fn a_higher_speed_gives_a_shorter_run() {
        let run = run_seconds(Items::new("Wesołych Świąt"));
        let end = |speed: f32| {
            let runs = libm::roundf(speed / PACE_SPEED * WRAP_SECONDS / run).max(1.0);
            WRAP_SECONDS / runs
        };
        assert!(end(0.5) < end(0.25) && end(0.25) < end(0.12));
        // The phase goes from 0 to the run and starts again after a whole run.
        for speed in [0.1, 0.25, 1.0] {
            assert_eq!(phase(0.0, speed, run), 0.0);
            let seconds = end(speed);
            assert!(phase(seconds * 0.999, speed, run) > run * 0.99);
        }
    }

    #[test]
    fn the_effect_does_not_jump_when_the_time_wraps() {
        for speed in [0.05, 0.25, 0.7, 1.0] {
            let p = params("Wesołych Świąt", speed);
            for (x, z) in grid().step_by(37) {
                let pos = Vec3::new(x, -100.0, z);
                assert_eq!(text(pos, 0.0, &p), text(pos, WRAP_SECONDS, &p));
            }
        }
    }

    #[test]
    fn the_rainbow_gives_each_letter_its_own_hue() {
        let p = params("AB", 0.25);
        let colour = |item_start: f32| {
            let t = at(&p, item_start, 1.4);
            // The pixel with the most light has the full ink.
            grid()
                .map(|(x, z)| text_rainbow(Vec3::new(x, -100.0, z), t, &p))
                .max_by_key(|c| u16::from(c.r) + u16::from(c.g) + u16::from(c.b))
                .unwrap()
        };
        let (first, second) = (colour(0.0), colour(2.2));
        assert_ne!(first, second);
        assert_ne!(first, WHITE);
    }

    #[test]
    fn a_larger_scale_gives_a_larger_letter() {
        let height = |scale: f32| {
            let p = Params {
                scale,
                ..params("H", 0.0)
            };
            let zs: Vec<i32> = lit(&p, 0.0).iter().map(|p| p.1).collect();
            zs.iter().max().unwrap() - zs.iter().min().unwrap()
        };
        assert!(height(1200.0) > height(1000.0) && height(1000.0) > height(700.0));
    }

    #[test]
    fn a_text_without_a_letter_stays_dark_and_odd_values_do_not_break() {
        for text_without in ["   ", "€€", "🎄"] {
            let p = params(text_without, 0.25);
            assert!(lit(&p, 1.0).is_empty());
            assert_eq!(text(Vec3::new(0.0, -100.0, 500.0), 3.0, &p), BLUE);
        }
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
        let _ = text(Vec3::new(f32::NAN, -100.0, 5.0), f32::NAN, &p);
    }
}
