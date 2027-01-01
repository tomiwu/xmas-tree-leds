//! The Kolęda effect `kmb`.
//!
//! The effect writes "K+M+B 2027" on the front of the tree, letter by letter,
//! like chalk. Then the star of Bethlehem climbs around the tree in a spiral
//! and stops at the top. Rockets fly up from the base to the star. The star
//! flashes and sends a golden shimmer down the tree. Then the light fades and
//! the loop starts again. One loop takes 50 s at the default speed.

use core::f32::consts::TAU;

use crate::color::Rgb;
use crate::effect::{Params, blend, fract};
use crate::effects_fireworks::{add, dim};
use crate::effects_more::{position_hash, smooth, unit_hash};
use crate::effects_text::{Pen, letter_cover};
use crate::speed::WRAP_SECONDS;
use crate::strokes::{CAP_H, GLYPH_W};
use crate::vec3::Vec3;

/// The length of one loop, in seconds.
const LOOP_S: f32 = 50.0;

/// The loops in each effect cycle. At the default speed 0.25, one loop is 50 s.
const LOOP_RATE: f32 = 0.08;

/// The end of the chalk text, in seconds of the loop.
const TEXT_END: f32 = 29.7;
/// The time of one big letter, in seconds.
const LETTER_S: f32 = 1.4;
/// The time of the fade of the text, in seconds.
const TEXT_FADE_S: f32 = 0.8;

/// The end of the climb of the star, in seconds of the loop.
const CLIMB_END: f32 = TEXT_END + 10.0;
/// The end of the glow of the star at the top, in seconds of the loop.
const GLOW_END: f32 = CLIMB_END + 2.0;
/// The end of the flight of the rockets, in seconds of the loop.
const ROCKET_END: f32 = GLOW_END + 4.0;
/// The end of the shimmer, in seconds of the loop.
const SHIMMER_END: f32 = ROCKET_END + 2.5;

/// The height of the star at the top, in millimetres.
const STAR_TOP_Z: f32 = 2850.0;

/// The height of one big chalk letter, in millimetres.
const BIG_H: f32 = 1000.0;
/// The height of the centre of a big letter, in millimetres.
const BIG_Z: f32 = 1100.0;
/// The time when the full text shows, in seconds of the loop.
const ALL_AT: f32 = 12.8;
/// The time when the scroll stops and the last digits "27" show, in seconds.
const YEAR_AT: f32 = 27.6;
/// The height of a letter of the full text, in millimetres.
const SCROLL_H: f32 = 850.0;
/// The distance between two letters of the full text, in millimetres.
const SCROLL_CELL: f32 = 800.0;
/// The place of the centre of the full text at the start of the scroll, in millimetres.
const SCROLL_FROM: f32 = 4400.0;
/// The place of the centre of the full text at the end of the scroll, in millimetres.
const SCROLL_TO: f32 = -2800.0;

/// The turns of the spiral of the star around the tree.
const STAR_TURNS: f32 = 3.0;
/// The radius of the glow of the star, in millimetres.
const STAR_R: f32 = 330.0;
/// The length of the tail of the star, in turns.
const TAIL_TURNS: f32 = 0.45;

/// The number of rockets.
const ROCKETS: usize = 6;
/// The length of the tail of a rocket, as a part of its path.
const ROCKET_TAIL: f32 = 0.3;

const CHALK: Rgb = Rgb::new(255, 236, 200);
const GOLD: Rgb = Rgb::new(255, 180, 40);
const WHITE: Rgb = Rgb::new(255, 255, 255);
const RED: Rgb = Rgb::new(255, 20, 10);
const GREEN: Rgb = Rgb::new(20, 255, 40);

/// The letters in writing order.
const LETTERS: [char; 9] = ['K', '+', 'M', '+', 'B', '2', '0', '2', '7'];

/// The colours of the rockets.
const ROCKET_COLORS: [Rgb; ROCKETS] = [GOLD, WHITE, RED, GOLD, GREEN, WHITE];

/// Return the time in the loop, from 0 to 50 s. The loop count in one time
/// wrap is a whole number, thus the wrap gives no jump. A speed above 0 gives
/// at least one loop.
fn loop_time(t: f32, params: &Params) -> f32 {
    if params.speed <= 0.0 {
        // Speed 0 stops the loop on the first letter, fully written.
        return 1.4;
    }
    let loops = libm::roundf(params.speed * LOOP_RATE * WRAP_SECONDS);
    let loops = loops.max(1.0);
    fract(t / WRAP_SECONDS * loops) * LOOP_S
}

/// Return the angle around the tree, in turns, from 0 at the front. The front
/// is the -Y side. The angle grows to the right of the viewer.
fn turns(pos: Vec3) -> f32 {
    libm::atan2f(pos.x, -pos.y) / TAU
}

/// Return the distance between two angles in turns, from -0.5 to 0.5.
fn angle_gap(a: f32, b: f32) -> f32 {
    fract(a - b + 0.5) - 0.5
}

/// Return the brightness of the text at loop time `s`: 1, then a fade to 0.
fn fade_of(s: f32) -> f32 {
    let fade_start = TEXT_END - TEXT_FADE_S;
    1.0 - smooth(((s - fade_start) / TEXT_FADE_S).clamp(0.0, 1.0))
}

/// Return the chalk light of a pixel at loop time `s`. One big letter shows at
/// a time, written like with a pen. After the last letter, the full text
/// "K+M+B 2027" travels across the front. Then the last two digits "27" show
/// one above the other.
fn chalk(pos: Vec3, s: f32) -> Rgb {
    if pos.y >= 0.0 {
        return dim(CHALK, 0.015 * fade_of(s));
    }
    let fade = fade_of(s);
    let cover = if s < ALL_AT {
        let i = (((s - 0.2) / LETTER_S) as usize).min(LETTERS.len() - 1);
        let written = if s < 0.2 {
            0.0
        } else {
            ((s - 0.2 - i as f32 * LETTER_S) / (LETTER_S * 0.7)).clamp(0.0, 1.0)
        };
        let unit = BIG_H / CAP_H;
        let x = pos.x / unit + GLYPH_W / 2.0;
        let y = (pos.z - BIG_Z) / unit + CAP_H / 2.0;
        letter_cover(LETTERS[i], x, y, written, Pen::new(BIG_H))
    } else if s < YEAR_AT {
        scroll_cover(pos, s)
    } else {
        year_cover(pos)
    };
    dim(CHALK, cover * fade)
}

/// Return the chalk cover of the full text "K+M+B 2027" at loop time `s`. The
/// full text is too wide for the front. It travels across the front from the
/// right to the left, with letters that people can read.
fn scroll_cover(pos: Vec3, s: f32) -> f32 {
    let unit = SCROLL_H / CAP_H;
    let pen = Pen::new(SCROLL_H);
    let k = ((s - ALL_AT) / (YEAR_AT - ALL_AT)).clamp(0.0, 1.0);
    let centre = SCROLL_FROM + (SCROLL_TO - SCROLL_FROM) * k;
    let mut cover = 0.0f32;
    for (i, c) in LETTERS.iter().enumerate() {
        // A space comes before "2027".
        let gap = if i >= 5 { SCROLL_CELL * 0.5 } else { 0.0 };
        let place = centre + (i as f32 - 4.25) * SCROLL_CELL + gap;
        if (pos.x - place).abs() > SCROLL_CELL * 0.5 {
            continue;
        }
        let x = (pos.x - place) / unit + GLYPH_W / 2.0;
        let y = (pos.z - BIG_Z) / unit + CAP_H / 2.0;
        cover = cover.max(letter_cover(*c, x, y, 1.0, pen));
    }
    cover
}

/// Return the chalk cover of the last two digits "27": "2" above "7".
fn year_cover(pos: Vec3) -> f32 {
    let height = 720.0;
    let unit = height / CAP_H;
    let (c, z) = if pos.z >= 975.0 {
        ('2', 1460.0)
    } else {
        ('7', 490.0)
    };
    let x = pos.x / unit + GLYPH_W / 2.0;
    let y = (pos.z - z) / unit + CAP_H / 2.0;
    letter_cover(c, x, y, 1.0, Pen::new(height))
}

/// Return the place of the star at loop time `s`: the angle in turns and the height.
fn star_place(s: f32) -> (f32, f32) {
    let k = smooth(((s - TEXT_END) / (CLIMB_END - TEXT_END)).clamp(0.0, 1.0));
    let z = 150.0 + (STAR_TOP_Z - 150.0) * k;
    // Start at the front and end at the front.
    let a = STAR_TURNS * k;
    (a, z)
}

/// Return the distance on the tree between a pixel and a place, in millimetres.
fn tree_distance(pos: Vec3, angle: f32, z: f32) -> f32 {
    let radius = 710.0 * (1.0 - pos.z / 3214.0).max(0.08);
    let arc = angle_gap(turns(pos), angle) * TAU * radius;
    libm::hypotf(arc, pos.z - z)
}

/// Return the light of the star and its tail at loop time `s`.
fn star(pos: Vec3, s: f32) -> Rgb {
    if s < TEXT_END - 0.5 || s > SHIMMER_END {
        return Rgb::BLACK;
    }
    let appear = smooth(((s - (TEXT_END - 0.5)) / 0.5).clamp(0.0, 1.0));
    let (a, z) = star_place(s);
    let flash = if s >= ROCKET_END {
        let k = ((s - ROCKET_END) / 0.35).clamp(0.0, 1.0);
        1.0 - k
    } else {
        0.0
    };
    let pulse = 0.85 + 0.15 * libm::sinf(s * 9.0);
    let d = tree_distance(pos, a, z);
    let core = (1.0 - d / STAR_R).clamp(0.0, 1.0);
    let halo = (1.0 - d / (STAR_R * 2.2)).clamp(0.0, 1.0);
    let mut light = core * core * pulse + halo * halo * 0.6 + flash * halo;
    light += tail(pos, s, a, z);
    let fade = 1.0 - smooth(((s - SHIMMER_END + 1.2) / 1.2).clamp(0.0, 1.0));
    let color = blend(GOLD, WHITE, (core * 0.6 + flash).clamp(0.0, 1.0));
    dim(color, (light * appear * fade).clamp(0.0, 1.0))
}

/// Return the light of the tail behind the star. The tail follows the spiral
/// while the star climbs. It sparkles.
fn tail(pos: Vec3, s: f32, a: f32, z: f32) -> f32 {
    if s >= GLOW_END {
        return 0.0;
    }
    let back = angle_gap(a, turns(pos));
    let along = back / TAIL_TURNS;
    if back <= 0.0 || along >= 1.0 {
        return 0.0;
    }
    let tail_z = z - along * TAIL_TURNS / STAR_TURNS * (STAR_TOP_Z - 150.0);
    let dz = (pos.z - tail_z).abs();
    let sparkle = 0.6 + 0.4 * unit_hash(position_hash(pos, (s * 12.0) as u32));
    let fade = ((GLOW_END - s) / (GLOW_END - CLIMB_END)).clamp(0.0, 1.0);
    fade * (1.0 - along) * (1.0 - dz / 240.0).clamp(0.0, 1.0) * 0.9 * sparkle
}

/// Return the light of the rockets at loop time `s`.
fn rockets(pos: Vec3, s: f32) -> Rgb {
    if s < GLOW_END || s > ROCKET_END + 1.2 {
        return Rgb::BLACK;
    }
    let k = ((s - GLOW_END) / (ROCKET_END - GLOW_END)).clamp(0.0, 1.0 + ROCKET_TAIL);
    let mut light = Rgb::BLACK;
    for (i, color) in ROCKET_COLORS.iter().enumerate() {
        light = add(light, dim(*color, rocket(pos, k, i)));
    }
    light
}

/// Return the brightness of rocket `i` at a pixel. `k` is the part of the
/// flight that is done, from 0 to 1 plus the tail length.
fn rocket(pos: Vec3, k: f32, i: usize) -> f32 {
    let start = (i as f32 - 2.5) / 6.0;
    // Distance along the path: compare the height, and the angle at that height.
    let along = (pos.z - 80.0) / (STAR_TOP_Z - 80.0);
    let behind = k - along;
    if along < 0.0 || along > 1.0 || behind < 0.0 || behind > ROCKET_TAIL {
        return 0.0;
    }
    let path_a = start * (1.0 - along);
    let radius = 710.0 * (1.0 - pos.z / 3214.0).max(0.08);
    let arc = angle_gap(turns(pos), path_a).abs() * TAU * radius;
    let width = (1.0 - arc / 230.0).clamp(0.0, 1.0);
    width * width * (1.0 - behind / ROCKET_TAIL)
}

/// Return the golden shimmer that goes down the tree after the flash.
fn shimmer(pos: Vec3, s: f32) -> Rgb {
    if s < ROCKET_END {
        return Rgb::BLACK;
    }
    let k = ((s - ROCKET_END) / (SHIMMER_END - ROCKET_END)).clamp(0.0, 1.0);
    let front = STAR_TOP_Z - k * (STAR_TOP_Z + 300.0);
    let band = (1.0 - (pos.z - front).abs() / 450.0).clamp(0.0, 1.0);
    let sparkle = unit_hash(position_hash(pos, (s * 10.0) as u32));
    let fade = 1.0 - smooth(((s - SHIMMER_END) / (LOOP_S - SHIMMER_END)).clamp(0.0, 1.0));
    let glow = 0.25 * smooth((k / 0.2).min(1.0));
    dim(GOLD, (band * (0.45 + 0.55 * sparkle) + glow) * fade)
}

/// The Kolęda effect: chalk text "K+M+B 2027", the star of Bethlehem, and
/// rockets that point to the star. The effect uses only `speed`.
pub fn kmb(pos: Vec3, t: f32, params: &Params) -> Rgb {
    let s = loop_time(t, params);
    let mut light = Rgb::BLACK;
    if s < TEXT_END {
        light = chalk(pos, s);
    }
    light = add(light, star(pos, s));
    light = add(light, rockets(pos, s));
    add(light, shimmer(pos, s))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::strokes::glyph;

    const FRONT: Vec3 = Vec3::new(0.0, -500.0, 1100.0);
    const BACK: Vec3 = Vec3::new(0.0, 500.0, 1100.0);

    fn with_speed(speed: f32) -> Params {
        Params {
            speed,
            ..Params::default()
        }
    }

    fn sum(c: Rgb) -> u32 {
        u32::from(c.r) + u32::from(c.g) + u32::from(c.b)
    }

    #[test]
    fn the_font_has_the_plus_sign() {
        assert!(glyph('+').is_some());
        for c in LETTERS {
            assert!(glyph(c).is_some());
        }
    }

    #[test]
    fn loop_time_follows_the_default_speed() {
        let p = Params::default();
        assert_eq!(LOOP_S, 50.0);
        assert!((loop_time(5.0, &p) - 5.0).abs() < 0.01);
        assert!((loop_time(55.0, &p) - 5.0).abs() < 0.01);
        assert!((loop_time(49.0, &p) - 49.0).abs() < 0.01);
        assert_eq!(loop_time(30.0, &with_speed(0.0)), 1.4);
        let stopped = with_speed(0.0);
        let left = Vec3::new(-333.0, -500.0, 1100.0);
        assert!(sum(kmb(left, 3.0, &stopped)) > 100);
        assert_eq!(kmb(left, 3.0, &stopped), kmb(left, 20.0, &stopped));
    }

    #[test]
    fn the_letters_are_written_slower_and_hold() {
        assert!((1.4..=1.5).contains(&LETTER_S));
        // A pixel near the end of the last stroke of K.
        let m = |s: f32| chalk(Vec3::new(250.0, -500.0, 658.3), s);
        assert_eq!(sum(m(1.0)), 0);
        // The K is fully written before the end of its slot, and it holds.
        assert_eq!(m(1.2), m(1.5));
        assert!(sum(m(1.5)) > 100);
        assert!((ALL_AT - (0.2 + 9.0 * LETTER_S)).abs() < 0.001);
    }

    #[test]
    fn the_scroll_is_slower_and_ends_with_the_last_two_digits() {
        let speed = (SCROLL_FROM - SCROLL_TO) / (YEAR_AT - ALL_AT);
        assert!((450.0..=500.0).contains(&speed), "speed {speed}");
        // The top of the plus sign is at the centre at one time. Half a second
        // later, the same point of the plus sign is about 243 mm to the left.
        let top = 1100.0 + (16.0 - 12.0) * SCROLL_H / CAP_H;
        let first = SCROLL_FROM - 3.25 * SCROLL_CELL;
        let at_centre = ALL_AT + first / speed;
        let later = at_centre + 0.5;
        assert!(scroll_cover(Vec3::new(0.0, -500.0, top), at_centre) > 0.5);
        assert!(scroll_cover(Vec3::new(-243.0, -500.0, top), later) > 0.5);
        assert!(scroll_cover(Vec3::new(0.0, -500.0, top), later) < 0.5);
        // The end shows a 2 above a 7, and it holds until the fade.
        let two = Vec3::new(0.0, -500.0, 1100.0);
        let seven = Vec3::new(0.0, -500.0, 850.0);
        let gap = Vec3::new(0.0, -500.0, 975.0);
        let p = Params::default();
        assert!(sum(kmb(two, 27.7, &p)) > 100);
        assert!(sum(kmb(seven, 27.7, &p)) > 100);
        assert_eq!(sum(kmb(gap, 27.7, &p)), 0);
        assert_eq!(kmb(two, 27.7, &p), kmb(two, 28.8, &p));
        assert!(sum(kmb(two, 29.6, &p)) < sum(kmb(two, 28.8, &p)));
    }

    #[test]
    fn loop_time_has_no_jump_at_the_time_wrap() {
        for speed in [0.01, 0.25, 0.37, 1.0] {
            let p = with_speed(speed);
            let a = loop_time(0.0, &p);
            let b = loop_time(WRAP_SECONDS, &p);
            assert!((a - b).abs() < 0.01, "speed {speed}: {a} {b}");
        }
    }

    #[test]
    fn slow_speeds_still_move_the_loop() {
        assert!(loop_time(50.0, &with_speed(0.01)) > 1.0);
        assert!((loop_time(25.0, &with_speed(0.01)) - 12.5).abs() < 0.01);
    }

    #[test]
    fn the_chalk_is_on_the_front_and_dim_on_the_back() {
        let front = sum(kmb(FRONT, 6.6, &Params::default()));
        let back = sum(kmb(BACK, 6.6, &Params::default()));
        assert!(front > 100);
        assert!(back < front / 10);
    }

    #[test]
    fn the_star_glows_at_the_top_and_the_shimmer_lights_the_tree() {
        let top = Vec3::new(0.0, -60.0, 2850.0);
        assert!(sum(kmb(top, 40.7, &Params::default())) > 300);
        let low = Vec3::new(300.0, -400.0, 400.0);
        assert!(sum(kmb(low, 47.7, &Params::default())) > 50);
        assert!(sum(kmb(low, LOOP_S - 0.01, &Params::default())) < 30);
    }

    #[test]
    fn the_look_does_not_depend_on_the_scale() {
        let p = Params {
            scale: 300.0,
            ..Params::default()
        };
        for t in [3.0, 15.0, 28.0, 35.0, 44.0, 47.0] {
            assert_eq!(kmb(FRONT, t, &p), kmb(FRONT, t, &Params::default()));
        }
    }
}
