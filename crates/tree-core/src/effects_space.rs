//! Shared math of the 3D effects: fast sine, 3D noise, the view frame and time.
//!
//! The view frame has X to the right of the viewer, Y towards the viewer and Z
//! up. The angle `textfront` turns the viewer around the tree. All angles are in
//! turns. The code uses `f32` only, because the ESP32 has no `f64` hardware.

use crate::effect::{Params, mix32};
use crate::effects_more::{lerp, smooth, unit_hash};
use crate::speed::WRAP_SECONDS;
use crate::vec3::Vec3;

/// Return the sine of an angle in turns. The error is below 0.002.
pub(crate) fn sin_turns(x: f32) -> f32 {
    let x = x - libm::floorf(x + 0.5);
    let y = 8.0 * x - 16.0 * x * libm::fabsf(x);
    y + 0.225 * (y * libm::fabsf(y) - y)
}

/// Return the cosine of an angle in turns.
pub(crate) fn cos_turns(x: f32) -> f32 {
    sin_turns(x + 0.25)
}

/// Return the phase of a motion with about `rate` turns in each effect cycle.
/// The motion does a whole number of turns before the engine wraps the time.
/// Thus the wrap gives no jump. Speed 0 stops the motion.
pub(crate) fn phase(t: f32, params: &Params, rate: f32) -> f32 {
    let turns = libm::ceilf(params.speed * rate * WRAP_SECONDS - 0.001);
    t / WRAP_SECONDS * turns
}

/// Turn a vector of the view frame around Z. The front moves to the right.
pub(crate) fn turn(v: Vec3, turns: f32) -> Vec3 {
    let (sin, cos) = (sin_turns(turns), cos_turns(turns));
    Vec3::new(v.x * cos + v.y * sin, v.y * cos - v.x * sin, v.z)
}

/// Return the position in the view frame.
pub(crate) fn view(pos: Vec3, params: &Params) -> Vec3 {
    let front = f32::from(params.layout.front_deg) / 360.0;
    turn(Vec3::new(pos.x, -pos.y, pos.z), -front)
}

/// Return the vector with the length 1. A vector near zero stays near zero.
pub(crate) fn unit(v: Vec3) -> Vec3 {
    v * (1.0 / v.length().max(0.001))
}

/// Return the size factor of `scale`. It is 1 at the default of 1000 mm.
pub(crate) fn size(params: &Params) -> f32 {
    (params.scale / 1000.0).clamp(0.25, 4.0)
}

/// Return 1 at the distance 0 and 0 at `width` or more, with a smooth slope.
pub(crate) fn glow(distance: f32, width: f32) -> f32 {
    smooth((1.0 - distance / width).clamp(0.0, 1.0))
}

/// Return smooth 3D value noise from 0 to 1.
pub(crate) fn noise3(seed: u32, p: Vec3) -> f32 {
    let (fx, fy, fz) = (libm::floorf(p.x), libm::floorf(p.y), libm::floorf(p.z));
    let (i, j, k) = (fx as i32, fy as i32, fz as i32);
    let (kx, ky, kz) = (smooth(p.x - fx), smooth(p.y - fy), smooth(p.z - fz));
    let row = |hash: u32, dj: i32| {
        let hash = mix32(hash, j.wrapping_add(dj) as u32);
        let corner = |di: i32| unit_hash(mix32(hash, i.wrapping_add(di) as u32));
        lerp(corner(0), corner(1), kx)
    };
    let layer = |dk: i32| {
        let hash = mix32(seed, k.wrapping_add(dk) as u32);
        lerp(row(hash, 0), row(hash, 1), ky)
    };
    lerp(layer(0), layer(1), kz)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::color::Rgb;
    use crate::effect::EffectFn;
    use crate::effect::tests::tree_positions;
    use std::vec::Vec;

    /// Return the default parameters with this front angle.
    pub(crate) fn front(front_deg: u16) -> Params {
        let mut p = Params::default();
        p.layout.front_deg = front_deg;
        p
    }

    /// Return the colours of all pixels of the test tree.
    pub(crate) fn colours(effect: EffectFn, t: f32, p: &Params) -> Vec<Rgb> {
        let positions = tree_positions();
        positions
            .iter()
            .map(|pos| effect(pos.to_vec3(), t, p))
            .collect()
    }

    /// Return the sum of all channels of all pixels.
    pub(crate) fn light(pixels: &[Rgb]) -> u32 {
        let sum = |c: &Rgb| u32::from(c.r) + u32::from(c.g) + u32::from(c.b);
        pixels.iter().map(sum).sum()
    }

    /// Return the mean difference of a channel between two frames.
    fn difference(a: &[Rgb], b: &[Rgb]) -> f32 {
        let one = |(a, b): (&Rgb, &Rgb)| {
            a.r.abs_diff(b.r) as f32 + a.g.abs_diff(b.g) as f32 + a.b.abs_diff(b.b) as f32
        };
        a.iter().zip(b).map(one).sum::<f32>() / (3 * a.len()) as f32
    }

    /// Check that the effect moves, that speed 0 stops it and that the time
    /// wrap of the engine gives no jump.
    pub(crate) fn check_motion(effect: EffectFn) {
        for speed in [0.01, 0.25, 0.37, 1.0] {
            let p = Params { speed, ..front(0) };
            let start = colours(effect, 0.0, &p);
            let end = colours(effect, WRAP_SECONDS, &p);
            assert!(difference(&start, &end) < 1.0, "jump at speed {speed}");
            let later = colours(effect, 0.37 / speed, &p);
            assert!(difference(&start, &later) > 1.0, "no motion at {speed}");
        }
        let still = Params {
            speed: 0.0,
            ..front(0)
        };
        assert_eq!(colours(effect, 0.0, &still), colours(effect, 9.0, &still));
    }

    /// Check that the front angle turns the picture around the tree.
    pub(crate) fn check_front(effect: EffectFn) {
        for i in 0..60 {
            let (r, z) = (700.0 - i as f32 * 11.0, i as f32 * 50.0);
            let (sin, cos) = (sin_turns(i as f32 * 0.13), cos_turns(i as f32 * 0.13));
            let a = effect(Vec3::new(r * cos, r * sin, z), 1.7, &front(0));
            let b = effect(Vec3::new(-r * sin, r * cos, z), 1.7, &front(90));
            assert!(difference(&[a], &[b]) < 3.0, "{a:?} {b:?}");
        }
    }

    #[test]
    fn the_fast_sine_is_near_the_exact_sine() {
        for i in -300..300 {
            let x = i as f32 / 100.0;
            let exact = libm::sinf(x * core::f32::consts::TAU);
            assert!((sin_turns(x) - exact).abs() < 0.002, "{x}");
        }
        assert!((cos_turns(0.0) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn the_view_frame_follows_the_front_angle() {
        let near = |a: Vec3, b: Vec3| (a - b).length() < 1.0;
        let v = view(Vec3::new(120.0, -300.0, 70.0), &front(0));
        assert!(near(v, Vec3::new(120.0, 300.0, 70.0)));
        let v = view(Vec3::new(300.0, 80.0, 70.0), &front(90));
        assert!(near(v, Vec3::new(80.0, 300.0, 70.0)));
        let right = turn(Vec3::new(0.0, 1.0, 0.0), 0.25);
        assert!((right.x - 1.0).abs() < 0.001);
    }

    #[test]
    fn noise_is_smooth_and_in_range() {
        let at = |x: f32| noise3(5, Vec3::new(x, 0.3 * x, 1.7 - x));
        let mut span = (1.0f32, 0.0f32);
        for i in -500..500 {
            let (a, b) = (at(i as f32 * 0.01), at(i as f32 * 0.01 + 0.01));
            assert!((0.0..=1.0).contains(&a) && (a - b).abs() < 0.06);
            span = (span.0.min(a), span.1.max(a));
        }
        assert!(span.1 - span.0 > 0.5);
        assert_ne!(at(0.5), noise3(6, Vec3::new(0.5, 0.15, 1.2)));
    }

    #[test]
    fn glow_and_size_have_limits() {
        assert_eq!((glow(0.0, 9.0), glow(9.0, 9.0)), (1.0, 0.0));
        assert_eq!(size(&front(0)), 1.0);
        let big = Params {
            scale: 1e9,
            ..front(0)
        };
        assert_eq!(size(&big), 4.0);
        assert_eq!(unit(Vec3::default()), Vec3::default());
    }
}
