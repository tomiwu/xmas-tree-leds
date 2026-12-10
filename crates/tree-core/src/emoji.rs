//! The emoji pictograms of the text effects.
//!
//! A pictogram is a list of simple shapes. A later shape draws over an earlier
//! shape, and each shape has its own colour. The shapes are in the lattice of the
//! stroke font, but around the centre 0, 0 (the middle of a capital letter).
//! Every shape is inside a circle of radius 12 around the centre, and a sharp tip
//! reaches up to 2 units further with the soft edge.
//!
//! A text can name a pictogram with a Unicode emoji (`🎄`) or with an ASCII
//! alias between colons (`:tree:`). The aliases are for the Kody relay, which
//! takes only ASCII.

use crate::color::Rgb;
use crate::effect::blend;
use crate::strokes::segment_distance;

/// The soft edge of a shape, in lattice units.
const EDGE: f32 = 1.2;

/// The height of the pictogram, in lattice units. The wipe of the drawing goes this far.
const SIZE: f32 = 23.0;

const RED: Rgb = Rgb::new(255, 20, 40);
const PINK: Rgb = Rgb::new(255, 140, 160);
const GOLD: Rgb = Rgb::new(255, 190, 0);
const AMBER: Rgb = Rgb::new(220, 120, 0);
const YELLOW: Rgb = Rgb::new(255, 215, 0);
const LIGHT: Rgb = Rgb::new(255, 240, 150);
const GREEN1: Rgb = Rgb::new(0, 150, 40);
const GREEN2: Rgb = Rgb::new(0, 190, 60);
const GREEN3: Rgb = Rgb::new(40, 225, 80);
const BROWN: Rgb = Rgb::new(150, 80, 20);
const BLUE: Rgb = Rgb::new(40, 90, 255);
const ICE: Rgb = Rgb::new(130, 210, 255);
const WHITE: Rgb = Rgb::new(255, 255, 255);
const SNOW: Rgb = Rgb::new(235, 240, 255);
const ORANGE: Rgb = Rgb::new(255, 100, 0);

#[derive(Clone, Copy)]
enum Shape {
    /// Centre X, centre Y, radius.
    Disc(f32, f32, f32),
    /// Centre X, centre Y, half width, half height.
    Rect(f32, f32, f32, f32),
    /// Three corners: X and Y of each.
    Tri([f32; 6]),
    /// A thick line: start X and Y, end X and Y, radius.
    Seg(f32, f32, f32, f32, f32),
    /// A circle line: centre X, centre Y, radius, half width.
    Ring(f32, f32, f32, f32),
}

#[derive(Clone, Copy)]
struct Piece(Shape, Rgb);

/// A name of a pictogram: an alias and the number of the pictogram.
const ALIASES: [(&str, usize); 12] = [
    ("heart", 0),
    ("star", 1),
    ("tree", 2),
    ("snowman", 3),
    ("smile", 4),
    ("smiley", 4),
    ("gift", 5),
    ("snowflake", 6),
    ("snow", 6),
    ("bell", 7),
    ("hat", 8),
    ("santa", 8),
];

/// The Unicode emoji and the number of their pictogram.
#[rustfmt::skip]
const EMOJI: [(char, usize); 18] = [
    ('\u{2764}', 0), ('\u{2665}', 0), ('\u{1F496}', 0), ('\u{2B50}', 1), ('\u{1F31F}', 1),
    ('\u{2605}', 1), ('\u{1F384}', 2), ('\u{26C4}', 3), ('\u{2603}', 3), ('\u{1F600}', 4),
    ('\u{1F603}', 4), ('\u{1F604}', 4), ('\u{1F642}', 4), ('\u{1F60A}', 4), ('\u{1F381}', 5),
    ('\u{2744}', 6), ('\u{1F514}', 7), ('\u{1F385}', 8),
];

/// The number of pictograms.
pub const COUNT: usize = 9;

#[rustfmt::skip]
const HEART: [Piece; 4] = [
    Piece(Shape::Disc(-5.3, 3.2, 5.6), RED),
    Piece(Shape::Disc(5.3, 3.2, 5.6), RED),
    Piece(Shape::Tri([-10.6, 2.4, 10.6, 2.4, 0.0, -10.2]), RED),
    Piece(Shape::Seg(-7.6, 6.2, -5.9, 7.8, 0.8), PINK),
];
#[rustfmt::skip]
const STAR: [Piece; 7] = [
    Piece(Shape::Tri([0.0, 10.9, 3.4, 4.2, -3.4, 4.2]), GOLD),
    Piece(Shape::Tri([-10.8, 3.0, -3.4, 4.2, -5.5, -2.3]), GOLD),
    Piece(Shape::Tri([-6.7, -9.7, -5.5, -2.3, 0.0, -6.3]), GOLD),
    Piece(Shape::Tri([6.7, -9.7, 0.0, -6.3, 5.5, -2.3]), GOLD),
    Piece(Shape::Tri([10.8, 3.0, 5.5, -2.3, 3.4, 4.2]), GOLD),
    Piece(Shape::Disc(0.0, -0.5, 5.4), GOLD),
    Piece(Shape::Disc(0.0, -0.5, 3.2), LIGHT),
];
#[rustfmt::skip]
const TREE: [Piece; 10] = [
    Piece(Shape::Tri([0.0, 9.0, -5.5, 3.5, 5.5, 3.5]), GREEN1),
    Piece(Shape::Tri([0.0, 6.0, -8.0, -3.0, 8.0, -3.0]), GREEN2),
    Piece(Shape::Tri([0.0, 2.0, -9.5, -7.5, 9.5, -7.5]), GREEN3),
    Piece(Shape::Rect(0.0, -9.3, 1.6, 1.7), BROWN),
    Piece(Shape::Disc(0.0, 9.8, 1.7), GOLD),
    Piece(Shape::Disc(-4.0, -5.2, 1.3), RED),
    Piece(Shape::Disc(4.0, -5.4, 1.3), GOLD),
    Piece(Shape::Disc(-2.0, -0.2, 1.2), BLUE),
    Piece(Shape::Disc(2.4, 0.4, 1.2), RED),
    Piece(Shape::Disc(0.0, 5.0, 1.0), WHITE),
];
#[rustfmt::skip]
const SNOWMAN: [Piece; 14] = [
    Piece(Shape::Disc(0.0, -5.6, 5.6), SNOW),
    Piece(Shape::Disc(0.0, 2.6, 3.9), SNOW),
    Piece(Shape::Rect(0.0, 7.0, 4.3, 0.7), BLUE),
    Piece(Shape::Rect(0.0, 9.0, 2.7, 1.8), BLUE),
    Piece(Shape::Seg(-3.6, -1.0, 3.6, -1.0, 0.9), RED),
    Piece(Shape::Seg(2.2, -1.0, 2.8, -4.0, 0.8), RED),
    Piece(Shape::Tri([-0.3, 2.9, -0.3, 1.9, 3.8, 2.2]), ORANGE),
    Piece(Shape::Seg(-5.0, -4.0, -10.0, -1.0, 0.6), BROWN),
    Piece(Shape::Seg(5.0, -4.0, 10.0, -1.0, 0.6), BROWN),
    Piece(Shape::Disc(-1.5, 3.8, 0.8), BLUE),
    Piece(Shape::Disc(1.5, 3.8, 0.8), BLUE),
    Piece(Shape::Disc(0.0, -3.2, 0.8), BLUE),
    Piece(Shape::Disc(0.0, -5.6, 0.8), BLUE),
    Piece(Shape::Disc(0.0, -8.0, 0.8), BLUE),
];
#[rustfmt::skip]
const SMILE: [Piece; 10] = [
    Piece(Shape::Disc(0.0, 0.0, 10.5), YELLOW),
    Piece(Shape::Disc(-3.8, 3.4, 2.2), BLUE),
    Piece(Shape::Disc(3.8, 3.4, 2.2), BLUE),
    Piece(Shape::Seg(-5.6, -1.8, -4.2, -3.7, 1.2), RED),
    Piece(Shape::Seg(-4.2, -3.7, -2.2, -5.0, 1.2), RED),
    Piece(Shape::Seg(-2.2, -5.0, 0.1, -5.4, 1.2), RED),
    Piece(Shape::Seg(0.1, -5.4, 2.4, -4.9, 1.2), RED),
    Piece(Shape::Seg(2.4, -4.9, 4.4, -3.6, 1.2), RED),
    Piece(Shape::Disc(-7.2, -1.2, 1.3), PINK),
    Piece(Shape::Disc(7.2, -1.2, 1.3), PINK),
];
#[rustfmt::skip]
const GIFT: [Piece; 6] = [
    Piece(Shape::Rect(0.0, -3.8, 8.5, 6.2), RED),
    Piece(Shape::Rect(0.0, 4.0, 9.5, 1.7), PINK),
    Piece(Shape::Rect(0.0, -2.0, 1.7, 7.9), GOLD),
    Piece(Shape::Ring(-3.2, 7.8, 2.4, 0.9), GOLD),
    Piece(Shape::Ring(3.2, 7.8, 2.4, 0.9), GOLD),
    Piece(Shape::Disc(0.0, 6.9, 1.3), GOLD),
];
#[rustfmt::skip]
const SNOWFLAKE: [Piece; 16] = [
    Piece(Shape::Seg(0.0, -10.5, 0.0, 10.5, 1.4), ICE),
    Piece(Shape::Seg(9.1, -5.2, -9.1, 5.2, 1.4), ICE),
    Piece(Shape::Seg(9.1, 5.3, -9.1, -5.3, 1.4), ICE),
    Piece(Shape::Seg(0.0, 6.2, 3.1, 8.4, 1.1), ICE),
    Piece(Shape::Seg(0.0, 6.2, -3.1, 8.4, 1.1), ICE),
    Piece(Shape::Seg(-5.4, 3.1, -5.7, 6.9, 1.1), ICE),
    Piece(Shape::Seg(-5.4, 3.1, -8.8, 1.5, 1.1), ICE),
    Piece(Shape::Seg(-5.4, -3.1, -8.8, -1.5, 1.1), ICE),
    Piece(Shape::Seg(-5.4, -3.1, -5.7, -6.9, 1.1), ICE),
    Piece(Shape::Seg(0.0, -6.2, -3.1, -8.4, 1.1), ICE),
    Piece(Shape::Seg(0.0, -6.2, 3.1, -8.4, 1.1), ICE),
    Piece(Shape::Seg(5.4, -3.1, 5.7, -6.9, 1.1), ICE),
    Piece(Shape::Seg(5.4, -3.1, 8.8, -1.5, 1.1), ICE),
    Piece(Shape::Seg(5.4, 3.1, 8.8, 1.5, 1.1), ICE),
    Piece(Shape::Seg(5.4, 3.1, 5.7, 6.9, 1.1), ICE),
    Piece(Shape::Disc(0.0, 0.0, 2.8), WHITE),
];
#[rustfmt::skip]
const BELL: [Piece; 6] = [
    Piece(Shape::Disc(0.0, 2.5, 7.0), GOLD),
    Piece(Shape::Tri([-10.0, -5.5, 10.0, -5.5, 0.0, 6.0]), GOLD),
    Piece(Shape::Seg(-10.0, -6.3, 10.0, -6.3, 1.1), AMBER),
    Piece(Shape::Disc(0.0, -9.3, 2.2), BROWN),
    Piece(Shape::Ring(0.0, 10.2, 1.4, 0.6), AMBER),
    Piece(Shape::Seg(-4.2, 5.2, -4.8, -1.8, 0.7), LIGHT),
];
#[rustfmt::skip]
const HAT: [Piece; 4] = [
    Piece(Shape::Tri([-9.5, -4.0, 9.5, -4.0, 0.0, 8.5]), RED),
    Piece(Shape::Seg(-8.5, -5.5, 8.5, -5.5, 2.6), WHITE),
    Piece(Shape::Disc(0.6, 9.0, 2.2), WHITE),
    Piece(Shape::Seg(-3.0, 2.0, -5.5, -2.0, 0.7), PINK),
];

/// The pictograms, in the order of the numbers in the tables above.
static PICTURES: [&[Piece]; COUNT] = [
    &HEART, &STAR, &TREE, &SNOWMAN, &SMILE, &GIFT, &SNOWFLAKE, &BELL, &HAT,
];

/// Return the number of the pictogram with this alias (without the colons).
/// The case of the letters does not matter.
pub fn by_alias(name: &str) -> Option<usize> {
    ALIASES
        .iter()
        .find(|(alias, _)| alias.eq_ignore_ascii_case(name))
        .map(|entry| entry.1)
}

/// Return the number of the pictogram for a Unicode emoji.
pub fn by_char(c: char) -> Option<usize> {
    EMOJI.iter().find(|entry| entry.0 == c).map(|entry| entry.1)
}

/// Return the light of a cover: 0 to 1. `distance` is below 0 inside a shape.
fn cover(distance: f32) -> f32 {
    (0.5 - distance / EDGE).clamp(0.0, 1.0)
}

/// Return the distance from the line `a` to `b` to the point, positive on the left.
fn left_of(a: (f32, f32), b: (f32, f32), x: f32, y: f32) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    (dx * (y - a.1) - dy * (x - a.0)) / libm::hypotf(dx, dy).max(1e-6)
}

/// Return the distance from the point to the triangle `c`. It is below 0 inside.
fn triangle(c: [f32; 6], x: f32, y: f32) -> f32 {
    let turn = (c[2] - c[0]) * (c[5] - c[1]) - (c[3] - c[1]) * (c[4] - c[0]);
    let sign = if turn >= 0.0 { 1.0 } else { -1.0 };
    let side = |i: usize| {
        let j = (i + 1) % 3;
        sign * left_of((c[2 * i], c[2 * i + 1]), (c[2 * j], c[2 * j + 1]), x, y)
    };
    -side(0).min(side(1)).min(side(2))
}

impl Shape {
    /// Return the distance from the point to the shape. It is below 0 inside.
    fn distance(self, x: f32, y: f32) -> f32 {
        match self {
            Shape::Disc(cx, cy, r) => libm::hypotf(x - cx, y - cy) - r,
            Shape::Rect(cx, cy, hw, hh) => (libm::fabsf(x - cx) - hw).max(libm::fabsf(y - cy) - hh),
            Shape::Seg(ax, ay, bx, by, r) => segment_distance(x, y, (ax, ay), (bx, by)) - r,
            Shape::Ring(cx, cy, r, w) => libm::fabsf(libm::hypotf(x - cx, y - cy) - r) - w,
            Shape::Tri(c) => triangle(c, x, y),
        }
    }
}

/// Return the colour of the pictogram `index` at the place `x`, `y` (relative to
/// the centre). `reveal` goes from 0 to 1: the pictogram draws in from the
/// bottom to the top. A place with no shape has the colour `background`.
pub fn paint(index: usize, x: f32, y: f32, reveal: f32, background: Rgb) -> Rgb {
    let top = -SIZE / 2.0 - EDGE + reveal.clamp(0.0, 1.0) * (SIZE + 2.0 * EDGE);
    let wipe = cover(y - top);
    let pieces = PICTURES.get(index).copied().unwrap_or_default();
    pieces.iter().fold(background, |out, Piece(shape, color)| {
        blend(out, *color, cover(shape.distance(x, y)) * wipe)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;

    const BG: Rgb = Rgb::new(0, 0, 40);

    /// The places of a grid of 0.5 units around the centre.
    fn grid() -> impl Iterator<Item = (f32, f32)> {
        (-32..=32).flat_map(|i| (-32..=32).map(move |j| (i as f32 * 0.5, j as f32 * 0.5)))
    }

    fn colours(index: usize, reveal: f32) -> Vec<((f32, f32), Rgb)> {
        grid()
            .map(|(x, y)| ((x, y), paint(index, x, y, reveal, BG)))
            .filter(|(_, c)| *c != BG)
            .collect()
    }

    #[test]
    fn the_aliases_and_the_emoji_name_the_nine_pictures() {
        for (alias, index) in ALIASES {
            assert_eq!(by_alias(alias), Some(index));
            assert_eq!(by_alias(&alias.to_uppercase()), Some(index));
        }
        for (c, index) in EMOJI {
            assert_eq!(by_char(c), Some(index), "{c}");
        }
        for index in 0..COUNT {
            assert!(ALIASES.iter().any(|a| a.1 == index), "{index} has no alias");
            assert!(EMOJI.iter().any(|e| e.1 == index), "{index} has no emoji");
        }
        assert_eq!(by_alias("nope"), None);
        assert_eq!(by_alias(""), None);
        assert_eq!(by_char('a'), None);
        assert_eq!(by_char('🎄'), Some(2));
        assert_eq!(by_char('❤'), Some(0));
    }

    #[test]
    fn each_picture_is_big_and_inside_the_circle() {
        for index in 0..COUNT {
            let lit = colours(index, 1.0);
            assert!(lit.len() > 250, "picture {index}: {} places", lit.len());
            for ((x, y), _) in &lit {
                assert!(libm::hypotf(*x, *y) <= 14.0, "picture {index}: {x}, {y}");
            }
        }
    }

    #[test]
    fn each_picture_has_more_than_one_colour() {
        for index in 0..COUNT {
            let mut seen: Vec<Rgb> = Vec::new();
            for (_, c) in colours(index, 1.0) {
                if !seen.contains(&c) {
                    seen.push(c);
                }
            }
            assert!(
                seen.len() >= 4,
                "picture {index} has {} colours",
                seen.len()
            );
        }
    }

    #[test]
    fn the_pictures_have_the_expected_colours_at_known_places() {
        let at = |index, x, y| paint(index, x, y, 1.0, BG);
        assert_eq!(at(0, 0.0, 0.0), RED);
        assert_eq!(at(1, 0.0, 6.0), GOLD);
        assert_eq!(at(1, 0.0, -0.5), LIGHT);
        assert_eq!(at(2, 0.0, -2.0), GREEN3);
        assert_eq!(at(3, 4.0, -7.0), SNOW);
        assert_eq!(at(4, 8.0, 5.0), YELLOW);
        assert_eq!(at(4, -3.8, 3.4), BLUE);
        assert_eq!(at(5, 5.0, -6.0), RED);
        assert_eq!(at(6, 0.0, 6.0), ICE);
        assert_eq!(at(7, 5.0, 1.0), GOLD);
        assert_eq!(at(8, 0.0, 0.0), RED);
        assert_eq!(at(0, 11.0, 11.0), BG);
    }

    #[test]
    fn a_picture_draws_in_from_the_bottom_to_the_top() {
        for index in 0..COUNT {
            assert!(colours(index, 0.0).is_empty(), "picture {index}");
            let half = colours(index, 0.5);
            let full = colours(index, 1.0);
            assert!(!half.is_empty() && half.len() < full.len());
            assert!(half.iter().all(|((_, y), _)| *y < 1.0), "picture {index}");
            assert!(full.iter().any(|((_, y), _)| *y > 6.0));
        }
    }

    #[test]
    fn an_unknown_picture_shows_the_background() {
        assert_eq!(paint(COUNT, 0.0, 0.0, 1.0, BG), BG);
    }

    #[test]
    fn the_shapes_have_the_right_inside_and_outside() {
        assert!(Shape::Disc(0.0, 0.0, 2.0).distance(0.0, 0.0) < 0.0);
        assert!(Shape::Disc(0.0, 0.0, 2.0).distance(3.0, 0.0) > 0.0);
        assert!(Shape::Rect(0.0, 0.0, 2.0, 1.0).distance(1.5, 0.5) < 0.0);
        assert!(Shape::Rect(0.0, 0.0, 2.0, 1.0).distance(0.0, 2.0) > 0.0);
        assert!(Shape::Seg(0.0, 0.0, 4.0, 0.0, 1.0).distance(2.0, 0.5) < 0.0);
        assert!(Shape::Seg(0.0, 0.0, 4.0, 0.0, 1.0).distance(6.0, 0.0) > 0.0);
        assert!(Shape::Ring(0.0, 0.0, 3.0, 0.5).distance(3.0, 0.0) < 0.0);
        assert!(Shape::Ring(0.0, 0.0, 3.0, 0.5).distance(0.0, 0.0) > 0.0);
        // A triangle works with both turns.
        for corners in [
            [0.0, 0.0, 4.0, 0.0, 0.0, 4.0],
            [0.0, 0.0, 0.0, 4.0, 4.0, 0.0],
        ] {
            let tri = Shape::Tri(corners);
            assert!(tri.distance(1.0, 1.0) < 0.0);
            assert!(tri.distance(3.0, 3.0) > 0.0);
            assert!(tri.distance(-1.0, 1.0) > 0.0);
        }
    }
}
