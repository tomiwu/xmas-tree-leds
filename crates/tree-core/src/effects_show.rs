//! The looping light show `tree_show`.
//!
//! The effect plays 12 scenes in a loop of 48 s. Each scene change is a hard
//! cut. The scenes are solid colours, spiral stripes in two or three colours,
//! a thin white spiral with shimmer, and one blackout.

use core::f32::consts::TAU;

use crate::color::Rgb;
use crate::effect::{Params, fract, mix32};
use crate::effects_fireworks::dim;
use crate::effects_more::unit_hash;
use crate::speed::WRAP_SECONDS;
use crate::vec3::Vec3;

/// The length of one loop, in seconds.
const LOOP_S: f32 = 48.0;

/// The loops in each effect cycle. At the default speed 0.25, one loop is 48 s.
const LOOP_RATE: f32 = 1.0 / 12.0;

/// The end time of each scene, in seconds of the loop.
const ENDS: [f32; 12] = [
    8.0, 12.0, 16.0, 20.0, 24.0, 26.0, 29.0, 32.0, 39.0, 40.0, 44.0, 48.0,
];

/// The turns of a spiral around the tree, from the base to the top.
const TURNS: f32 = 2.0;

/// The turns of the chunky spiral bands, from the base to the top.
const CHUNKY_TURNS: f32 = 1.25;

/// The height of the tree, in millimetres.
const TREE_H: f32 = 3000.0;

/// The turns of the spiral rotation in each second of the loop.
const SPIN: f32 = 0.12;

/// The width of the thin white spiral, as a part of one spiral period.
const WHITE_WIDTH: f32 = 0.10;

/// The shimmer steps in each second of the loop.
const SHIMMER_HZ: f32 = 8.0;

const GREEN: Rgb = Rgb::new(0, 255, 30);
const ORANGE: Rgb = Rgb::new(255, 110, 0);
const RED: Rgb = Rgb::new(255, 0, 0);
const CYAN: Rgb = Rgb::new(0, 220, 200);
const INDIGO: Rgb = Rgb::new(60, 0, 220);
const DEEP_BLUE: Rgb = Rgb::new(0, 20, 255);
const BRIGHT_BLUE: Rgb = Rgb::new(0, 70, 255);
const DIM_BLUE: Rgb = Rgb::new(0, 0, 45);

/// Return the time in the loop, from 0 to 48 s. The loop count in one time
/// wrap is a whole number, thus the wrap gives no jump.
fn loop_time(t: f32, params: &Params) -> f32 {
    let loops = libm::roundf(params.speed * LOOP_RATE * WRAP_SECONDS);
    fract(t / WRAP_SECONDS * loops) * LOOP_S
}

/// Return the index of the scene at loop time `s`.
fn scene_at(s: f32) -> usize {
    let mut index = 0;
    while index < ENDS.len() - 1 && s >= ENDS[index] {
        index += 1;
    }
    index
}

/// Return the spiral coordinate of `pos` at loop time `s`, in periods.
/// The coordinate grows with the angle and with the height.
fn spiral_coord(pos: Vec3, s: f32, turns: f32) -> f32 {
    let angle = libm::atan2f(pos.y, pos.x) / TAU;
    angle + pos.z / TREE_H * turns - s * SPIN
}

/// Return the colour of stripe `k` of `n` stripes.
fn stripe_color(k: usize, scene: usize) -> Rgb {
    const THREE: [Rgb; 3] = [GREEN, ORANGE, RED];
    const PAIRS: [[Rgb; 2]; 4] = [
        [GREEN, RED],
        [GREEN, DEEP_BLUE],
        [RED, DEEP_BLUE],
        [ORANGE, DEEP_BLUE],
    ];
    if scene == 0 {
        return THREE[k % 3];
    }
    if scene == 10 {
        return PAIRS[0][k % 2];
    }
    PAIRS[(scene - 3).min(3)][k % 2]
}

/// Return the spiral stripe colour of `pos` in spiral `scene`.
fn stripes(pos: Vec3, s: f32, scene: usize) -> Rgb {
    let (n, turns) = if scene == 0 {
        (3, TURNS)
    } else if scene == 10 {
        (2, CHUNKY_TURNS)
    } else {
        (2, TURNS)
    };
    let u = fract(spiral_coord(pos, s, turns)) * n as f32;
    stripe_color(u as usize, scene)
}

/// Return the shimmer level of the white spiral at `pos` and loop time `s`.
fn shimmer(pos: Vec3, s: f32, params: &Params) -> f32 {
    let step = libm::floorf(s * SHIMMER_HZ) as i32 as u32;
    let hash = mix32(mix32(params.seed, step), position_key(pos));
    0.45 + 0.55 * unit_hash(hash)
}

/// Return a hash key of a position in millimetres.
fn position_key(pos: Vec3) -> u32 {
    let x = mix32(pos.x as i32 as u32, pos.y as i32 as u32);
    mix32(x, pos.z as i32 as u32)
}

/// Return the thin white spiral with shimmer on the dim blue background.
fn white_spiral(pos: Vec3, s: f32, params: &Params) -> Rgb {
    let d = (fract(spiral_coord(pos, s, TURNS)) - 0.5).abs();
    if d > WHITE_WIDTH * 0.5 {
        return DIM_BLUE;
    }
    dim(Rgb::WHITE, shimmer(pos, s, params))
}

/// Return the solid colour of a solid scene.
fn solid_scene(scene: usize) -> Rgb {
    match scene {
        1 => CYAN,
        2 => INDIGO,
        7 => DEEP_BLUE,
        _ => BRIGHT_BLUE,
    }
}

/// The looping megatree light show: 12 scenes with hard cuts in 48 s.
pub fn tree_show(pos: Vec3, t: f32, params: &Params) -> Rgb {
    let s = loop_time(t, params);
    let scene = scene_at(s);
    match scene {
        0 | 3 | 4 | 5 | 6 | 10 => stripes(pos, s, scene),
        8 => white_spiral(pos, s, params),
        9 => Rgb::BLACK,
        _ => solid_scene(scene),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Return the clock time that gives loop time `s` at the default speed.
    /// The wrap of 100 s holds 2 loops, thus the clock runs 50/48 of the loop time.
    fn clock(s: f32) -> f32 {
        s * 50.0 / 48.0
    }

    fn show(pos: Vec3, s: f32) -> Rgb {
        tree_show(pos, clock(s), &Params::default())
    }

    const A: Vec3 = Vec3::new(300.0, -200.0, 500.0);
    const B: Vec3 = Vec3::new(-100.0, 400.0, 2500.0);

    #[test]
    fn loop_time_follows_the_default_speed() {
        let p = Params::default();
        assert!((loop_time(clock(5.0), &p) - 5.0).abs() < 0.01);
        assert!((loop_time(clock(5.0) + 50.0, &p) - 5.0).abs() < 0.01);
        let still = Params { speed: 0.0, ..p };
        assert_eq!(loop_time(30.0, &still), 0.0);
    }

    #[test]
    fn loop_time_has_no_jump_at_the_time_wrap() {
        for speed in [0.01, 0.25, 0.37, 1.0] {
            let p = Params {
                speed,
                ..Params::default()
            };
            let a = loop_time(0.0, &p);
            let b = loop_time(WRAP_SECONDS, &p);
            assert!((a - b).abs() < 0.01, "speed {speed}: {a} {b}");
        }
    }

    #[test]
    fn scene_at_finds_each_scene() {
        let mids = [
            4.0, 10.0, 14.0, 18.0, 22.0, 25.0, 27.5, 30.5, 35.0, 39.5, 42.0, 46.0,
        ];
        for (i, s) in mids.iter().enumerate() {
            assert_eq!(scene_at(*s), i);
        }
        assert_eq!(scene_at(8.0), 1);
        assert_eq!(scene_at(48.0), 11);
    }

    #[test]
    fn solid_scenes_and_blackout_are_uniform() {
        assert_eq!(show(A, 10.0), CYAN);
        assert_eq!(show(B, 14.0), INDIGO);
        assert_eq!(show(A, 30.5), DEEP_BLUE);
        assert_eq!(show(A, 39.5), Rgb::BLACK);
        assert_eq!(show(B, 39.5), Rgb::BLACK);
        assert_eq!(show(B, 46.0), BRIGHT_BLUE);
    }

    /// Return the colours on a vertical line at loop time `s`.
    fn column(s: f32) -> std::vec::Vec<Rgb> {
        (0..60)
            .map(|i| show(Vec3::new(400.0, -300.0, i as f32 * 50.0), s))
            .collect()
    }

    #[test]
    fn the_first_scene_has_green_orange_and_red_stripes() {
        let col = column(4.0);
        assert!(col.contains(&GREEN) && col.contains(&ORANGE) && col.contains(&RED));
    }

    #[test]
    fn two_colour_spirals_use_their_pairs() {
        let only = |s: f32, a: Rgb, b: Rgb| {
            let col = column(s);
            col.contains(&a) && col.contains(&b) && col.iter().all(|c| *c == a || *c == b)
        };
        assert!(only(18.0, GREEN, RED));
        assert!(only(22.0, GREEN, DEEP_BLUE));
        assert!(only(25.0, RED, DEEP_BLUE));
        assert!(only(27.5, ORANGE, DEEP_BLUE));
        assert!(only(42.0, GREEN, RED));
    }

    #[test]
    fn white_spiral_has_white_and_dim_blue_and_shimmers() {
        let mut lit = 0;
        let mut blue = 0;
        let mut changed = false;
        for i in 0..80 {
            let pos = Vec3::new(450.0, -250.0, i as f32 * 37.0);
            let c = show(pos, 35.0);
            if c == DIM_BLUE {
                blue += 1;
            } else {
                lit += 1;
                changed |= show(pos, 35.2) != c;
            }
        }
        assert!(lit > 0 && blue > lit);
        assert!(changed);
    }

    #[test]
    fn chunky_bands_are_wider_than_the_thick_bands() {
        let changes = |s: f32| {
            let mut n = 0;
            let mut last = show(Vec3::new(500.0, 0.0, 0.0), s);
            for i in 1..=300 {
                let c = show(Vec3::new(500.0, 0.0, i as f32 * 10.0), s);
                n += usize::from(c != last);
                last = c;
            }
            n
        };
        assert!(changes(42.0) < changes(18.0));
    }
}
