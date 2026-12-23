//! The planet effects: `planets`, `sun`, `moon`, `earth`, `mars`, `jupiter` and
//! `saturn`.
//!
//! Each planet is a round, rotating 3D shaded globe in the dense lower-middle
//! part of the tree, surrounded by dark space (`color_b`). The globe faces
//! `textfront`. The back of the tree stays dark so the front silhouette stays
//! sharp. `scale` sets the globe radius. `seed` changes the surface detail.

use crate::color::Rgb;
use crate::effect::{EffectFn, Params, blend, fract};
use crate::effects_fireworks::{add, dim};
use crate::effects_more::smooth;
use crate::effects_space::{glow, noise3, phase, sin_turns, size, turn, unit, view};
use crate::vec3::Vec3;

/// The centre height of a globe, in millimetres.
const GLOBE_Z_MM: f32 = 880.0;

/// The radius of a globe at `scale 1000`, in millimetres.
const GLOBE_R_MM: f32 = 450.0;

/// The radius of Saturn as a part of `GLOBE_R_MM`, so the ring fits the cone.
const SATURN_RATIO: f32 = 0.66;

/// The turns of a globe in each effect cycle. One turn takes 10 s at speed 0.25.
const SPIN: f32 = 0.4;

/// The tours through all six bodies in each effect cycle (~8.3 s each at speed 0.25).
const TOUR: f32 = 0.08;

/// The blend to the next body starts at this part of the time of one body.
const BLEND_START: f32 = 0.88;

/// The brightness of the night side of a planet.
const NIGHT: f32 = 0.08;

/// The light direction in the view frame (front-left-top).
const LIGHT: Vec3 = Vec3::new(-0.45, 0.85, 0.25);

/// The normal of Saturn's tilted ring plane in the view frame (unit length).
const RING_NORMAL: Vec3 = Vec3::new(0.24, 0.34, 0.91);

/// The brightness of flat ground on the Moon. The rest is room for bright rims.
const MOON_FLAT: f32 = 0.72;

/// The craters of the Moon: surface direction and radius.
const CRATERS: [(Vec3, f32); 5] = [
    (Vec3::new(0.15, 0.95, -0.25), 0.32),
    (Vec3::new(0.82, 0.42, 0.38), 0.28),
    (Vec3::new(0.70, -0.58, -0.40), 0.32),
    (Vec3::new(-0.75, -0.45, 0.46), 0.30),
    (Vec3::new(-0.68, 0.58, -0.44), 0.28),
];

/// The bodies of `planets`, in tour order.
const BODIES: [EffectFn; 6] = [sun, moon, earth, mars, jupiter, saturn];

/// A hit on the front hemisphere of a localized 3D globe.
struct Hit {
    /// The unit normal on the front hemisphere (view frame).
    normal: Vec3,
    /// Soft edge factor, 1 inside and 0 at the outline.
    edge: f32,
}

/// Test a pixel against a front-facing 3D globe of radius `radius`.
/// The back half of the tree (`v.y <= 0`) returns `None`.
fn hit_globe(v: Vec3, radius: f32) -> Option<Hit> {
    if v.y <= 0.0 {
        return None;
    }
    let u = v.x / radius;
    let w = (v.z - GLOBE_Z_MM) / radius;
    let d2 = u * u + w * w;
    if d2 >= 1.0 {
        return None;
    }
    let ny = libm::sqrtf((1.0 - d2).max(0.0));
    let edge = smooth(((1.0 - d2) / 0.16).clamp(0.0, 1.0));
    Some(Hit {
        normal: Vec3::new(u, ny, w),
        edge,
    })
}

/// Return the globe radius in millimetres for `params`.
fn globe_radius(params: &Params) -> f32 {
    GLOBE_R_MM * size(params)
}

/// Return the spinning surface point for a front-hemisphere normal.
fn spin_point(normal: Vec3, t: f32, params: &Params, rate: f32) -> Vec3 {
    turn(normal, -phase(t, params, rate))
}

/// Return 0 below `edge` and 1 above it, with a smooth ramp of width `soft`.
fn step(x: f32, edge: f32, soft: f32) -> f32 {
    smooth(((x - edge) / soft + 0.5).clamp(0.0, 1.0))
}

/// Shade a planet surface colour with day/night lighting.
fn shade(color: Rgb, normal: Vec3, light: Vec3) -> Rgb {
    let day = step(normal.dot(light), 0.05, 0.55);
    dim(color, NIGHT + (1.0 - NIGHT) * day)
}

/// Render a localized globe with a surface shader `paint`, surrounded by `color_b`.
fn draw_globe(pos: Vec3, params: &Params, radius: f32, paint: impl FnOnce(Vec3) -> Rgb) -> Rgb {
    let v = view(pos, params);
    let Some(hit) = hit_globe(v, radius) else {
        return params.color_b;
    };
    blend(params.color_b, paint(hit.normal), hit.edge)
}

/// The Sun: bright golden-orange glowing globe with granulation and warm flares.
pub fn sun(pos: Vec3, t: f32, params: &Params) -> Rgb {
    draw_globe(pos, params, globe_radius(params), |n| {
        let p = spin_point(n, t, params, SPIN);
        let grain = noise3(params.seed, p * 3.4);
        let flare = step(noise3(params.seed.wrapping_add(11), p * 5.2), 0.72, 0.14);
        let base = blend(Rgb::new(220, 65, 0), Rgb::new(255, 195, 25), grain);
        let hot = blend(base, Rgb::new(255, 255, 210), flare);
        dim(hot, 0.58 + 0.42 * n.y)
    })
}

/// Return the crater brightness factor at a Moon surface point (0.35 to 1.0).
fn craters(point: Vec3) -> f32 {
    let mut level = MOON_FLAT;
    for &(centre, radius) in &CRATERS {
        let d = (point - centre).length();
        let bowl = glow(d, radius * 0.80);
        let rim = glow((d - radius * 0.90).abs(), radius * 0.30);
        level += 0.28 * rim - 0.35 * bowl;
    }
    level.clamp(0.30, 1.0)
}

/// The Moon: silver-grey globe with dark maria, bright rims and sweeping phases.
pub fn moon(pos: Vec3, t: f32, params: &Params) -> Rgb {
    draw_globe(pos, params, globe_radius(params), |n| {
        let p = spin_point(n, t, params, SPIN * 0.5);
        let maria = step(noise3(params.seed, p * 2.4), 0.52, 0.20);
        let ground = blend(Rgb::new(240, 245, 255), Rgb::new(90, 100, 118), maria);
        let face = dim(ground, craters(p));
        let sweep = 0.28 * sin_turns(phase(t, params, SPIN));
        let light = turn(Vec3::new(0.0, 1.0, 0.0), sweep);
        shade(face, n, light)
    })
}

/// Earth: bold deep-blue ocean, green continents, white polar caps and 3D shading.
pub fn earth(pos: Vec3, t: f32, params: &Params) -> Rgb {
    draw_globe(pos, params, globe_radius(params), |n| {
        let p = spin_point(n, t, params, SPIN);
        let height = noise3(params.seed, p * 2.3);
        let land = step(height, 0.50, 0.10);
        let inland = step(height, 0.66, 0.14);
        let ice = step(libm::fabsf(n.z), 0.76, 0.10);
        let ground = blend(Rgb::new(20, 215, 55), Rgb::new(195, 130, 45), inland);
        let wet = blend(Rgb::new(0, 55, 255), ground, land);
        shade(blend(wet, Rgb::new(235, 245, 255), ice), n, LIGHT)
    })
}

/// Mars: bold rust-red globe with darker basalt patches, polar cap and 3D shading.
pub fn mars(pos: Vec3, t: f32, params: &Params) -> Rgb {
    draw_globe(pos, params, globe_radius(params), |n| {
        let p = spin_point(n, t, params, SPIN);
        let dark = step(noise3(params.seed, p * 2.6), 0.54, 0.18);
        let ice = step(libm::fabsf(n.z), 0.80, 0.10);
        let ground = blend(Rgb::new(245, 78, 18), Rgb::new(110, 26, 10), dark);
        shade(blend(ground, Rgb::new(245, 220, 200), ice), n, LIGHT)
    })
}

/// Jupiter: bold alternating cream/orange/brown bands and rotating Great Red Spot.
pub fn jupiter(pos: Vec3, t: f32, params: &Params) -> Rgb {
    draw_globe(pos, params, globe_radius(params), |n| {
        let p = spin_point(n, t, params, SPIN);
        let ripple = (noise3(params.seed, p * 3.0) - 0.5) * 0.16;
        let band = 0.5 + 0.5 * sin_turns((n.z + ripple) * 1.5);
        let stripe = blend(Rgb::new(155, 58, 18), Rgb::new(255, 225, 160), band);
        let mid = blend(
            stripe,
            Rgb::new(240, 130, 35),
            glow((n.z - 0.10).abs(), 0.28),
        );
        let spot = glow((p - unit(Vec3::new(0.0, 0.96, -0.25))).length(), 0.44);
        shade(blend(mid, Rgb::new(255, 28, 10), spot), n, LIGHT)
    })
}

/// Return the ring weight and front depth of Saturn's tilted ring at `(u, w)` in Saturn radii.
/// Returns `(weight, depth)` where `depth > 0` means in front of Saturn's centre.
fn saturn_ring(u: f32, w: f32, spin: f32) -> (f32, f32) {
    // Intersect the view ray `(u, y, w)` with the ring plane `dot(p, RING_NORMAL) = 0`.
    let depth = -(u * RING_NORMAL.x + w * RING_NORMAL.z) / RING_NORMAL.y;
    let r = libm::sqrtf(u * u + depth * depth + w * w);
    let inner = step(r, 1.32, 0.12);
    let outer = 1.0 - step(r, 2.02, 0.14);
    let gap = 1.0 - 0.55 * glow((r - 1.68).abs(), 0.08);
    let angle = libm::atan2f(depth, u) / core::f32::consts::TAU;
    let sparkle = 0.72 + 0.28 * sin_turns(angle * 2.0 - spin * 2.0);
    ((inner * outer * gap * sparkle).clamp(0.0, 1.0), depth)
}

/// Return Saturn's globe colour at normal `n`.
fn saturn_body(n: Vec3, t: f32, params: &Params) -> Rgb {
    let p = spin_point(n, t, params, SPIN);
    let ripple = (noise3(params.seed, p * 2.5) - 0.5) * 0.10;
    let band = 0.5 + 0.5 * sin_turns((n.z + ripple) * 1.4);
    let base = blend(Rgb::new(195, 108, 22), Rgb::new(255, 195, 78), band);
    shade(base, n, LIGHT)
}

/// Saturn: golden banded globe with a crisp tilted 3D ring that passes in front and behind.
pub fn saturn(pos: Vec3, t: f32, params: &Params) -> Rgb {
    let v = view(pos, params);
    if v.y <= 0.0 {
        return params.color_b;
    }
    let radius = globe_radius(params) * SATURN_RATIO;
    let u = v.x / radius;
    let w = (v.z - GLOBE_Z_MM) / radius;
    let (ring_w, ring_depth) = saturn_ring(u, w, phase(t, params, SPIN));
    let ring_col = Rgb::new(210, 240, 255);
    let Some(hit) = hit_globe(v, radius) else {
        return blend(params.color_b, ring_col, ring_w);
    };
    let body = blend(params.color_b, saturn_body(hit.normal, t, params), hit.edge);
    if ring_depth > hit.normal.y {
        return blend(body, add(dim(body, 0.25), ring_col), ring_w);
    }
    body
}

/// All six rotating planet globes in a smooth cycle.
pub fn planets(pos: Vec3, t: f32, params: &Params) -> Rgb {
    let place = fract(phase(t, params, TOUR)) * BODIES.len() as f32;
    let index = (place as usize).min(BODIES.len() - 1);
    let next = (index + 1) % BODIES.len();
    let part = fract(place);
    let current = BODIES[index](pos, t, params);
    if part <= BLEND_START {
        return current;
    }
    let mix = smooth((part - BLEND_START) / (1.0 - BLEND_START));
    blend(current, BODIES[next](pos, t, params), mix)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effect::tests::golden;
    use crate::effects_space::tests::{check_front, check_motion, colours, front, light};

    #[test]
    fn every_planet_moves_and_wraps_with_no_jump() {
        for body in BODIES {
            check_motion(body);
        }
        check_motion(planets);
    }

    #[test]
    fn every_planet_follows_the_front_angle() {
        for body in BODIES {
            check_front(body);
        }
        check_front(planets);
    }

    #[test]
    fn planets_are_localized_globes_with_dark_space_around_them() {
        let p = front(0);
        // Above the globe and on the back half of the tree must be dark space.
        let top = Vec3::new(0.0, -200.0, 2200.0);
        let back = Vec3::new(0.0, 400.0, GLOBE_Z_MM);
        let centre = Vec3::new(0.0, -500.0, GLOBE_Z_MM);
        for body in BODIES {
            assert_eq!(body(top, 0.0, &p), Rgb::BLACK);
            assert_eq!(body(back, 0.0, &p), Rgb::BLACK);
            assert!(light(&[body(centre, 0.0, &p)]) > 80);
        }
    }

    #[test]
    fn the_sun_is_brighter_than_the_shaded_planets() {
        let p = front(0);
        let sun_light = light(&colours(sun, 0.0, &p));
        let mars_light = light(&colours(mars, 0.0, &p));
        assert!(sun_light > mars_light);
    }

    #[test]
    fn moon_phases_sweep_and_crater_rims_brighten() {
        let p = front(0);
        let at_0 = light(&colours(moon, 0.0, &p));
        let at_crescent = light(&colours(moon, 2.5, &p));
        assert!(at_0 > at_crescent && at_crescent > 500);
        let (centre, radius) = CRATERS[0];
        let rim = unit(centre + Vec3::new(radius * 0.90, 0.0, 0.0));
        let flat = unit(Vec3::new(-0.30, 0.95, 0.05));
        assert!(craters(rim) > craters(flat));
        assert!(craters(centre) < craters(flat));
    }

    #[test]
    fn saturn_ring_lights_outside_the_globe() {
        let p = front(0);
        let r = globe_radius(&p) * SATURN_RATIO;
        // Point outside Saturn's globe on the tilted ring plane.
        let on_ring = Vec3::new(r * 1.45, -450.0, GLOBE_Z_MM - r * 0.35);
        assert!(light(&[saturn(on_ring, 0.0, &p)]) > 100);
        // Point far above Saturn is dark space.
        let above = Vec3::new(0.0, -450.0, GLOBE_Z_MM + r * 2.5);
        assert_eq!(saturn(above, 0.0, &p), Rgb::BLACK);
    }

    #[test]
    fn the_tour_shows_each_body_and_blends() {
        let time = |place: f32| place * 100.0 / 12.0;
        for (index, body) in BODIES.iter().enumerate() {
            let t = time(index as f32 + 0.4);
            assert_eq!(colours(planets, t, &front(0)), colours(*body, t, &front(0)));
        }
        let t = time(5.94);
        let mixed = colours(planets, t, &front(0));
        assert_ne!(mixed, colours(saturn, t, &front(0)));
        assert_ne!(mixed, colours(sun, t, &front(0)));
    }

    #[test]
    fn scale_and_seed_change_the_globe() {
        let base = colours(earth, 0.0, &front(0));
        let scaled = Params {
            scale: 600.0,
            ..front(0)
        };
        let seeded = Params {
            seed: 4,
            ..front(0)
        };
        assert_ne!(base, colours(earth, 0.0, &scaled));
        assert_ne!(base, colours(earth, 0.0, &seeded));
    }

    #[test]
    fn golden_hashes_are_distinct() {
        let hashes = BODIES.map(golden);
        for i in 0..hashes.len() {
            for j in (i + 1)..hashes.len() {
                assert_ne!(hashes[i], hashes[j]);
            }
        }
        assert_eq!(golden(planets), hashes[0]);
    }
}
