//! The 3D effects `helix`, `shockwaves` and `tilt_plane`.
//!
//! Each effect fills the volume of the tree, so it looks right from each side.
//! The effects are pure functions. Time is an argument.

use core::f32::consts::TAU;

use crate::color::Rgb;
use crate::effect::{Params, blend, fract};
use crate::effects_fireworks::{add, dim, hue_color};
use crate::effects_more::{triangle, unit_hash};
use crate::effects_space::{cos_turns, glow, phase, sin_turns, size, view};
use crate::vec3::Vec3;

/// One turn of the helix takes this height at the default scale, in millimetres.
const PITCH_MM: f32 = 1300.0;

/// A strand of the helix is this wide on each side, in millimetres.
const STRAND_MM: f32 = 130.0;

/// The number of rungs in one turn of the helix.
const RUNGS: f32 = 4.0;

/// A rung is this wide on each side, in millimetres.
const RUNG_MM: f32 = 75.0;

/// The number of waves in the tree at the same time.
const WAVES: u8 = 3;

/// The last radius of a wave at the default scale, in millimetres.
const WAVE_MM: f32 = 1700.0;

/// The front of a wave is this thick on each side, in millimetres.
const FRONT_MM: f32 = 130.0;

/// The middle height of the tree, in millimetres.
const MIDDLE_MM: f32 = 1500.0;

/// The slope of the tilted plane.
const SLOPE: f32 = 0.6;

/// The length of the normal of the tilted plane with this slope.
const NORMAL_LENGTH: f32 = 1.166;

/// The bright sheet of the plane is this thick on each side, in millimetres.
const SHEET_MM: f32 = 170.0;

/// Return true when the colours are the defaults: white and black.
fn has_default_colors(params: &Params) -> bool {
    (params.color_a, params.color_b) == (Rgb::WHITE, Rgb::BLACK)
}

/// Return the colours of the two strands. The defaults are cyan and magenta.
fn strand_colors(params: &Params) -> (Rgb, Rgb) {
    if has_default_colors(params) {
        (Rgb::new(0, 230, 255), Rgb::new(255, 0, 170))
    } else {
        (params.color_a, params.color_b)
    }
}

/// Return the distance in turns to the nearest whole number.
fn off_whole(x: f32) -> f32 {
    libm::fabsf(x - libm::roundf(x))
}

/// Return the light of a rung. It joins the strands on one side of the tree.
/// `place` is the angle from the first strand in turns, 0 to 1.
fn rung(z: f32, pitch: f32, place: f32, colors: (Rgb, Rgb)) -> Rgb {
    if place > 0.5 {
        return Rgb::BLACK;
    }
    let away = off_whole(z / pitch * RUNGS) * pitch / RUNGS;
    let color = blend(colors.0, colors.1, place * 2.0);
    dim(color, 0.55 * glow(away, RUNG_MM))
}

/// A double helix (DNA) turns around the tree. The strands have colour A and
/// colour B. Glowing rungs join them. One turn takes 1.3 * `scale` of height.
pub fn helix(pos: Vec3, t: f32, params: &Params) -> Rgb {
    let v = view(pos, params);
    let pitch = PITCH_MM * size(params);
    let place = libm::atan2f(v.x, v.y) / TAU - v.z / pitch - phase(t, params, 0.6);
    let around = TAU * Vec3::new(v.x, v.y, 0.0).length();
    // A strand is oblique. This factor gives the distance at a right angle to it.
    let slant = Vec3::new(1.0, around / pitch, 0.0).length();
    let strand = |offset: f32| glow(off_whole(place + offset) * around / slant, STRAND_MM);
    let colors = strand_colors(params);
    let strands = add(dim(colors.0, strand(0.0)), dim(colors.1, strand(0.5)));
    add(strands, rung(v.z, pitch, fract(place), colors))
}

/// Return the light of one wave.
fn wave(v: Vec3, t: f32, index: u8, params: &Params) -> Rgb {
    let offset = f32::from(index) / f32::from(WAVES);
    let path = phase(t, params, 0.24) + offset + unit_hash(params.seed);
    let centre = Vec3::new(
        220.0 * sin_turns(2.0 * path),
        220.0 * cos_turns(path),
        MIDDLE_MM - 300.0 + 800.0 * sin_turns(path),
    );
    let life = fract(phase(t, params, 1.0) + offset);
    let away = (v - centre).length() - life * WAVE_MM * size(params);
    let level = glow(libm::fabsf(away), FRONT_MM) * (1.0 - life * life);
    dim(hue_color(offset + path), level)
}

/// Spherical waves grow from three centres that move inside the tree. Each wave
/// draws a coloured ring on the tree and fades. Colour B is the sky. Colour A is
/// not used. The last radius is 1.7 * `scale`.
pub fn shockwaves(pos: Vec3, t: f32, params: &Params) -> Rgb {
    let v = view(pos, params);
    (0..WAVES).fold(params.color_b, |sum, index| {
        add(sum, wave(v, t, index, params))
    })
}

/// Return the colour at a place of the gradient. The default is a rainbow.
/// Other colours give a gradient between colour A and colour B.
fn gradient(place: f32, params: &Params) -> Rgb {
    if has_default_colors(params) {
        hue_color(place)
    } else {
        blend(params.color_a, params.color_b, triangle(place))
    }
}

/// A tilted plane moves up and down through the tree and wobbles. The colour
/// follows the distance from the plane. The plane itself is a bright sheet. One
/// colour cycle takes 1.5 * `scale`.
pub fn tilt_plane(pos: Vec3, t: f32, params: &Params) -> Rgb {
    let v = view(pos, params);
    let wobble = phase(t, params, 0.8);
    let normal = Vec3::new(SLOPE * sin_turns(wobble), SLOPE * cos_turns(wobble), 1.0);
    let height = MIDDLE_MM - MIDDLE_MM * cos_turns(phase(t, params, 0.4));
    let away = (v - Vec3::new(0.0, 0.0, height)).dot(normal) / NORMAL_LENGTH;
    let turns = away / (1500.0 * size(params)) + phase(t, params, 0.2);
    let color = gradient(turns, params);
    let sheet = glow(libm::fabsf(away), SHEET_MM);
    blend(
        dim(color, 0.45 + 0.55 * sheet),
        Rgb::WHITE,
        0.7 * sheet * sheet,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effect::tests::{A, B, golden, params};
    use crate::effects_space::tests::{check_front, check_motion, colours, front};

    #[test]
    fn they_move_without_a_jump_and_follow_the_front() {
        for effect in [helix, shockwaves, tilt_plane] {
            check_motion(effect);
            check_front(effect);
        }
    }

    #[test]
    fn the_helix_has_two_strands_with_the_two_colours() {
        // This height is between two rungs and one eighth of a turn up.
        let z = PITCH_MM / 8.0;
        let at = |p: &Params, r: f32| helix(Vec3::new(r, -r, z), 0.0, p);
        let near = |a: Rgb, b: Rgb| (a.r.abs_diff(b.r)).max(a.g.abs_diff(b.g)) < 3;
        for p in [front(0), params()] {
            let colors = strand_colors(&p);
            assert!(near(at(&p, 480.0), colors.0) && near(at(&p, -480.0), colors.1));
        }
        assert_eq!(strand_colors(&params()), (A, B));
        assert_ne!(strand_colors(&front(0)), (Rgb::WHITE, Rgb::BLACK));
    }

    #[test]
    fn a_rung_joins_the_strands_on_one_side() {
        let colors = (A, B);
        assert_eq!(rung(0.0, 1300.0, 0.0, colors), dim(A, 0.55));
        assert_eq!(rung(325.0, 1300.0, 0.5, colors), dim(B, 0.55));
        assert_eq!(rung(0.0, 1300.0, 0.6, colors), Rgb::BLACK);
        assert_eq!(rung(160.0, 1300.0, 0.2, colors), Rgb::BLACK);
    }

    #[test]
    fn a_wave_grows_and_fades() {
        let p = front(0);
        let sizes = [0.8f32, 1.6, 2.8].map(|t| {
            let lit = |z: &i32| wave(Vec3::new(0.0, 0.0, *z as f32), t, 0, &p) != Rgb::BLACK;
            (-3000..6000).step_by(10).filter(lit).max().unwrap()
        });
        assert!(sizes[0] < sizes[1] && sizes[1] < sizes[2]);
        let peak = |t: f32| {
            let level = |z: i32| wave(Vec3::new(0.0, 0.0, z as f32), t, 0, &p);
            let top = |c: Rgb| c.r.max(c.g).max(c.b);
            (-3000..6000)
                .step_by(10)
                .map(|z| top(level(z)))
                .max()
                .unwrap()
        };
        assert!(peak(0.8) > 230 && peak(3.8) < 60);
    }

    #[test]
    fn the_sky_of_the_waves_is_colour_b() {
        assert_eq!(shockwaves(Vec3::new(0.0, 0.0, 90_000.0), 1.0, &params()), B);
    }

    #[test]
    fn the_plane_is_a_bright_sheet_that_moves() {
        let axis = |z: f32, t: f32, p: &Params| tilt_plane(Vec3::new(0.0, 0.0, z), t, p);
        let white = |c: Rgb| c.r.min(c.g).min(c.b) > 170;
        assert!(white(axis(0.0, 0.0, &front(0))) && !white(axis(3000.0, 0.0, &front(0))));
        assert!(white(axis(3000.0, 5.0, &front(0))) && !white(axis(0.0, 5.0, &front(0))));
        let tilted = colours(tilt_plane, 2.5, &front(0));
        assert!(tilted.iter().any(|c| white(*c)));
    }

    #[test]
    fn the_gradient_uses_the_colours() {
        assert_eq!(gradient(0.0, &front(0)), Rgb::new(255, 0, 0));
        assert_eq!((gradient(0.0, &params()), gradient(0.5, &params())), (A, B));
    }

    #[test]
    fn golden_hashes() {
        assert_eq!(
            [helix, shockwaves, tilt_plane].map(golden),
            [
                2094130015427423897,
                7413117681907772525,
                5592590402054496111
            ]
        );
    }
}
