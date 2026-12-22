//! The `fireworks` effect for New Year's Eve.
//!
//! The effect is a pure function. One cycle is one firework. A cycle has three
//! parts: the rocket rises, the rocket bursts and fades, and a pause with a
//! dark tree. The next rocket starts only after the pause. A hash of the seed
//! and the cycle gives the rocket: the azimuth near the front of the tree, the
//! burst height, the burst radius and the first hue. The rocket rises up the
//! front of the tree as a bright dot. The burst is a multicolour shell: the
//! shell has colour sectors around the vertical axis, and coloured sparks
//! follow the shell. Colour B is the sky. Time is an argument. The effect has
//! no state.

use core::f32::consts::TAU;

use crate::color::{Hsv, Rgb, hsv_to_rgb};
use crate::effect::{Params, blend, fract, mix32};
use crate::effects_more::{position_hash, unit_hash};
use crate::vec3::Vec3;

/// The front of the tree is the side that faces the viewer. The camera of the
/// 3D preview sits in front of the tree and looks along +Y ("Y is away", see
/// `tree-web` projection). Thus the front is the -Y side. Its azimuth is -90
/// degrees, in radians.
const FRONT_AZIMUTH: f32 = -core::f32::consts::FRAC_PI_2;

/// The launch azimuth is at most this far from the front, to each side, in
/// radians. The value is 30 degrees.
const AZIMUTH_SPREAD: f32 = core::f32::consts::FRAC_PI_6;

/// The rise ends at this part of a cycle.
const RISE_END: f32 = 0.25;

/// The burst is fully faded at this part of a cycle. After it, the tree is
/// dark (the pause) until the next cycle starts.
const BURST_END: f32 = 0.85;

/// The number of colour sectors around a burst.
const SECTORS: f32 = 5.0;

/// The lowest burst height, in millimetres.
const BURST_MIN_Z: f32 = 1500.0;

/// The burst height is this much higher at most, in millimetres.
const BURST_Z_SPAN: f32 = 900.0;

/// The smallest final radius of a burst, in millimetres.
const BURST_MIN_RADIUS: f32 = 500.0;

/// The final radius is this much bigger at most, in millimetres.
const BURST_RADIUS_SPAN: f32 = 300.0;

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
const CRACKLE_ODDS: u32 = 12;

/// The colour of the rising rocket.
const ROCKET_COLOR: Rgb = Rgb::new(255, 190, 100);

/// The part of one cycle that the effect shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    /// The rocket rises.
    Rise,
    /// The rocket bursts and fades.
    Burst,
    /// The tree is dark. The next rocket has not started.
    Pause,
}

/// One rocket. The fields come from a hash.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Rocket {
    /// The angle around the tree in radians.
    azimuth: f32,
    /// The burst height in millimetres.
    top: f32,
    /// The final radius of the burst in millimetres.
    radius: f32,
    /// The first hue of the burst in turns.
    hue: f32,
    /// The hash of the rocket. It seeds the sparks.
    hash: u32,
}

/// Return the rocket of a cycle.
fn rocket(seed: u32, cycle: i32) -> Rocket {
    let hash = mix32(mix32(seed, 0xF1E0), cycle as u32);
    let part = |salt: u32| unit_hash(mix32(hash, salt));
    Rocket {
        azimuth: FRONT_AZIMUTH + AZIMUTH_SPREAD * (2.0 * part(0) - 1.0),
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

/// Return the stage of a cycle at the part `phase` of the cycle.
fn stage(phase: f32) -> Stage {
    if phase < RISE_END {
        Stage::Rise
    } else if phase < BURST_END {
        Stage::Burst
    } else {
        Stage::Pause
    }
}

/// Add two colours. A channel stops at 255.
pub(crate) fn add(a: Rgb, b: Rgb) -> Rgb {
    Rgb::new(
        a.r.saturating_add(b.r),
        a.g.saturating_add(b.g),
        a.b.saturating_add(b.b),
    )
}

/// Return `color` at the part `k` of its brightness.
pub(crate) fn dim(color: Rgb, k: f32) -> Rgb {
    blend(Rgb::BLACK, color, k)
}

/// Return a fully saturated colour with this hue in turns.
pub(crate) fn hue_color(hue: f32) -> Rgb {
    hsv_to_rgb(Hsv::new(hue, 1.0, 1.0))
}

/// Return the hue of the sector that holds the offset from the burst centre.
/// The sectors go around the vertical axis.
fn sector_hue(base: f32, offset: Vec3) -> f32 {
    let angle = libm::atan2f(offset.y, offset.x) + core::f32::consts::PI;
    let sector = libm::floorf(angle / TAU * SECTORS);
    fract(base + sector / SECTORS)
}

/// Return the light of a rising rocket. `u` is the part of the rise, 0 to 1.
fn rise_light(rocket: &Rocket, pos: Vec3, u: f32) -> Rgb {
    let slow_down = 1.0 - (1.0 - u) * (1.0 - u);
    let dot = on_tree(rocket.azimuth, rocket.top * slow_down);
    dim(ROCKET_COLOR, 1.0 - (pos - dot).length() / DOT_MM)
}

/// Return the radius, the brightness and the white flash of a burst at the part
/// `q`. The shell grows fast at first. The brightness is zero at `q` = 1. The
/// flash drops fast.
fn burst_shape(rocket: &Rocket, q: f32) -> (f32, f32, f32) {
    let slow = (1.0 - q) * (1.0 - q);
    (rocket.radius * (1.0 - slow), 1.0 - q * q, slow * slow)
}

/// Return the centre of a burst at the part `q`.
fn burst_centre(rocket: &Rocket, q: f32) -> Vec3 {
    on_tree(rocket.azimuth, rocket.top) - Vec3::new(0.0, 0.0, GRAVITY_MM * q * q)
}

/// Return the light of a burst. `q` is the part of the burst, 0 to 1.
fn burst_light(rocket: &Rocket, pos: Vec3, q: f32, step: f32) -> Rgb {
    let (radius, fade, flash) = burst_shape(rocket, q);
    let offset = pos - burst_centre(rocket, q);
    let distance = offset.length();
    let shell = 1.0 - libm::fabsf(distance - radius) / SHELL_MM;
    let hue = hue_color(sector_hue(rocket.hue, offset));
    let body = dim(blend(hue, Rgb::WHITE, flash), shell * fade);
    add(
        body,
        crackle(rocket, pos, step, distance < radius + SHELL_MM, fade),
    )
}

/// Return a coloured spark. A spark can show only inside the burst.
fn crackle(rocket: &Rocket, pos: Vec3, step: f32, inside: bool, fade: f32) -> Rgb {
    let hash = mix32(position_hash(pos, rocket.hash), step as i32 as u32);
    if inside && (hash >> 8).is_multiple_of(CRACKLE_ODDS) {
        dim(hue_color(unit_hash(mix32(hash, 0x5A5A))), fade)
    } else {
        Rgb::BLACK
    }
}

/// Return the light of the rocket of this cycle at the part `phase`.
fn rocket_light(rocket: &Rocket, pos: Vec3, phase: f32, step: f32) -> Rgb {
    match stage(phase) {
        Stage::Rise => rise_light(rocket, pos, phase / RISE_END),
        Stage::Burst => {
            let q = (phase - RISE_END) / (BURST_END - RISE_END);
            burst_light(rocket, pos, q, step)
        }
        Stage::Pause => Rgb::BLACK,
    }
}

/// One rocket rises up the front of the tree and bursts into a multicolour
/// shell on a sky of colour B. Only one rocket is in the air at a time. After
/// the burst fades, the tree is dark for a short pause. Then the next rocket
/// starts. The seed changes the rockets. Colour A is not used. The `scale` is
/// not used.
pub fn fireworks(pos: Vec3, t: f32, params: &Params) -> Rgb {
    let cycles = t * params.speed;
    let rocket = rocket(params.seed, libm::floorf(cycles) as i32);
    let step = libm::floorf(cycles * CRACKLE_STEPS);
    add(
        params.color_b,
        rocket_light(&rocket, pos, fract(cycles), step),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effect::tests::{B, golden, params, tree_positions};
    use crate::frame::Frame;

    const SKY: Rgb = Rgb::BLACK;

    /// The number of samples of the map in the tests of one rocket at a time.
    const SAMPLES: usize = 2000;

    fn sky_params() -> Params {
        Params {
            color_b: SKY,
            ..params()
        }
    }

    /// Return the colours of all map pixels at this time.
    fn frame_at(frame_time: f32, p: &Params) -> std::vec::Vec<Rgb> {
        let mut frame = Frame::new(500).unwrap();
        crate::effect::render(&mut frame, &tree_positions(), fireworks, frame_time, p);
        frame.pixels().to_vec()
    }

    fn sum(c: Rgb) -> u32 {
        c.r as u32 + c.g as u32 + c.b as u32
    }

    /// Return the time of the part `phase` of the cycle `cycle`. The speed is 1.
    fn at(cycle: i32, phase: f32) -> f32 {
        cycle as f32 + phase
    }

    fn rocket_one() -> Rocket {
        rocket(7, 3)
    }

    #[test]
    fn rocket_is_the_same_for_the_same_cycle_and_differs_between_cycles() {
        assert_eq!(rocket(7, 5), rocket(7, 5));
        assert_ne!(rocket(7, 5), rocket(7, 6));
        assert_ne!(rocket(7, 5), rocket(8, 5));
    }

    #[test]
    fn rocket_values_stay_in_range() {
        for cycle in -20..200 {
            let r = rocket(cycle as u32, cycle);
            assert!(r.top >= BURST_MIN_Z && r.top < BURST_MIN_Z + BURST_Z_SPAN);
            assert!(r.radius >= BURST_MIN_RADIUS);
            assert!(r.radius < BURST_MIN_RADIUS + BURST_RADIUS_SPAN);
            assert!((0.0..1.0).contains(&r.hue));
        }
    }

    #[test]
    fn every_rocket_launches_near_the_front() {
        let mut left = false;
        let mut right = false;
        for cycle in -20..200 {
            let offset = rocket(cycle as u32, cycle).azimuth - FRONT_AZIMUTH;
            assert!(offset.abs() <= AZIMUTH_SPREAD + 1e-5, "offset {offset}");
            left |= offset < -0.3;
            right |= offset > 0.3;
        }
        assert!(left && right, "the launch place varies to both sides");
        let front = on_tree(FRONT_AZIMUTH, 0.0);
        assert!(front.y < -TREE_BASE_RADIUS + 0.01 && front.x.abs() < 0.01);
    }

    #[test]
    fn on_tree_follows_the_cone() {
        let base = on_tree(0.0, 0.0);
        assert!((base.x - TREE_BASE_RADIUS).abs() < 0.01 && base.z == 0.0);
        let top = on_tree(1.0, TREE_HEIGHT);
        assert_eq!((top.x, top.y), (0.0, 0.0));
        assert_eq!(on_tree(0.0, 2.0 * TREE_HEIGHT).x, 0.0);
    }

    #[test]
    fn a_cycle_has_rise_then_burst_then_pause() {
        assert_eq!(stage(0.0), Stage::Rise);
        assert_eq!(stage(RISE_END - 0.001), Stage::Rise);
        assert_eq!(stage(RISE_END), Stage::Burst);
        assert_eq!(stage(BURST_END - 0.001), Stage::Burst);
        assert_eq!(stage(BURST_END), Stage::Pause);
        assert_eq!(stage(0.999), Stage::Pause);
        const { assert!(RISE_END < BURST_END && BURST_END < 1.0) };
    }

    /// At most one burst at a time: at each time, the light of the effect is
    /// the light of the one rocket of the current cycle, on the sky.
    #[test]
    fn at_most_one_burst_is_active_at_a_time() {
        let p = sky_params();
        let positions = tree_positions();
        for k in 0..SAMPLES {
            let t = k as f32 * 0.0137;
            let cycles = t * p.speed;
            let current = rocket(p.seed, libm::floorf(cycles) as i32);
            let step = libm::floorf(cycles * CRACKLE_STEPS);
            for pos in positions.iter() {
                let pos = pos.to_vec3();
                let one = rocket_light(&current, pos, fract(cycles), step);
                assert_eq!(fireworks(pos, t, &p), one);
            }
        }
    }

    /// The next launch only after the fade: in the pause of each cycle every
    /// map pixel is dark, and the burst of that cycle is dark at its end.
    #[test]
    fn the_pause_after_each_burst_is_dark_before_the_next_launch() {
        let p = sky_params();
        for cycle in 0..6 {
            for phase in [BURST_END, 0.9, 0.95, 0.999] {
                let dark = frame_at(at(cycle, phase), &p);
                assert!(
                    dark.iter().all(|c| *c == SKY),
                    "cycle {cycle} phase {phase}"
                );
            }
            let just_before = frame_at(at(cycle, BURST_END - 0.002), &p);
            assert!(just_before.iter().all(|c| sum(*c) < 12));
            let launch = frame_at(at(cycle + 1, 0.01), &p);
            assert!(launch.iter().any(|c| *c != SKY), "a new rocket starts");
        }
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
        let centre = burst_centre(&r, q);
        let light = |p: Vec3| burst_light(&r, p, q, 0.0);
        let bright = light(centre + Vec3::new(radius, 0.0, 0.0));
        assert!(bright.r.max(bright.g).max(bright.b) > 100);
        assert_eq!(
            light(centre + Vec3::new(radius + 2.0 * SHELL_MM, 0.0, 0.0)),
            Rgb::BLACK
        );
        assert_eq!(light(centre), Rgb::BLACK);
        assert!(burst_shape(&r, 0.7).0 > radius);
        assert_eq!(burst_shape(&r, 1.0), (r.radius, 0.0, 0.0));
        assert_eq!(burst_shape(&r, 0.0).0, 0.0);
    }

    #[test]
    fn burst_fades_out_and_starts_white() {
        let r = rocket_one();
        let peak = |q: f32| {
            let (radius, _, _) = burst_shape(&r, q);
            burst_light(
                &r,
                burst_centre(&r, q) + Vec3::new(radius, 0.0, 0.0),
                q,
                0.0,
            )
        };
        assert!(sum(peak(0.2)) > sum(peak(0.6)));
        assert!(sum(peak(0.6)) > sum(peak(0.95)));
        assert_eq!(peak(1.0), Rgb::BLACK);
        let early = peak(0.05);
        assert!(early.r > 150 && early.g > 150 && early.b > 150);
    }

    #[test]
    fn the_shell_has_several_hues() {
        let mut hues = std::vec::Vec::new();
        for i in 0..24 {
            let angle = i as f32 / 24.0 * TAU;
            let offset = Vec3::new(libm::cosf(angle), libm::sinf(angle), 0.0);
            let hue = sector_hue(0.1, offset);
            if !hues.iter().any(|h: &f32| (h - hue).abs() < 1e-4) {
                hues.push(hue);
            }
        }
        assert_eq!(hues.len(), SECTORS as usize);
        let r = rocket_one();
        let q = 0.5;
        let (radius, _, _) = burst_shape(&r, q);
        let centre = burst_centre(&r, q);
        let colours: std::vec::Vec<Rgb> = (0..24)
            .map(|i| {
                let angle = i as f32 / 24.0 * TAU;
                let d = Vec3::new(radius * libm::cosf(angle), radius * libm::sinf(angle), 0.0);
                burst_light(&r, centre + d, q, 0.0)
            })
            .collect();
        assert!(colours.iter().any(|c| *c != colours[0]));
    }

    #[test]
    fn sparks_are_coloured_and_only_inside_the_burst() {
        let r = rocket_one();
        let sparks: std::vec::Vec<Rgb> = (0..600)
            .map(|i| crackle(&r, Vec3::new(i as f32, 3.0, 5.0), 1.0, true, 1.0))
            .filter(|c| *c != Rgb::BLACK)
            .collect();
        assert!(sparks.len() > 5);
        assert!(sparks.iter().any(|c| *c != sparks[0]), "sparks have hues");
        let outside = (0..600)
            .any(|i| crackle(&r, Vec3::new(i as f32, 3.0, 5.0), 1.0, false, 1.0) != Rgb::BLACK);
        assert!(!outside);
        assert_eq!(
            crackle(&r, Vec3::new(0.0, 0.0, 0.0), 1.0, true, 0.0),
            Rgb::BLACK
        );
    }

    #[test]
    fn sparks_change_with_time() {
        let r = rocket_one();
        let pattern = |step: f32| -> std::vec::Vec<bool> {
            (0..200)
                .map(|i| crackle(&r, Vec3::new(i as f32, 0.0, 0.0), step, true, 1.0) != Rgb::BLACK)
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
        let a: std::vec::Vec<Rgb> = (0..8)
            .flat_map(|k| frame_at(k as f32 + 0.5, &params()))
            .collect();
        let b: std::vec::Vec<Rgb> = (0..8)
            .flat_map(|k| frame_at(k as f32 + 0.5, &other))
            .collect();
        assert_ne!(a, b);
    }

    #[test]
    fn the_effect_is_deterministic() {
        assert_eq!(golden(fireworks), golden(fireworks));
    }

    #[test]
    fn golden_hash_fireworks() {
        assert_eq!(golden(fireworks), 10615419486286222105);
    }
}
