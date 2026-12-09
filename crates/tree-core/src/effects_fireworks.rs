//! The `fireworks` effect for New Year's Eve.
//!
//! The effect is a pure function. Several rocket lanes run at the same time.
//! Each lane has its own time slot. A hash of the seed, the lane and the slot
//! gives the rocket: the azimuth, the burst height, the burst radius and the
//! hue. A rocket rises up the tree as a bright dot. Then it bursts into a shell
//! that grows, fades and falls a little. Sparks of colour A follow the shell.
//! Colour B is the sky. Time is an argument. The effect has no state.

use core::f32::consts::TAU;

use crate::color::{Hsv, Rgb, hsv_to_rgb};
use crate::effect::{Params, blend, fract, mix32};
use crate::effects_more::{position_hash, unit_hash};
use crate::vec3::Vec3;

/// The number of rockets in the air at the same time.
const LANES: u32 = 5;

/// A lane starts a new rocket in each cycle. The rise is this part of a cycle.
const RISE_PART: f32 = 0.35;

/// The lowest burst height, in millimetres.
const BURST_MIN_Z: f32 = 1300.0;

/// The burst height is this much higher at most, in millimetres.
const BURST_Z_SPAN: f32 = 1000.0;

/// The smallest final radius of a burst, in millimetres.
const BURST_MIN_RADIUS: f32 = 450.0;

/// The final radius is this much bigger at most, in millimetres.
const BURST_RADIUS_SPAN: f32 = 350.0;

/// The radius of the tree at the base, in millimetres.
const TREE_BASE_RADIUS: f32 = 700.0;

/// The height of the tree, in millimetres.
const TREE_HEIGHT: f32 = 3000.0;

/// The shell is this thick on each side, in millimetres.
const SHELL_MM: f32 = 130.0;

/// The rising rocket is this wide on each side, in millimetres.
const DOT_MM: f32 = 160.0;

/// The burst falls this far in its life, in millimetres.
const GRAVITY_MM: f32 = 300.0;

/// The spark pattern changes this many times in each cycle.
const CRACKLE_STEPS: f32 = 40.0;

/// One pixel in this many has a spark.
const CRACKLE_ODDS: u32 = 16;

/// The colour of the rising rocket.
const ROCKET_COLOR: Rgb = Rgb::new(255, 190, 100);

/// One rocket. The fields come from a hash.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Rocket {
    /// The angle around the tree in radians.
    azimuth: f32,
    /// The burst height in millimetres.
    top: f32,
    /// The final radius of the burst in millimetres.
    radius: f32,
    /// The hue of the burst in turns.
    hue: f32,
    /// The hash of the rocket. It seeds the sparks.
    hash: u32,
}

/// Return the rocket of a lane in a time slot.
fn rocket(seed: u32, lane: u32, slot: i32) -> Rocket {
    let hash = mix32(mix32(mix32(seed, 0xF1E0), lane), slot as u32);
    let part = |salt: u32| unit_hash(mix32(hash, salt));
    Rocket {
        azimuth: TAU * part(0),
        top: BURST_MIN_Z + BURST_Z_SPAN * part(1),
        radius: BURST_MIN_RADIUS + BURST_RADIUS_SPAN * part(2),
        hue: part(3),
        hash,
    }
}

/// Return the point on the cone of the tree at this azimuth and height.
fn on_tree(azimuth: f32, z: f32) -> Vec3 {
    let radius = TREE_BASE_RADIUS * (1.0 - z / TREE_HEIGHT).max(0.0);
    Vec3::new(
        radius * libm::cosf(azimuth),
        radius * libm::sinf(azimuth),
        z,
    )
}

/// Return the start offset of a lane in cycles. The lanes start one after the
/// other, with a small random shift for each lane.
fn lane_offset(seed: u32, lane: u32) -> f32 {
    let shift = unit_hash(mix32(mix32(seed, 0xBEEF), lane));
    (lane as f32 + 0.6 * shift) / LANES as f32
}

/// Add two colours. A channel stops at 255.
fn add(a: Rgb, b: Rgb) -> Rgb {
    Rgb::new(
        a.r.saturating_add(b.r),
        a.g.saturating_add(b.g),
        a.b.saturating_add(b.b),
    )
}

/// Return `color` at the part `k` of its brightness.
fn dim(color: Rgb, k: f32) -> Rgb {
    blend(Rgb::BLACK, color, k)
}

/// Return the light of a rising rocket. `u` is the part of the rise, 0 to 1.
fn rise_light(rocket: &Rocket, pos: Vec3, u: f32) -> Rgb {
    let slow_down = 1.0 - (1.0 - u) * (1.0 - u);
    let dot = on_tree(rocket.azimuth, rocket.top * slow_down);
    dim(ROCKET_COLOR, 1.0 - (pos - dot).length() / DOT_MM)
}

/// Return the radius, the brightness and the white flash of a burst at the part
/// `q`. The shell grows fast at first. The brightness drops late. The flash
/// drops fast.
fn burst_shape(rocket: &Rocket, q: f32) -> (f32, f32, f32) {
    let slow = (1.0 - q) * (1.0 - q);
    (rocket.radius * (1.0 - slow), 1.0 - q * q, slow * slow)
}

/// Return the light of a burst. `q` is the part of the burst, 0 to 1.
fn burst_light(rocket: &Rocket, pos: Vec3, q: f32, step: f32, color_a: Rgb) -> Rgb {
    let (radius, fade, flash) = burst_shape(rocket, q);
    let drop = Vec3::new(0.0, 0.0, GRAVITY_MM * q * q);
    let distance = (pos - (on_tree(rocket.azimuth, rocket.top) - drop)).length();
    let shell = 1.0 - libm::fabsf(distance - radius) / SHELL_MM;
    let hue = hsv_to_rgb(Hsv::new(rocket.hue, 1.0, 1.0));
    let body = dim(blend(hue, Rgb::WHITE, flash), shell * fade);
    add(
        body,
        crackle(
            rocket,
            pos,
            step,
            distance < radius + SHELL_MM,
            color_a,
            fade,
        ),
    )
}

/// Return a spark of colour A. A spark can show only inside the burst.
fn crackle(rocket: &Rocket, pos: Vec3, step: f32, inside: bool, color_a: Rgb, fade: f32) -> Rgb {
    let hash = mix32(position_hash(pos, rocket.hash), step as i32 as u32);
    if inside && (hash >> 8).is_multiple_of(CRACKLE_ODDS) {
        dim(color_a, fade)
    } else {
        Rgb::BLACK
    }
}

/// Return the light of one lane.
fn lane_light(lane: u32, pos: Vec3, t: f32, params: &Params) -> Rgb {
    let cycles = t * params.speed + lane_offset(params.seed, lane);
    let phase = fract(cycles);
    let rocket = rocket(params.seed, lane, libm::floorf(cycles) as i32);
    if phase < RISE_PART {
        rise_light(&rocket, pos, phase / RISE_PART)
    } else {
        let q = (phase - RISE_PART) / (1.0 - RISE_PART);
        let step = libm::floorf(t * params.speed * CRACKLE_STEPS);
        burst_light(&rocket, pos, q, step, params.color_a)
    }
}

/// Rockets rise up the tree and burst into coloured shells on a sky of colour B.
/// The effect has five lanes. Each lane fires one rocket in each cycle. The
/// seed changes the rockets. Colour A is the colour of the sparks. The hue of
/// each burst is random. The `scale` is not used.
pub fn fireworks(pos: Vec3, t: f32, params: &Params) -> Rgb {
    (0..LANES).fold(params.color_b, |sky, lane| {
        add(sky, lane_light(lane, pos, t, params))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effect::tests::{A, B, golden, params, tree_positions};
    use crate::frame::Frame;

    const SKY: Rgb = Rgb::BLACK;

    fn sky_params() -> Params {
        Params {
            color_b: SKY,
            ..params()
        }
    }

    fn lit(frame_time: f32, p: &Params) -> usize {
        let mut frame = Frame::new(500).unwrap();
        crate::effect::render(&mut frame, &tree_positions(), fireworks, frame_time, p);
        frame
            .pixels()
            .iter()
            .filter(|c| c.r as u32 + c.g as u32 + c.b as u32 > 150)
            .count()
    }

    fn rocket_one() -> Rocket {
        rocket(7, 0, 3)
    }

    #[test]
    fn rocket_is_the_same_for_the_same_slot_and_differs_between_slots() {
        assert_eq!(rocket(7, 2, 5), rocket(7, 2, 5));
        assert_ne!(rocket(7, 2, 5), rocket(7, 2, 6));
        assert_ne!(rocket(7, 2, 5), rocket(7, 3, 5));
        assert_ne!(rocket(7, 2, 5), rocket(8, 2, 5));
    }

    #[test]
    fn rocket_values_stay_in_range() {
        for slot in -20..200 {
            let r = rocket(slot as u32, slot as u32 % LANES, slot);
            assert!((0.0..TAU).contains(&r.azimuth));
            assert!(r.top >= BURST_MIN_Z && r.top < BURST_MIN_Z + BURST_Z_SPAN);
            assert!(r.radius >= BURST_MIN_RADIUS);
            assert!(r.radius < BURST_MIN_RADIUS + BURST_RADIUS_SPAN);
            assert!((0.0..1.0).contains(&r.hue));
        }
    }

    #[test]
    fn on_tree_follows_the_cone() {
        let base = on_tree(0.0, 0.0);
        assert!((base.x - TREE_BASE_RADIUS).abs() < 0.01 && base.z == 0.0);
        let top = on_tree(1.0, TREE_HEIGHT);
        assert!(top.length() < 0.01 + TREE_HEIGHT);
        assert_eq!((top.x, top.y), (0.0, 0.0));
        assert_eq!(on_tree(0.0, 2.0 * TREE_HEIGHT).x, 0.0);
    }

    #[test]
    fn lane_offsets_are_in_order_and_inside_one_cycle() {
        let offsets: [f32; 5] = core::array::from_fn(|i| lane_offset(3, i as u32));
        assert!(offsets.windows(2).all(|w| w[0] < w[1]));
        assert!(offsets[0] >= 0.0 && offsets[4] < 1.0);
    }

    #[test]
    fn add_stops_at_255_and_dim_scales() {
        assert_eq!(
            add(Rgb::new(200, 1, 0), Rgb::new(100, 2, 0)),
            Rgb::new(255, 3, 0)
        );
        assert_eq!(dim(Rgb::WHITE, 0.0), Rgb::BLACK);
        assert_eq!(dim(Rgb::WHITE, 2.0), Rgb::WHITE);
        assert_eq!(dim(Rgb::WHITE, -1.0), Rgb::BLACK);
    }

    #[test]
    fn rising_rocket_is_a_bright_dot_that_goes_up() {
        let r = rocket_one();
        let at = |u: f32| on_tree(r.azimuth, r.top * (1.0 - (1.0 - u) * (1.0 - u)));
        assert_eq!(rise_light(&r, at(0.3), 0.3), ROCKET_COLOR);
        assert_eq!(rise_light(&r, at(0.3), 0.7), Rgb::BLACK);
        let near = at(0.3) + Vec3::new(0.0, 0.0, DOT_MM / 2.0);
        let glow = rise_light(&r, near, 0.3);
        assert!(glow.r > 100 && glow.r < 255);
        assert!(at(0.5).z > at(0.3).z);
        assert_eq!(at(0.0).z, 0.0);
        assert!((at(1.0).z - r.top).abs() < 0.01);
    }

    #[test]
    fn burst_has_a_bright_shell_at_the_radius() {
        let r = rocket_one();
        let q = 0.4;
        let (radius, _, _) = burst_shape(&r, q);
        let centre = on_tree(r.azimuth, r.top) - Vec3::new(0.0, 0.0, GRAVITY_MM * q * q);
        let on_shell = centre + Vec3::new(radius, 0.0, 0.0);
        let light = |p: Vec3| burst_light(&r, p, q, 0.0, Rgb::BLACK);
        let bright = light(on_shell);
        assert!(bright.r.max(bright.g).max(bright.b) > 100);
        assert_eq!(
            light(centre + Vec3::new(radius + 2.0 * SHELL_MM, 0.0, 0.0)),
            Rgb::BLACK
        );
        assert_eq!(light(centre), Rgb::BLACK);
        assert!(burst_shape(&r, 0.7).0 > radius);
        assert!(burst_shape(&r, 1.0).0 == r.radius);
        assert!(burst_shape(&r, 0.0).0 == 0.0);
    }

    #[test]
    fn burst_fades_out_and_starts_white() {
        let r = rocket_one();
        let peak = |q: f32| {
            let (radius, _, _) = burst_shape(&r, q);
            let drop = Vec3::new(0.0, 0.0, GRAVITY_MM * q * q);
            let on_shell = on_tree(r.azimuth, r.top) - drop + Vec3::new(radius, 0.0, 0.0);
            burst_light(&r, on_shell, q, 0.0, Rgb::BLACK)
        };
        let sum = |c: Rgb| c.r as u32 + c.g as u32 + c.b as u32;
        assert!(sum(peak(0.2)) > sum(peak(0.6)));
        assert!(sum(peak(0.6)) > sum(peak(0.95)));
        let early = peak(0.05);
        assert!(early.r > 150 && early.g > 150 && early.b > 150);
    }

    #[test]
    fn sparks_use_colour_a_only_inside_the_burst() {
        let r = rocket_one();
        let find = |inside: bool| {
            (0..400).any(|i| {
                let pos = Vec3::new(i as f32, 3.0, 5.0);
                crackle(&r, pos, 1.0, inside, A, 1.0) == A
            })
        };
        assert!(find(true));
        assert!(!find(false));
        let spark = crackle(&r, Vec3::new(0.0, 0.0, 0.0), 1.0, true, A, 0.0);
        assert_eq!(spark, Rgb::BLACK);
    }

    #[test]
    fn sparks_change_with_time() {
        let r = rocket_one();
        let pattern = |step: f32| -> std::vec::Vec<bool> {
            (0..200)
                .map(|i| crackle(&r, Vec3::new(i as f32, 0.0, 0.0), step, true, A, 1.0) == A)
                .collect()
        };
        assert_ne!(pattern(1.0), pattern(2.0));
    }

    #[test]
    fn the_sky_is_colour_b_away_from_the_tree() {
        let far = Vec3::new(90_000.0, 90_000.0, 90_000.0);
        for t in [0.0, 0.7, 3.1, 11.0] {
            assert_eq!(fireworks(far, t, &params()), B);
            assert_eq!(fireworks(far, t, &sky_params()), SKY);
        }
    }

    #[test]
    fn most_of_the_tree_is_dark_between_bursts() {
        let p = sky_params();
        let counts: std::vec::Vec<usize> = (0..60).map(|i| lit(i as f32 / 15.0, &p)).collect();
        let mean = counts.iter().sum::<usize>() / counts.len();
        assert!(mean < 150, "mean lit {mean}");
        assert!(counts.iter().any(|c| *c > 40));
        assert!(counts.iter().any(|c| *c < 100));
    }

    #[test]
    fn speed_scales_the_pace() {
        let slow = Params {
            speed: 0.5,
            ..params()
        };
        let fast = Params {
            speed: 1.0,
            ..params()
        };
        for i in 0..50 {
            let pos = Vec3::new(i as f32 * 20.0 - 500.0, 100.0, i as f32 * 60.0);
            assert_eq!(fireworks(pos, 3.0, &slow), fireworks(pos, 1.5, &fast));
        }
    }

    #[test]
    fn the_seed_changes_the_show() {
        let other = Params {
            seed: 99,
            ..params()
        };
        assert_ne!(lit(1.3, &params()), 0);
        let a: std::vec::Vec<Rgb> = tree_positions()
            .iter()
            .map(|p| fireworks(p.to_vec3(), 1.3, &params()))
            .collect();
        let b: std::vec::Vec<Rgb> = tree_positions()
            .iter()
            .map(|p| fireworks(p.to_vec3(), 1.3, &other))
            .collect();
        assert_ne!(a, b);
    }

    #[test]
    fn the_effect_is_deterministic() {
        assert_eq!(golden(fireworks), golden(fireworks));
    }

    #[test]
    fn golden_hash_fireworks() {
        assert_eq!(golden(fireworks), 15748592784261040827);
    }
}
