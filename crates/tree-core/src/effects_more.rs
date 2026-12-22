//! More effects: `fire`, `snow`, `twinkle`, `aurora`, `sweep` and `candy`.
//!
//! These are pure functions like the effects in `effect`. The random effects use
//! `Params::seed`. Time is an argument.

use core::f32::consts::TAU;

use crate::color::Rgb;
use crate::effect::{Params, blend, fract, mix32, per_scale};
use crate::vec3::Vec3;

/// The flame pattern has this many cells around the tree.
const FIRE_CELLS: i32 = 8;

/// The flame pattern has this many cells in each `scale` of height.
const FIRE_STRETCH: f32 = 2.0;

/// The aurora pattern has this many cells around the tree.
const AURORA_CELLS: i32 = 3;

/// The aurora turns around the tree at this fraction of the speed.
const AURORA_DRIFT: f32 = 0.3;

/// The aurora moves up at this fraction of the speed.
const AURORA_RISE: f32 = 0.5;

/// The width of one snow column, in millimetres.
const SNOW_COLUMN_MM: f32 = 150.0;

/// The height of one snow flake, in millimetres.
const SNOW_FLAKE_MM: f32 = 60.0;

/// A snow flake falls through this many `scale` lengths, then it starts again.
const SNOW_PERIOD: f32 = 4.0;

/// The sweep plane moves through this many `scale` lengths of height.
const SWEEP_SPAN: f32 = 3.5;

/// The sweep plane is this part of `scale` thick on each side.
const SWEEP_THICKNESS: f32 = 0.25;

/// The tree has this many red stripes and this many white stripes around it.
const CANDY_STRIPES: f32 = 4.0;

const CANDY_RED: Rgb = Rgb::new(255, 0, 0);

/// Return a number from 0 to 1 (not 1) for a hash.
pub(crate) fn unit_hash(hash: u32) -> f32 {
    (hash >> 8) as f32 / 16_777_216.0
}

/// Return a hash of the seed and the position.
pub(crate) fn position_hash(pos: Vec3, seed: u32) -> u32 {
    let hash = mix32(seed, pos.x as i32 as u32);
    let hash = mix32(hash, pos.y as i32 as u32);
    mix32(hash, pos.z as i32 as u32)
}

/// Return a number from 0 to 1 for a lattice point.
fn lattice(seed: u32, i: i32, j: i32) -> f32 {
    unit_hash(mix32(mix32(seed, i as u32), j as u32))
}

/// Ease a number from 0 to 1. The slope is zero at both ends.
pub(crate) fn smooth(f: f32) -> f32 {
    f * f * (3.0 - 2.0 * f)
}

pub(crate) fn lerp(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}

/// Return a wave from 0 up to 1 and back to 0 in each cycle of `x`.
pub(crate) fn triangle(x: f32) -> f32 {
    1.0 - libm::fabsf(2.0 * fract(x) - 1.0)
}

/// Return smooth value noise from 0 to 1. The lattice repeats after `cells` in `u`.
/// Thus `u` can go around a circle without a seam.
fn noise2(seed: u32, u: f32, v: f32, cells: i32) -> f32 {
    let (fu, fv) = (libm::floorf(u), libm::floorf(v));
    let (i, j) = (fu as i32, fv as i32);
    let corner = |di: i32, dj: i32| {
        lattice(
            seed,
            i.wrapping_add(di).rem_euclid(cells),
            j.wrapping_add(dj),
        )
    };
    let (ku, kv) = (smooth(u - fu), smooth(v - fv));
    lerp(
        lerp(corner(0, 0), corner(1, 0), ku),
        lerp(corner(0, 1), corner(1, 1), ku),
        kv,
    )
}

/// Return the angle around the Z axis in turns, from -0.5 to 0.5.
fn turns(pos: Vec3) -> f32 {
    libm::atan2f(pos.y, pos.x) / TAU
}

/// Flames of colour A rise along Z on a background of colour B. Flames are
/// `scale` / 2 tall. They rise `scale` of height in each cycle.
pub fn fire(pos: Vec3, t: f32, params: &Params) -> Rgb {
    let u = turns(pos) * FIRE_CELLS as f32;
    let v = FIRE_STRETCH * (per_scale(pos.z, params) - t * params.speed);
    let heat = noise2(params.seed, u, v, FIRE_CELLS);
    blend(params.color_b, params.color_a, heat * heat)
}

/// Flakes of colour A fall on a background of colour B. Each column of the tree
/// has one flake. A flake falls `scale` * 4 in each cycle.
pub fn snow(pos: Vec3, t: f32, params: &Params) -> Rgb {
    let column = |v: f32| libm::floorf(v / SNOW_COLUMN_MM) as i32 as u32;
    let offset = unit_hash(mix32(mix32(params.seed, column(pos.x)), column(pos.y)));
    let period = params.scale.max(1.0) * SNOW_PERIOD;
    let depth = fract(pos.z / period + t * params.speed - offset);
    if depth * period < SNOW_FLAKE_MM {
        params.color_a
    } else {
        params.color_b
    }
}

/// Each pixel fades between colour B and colour A. The seed and the position
/// decide the phase and the rate of the pixel.
pub fn twinkle(pos: Vec3, t: f32, params: &Params) -> Rgb {
    let hash = position_hash(pos, params.seed);
    let rate = 0.5 + unit_hash(mix32(hash, 1));
    let wave = triangle(unit_hash(hash) + t * params.speed * rate);
    blend(params.color_b, params.color_a, wave * wave * wave)
}

/// Smooth noise along Z and around the tree. The colour moves between colour B
/// and colour A. The pattern is about `scale` tall. It drifts and rises with time.
pub fn aurora(pos: Vec3, t: f32, params: &Params) -> Rgb {
    let drift = t * params.speed * AURORA_DRIFT;
    let u = turns(pos) * AURORA_CELLS as f32 + drift;
    let v = per_scale(pos.z, params) + t * params.speed * AURORA_RISE;
    blend(
        params.color_b,
        params.color_a,
        noise2(params.seed, u, v, AURORA_CELLS),
    )
}

/// A horizontal plane of colour A moves up and down. It is `scale` / 4 thick on
/// each side. The plane moves through 3.5 * `scale` of height. Away from the
/// plane the colour is colour B.
pub fn sweep(pos: Vec3, t: f32, params: &Params) -> Rgb {
    let scale = params.scale.max(1.0);
    let plane = triangle(t * params.speed) * SWEEP_SPAN * scale;
    let closeness = 1.0 - libm::fabsf(pos.z - plane) / (scale * SWEEP_THICKNESS);
    blend(params.color_b, params.color_a, closeness)
}

/// Red and white stripes go around the tree like a spiral. At one angle, the
/// pattern repeats in each `scale` of height. One stripe goes once around the
/// tree in 4 * `scale` of height. The colours A and B are not used.
pub fn candy(pos: Vec3, t: f32, params: &Params) -> Rgb {
    let phase = turns(pos) * CANDY_STRIPES + per_scale(pos.z, params) - t * params.speed;
    if fract(phase) < 0.5 {
        CANDY_RED
    } else {
        Rgb::WHITE
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effect::tests::{A, B, between, golden, params};
    use crate::effect::{EFFECTS, EffectFn};
    use proptest::prelude::*;

    fn at(effect: EffectFn, x: f32, y: f32, z: f32, t: f32) -> Rgb {
        effect(Vec3::new(x, y, z), t, &params())
    }

    fn close(a: Rgb, b: Rgb) -> bool {
        let near = |x: u8, y: u8| x.abs_diff(y) <= 1;
        near(a.r, b.r) && near(a.g, b.g) && near(a.b, b.b)
    }

    fn steps(effect: EffectFn, f: impl Fn(f32) -> (f32, f32, f32, f32)) -> std::vec::Vec<Rgb> {
        (0..400)
            .map(|i| {
                let (x, y, z, t) = f(i as f32);
                at(effect, x, y, z, t)
            })
            .collect()
    }

    #[test]
    fn helpers() {
        assert_eq!(unit_hash(0), 0.0);
        assert!(unit_hash(u32::MAX) < 1.0);
        assert_eq!(smooth(0.0), 0.0);
        assert_eq!(smooth(0.5), 0.5);
        assert_eq!(smooth(1.0), 1.0);
        assert_eq!(lerp(2.0, 4.0, 0.25), 2.5);
        assert_eq!(triangle(0.0), 0.0);
        assert_eq!(triangle(0.25), 0.5);
        assert_eq!(triangle(0.5), 1.0);
        assert_eq!(triangle(1.75), 0.5);
        assert_eq!(turns(Vec3::new(1.0, 0.0, 9.0)), 0.0);
        assert_eq!(turns(Vec3::new(-1.0, 0.0, 9.0)), 0.5);
    }

    #[test]
    fn noise_is_exact_at_lattice_points_and_wraps() {
        assert_eq!(noise2(3, 2.0, 5.0, 8), lattice(3, 2, 5));
        assert_eq!(noise2(3, -8.0, 5.0, 8), noise2(3, 0.0, 5.0, 8));
        assert_eq!(noise2(3, 7.5, 1.5, 8), noise2(3, -0.5, 1.5, 8));
        assert_eq!(noise2(3, 0.5, 0.5, 4), noise2(3, 0.5, 0.5, 4));
        assert_ne!(noise2(3, 0.5, 0.5, 4), noise2(4, 0.5, 0.5, 4));
        let _ = noise2(1, f32::MAX, f32::MIN, 3);
    }

    #[test]
    fn fire_table() {
        assert_eq!(
            at(fire, 1000.0, 0.0, 0.0, 0.0),
            blend(B, A, lattice(7, 0, 0).powi(2))
        );
        assert!(close(
            at(fire, 1000.0, 0.0, 0.0, 0.0),
            at(fire, 1000.0, 0.0, 500.0, 0.5)
        ));
        assert!(close(
            at(fire, 300.0, 400.0, 250.0, 2.0),
            at(fire, 300.0, 400.0, 750.0, 2.5)
        ));
        let flicker = steps(fire, |i| (300.0, 400.0, 250.0, i / 50.0));
        assert!(flicker.iter().any(|c| *c != flicker[0]));
    }

    #[test]
    fn snow_table() {
        let flake = |z: f32, t: f32| at(snow, 10.0, 10.0, z, t) == A;
        let lit: std::vec::Vec<f32> = (0..400)
            .map(|i| i as f32 * 10.0)
            .filter(|z| flake(*z, 0.0))
            .collect();
        assert!((5..=7).contains(&lit.len()), "lit: {lit:?}");
        assert!(lit.windows(2).all(|w| w[1] - w[0] == 10.0));
        let fallen: std::vec::Vec<f32> = lit.iter().map(|z| z - 200.0).collect();
        for z in (0..400).map(|i| i as f32 * 10.0) {
            assert_eq!(flake(z, 0.05), fallen.contains(&z), "z {z}");
        }
        assert_eq!(
            at(snow, 10.0, 10.0, 0.0, 0.0),
            at(snow, 10.0, 10.0, 4000.0, 0.0)
        );
    }

    #[test]
    fn snow_columns_differ_and_the_seed_matters() {
        let first_lit = |seed: u32| {
            let p = Params { seed, ..params() };
            (0..40)
                .map(|i| {
                    (0..400).position(|k| {
                        snow(Vec3::new(i as f32 * 150.0, 0.0, k as f32 * 10.0), 0.0, &p) == A
                    })
                })
                .collect::<std::vec::Vec<_>>()
        };
        assert_eq!(first_lit(1), first_lit(1));
        assert_ne!(first_lit(1), first_lit(2));
        assert!(first_lit(1).iter().all(Option::is_some));
        assert!(first_lit(1).windows(2).any(|w| w[0] != w[1]));
    }

    #[test]
    fn snow_is_sparse_on_the_tree() {
        let count = crate::effect::tests::lit_count(snow);
        assert!((5..=100).contains(&count), "lit pixels: {count}");
    }

    #[test]
    fn twinkle_pixels_fade_and_differ() {
        let one = steps(twinkle, |i| (100.0, 200.0, 300.0, i / 100.0));
        assert!(one.iter().any(|c| *c == B || close(*c, B)));
        assert!(one.iter().any(|c| c.r > 150));
        let first = |x: f32| at(twinkle, x, 0.0, 0.0, 0.0);
        assert_eq!(first(5.0), first(5.0));
        assert!((0..50).any(|x| first(x as f32) != first(0.0)));
    }

    #[test]
    fn twinkle_table() {
        // The pixel is dark at the start of its cycle and bright at the middle.
        let hash = position_hash(Vec3::new(100.0, 200.0, 300.0), 7);
        let (phase, rate) = (unit_hash(hash), 0.5 + unit_hash(mix32(hash, 1)));
        let when = |cycle: f32| (cycle - phase) / rate;
        assert!(close(at(twinkle, 100.0, 200.0, 300.0, when(1.0)), B));
        assert!(close(at(twinkle, 100.0, 200.0, 300.0, when(1.5)), A));
        assert!(close(at(twinkle, 100.0, 200.0, 300.0, when(2.0)), B));
        let other = Params {
            seed: 8,
            ..params()
        };
        let pos = Vec3::new(100.0, 200.0, 300.0);
        assert_ne!(twinkle(pos, when(1.5), &other), A);
    }

    #[test]
    fn aurora_is_smooth_and_has_no_seam() {
        let line = steps(aurora, |i| (1000.0, 0.0, i * 10.0, 0.5));
        assert!(line.windows(2).all(|w| w[0].r.abs_diff(w[1].r) <= 8));
        assert!(
            line.iter().map(|c| c.r).max() > Some(150) && line.iter().map(|c| c.r).min() < Some(50)
        );
        assert!(close(
            at(aurora, -1000.0, 1.0, 700.0, 1.0),
            at(aurora, -1000.0, -1.0, 700.0, 1.0)
        ));
        assert_ne!(
            at(aurora, 1000.0, 0.0, 700.0, 0.0),
            at(aurora, 1000.0, 0.0, 700.0, 1.0)
        );
    }

    #[test]
    fn sweep_table() {
        assert_eq!(at(sweep, 5.0, 5.0, 0.0, 0.0), A);
        assert_eq!(at(sweep, 0.0, 0.0, 125.0, 0.0), Rgb::new(100, 50, 50));
        assert_eq!(at(sweep, 0.0, 0.0, 250.0, 0.0), B);
        assert_eq!(at(sweep, 0.0, 0.0, 1750.0, 0.25), A);
        assert_eq!(at(sweep, 0.0, 0.0, 3500.0, 0.5), A);
        assert_eq!(at(sweep, 0.0, 0.0, 1750.0, 0.75), A);
        assert_eq!(at(sweep, 0.0, 0.0, 3500.0, 0.0), B);
    }

    #[test]
    fn candy_table() {
        let white = Rgb::WHITE;
        assert_eq!(at(candy, 1000.0, 0.0, 0.0, 0.0), CANDY_RED);
        assert_eq!(at(candy, 1000.0, 0.0, 500.0, 0.0), white);
        assert_eq!(at(candy, 1000.0, 0.0, 0.0, 0.25), white);
        assert_eq!(at(candy, 1000.0, 0.0, 0.0, 0.75), CANDY_RED);
        assert_eq!(at(candy, 1000.0, 0.0, 1000.0, 0.0), CANDY_RED);
        assert_eq!(at(candy, 0.0, 1000.0, 100.0, 0.0), CANDY_RED);
        assert_eq!(at(candy, -1000.0, 1.0, 100.0, 0.0), CANDY_RED);
    }

    #[test]
    fn new_effects_are_in_the_table() {
        for name in ["fire", "snow", "twinkle", "aurora", "sweep", "candy"] {
            assert!(EFFECTS.iter().any(|e| e.name == name), "{name}");
        }
    }

    proptest! {
        #[test]
        fn new_effects_give_valid_output(
            x in any::<i16>(), y in any::<i16>(), z in any::<i16>(),
            t in 0.0f32..100_000.0, speed in -10.0f32..10.0, scale in 1.0f32..10_000.0,
            seed in any::<u32>(),
        ) {
            let p = Params { speed, scale, seed, ..params() };
            let pos = crate::frame::PixelPos::new(x, y, z).to_vec3();
            for effect in [fire, twinkle, aurora, sweep] {
                prop_assert!(between(effect(pos, t, &p), A, B));
            }
            let s = snow(pos, t, &p);
            prop_assert!(s == A || s == B);
            let c = candy(pos, t, &p);
            prop_assert!(c == CANDY_RED || c == Rgb::WHITE);
        }
    }

    #[test]
    fn golden_hash_fire() {
        assert_eq!(golden(fire), 11426348268236193443);
    }

    #[test]
    fn golden_hash_snow() {
        assert_eq!(golden(snow), 12376399755671075045);
    }

    #[test]
    fn golden_hash_twinkle() {
        assert_eq!(golden(twinkle), 16478630388339053484);
    }

    #[test]
    fn golden_hash_aurora() {
        assert_eq!(golden(aurora), 679472840428239439);
    }

    #[test]
    fn golden_hash_sweep() {
        assert_eq!(golden(sweep), 15266803033506676315);
    }

    #[test]
    fn golden_hash_candy() {
        assert_eq!(golden(candy), 10645269202636503583);
    }
}
