//! Dynamic 3D effects: `lava_lamp`, `tornado` and `bouncing_balls`.
//!
//! `lava_lamp` renders a 3D metaball field of drifting, merging blobs.
//! `tornado` spins a bright 3D funnel pulling rising sparkles upward.
//! `bouncing_balls` bounces three 3D shaded spheres inside the cone with trails.

use core::f32::consts::TAU;

use crate::color::Rgb;
use crate::effect::{Params, blend, fract, mix32};
use crate::effects_fireworks::{add, dim};
use crate::effects_more::{smooth, unit_hash};
use crate::effects_space::{cos_turns, glow, phase, sin_turns, size, view};
use crate::vec3::Vec3;

/// The height of the tree, in millimetres.
const TREE_H: f32 = 3000.0;

/// The cone half-width at the base, in millimetres.
const BASE_R: f32 = 680.0;

/// One metaball of `lava_lamp`: vertical rate, horizontal rate, phase, radius (mm).
const BLOBS: [(f32, f32, f32, f32); 5] = [
    (0.16, 0.12, 0.00, 240.0),
    (0.20, 0.16, 0.21, 220.0),
    (0.24, 0.20, 0.47, 210.0),
    (0.12, 0.24, 0.68, 235.0),
    (0.28, 0.16, 0.85, 200.0),
];

/// One ball of `bouncing_balls`: bounce rate, horizontal rate, phase, colour.
const BALLS: [(f32, f32, f32, Rgb); 3] = [
    (0.80, 0.28, 0.00, Rgb::new(255, 55, 25)),
    (0.96, 0.36, 0.33, Rgb::new(25, 220, 255)),
    (0.68, 0.24, 0.67, Rgb::new(150, 255, 35)),
];

/// The light direction for the 3D shaded bouncing balls.
const BALL_LIGHT: Vec3 = Vec3::new(-0.45, 0.85, 0.25);

/// Return `true` when the user kept the default white and black colours.
fn uses_default(params: &Params) -> bool {
    params.color_a == Rgb::WHITE && params.color_b == Rgb::BLACK
}

/// Return the cone radius at height `z`, in millimetres.
fn cone_radius(z: f32) -> f32 {
    let h = (z / TREE_H).clamp(0.0, 1.0);
    BASE_R * (1.0 - 0.90 * h)
}

/// Return the 3D position of metaball `i` at time `t`.
fn blob_pos(i: usize, t: f32, params: &Params) -> Vec3 {
    let (vz, vh, off, _) = BLOBS[i];
    let s = unit_hash(mix32(params.seed, i as u32));
    let pz = phase(t, params, vz) + off + s;
    let ph = phase(t, params, vh) + off * 1.7 + s * 0.5;
    let z = 1280.0 + 980.0 * sin_turns(pz);
    let r = cone_radius(z) * 0.78;
    Vec3::new(r * cos_turns(ph), r * sin_turns(ph), z)
}

/// Return the metaball field strength at `v`.
fn metaball_field(v: Vec3, t: f32, params: &Params) -> f32 {
    let scale = size(params).clamp(0.5, 2.0);
    let mut sum = 0.0;
    for (i, &(_, _, _, r0)) in BLOBS.iter().enumerate() {
        let r = r0 * scale;
        let d = v - blob_pos(i, t, params);
        sum += (r * r) / (d.dot(d) + 2500.0);
    }
    sum
}

/// 3D lava lamp: five soft metaball blobs drift and merge inside the cone.
pub fn lava_lamp(pos: Vec3, t: f32, params: &Params) -> Rgb {
    let v = view(pos, params);
    let field = metaball_field(v, t, params);
    let (bg, mid, hot) = if uses_default(params) {
        (
            Rgb::new(22, 4, 28),
            Rgb::new(255, 65, 15),
            Rgb::new(255, 225, 70),
        )
    } else {
        (
            params.color_b,
            params.color_a,
            blend(params.color_a, Rgb::WHITE, 0.55),
        )
    };
    let blob = smooth(((field - 0.76) / 0.45).clamp(0.0, 1.0));
    let core = smooth(((field - 1.35) / 0.65).clamp(0.0, 1.0));
    blend(blend(bg, mid, blob), hot, core)
}

/// Return the sparkle brightness of rising debris inside `tornado`.
fn debris_spark(v: Vec3, t: f32, params: &Params) -> f32 {
    let rise = phase(t, params, 0.80) * TREE_H;
    let swirl = phase(t, params, 1.60);
    let angle = fract(libm::atan2f(v.y, v.x) / TAU - swirl);
    let sector = (angle * 16.0) as u32;
    let band = (libm::floorf((v.z - rise) / 150.0) as i32).rem_euclid(20) as u32;
    let hash = mix32(mix32(params.seed, sector), band);
    if !hash.is_multiple_of(11) {
        return 0.0;
    }
    let within = fract((v.z - rise) / 150.0);
    glow((within - 0.5).abs(), 0.45)
}

/// 3D tornado: bright spinning vortex funnel pulling rising sparkles upward.
pub fn tornado(pos: Vec3, t: f32, params: &Params) -> Rgb {
    let v = view(pos, params);
    let pitch = 720.0 * size(params).clamp(0.4, 2.5);
    let spin = phase(t, params, 1.60);
    let angle = libm::atan2f(v.y, v.x) / TAU;
    let twist = fract(angle * 2.0 + v.z / pitch - spin * 2.0);
    let arm = glow((twist - 0.5).abs(), 0.24);
    let top_cloud = 0.35 * smooth(((v.z - 2200.0) / 800.0).clamp(0.0, 1.0));
    let funnel =
        (arm * (0.55 + 0.45 * (1.0 - (v.z / TREE_H).clamp(0.0, 1.0))) + top_cloud).min(1.0);
    let spark = debris_spark(v, t, params);
    let vortex_col = if uses_default(params) {
        Rgb::new(70, 215, 255)
    } else {
        params.color_a
    };
    let body = blend(params.color_b, vortex_col, funnel);
    add(body, dim(Rgb::new(255, 245, 210), spark))
}

/// Return a triangle wave from -1 to 1 with period 1.
fn tri_wave(x: f32) -> f32 {
    1.0 - 4.0 * (fract(x) - 0.5).abs()
}

/// Return the `(x, z)` centre of bouncing ball `i` at time `t`.
fn ball_center(i: usize, t: f32, params: &Params, radius: f32) -> (f32, f32) {
    let (vb, vx, off, _) = BALLS[i];
    let s = unit_hash(mix32(params.seed, i as u32));
    let u = fract(phase(t, params, vb) + off + s);
    let arc = 1.0 - (2.0 * u - 1.0) * (2.0 * u - 1.0);
    let z = radius + (1850.0 - radius) * arc;
    let max_x = (cone_radius(z) - radius * 0.7).max(40.0);
    let x = max_x * tri_wave(phase(t, params, vx) + off * 1.3 + s);
    (x, z)
}

/// Return the shaded colour of one bouncing ball at `(bx, bz)` and `radius`.
fn shade_ball(v: Vec3, bx: f32, bz: f32, radius: f32, color: Rgb) -> Rgb {
    let u = (v.x - bx) / radius;
    let w = (v.z - bz) / radius;
    let d2 = u * u + w * w;
    if d2 >= 1.0 {
        return Rgb::BLACK;
    }
    let ny = libm::sqrtf((1.0 - d2).max(0.0));
    let n = Vec3::new(u, ny, w);
    let diff = 0.20 + 0.80 * n.dot(BALL_LIGHT).max(0.0);
    let spec = smooth(((n.dot(BALL_LIGHT) - 0.82) / 0.18).clamp(0.0, 1.0));
    let edge = smooth(((1.0 - d2) / 0.20).clamp(0.0, 1.0));
    let lit = blend(dim(color, diff), Rgb::WHITE, 0.55 * spec);
    dim(lit, edge)
}

/// Return the fading trail glow of ball `i` behind its current position.
fn ball_trail(v: Vec3, i: usize, t: f32, params: &Params, radius: f32) -> Rgb {
    let color = BALLS[i].3;
    let mut out = Rgb::BLACK;
    for step in 1..=2 {
        let dt = step as f32 * 0.09;
        let (tx, tz) = ball_center(i, t - dt, params, radius);
        let (dx, dz) = (v.x - tx, v.z - tz);
        let d = libm::sqrtf(dx * dx + dz * dz);
        let w = glow(d, radius * (0.92 - step as f32 * 0.22)) * (0.45 / step as f32);
        out = add(out, dim(color, w));
    }
    out
}

/// Bouncing 3D balls: three shaded spheres bounce inside the cone with fading trails.
pub fn bouncing_balls(pos: Vec3, t: f32, params: &Params) -> Rgb {
    let v = view(pos, params);
    let radius = 245.0 * size(params).clamp(0.5, 1.8);
    let mut sum = params.color_b;
    for (i, &(_, _, _, color)) in BALLS.iter().enumerate() {
        let (bx, bz) = ball_center(i, t, params, radius);
        let trail = ball_trail(v, i, t, params, radius);
        let ball = shade_ball(v, bx, bz, radius, color);
        sum = add(sum, add(trail, ball));
    }
    if v.y < 0.0 {
        return dim(sum, 0.10);
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effects_space::tests::{check_front, check_motion, colours, front, light};

    #[test]
    fn all_fluid_effects_move_and_wrap_cleanly() {
        check_motion(lava_lamp);
        check_motion(tornado);
        check_motion(bouncing_balls);
    }

    #[test]
    fn all_fluid_effects_follow_the_front_angle() {
        check_front(lava_lamp);
        check_front(tornado);
        check_front(bouncing_balls);
    }

    #[test]
    fn lava_lamp_lights_blobs_and_uses_custom_colours() {
        let p = front(0);
        assert!(light(&colours(lava_lamp, 0.0, &p)) > 1000);
        let custom = Params {
            color_a: Rgb::new(0, 200, 255),
            color_b: Rgb::new(0, 10, 30),
            ..p
        };
        assert!(light(&colours(lava_lamp, 2.0, &custom)) > 1000);
    }

    #[test]
    fn tornado_lights_funnel_and_sparks_with_custom_colour() {
        let p = front(0);
        assert!(light(&colours(tornado, 1.0, &p)) > 1000);
        let custom = Params {
            color_a: Rgb::new(255, 80, 0),
            ..p
        };
        assert!(light(&colours(tornado, 1.0, &custom)) > 1000);
    }

    #[test]
    fn bouncing_balls_are_brighter_on_the_front_and_stay_in_cone() {
        let p = front(0);
        let radius = 215.0;
        for i in 0..BALLS.len() {
            let (bx, bz) = ball_center(i, 1.5, &p, radius);
            assert!(bx.abs() <= cone_radius(bz));
            assert!(bz >= radius && bz <= 1900.0);
        }
        let (bx, bz) = ball_center(0, 0.0, &p, radius);
        let front_px = bouncing_balls(Vec3::new(bx, -400.0, bz), 0.0, &p);
        let back_px = bouncing_balls(Vec3::new(bx, 400.0, bz), 0.0, &p);
        assert!(light(&[front_px]) > light(&[back_px]) * 5);
    }
}
