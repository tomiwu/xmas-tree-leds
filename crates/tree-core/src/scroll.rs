//! The scroll mode of the text effects: the whole text travels across the
//! plane of the text (see `place.rs`).
//!
//! The text is a row of items (capital letters and pictograms, with a gap for a
//! space). The row lies along the reading axis. The row moves along the travel
//! direction. The first item leads when the row reads against the travel, for
//! example in the default direction 0 (the text moves to the left and reads to
//! the right). When the row would read backwards, the last item leads.
//!
//! The travel direction is an angle in degrees: 0 moves to the left, 90 moves up,
//! 180 moves to the right and 270 moves down. The letters stay upright. The option
//! `spin` turns the letters with the row.
//!
//! The pace is in lattice units per second at the speed 0.25, so a smaller text
//! has the same number of letters in each second. The number of passes in 100 s is
//! a whole number, thus the effect does not jump when the effect time wraps.

use crate::color::Rgb;
use crate::effect::{Params, blend, fract};
use crate::effects_text::{Pen, ink, letter_cover};
use crate::emoji;
use crate::font::Item;
use crate::layout::Surface;
use crate::place::{AROUND_TURN_MM, radians};
use crate::speed::WRAP_SECONDS;
use crate::strokes::{CAP_H, GLYPH_W};

/// The height of a scroll letter as a part of `scale`. The default scale gives 800 mm.
pub const HEIGHT_RATIO: f32 = 0.8;

/// The speed for which the pace is right. It is the speed of the slider position 70.
const PACE_SPEED: f32 = 0.25;

/// The pace of the text at the speed 0.25, in lattice units per second.
const UNITS_PER_S: f32 = 12.0;

/// The distance of two letters in a row, in lattice units: the width and the height of the box of a letter.
const ADVANCE_W: f32 = 22.0;
const ADVANCE_H: f32 = 29.0;

/// The gap for a space as a part of the distance of two letters.
const GAP_RATIO: f32 = 0.7;

/// The half size of the box that holds one item, in lattice units.
const BOX_HALF_W: f32 = 13.5;
const BOX_HALF_H: f32 = 14.0;

/// The part of the tree that the text must cross, in millimetres: the half width
/// and the lowest and the highest place above the default centre.
const VIEW_HALF_MM: f32 = 700.0;
const VIEW_LOW_MM: f32 = -600.0;
const VIEW_HIGH_MM: f32 = 2400.0;

/// The geometry of the row for one set of parameters.
struct Row {
    /// The size of one lattice unit in millimetres.
    unit: f32,
    pen: Pen,
    /// The reading axis.
    axis: (f32, f32),
    /// `true` when the row moves against its reading axis.
    against: bool,
    /// The distance of two letters in millimetres.
    pitch: f32,
    spin: bool,
    /// The length of one turn around the tree, or `None` on the front.
    turn: Option<f32>,
    /// The start and the end of the view along the axis in millimetres.
    view: (f32, f32),
}

impl Row {
    fn new(params: &Params) -> Self {
        let layout = &params.layout;
        let unit = params.scale.max(1.0) * HEIGHT_RATIO / CAP_H;
        let (axis, against) = reading_axis(layout.dir_deg);
        let turn = (layout.surface == Surface::Around).then_some(AROUND_TURN_MM);
        let half = turn.map_or(VIEW_HALF_MM, |t| t / 2.0);
        Self {
            unit,
            pen: Pen::new(unit * CAP_H),
            axis,
            against,
            pitch: pitch(axis, unit, layout.spin),
            spin: layout.spin,
            turn,
            view: view(axis, half),
        }
    }

    /// Return the length of the row of items in millimetres.
    fn length(&self, items: impl Iterator<Item = Item>) -> f32 {
        items.map(|item| self.advance(item)).sum()
    }

    /// Return the length that an item takes along the axis in millimetres.
    fn advance(&self, item: Item) -> f32 {
        match item {
            Item::Gap => self.pitch * GAP_RATIO,
            _ => self.pitch,
        }
    }

    /// Return the place of the start of the row along the axis in millimetres.
    fn start(&self, t: f32, speed: f32, length: f32) -> f32 {
        let (low, high) = self.view;
        let pass = length + high - low;
        if speed <= 0.0 {
            return (low + high - length) / 2.0;
        }
        let pace = UNITS_PER_S * self.unit;
        let passes = libm::roundf(speed / PACE_SPEED * WRAP_SECONDS * pace / pass).max(1.0);
        let moved = fract(t * passes / WRAP_SECONDS) * pass;
        if self.against {
            high - moved
        } else {
            low - length + moved
        }
    }

    /// Return the place of `(u, v)` in the frame of an item whose centre is at
    /// `centre` on the axis. The unit is the lattice unit.
    fn local(&self, u: f32, v: f32, centre: f32) -> (f32, f32) {
        let (ax, az) = self.axis;
        let mut dx = u - ax * centre;
        let dz = v - az * centre;
        if let Some(turn) = self.turn {
            dx -= turn * libm::roundf(dx / turn);
        }
        let (x, y) = if self.spin {
            (dx * ax + dz * az, -dx * az + dz * ax)
        } else {
            (dx, dz)
        };
        (x / self.unit, y / self.unit)
    }
}

/// Return the reading axis for a travel direction and `true` when the row moves
/// against the axis. The axis points to the right, or down for a mostly vertical travel.
fn reading_axis(dir_deg: u16) -> ((f32, f32), bool) {
    let (sin, cos) = libm::sincosf(radians(dir_deg));
    let travel = (-cos, sin);
    let upright = if travel.0.abs() >= travel.1.abs() {
        (1.0, 0.0)
    } else {
        (0.0, -1.0)
    };
    if -travel.0 * upright.0 - travel.1 * upright.1 >= 0.0 {
        ((-travel.0, -travel.1), true)
    } else {
        (travel, false)
    }
}

/// Return the distance of two letters along the axis in millimetres. An upright
/// letter needs a box of the letter: the distance is the length of the axis
/// inside the box. A turned letter has the same box in every direction.
fn pitch(axis: (f32, f32), unit: f32, spin: bool) -> f32 {
    if spin {
        return ADVANCE_W * unit;
    }
    let by = |size: f32, part: f32| if part > 1e-3 { size / part } else { f32::MAX };
    by(ADVANCE_W, axis.0.abs()).min(by(ADVANCE_H, axis.1.abs())) * unit
}

/// Return the start and the end of the view along the axis: the box of the
/// tree that the text must cross, projected on the axis.
fn view(axis: (f32, f32), half: f32) -> (f32, f32) {
    let across = axis.0.abs() * half;
    let (a, b) = (axis.1 * VIEW_LOW_MM, axis.1 * VIEW_HIGH_MM);
    (a.min(b) - across, a.max(b) + across)
}

/// Return the light of one pixel at the place `(u, v)` for the row of items.
pub fn scroll(
    items: impl Iterator<Item = Item> + Clone,
    place: (f32, f32),
    t: f32,
    params: &Params,
    rainbow: bool,
) -> Rgb {
    let row = Row::new(params);
    let length = row.length(items.clone());
    let (mut out, mut at, mut count) = (params.color_b, row.start(t, params.speed, length), 0);
    for item in items {
        let width = row.advance(item);
        let centre = at + width / 2.0;
        if item != Item::Gap && row.is_near_view(centre) {
            let color = || ink(params, rainbow, count);
            out = row.paint(item, place, centre, out, color);
        }
        count += usize::from(item != Item::Gap);
        at += width;
    }
    out
}

impl Row {
    /// Return `true` when an item with its centre at `centre` on the axis can be
    /// seen: it is not further out of the view than the size of its box.
    fn is_near_view(&self, centre: f32) -> bool {
        let margin = BOX_HALF_H * self.unit;
        centre >= self.view.0 - margin && centre <= self.view.1 + margin
    }

    /// Paint one item over `back`. Return `back` when the pixel is outside of the box of the item.
    fn paint(
        &self,
        item: Item,
        (u, v): (f32, f32),
        centre: f32,
        back: Rgb,
        color: impl FnOnce() -> Rgb,
    ) -> Rgb {
        let (x, y) = self.local(u, v, centre);
        if x.abs() > BOX_HALF_W || y.abs() > BOX_HALF_H {
            return back;
        }
        match item {
            Item::Letter(c) => {
                let cover = letter_cover(c, x + GLYPH_W / 2.0, y + CAP_H / 2.0, 1.0, self.pen);
                blend(back, color(), cover)
            }
            Item::Emoji(index) => emoji::paint(index, x, y, 1.0, back),
            Item::Gap => back,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effect::EffectFn;
    use crate::effects_text::text;
    use crate::layout::{Layout, TextMode};
    use crate::text::Text;
    use crate::vec3::Vec3;
    use std::vec::Vec;

    const WHITE: Rgb = Rgb::new(255, 255, 255);
    const BLUE: Rgb = Rgb::new(0, 0, 90);

    fn params(words: &str, speed: f32, layout: Layout) -> Params {
        Params {
            speed,
            color_a: WHITE,
            color_b: BLUE,
            scale: 1000.0,
            seed: 0,
            text: Text::new(words).unwrap(),
            layout: Layout {
                mode: TextMode::Scroll,
                ..layout
            },
        }
    }

    fn toward(dir_deg: u16) -> Layout {
        Layout {
            dir_deg,
            ..Layout::default()
        }
    }

    /// The places of the front plane (every 25 mm) where the effect is not colour B.
    fn lit(f: EffectFn, p: &Params, t: f32) -> Vec<(f32, f32)> {
        let mut places = Vec::new();
        for ix in -40..=40 {
            for iz in -4..=100 {
                let (x, z) = (ix as f32 * 25.0, iz as f32 * 25.0);
                if f(Vec3::new(x, -100.0, z), t, p) != BLUE {
                    places.push((x, z));
                }
            }
        }
        places
    }

    fn centre(places: &[(f32, f32)]) -> (f32, f32) {
        let n = places.len() as f32;
        (
            places.iter().map(|p| p.0).sum::<f32>() / n,
            places.iter().map(|p| p.1).sum::<f32>() / n,
        )
    }

    #[test]
    fn the_reading_axis_follows_the_direction() {
        let cases = [
            (0, (1.0, 0.0), true),
            (90, (0.0, -1.0), true),
            (180, (1.0, 0.0), false),
            (270, (0.0, -1.0), false),
        ];
        for (deg, axis, against) in cases {
            let (a, flag) = reading_axis(deg);
            assert!(
                (a.0 - axis.0).abs() < 1e-3 && (a.1 - axis.1).abs() < 1e-3,
                "{deg}"
            );
            assert_eq!(flag, against, "{deg}");
        }
        // A slanted travel reads to the right and a little down or up.
        let (up, _) = reading_axis(135);
        assert!(up.0 > 0.0 && up.1 > 0.0);
        let (down, _) = reading_axis(45);
        assert!(down.0 > 0.0 && down.1 < 0.0);
    }

    #[test]
    fn the_distance_of_two_letters_depends_on_the_box_and_the_spin() {
        assert_eq!(pitch((1.0, 0.0), 10.0, false), 220.0);
        assert_eq!(pitch((0.0, -1.0), 10.0, false), 290.0);
        assert_eq!(pitch((0.0, -1.0), 10.0, true), 220.0);
        let diagonal = pitch((0.707, 0.707), 10.0, false);
        assert!((diagonal - 22.0 / 0.707 * 10.0).abs() < 1.0);
    }

    #[test]
    fn the_view_covers_the_tree_along_the_axis() {
        assert_eq!(view((1.0, 0.0), 700.0), (-700.0, 700.0));
        assert_eq!(view((0.0, -1.0), 700.0), (-2400.0, 600.0));
        assert_eq!(view((1.0, 0.0), 1414.0), (-1414.0, 1414.0));
    }

    #[test]
    fn the_row_moves_against_the_axis_or_with_it() {
        let against = Row::new(&params("A", 0.25, Layout::default()));
        let with = Row::new(&params("A", 0.25, toward(180)));
        assert!(against.start(10.0, 0.25, 5000.0) < against.start(5.0, 0.25, 5000.0));
        assert!(with.start(10.0, 0.25, 5000.0) > with.start(5.0, 0.25, 5000.0));
        let pass = against.start(0.0, 0.25, 5000.0);
        assert!((against.start(WRAP_SECONDS, 0.25, 5000.0) - pass).abs() < 0.01);
        // Speed 0 holds the row in the middle of the view.
        assert_eq!(against.start(33.0, 0.0, 600.0), -300.0);
    }

    #[test]
    fn the_text_travels_to_the_left_and_a_direction_of_180_to_the_right() {
        let left = params("I", 0.25, Layout::default());
        let right = params("I", 0.25, toward(180));
        let early: Vec<f32> = [1.0, 2.0, 3.0]
            .iter()
            .map(|t| centre(&lit(text, &left, *t)).0)
            .collect();
        assert!(early[0] > early[1] && early[1] > early[2], "{early:?}");
        let late: Vec<f32> = [1.0, 2.0, 3.0]
            .iter()
            .map(|t| centre(&lit(text, &right, *t)).0)
            .collect();
        assert!(late[0] < late[1] && late[1] < late[2], "{late:?}");
    }

    #[test]
    fn a_direction_of_90_moves_the_text_up() {
        let p = params("I", 0.25, toward(90));
        let rows: Vec<f32> = [1.0, 1.5, 2.0]
            .iter()
            .map(|t| centre(&lit(text, &p, *t)).1)
            .collect();
        assert!(rows[0] < rows[1] && rows[1] < rows[2], "{rows:?}");
    }

    #[test]
    fn the_back_is_dark_and_the_front_shows_colour_b() {
        let p = params("I", 0.25, Layout::default());
        for (x, z) in [(0.0, 600.0), (300.0, 200.0), (-300.0, 1200.0)] {
            assert_eq!(text(Vec3::new(x, 0.0, z), 3.0, &p), Rgb::BLACK);
            assert_eq!(text(Vec3::new(x, 200.0, z), 3.0, &p), Rgb::BLACK);
        }
        assert_eq!(text(Vec3::new(400.0, -100.0, 1900.0), 3.0, &p), BLUE);
    }

    #[test]
    fn speed_zero_shows_the_row_in_the_middle_and_the_pen_is_at_the_end_of_the_path() {
        let p = params("I", 0.0, Layout::default());
        let places = lit(text, &p, 7.0);
        let (x, z) = centre(&places);
        assert!(x.abs() < 40.0 && (z - 600.0).abs() < 60.0, "{x} {z}");
        // The scroll letter is 800 mm high and shows all its strokes.
        let high = places.iter().map(|p| p.1).fold(f32::MIN, f32::max);
        let low = places.iter().map(|p| p.1).fold(f32::MAX, f32::min);
        assert!(high - low > 700.0, "{}", high - low);
    }

    #[test]
    fn the_spin_turns_the_letters_with_the_row() {
        let upright = params("I", 0.0, toward(90));
        let spin = Layout {
            spin: true,
            ..toward(90)
        };
        let turned = params("I", 0.0, spin);
        let size = |places: &[(f32, f32)]| {
            let x: Vec<f32> = places.iter().map(|p| p.0).collect();
            let z: Vec<f32> = places.iter().map(|p| p.1).collect();
            (
                x.iter().cloned().fold(f32::MIN, f32::max)
                    - x.iter().cloned().fold(f32::MAX, f32::min),
                z.iter().cloned().fold(f32::MIN, f32::max)
                    - z.iter().cloned().fold(f32::MAX, f32::min),
            )
        };
        let (upright_w, upright_h) = size(&lit(text, &upright, 1.0));
        let (turned_w, turned_h) = size(&lit(text, &turned, 1.0));
        assert!(upright_h > upright_w, "{upright_w} {upright_h}");
        assert!(turned_w > turned_h, "{turned_w} {turned_h}");
    }

    #[test]
    fn a_pictogram_scrolls_with_its_colours_and_a_space_gives_a_gap() {
        let tree = params(":tree:", 0.0, Layout::default());
        let places = lit(text, &tree, 1.0);
        assert!(places.len() > 30);
        let one = Row::new(&params("A B", 0.25, Layout::default()));
        assert_eq!(one.advance(Item::Gap), one.pitch * GAP_RATIO);
        assert_eq!(
            one.length(crate::font::Items::new("A B")),
            one.pitch * (2.0 + GAP_RATIO)
        );
    }

    #[test]
    fn around_wraps_the_row_at_the_seam_and_an_item_far_from_the_view_is_not_drawn() {
        let around = Layout {
            surface: Surface::Around,
            ..Layout::default()
        };
        let row = Row::new(&params("A", 0.25, around));
        let turn = AROUND_TURN_MM;
        let (x, _) = row.local(turn / 2.0 - 50.0, 0.0, -turn / 2.0 + 50.0);
        assert!((x * row.unit + 100.0).abs() < 1.0, "{x}");
        assert!(row.is_near_view(0.0));
        assert!(!row.is_near_view(row.view.1 + 20.0 * row.unit));
        assert!(!row.is_near_view(row.view.0 - 20.0 * row.unit));
        // A pixel that is outside the box of the item keeps the background.
        let outside = row.paint(Item::Letter('A'), (900.0, 0.0), 0.0, BLUE, || WHITE);
        assert_eq!(outside, BLUE);
        assert_eq!(row.paint(Item::Gap, (0.0, 0.0), 0.0, BLUE, || WHITE), BLUE);
    }

    #[test]
    fn a_small_scroll_text_still_lights_pixels() {
        let mut p = params("E", 0.0, Layout::default());
        p.scale = 400.0;
        let on = lit(text, &p, 1.0).len();
        assert!(on > 30, "{on}");
    }
}
