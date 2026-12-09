//! The maths of the built-in functions. Pixelblaze has the same names.

use core::f32::consts::TAU;

/// The part of `v` after the decimal point. It is 0 to 1, also for negative values.
pub fn frac(v: f32) -> f32 {
    v - libm::floorf(v)
}

/// `a` modulo `b` with the sign of `b`. A zero `b` gives 0.
pub fn modulo(a: f32, b: f32) -> f32 {
    if b == 0.0 {
        return 0.0;
    }
    a - b * libm::floorf(a / b)
}

/// A sine wave from 0 to 1. One cycle for each unit of `v`. `wave(0)` is 0.5.
pub fn wave(v: f32) -> f32 {
    (1.0 + libm::sinf(v * TAU)) / 2.0
}

/// A triangle wave from 0 to 1. `triangle(0)` is 0, `triangle(0.5)` is 1.
pub fn triangle(v: f32) -> f32 {
    1.0 - libm::fabsf(2.0 * frac(v) - 1.0)
}

/// A square wave: 1 for the first `duty` part of each cycle, else 0.
pub fn square(v: f32, duty: f32) -> f32 {
    f32::from(u8::from(frac(v) < duty))
}

/// A hash of one lattice point, from 0 to 1.
fn hash(x: i32, y: i32, z: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x8DA6_B343)
        ^ (y as u32).wrapping_mul(0xD816_3841)
        ^ (z as u32).wrapping_mul(0xCB1A_B31F);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    (h >> 8) as f32 / (1u32 << 24) as f32
}

/// The smooth step from 0 to 1.
fn smooth(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// The lattice cell and the smooth place in the cell of one coordinate.
fn cell(v: f32) -> (i32, f32) {
    let v = if v.is_finite() { v } else { 0.0 };
    let floor = libm::floorf(v);
    (floor as i32, smooth(v - floor))
}

/// The noise on one face of a lattice cell (fixed `z`).
fn face(x: (i32, f32), y: (i32, f32), z: i32) -> f32 {
    let x1 = x.0.wrapping_add(1);
    let row = |dy: i32| {
        let y = y.0.wrapping_add(dy);
        lerp(hash(x.0, y, z), hash(x1, y, z), x.1)
    };
    lerp(row(0), row(1), y.1)
}

/// Smooth 3D value noise from 0 to 1. Close points give close values.
/// Values that are not numbers give the noise of the lattice point 0.
pub fn noise(a: [f32; 3]) -> f32 {
    let [x, y, z] = a.map(cell);
    lerp(face(x, y, z.0), face(x, y, z.0.wrapping_add(1)), z.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    #[test]
    fn waves_have_the_pixelblaze_shape() {
        assert!(near(wave(0.0), 0.5) && near(wave(0.25), 1.0) && near(wave(0.75), 0.0));
        assert!(near(triangle(0.0), 0.0) && near(triangle(0.5), 1.0) && near(triangle(1.25), 0.5));
        assert_eq!(
            (square(0.2, 0.5), square(0.7, 0.5), square(-0.1, 0.5)),
            (1.0, 0.0, 0.0)
        );
        assert!(near(frac(-0.25), 0.75) && near(frac(2.5), 0.5));
    }

    #[test]
    fn modulo_has_the_sign_of_the_divisor() {
        assert!(near(modulo(5.5, 2.0), 1.5) && near(modulo(-1.0, 3.0), 2.0));
        assert_eq!(modulo(3.0, 0.0), 0.0);
    }

    #[test]
    fn noise_is_smooth_and_repeatable() {
        let a = noise([1.3, 2.7, 0.2]);
        assert_eq!(a, noise([1.3, 2.7, 0.2]));
        assert!(near(noise([1.3001, 2.7, 0.2]), a));
        assert_ne!(noise([5.5, 0.5, 0.5]), noise([0.5, 5.5, 0.5]));
        assert_eq!(noise([2.0, 3.0, 4.0]), hash(2, 3, 4));
    }

    proptest! {
        #[test]
        fn noise_stays_between_0_and_1(x in -1e6f32..1e6, y in -1e3f32..1e3, z in any::<f32>()) {
            let n = noise([x, y, z]);
            prop_assert!((0.0..=1.0).contains(&n));
        }
    }
}
