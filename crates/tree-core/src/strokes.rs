//! The stroke font of the text effects.
//!
//! A letter is a list of strokes. A stroke is a polyline: a pen goes from point
//! to point. The points are in a lattice of 16 columns and 24 rows. The Y axis
//! goes up. A capital letter has the rows 0 to 24 and the columns 0 to 16. A mark
//! above a letter (an accent or a dot) has rows above 24. A tail (a comma or an
//! ogonek) has rows below 0.
//!
//! The effect draws a stroke as a line of a fixed width around the polyline.
//! This gives thick and even strokes at any size. The pen path has a length, so
//! the effect can draw the letter in with the time: it uses only the first part
//! of the path (see `distance`).

/// The columns of a capital letter.
pub const GLYPH_W: f32 = 16.0;

/// The rows of a capital letter.
pub const CAP_H: f32 = 24.0;

/// A polyline of 2 or more points.
pub type Stroke = &'static [(i8, i8)];

/// The strokes of one letter, in the order of the pen.
pub type Glyph = &'static [Stroke];

/// The letters. They are sorted by character for the binary search.
#[rustfmt::skip]
static GLYPHS: [(char, Glyph); 54] = [
    ('!', &[
        &[(8, 24), (8, 8)],
        &[(8, 1), (8, 2)],
    ]),
    ('+', &[&[(3, 12), (13, 12)], &[(8, 7), (8, 17)]]),
    (',', &[
        &[(8, 3), (6, -3)],
    ]),
    ('-', &[
        &[(3, 12), (13, 12)],
    ]),
    ('.', &[
        &[(8, 1), (8, 2)],
    ]),
    ('0', &[
        &[(8, 24), (6, 23), (4, 21), (2, 18), (1, 14), (1, 10), (2, 6), (4, 3), (6, 1), (8, 0), (10, 1), (12, 3), (14, 6), (15, 10), (15, 14), (14, 18), (12, 21), (10, 23), (8, 24)],
        &[(5, 7), (11, 17)],
    ]),
    ('1', &[
        &[(3, 18), (9, 24), (9, 0)],
        &[(3, 0), (15, 0)],
    ]),
    ('2', &[
        &[(1, 19), (2, 21), (4, 23), (7, 24), (9, 24), (12, 23), (14, 21), (15, 19), (15, 17), (14, 15), (1, 0), (15, 0)],
    ]),
    ('3', &[
        &[(2, 21), (4, 23), (7, 24), (9, 24), (12, 23), (14, 21), (15, 19), (15, 16), (13, 14), (11, 13), (8, 12), (11, 12), (14, 10), (15, 8), (16, 6), (16, 4), (14, 2), (12, 1), (9, 0), (6, 0), (3, 1), (1, 3)],
    ]),
    ('4', &[
        &[(12, 0), (12, 24), (0, 8), (16, 8)],
    ]),
    ('5', &[
        &[(14, 24), (2, 24), (1, 13), (3, 12), (6, 14), (9, 14), (12, 13), (14, 11), (16, 9), (16, 6), (15, 3), (12, 1), (9, 0), (6, 0), (3, 1), (1, 4)],
    ]),
    ('6', &[
        &[(12, 23), (9, 24), (7, 23), (4, 22), (3, 19), (1, 16), (1, 12), (1, 7)],
        &[(15, 7), (14, 10), (13, 12), (11, 13), (8, 14), (5, 13), (3, 12), (2, 10), (1, 7), (2, 4), (3, 2), (5, 1), (8, 0), (11, 1), (13, 2), (14, 4), (15, 7)],
    ]),
    ('7', &[
        &[(1, 24), (15, 24), (5, 0)],
    ]),
    ('8', &[
        &[(8, 24), (6, 24), (4, 22), (2, 20), (2, 18), (2, 16), (4, 14), (6, 12), (8, 12), (10, 12), (12, 14), (14, 16), (14, 18), (14, 20), (12, 22), (10, 24), (8, 24)],
        &[(8, 12), (5, 12), (3, 10), (2, 8), (1, 6), (2, 4), (3, 2), (5, 0), (8, 0), (11, 0), (13, 2), (14, 4), (15, 6), (14, 8), (13, 10), (11, 12), (8, 12)],
    ]),
    ('9', &[
        &[(15, 17), (14, 20), (13, 22), (11, 23), (8, 24), (5, 23), (3, 22), (2, 20), (1, 17), (2, 14), (3, 12), (5, 11), (8, 10), (11, 11), (13, 12), (14, 14), (15, 17)],
        &[(15, 17), (15, 12), (15, 9), (14, 6), (12, 3), (11, 1), (9, 0), (6, 0), (4, 1)],
    ]),
    ('?', &[
        &[(2, 20), (4, 22), (6, 24), (9, 24), (12, 23), (13, 21), (14, 18), (13, 15), (12, 13), (9, 12), (8, 12), (8, 8)],
        &[(8, 1), (8, 2)],
    ]),
    ('A', &[
        &[(0, 0), (8, 24), (16, 0)],
        &[(3, 8), (13, 8)],
    ]),
    ('B', &[
        &[(1, 0), (1, 24), (9, 24), (11, 24), (13, 22), (15, 20), (15, 18), (15, 16), (13, 14), (11, 12), (9, 12), (1, 12)],
        &[(9, 12), (12, 12), (14, 10), (15, 8), (16, 6), (15, 4), (14, 2), (12, 0), (9, 0), (1, 0)],
    ]),
    ('C', &[
        &[(14, 20), (12, 22), (9, 24), (7, 24), (4, 22), (2, 20), (0, 16), (0, 12), (0, 8), (2, 4), (4, 2), (7, 0), (9, 0), (12, 2), (14, 4)],
    ]),
    ('D', &[
        &[(1, 0), (1, 24), (7, 24), (10, 23), (13, 20), (15, 17), (16, 12), (15, 7), (13, 4), (10, 1), (7, 0), (1, 0)],
    ]),
    ('E', &[
        &[(15, 24), (1, 24), (1, 0), (15, 0)],
        &[(1, 12), (12, 12)],
    ]),
    ('F', &[
        &[(15, 24), (1, 24), (1, 0)],
        &[(1, 12), (12, 12)],
    ]),
    ('G', &[
        &[(14, 20), (12, 23), (9, 24), (6, 24), (3, 22), (1, 19), (0, 14), (0, 10), (1, 6), (3, 3), (6, 1), (9, 0), (12, 1), (14, 4), (15, 8), (16, 12), (9, 12)],
    ]),
    ('H', &[
        &[(1, 0), (1, 24)],
        &[(15, 0), (15, 24)],
        &[(1, 12), (15, 12)],
    ]),
    ('I', &[
        &[(3, 24), (13, 24)],
        &[(8, 24), (8, 0)],
        &[(3, 0), (13, 0)],
    ]),
    ('J', &[
        &[(15, 24), (15, 7), (14, 4), (13, 2), (11, 1), (8, 0), (5, 1), (3, 2), (2, 4), (1, 7), (1, 9)],
    ]),
    ('K', &[
        &[(1, 0), (1, 24)],
        &[(15, 24), (1, 10)],
        &[(5, 14), (15, 0)],
    ]),
    ('L', &[
        &[(1, 24), (1, 0), (15, 0)],
    ]),
    ('M', &[
        &[(1, 0), (1, 24), (8, 10), (15, 24), (15, 0)],
    ]),
    ('N', &[
        &[(1, 0), (1, 24), (15, 0), (15, 24)],
    ]),
    ('O', &[
        &[(8, 24), (5, 23), (3, 21), (1, 18), (0, 14), (0, 10), (1, 6), (3, 3), (5, 1), (8, 0), (11, 1), (13, 3), (15, 6), (16, 10), (16, 14), (15, 18), (13, 21), (11, 23), (8, 24)],
    ]),
    ('P', &[
        &[(1, 0), (1, 24), (9, 24), (11, 23), (13, 22), (15, 20), (15, 17), (15, 14), (13, 12), (11, 11), (9, 10), (1, 10)],
    ]),
    ('Q', &[
        &[(8, 24), (5, 23), (3, 21), (1, 18), (0, 14), (0, 10), (1, 6), (3, 3), (5, 1), (8, 0), (11, 1), (13, 3), (15, 6), (16, 10), (16, 14), (15, 18), (13, 21), (11, 23), (8, 24)],
        &[(10, 5), (16, -1)],
    ]),
    ('R', &[
        &[(1, 0), (1, 24), (9, 24), (11, 23), (13, 22), (15, 20), (15, 17), (15, 14), (13, 12), (11, 11), (9, 10), (1, 10)],
        &[(8, 10), (15, 0)],
    ]),
    ('S', &[
        &[(15, 20), (13, 22), (11, 23), (8, 24), (6, 24), (3, 22), (2, 20), (1, 18), (2, 16), (3, 14), (5, 12), (8, 12), (11, 12), (13, 10), (14, 8), (15, 6), (14, 4), (13, 2), (10, 0), (8, 0), (5, 1), (3, 2), (1, 4)],
    ]),
    ('T', &[
        &[(0, 24), (16, 24)],
        &[(8, 24), (8, 0)],
    ]),
    ('U', &[
        &[(1, 24), (1, 8), (2, 5), (3, 2), (5, 1), (8, 0), (11, 1), (13, 2), (14, 5), (15, 8), (15, 24)],
    ]),
    ('V', &[
        &[(0, 24), (8, 0), (16, 24)],
    ]),
    ('W', &[
        &[(0, 24), (4, 0), (8, 16), (12, 0), (16, 24)],
    ]),
    ('X', &[
        &[(1, 24), (15, 0)],
        &[(15, 24), (1, 0)],
    ]),
    ('Y', &[
        &[(1, 24), (8, 12), (15, 24)],
        &[(8, 12), (8, 0)],
    ]),
    ('Z', &[
        &[(1, 24), (15, 24), (1, 0), (15, 0)],
    ]),
    ('Ä', &[
        &[(0, 0), (8, 24), (16, 0)],
        &[(3, 8), (13, 8)],
        &[(5, 30), (5, 31)],
        &[(11, 30), (11, 31)],
    ]),
    ('Ó', &[
        &[(8, 24), (5, 23), (3, 21), (1, 18), (0, 14), (0, 10), (1, 6), (3, 3), (5, 1), (8, 0), (11, 1), (13, 3), (15, 6), (16, 10), (16, 14), (15, 18), (13, 21), (11, 23), (8, 24)],
        &[(6, 30), (11, 35)],
    ]),
    ('Ö', &[
        &[(8, 24), (5, 23), (3, 21), (1, 18), (0, 14), (0, 10), (1, 6), (3, 3), (5, 1), (8, 0), (11, 1), (13, 3), (15, 6), (16, 10), (16, 14), (15, 18), (13, 21), (11, 23), (8, 24)],
        &[(5, 30), (5, 31)],
        &[(11, 30), (11, 31)],
    ]),
    ('Ü', &[
        &[(1, 24), (1, 8), (2, 5), (3, 2), (5, 1), (8, 0), (11, 1), (13, 2), (14, 5), (15, 8), (15, 24)],
        &[(5, 30), (5, 31)],
        &[(11, 30), (11, 31)],
    ]),
    ('Ą', &[
        &[(0, 0), (8, 24), (16, 0)],
        &[(3, 8), (13, 8)],
        &[(14, 0), (14, -3), (17, -5)],
    ]),
    ('Ć', &[
        &[(14, 20), (12, 22), (9, 24), (7, 24), (4, 22), (2, 20), (0, 16), (0, 12), (0, 8), (2, 4), (4, 2), (7, 0), (9, 0), (12, 2), (14, 4)],
        &[(6, 30), (11, 35)],
    ]),
    ('Ę', &[
        &[(15, 24), (1, 24), (1, 0), (15, 0)],
        &[(1, 12), (12, 12)],
        &[(12, 0), (12, -3), (15, -5)],
    ]),
    ('Ł', &[
        &[(1, 24), (1, 0), (15, 0)],
        &[(-2, 9), (7, 15)],
    ]),
    ('Ń', &[
        &[(1, 0), (1, 24), (15, 0), (15, 24)],
        &[(6, 30), (11, 35)],
    ]),
    ('Ś', &[
        &[(15, 20), (13, 22), (11, 23), (8, 24), (6, 24), (3, 22), (2, 20), (1, 18), (2, 16), (3, 14), (5, 12), (8, 12), (11, 12), (13, 10), (14, 8), (15, 6), (14, 4), (13, 2), (10, 0), (8, 0), (5, 1), (3, 2), (1, 4)],
        &[(6, 30), (11, 35)],
    ]),
    ('Ź', &[
        &[(1, 24), (15, 24), (1, 0), (15, 0)],
        &[(6, 30), (11, 35)],
    ]),
    ('Ż', &[
        &[(1, 24), (15, 24), (1, 0), (15, 0)],
        &[(8, 30), (8, 31)],
    ]),
];

/// Return the strokes of a capital letter, a digit or a sign. Return `None` for
/// a character that the font does not have. The lower-case letters are not in
/// the table: the caller makes them upper-case first.
pub fn glyph(c: char) -> Option<Glyph> {
    GLYPHS
        .binary_search_by_key(&c, |entry| entry.0)
        .ok()
        .map(|index| GLYPHS[index].1)
}

fn point(p: (i8, i8)) -> (f32, f32) {
    (f32::from(p.0), f32::from(p.1))
}

fn gap(a: (f32, f32), b: (f32, f32)) -> f32 {
    libm::hypotf(b.0 - a.0, b.1 - a.1)
}

/// Return the segments of a glyph in the order of the pen.
fn segments(glyph: Glyph) -> impl Iterator<Item = ((f32, f32), (f32, f32))> {
    glyph
        .iter()
        .flat_map(|stroke| stroke.windows(2))
        .map(|pair| (point(pair[0]), point(pair[1])))
}

/// Return the length of the pen path of a glyph, in lattice units.
pub fn length(glyph: Glyph) -> f32 {
    segments(glyph).map(|(a, b)| gap(a, b)).sum()
}

/// Return the distance from the point `x`, `y` to the segment `a` to `b`.
pub(crate) fn segment_distance(x: f32, y: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let square = dx * dx + dy * dy;
    let along = if square > 0.0 {
        (((x - a.0) * dx + (y - a.1) * dy) / square).clamp(0.0, 1.0)
    } else {
        0.0
    };
    libm::hypotf(x - (a.0 + dx * along), y - (a.1 + dy * along))
}

/// Return the distance from the point `x`, `y` to the part of the pen path that
/// the pen has drawn after the way `drawn` (in lattice units). A `drawn` of 0 or
/// less gives `f32::MAX`. A `drawn` above the length gives the whole path.
pub fn distance(glyph: Glyph, x: f32, y: f32, drawn: f32) -> f32 {
    let mut left = drawn;
    let mut best = f32::MAX;
    for (a, b) in segments(glyph) {
        if left <= 0.0 {
            break;
        }
        let long = gap(a, b);
        let part = if long > 0.0 {
            (left / long).min(1.0)
        } else {
            1.0
        };
        let end = (a.0 + (b.0 - a.0) * part, a.1 + (b.1 - a.1) * part);
        best = best.min(segment_distance(x, y, a, end));
        left -= long;
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    const POLISH: &str = "ĄĆĘŁŃÓŚŹŻ";

    #[test]
    fn the_font_has_the_capitals_the_digits_and_the_polish_letters() {
        for c in ('A'..='Z').chain('0'..='9').chain(POLISH.chars()) {
            assert!(glyph(c).is_some(), "{c} is missing");
        }
        for c in "ÄÖÜ.,!?-".chars() {
            assert!(glyph(c).is_some(), "{c} is missing");
        }
    }

    #[test]
    fn the_font_has_no_lower_case_letter_and_no_unknown_sign() {
        for c in ['a', 'z', 'ł', ' ', '€', '\u{0}', '🎄'] {
            assert!(glyph(c).is_none(), "{c} must not be in the table");
        }
    }

    #[test]
    fn the_table_is_sorted_and_has_no_double_entry() {
        assert!(GLYPHS.windows(2).all(|pair| pair[0].0 < pair[1].0));
    }

    #[test]
    fn each_stroke_has_two_points_and_all_points_are_near_the_lattice() {
        for (c, glyph) in &GLYPHS {
            assert!(!glyph.is_empty(), "{c}");
            for stroke in glyph.iter() {
                assert!(stroke.len() >= 2, "{c} has a stroke with one point");
                for &(x, y) in stroke.iter() {
                    assert!((-3..=19).contains(&x), "{c}: x {x}");
                    assert!((-6..=36).contains(&y), "{c}: y {y}");
                }
            }
        }
    }

    #[test]
    fn a_capital_fills_the_lattice_and_a_mark_goes_above_it() {
        let top = |c: char| {
            glyph(c)
                .unwrap()
                .iter()
                .flat_map(|s| s.iter().map(|p| p.1))
                .max()
                .unwrap()
        };
        assert_eq!(top('H'), 24);
        for c in "ĆŃÓŚŹŻÄÖÜ".chars() {
            assert!(top(c) > 28, "{c} has no mark above the capital");
        }
        let bottom = |c: char| {
            glyph(c)
                .unwrap()
                .iter()
                .flat_map(|s| s.iter().map(|p| p.1))
                .min()
                .unwrap()
        };
        assert_eq!(bottom('H'), 0);
        assert!(bottom('Ą') < 0 && bottom('Ę') < 0 && bottom(',') < 0);
    }

    #[test]
    fn the_length_is_the_sum_of_the_segments() {
        // I: two serifs of 10 and a stem of 24.
        assert_eq!(length(glyph('I').unwrap()), 44.0);
        // L: 24 up and 14 to the right.
        assert_eq!(length(glyph('L').unwrap()), 38.0);
    }

    #[test]
    fn nothing_is_near_before_the_pen_starts() {
        let h = glyph('H').unwrap();
        assert_eq!(distance(h, 1.0, 12.0, 0.0), f32::MAX);
        assert_eq!(distance(h, 1.0, 12.0, -3.0), f32::MAX);
    }

    #[test]
    fn the_pen_draws_the_strokes_in_order() {
        let h = glyph('H').unwrap();
        // The first stroke goes (1,0) to (1,24).
        assert_eq!(distance(h, 1.0, 10.0, 10.0), 0.0);
        assert!(distance(h, 1.0, 20.0, 10.0) > 9.0);
        // The point at (1,10) is not near the right stem before the pen reaches it.
        assert!(distance(h, 15.0, 10.0, 24.0) > 13.0);
        // After the first stem (24) and the second stem (24) the pen draws the bar.
        assert_eq!(distance(h, 15.0, 10.0, 34.0), 0.0);
        assert_eq!(distance(h, 8.0, 12.0, 48.0 + 8.0), 0.0);
        assert_eq!(distance(h, 12.0, 12.0, 48.0 + 8.0), 3.0);
        assert_eq!(distance(h, 12.0, 12.0, 48.0 + 14.0), 0.0);
    }

    #[test]
    fn a_drawn_length_above_the_length_gives_the_whole_glyph() {
        let g = glyph('Z').unwrap();
        let whole = length(g);
        assert_eq!(
            distance(g, 8.0, 12.0, whole + 100.0),
            distance(g, 8.0, 12.0, whole)
        );
        assert!(distance(g, 8.0, 12.0, whole) < 1.0);
    }

    #[test]
    fn a_point_beside_a_segment_has_the_distance_to_the_segment() {
        let i = glyph('I').unwrap();
        assert_eq!(distance(i, 11.0, 12.0, 100.0), 3.0);
        // Beyond the end of the serif the distance goes to the end point.
        assert_eq!(distance(i, 16.0, 24.0, 100.0), 3.0);
    }
}
