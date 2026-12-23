//! The planet effects: `planets`, `sun`, `moon`, `earth`, `mars`, `jupiter` and
//! `saturn`.
//!
//! The tree is a globe. A line from the virtual centre through a pixel gives a
//! point on a sphere. Thus the picture goes around the full tree. The sphere is
//! stretched along Z to fit the tall cone. Each body spins around Z. The light
//! is fixed in the view frame, so the surface moves through day and night.
//! The colours A and B are not used. `scale` sets the size of the surface
//! detail. The seed changes the surface.

use crate::color::Rgb;
use crate::effect::{EffectFn, Params, blend, fract};
use crate::effects_fireworks::{add, dim};
use crate::effects_more::smooth;
use crate::effects_space::{glow, noise3, phase, sin_turns, size, turn, unit, view};
use crate::vec3::Vec3;

/// The height of the virtual centre, in millimetres.
const CENTER_MM: f32 = 1300.0;

/// The height counts this much. A value below 1 stretches the globe along Z.
const SQUASH: f32 = 0.42;

/// The turns of a body in each effect cycle. One turn takes 10 s at speed 0.25.
const SPIN: f32 = 0.4;

/// The tours through all bodies in each effect cycle. At speed 0.25, one tour
/// takes 50 s and one body takes about 8 s.
const TOUR: f32 = 0.08;

/// The blend to the next body starts at this part of the time of a body.
const BLEND_START: f32 = 0.88;

/// The brightness of the night side.
const NIGHT: f32 = 0.07;

/// The direction of the light in the view frame. The length is about 1.
const LIGHT: Vec3 = Vec3::new(-0.55, 0.80, 0.25);

/// The normal of the ring plane of Saturn in the view frame. The length is about 1.
const RING_NORMAL: Vec3 = Vec3::new(0.24, 0.30, 0.92);

/// The brightness of flat ground on the Moon. The rest of the range is for the
/// rims of the craters, because `dim` stops at 1.
const MOON_FLAT: f32 = 0.69;

/// The craters of the Moon: the direction and the size.
const CRATERS: [(Vec3, f32); 7] = [
    (Vec3::new(0.10, 0.95, -0.30), 0.30),
    (Vec3::new(0.85, 0.40, 0.34), 0.26),
    (Vec3::new(0.75, -0.55, -0.37), 0.32),
    (Vec3::new(-0.20, -0.90, 0.39), 0.28),
    (Vec3::new(-0.90, -0.30, -0.32), 0.30),
    (Vec3::new(-0.70, 0.55, 0.46), 0.24),
    (Vec3::new(0.30, 0.45, 0.84), 0.25),
];

/// The bodies of the effect `planets`, in the order of the tour.
const BODIES: [EffectFn; 6] = [sun, moon, earth, mars, jupiter, saturn];

/// Return the point on the globe for a pixel, in the view frame.
fn globe(pos: Vec3, params: &Params) -> Vec3 {
    let v = view(pos, params);
    unit(Vec3::new(v.x, v.y, (v.z - CENTER_MM) * SQUASH))
}

/// Return the point on the spinning surface for a point on the globe.
fn surface(globe: Vec3, t: f32, params: &Params) -> Vec3 {
    turn(globe, -phase(t, params, SPIN))
}

/// Return noise on the surface. A bigger `scale` gives bigger spots.
fn spots(point: Vec3, detail: f32, params: &Params) -> f32 {
    noise3(params.seed, point * (detail / size(params)))
}

/// Return 0 below `edge` and 1 above it, with a ramp of the width `soft`.
fn step(x: f32, edge: f32, soft: f32) -> f32 {
    smooth(((x - edge) / soft + 0.5).clamp(0.0, 1.0))
}

/// Return the colour with day and night for a light from `light`.
fn shade(color: Rgb, globe: Vec3, light: Vec3) -> Rgb {
    let day = step(globe.dot(light), 0.1, 0.7);
    dim(color, NIGHT + (1.0 - NIGHT) * day)
}

/// Return the part of polar ice, 0 to 1. `edge` is the edge of the north cap.
/// The south cap is bigger, because the tree ends before the south pole.
fn ice(point: Vec3, edge: f32) -> f32 {
    step(libm::fabsf(point.z - 0.15), edge, 0.08)
}

/// Show the Sun, the Moon, Earth, Mars, Jupiter and Saturn one after the other.
/// Each body blends smoothly into the next one.
pub fn planets(pos: Vec3, t: f32, params: &Params) -> Rgb {
    let place = fract(phase(t, params, TOUR)) * BODIES.len() as f32;
    let index = place as usize % BODIES.len();
    let color = BODIES[index](pos, t, params);
    let k = (fract(place) - BLEND_START) / (1.0 - BLEND_START);
    if k <= 0.0 {
        return color;
    }
    let next = BODIES[(index + 1) % BODIES.len()](pos, t, params);
    blend(color, next, smooth(k.min(1.0)))
}

/// The Sun: a glowing star with granules and flares. It has no night side. The
/// brightness goes down to the poles.
pub fn sun(pos: Vec3, t: f32, params: &Params) -> Rgb {
    let globe = globe(pos, params);
    let point = surface(globe, t, params);
    let back = turn(globe, phase(t, params, SPIN));
    let grain = 0.5 * (spots(point, 5.0, params) + spots(back, 4.0, params));
    let hot = blend(
        Rgb::new(255, 70, 0),
        Rgb::new(255, 190, 20),
        step(grain, 0.48, 0.4),
    );
    let flare = step(spots(back, 1.9, params), 0.72, 0.3);
    let color = blend(hot, Rgb::new(255, 245, 190), flare);
    dim(color, 1.0 - 0.45 * globe.z * globe.z)
}

/// Return the brightness of the craters at a point: 1 on flat ground, less on
/// the floor of a crater and more on its rim.
fn craters(point: Vec3) -> f32 {
    CRATERS.iter().fold(1.0, |level, &(centre, radius)| {
        let part = (point - centre).length() / radius;
        level - 0.6 * glow(part, 1.0) + 0.45 * glow(libm::fabsf(part - 1.0), 0.35)
    })
}

/// Return the colour of the ground of the Moon in full light. The rim of a
/// crater is brighter than flat ground.
fn moon_ground(point: Vec3, params: &Params) -> Rgb {
    let maria = step(spots(point, 2.1, params), 0.55, 0.2);
    let ground = blend(Rgb::new(240, 244, 255), Rgb::new(101, 107, 128), maria);
    dim(ground, MOON_FLAT * craters(point))
}

/// The Moon: silver-grey ground with dark maria and craters. The line between
/// day and night moves around the Moon.
pub fn moon(pos: Vec3, t: f32, params: &Params) -> Rgb {
    let globe = globe(pos, params);
    let point = surface(
        globe,
        t,
        &Params {
            speed: params.speed * 0.5,
            ..*params
        },
    );
    let light = turn(LIGHT, -phase(t, params, SPIN));
    shade(moon_ground(point, params), globe, light)
}

/// Earth: blue oceans, green and brown land, and white polar caps.
pub fn earth(pos: Vec3, t: f32, params: &Params) -> Rgb {
    let globe = globe(pos, params);
    let point = surface(globe, t, params);
    let height = 0.7 * spots(point, 2.0, params) + 0.3 * spots(point, 5.0, params);
    let dry = step(spots(point, 3.1, params), 0.55, 0.3);
    let land = blend(Rgb::new(10, 200, 20), Rgb::new(170, 85, 15), dry);
    let ground = blend(Rgb::new(0, 45, 255), land, step(height, 0.52, 0.08));
    shade(blend(ground, Rgb::WHITE, ice(point, 0.78)), globe, LIGHT)
}

/// Mars: rust-red ground, dark basalt and small, dim polar caps.
pub fn mars(pos: Vec3, t: f32, params: &Params) -> Rgb {
    let globe = globe(pos, params);
    let point = surface(globe, t, params);
    let dust = blend(
        Rgb::new(255, 45, 0),
        Rgb::new(255, 110, 25),
        spots(point, 4.0, params),
    );
    let basalt = step(spots(point, 2.2, params), 0.58, 0.15);
    let ground = blend(dust, Rgb::new(85, 18, 8), basalt);
    let cap = 0.75 * ice(point, 0.82);
    shade(blend(ground, Rgb::new(255, 225, 210), cap), globe, LIGHT)
}

/// Return the colour of a gas giant: bands along the latitude from `light` over
/// `middle` to `dark`. `bands` is the number of bands from pole to pole.
fn gas(latitude: f32, bands: f32, colors: [Rgb; 3]) -> Rgb {
    let wave = 1.0 + sin_turns(latitude * bands / 2.0);
    let first = blend(colors[0], colors[1], wave);
    blend(first, colors[2], wave - 1.0)
}

/// Jupiter: cream, ochre and rust bands with ripples, and the Great Red Spot.
pub fn jupiter(pos: Vec3, t: f32, params: &Params) -> Rgb {
    const BANDS: [Rgb; 3] = [
        Rgb::new(255, 215, 150),
        Rgb::new(235, 130, 35),
        Rgb::new(140, 45, 10),
    ];
    let globe = globe(pos, params);
    let point = surface(globe, t, params);
    let ripple = 0.16 * (spots(point, 4.5, params) - 0.5);
    let color = gas(point.z + ripple, 7.0, BANDS);
    let offset = point - Vec3::new(0.0, 0.95, -0.30);
    let away = Vec3::new(offset.x, offset.y, offset.z * 1.5).length();
    let spot = step(0.45 - away, 0.0, 0.1);
    shade(blend(color, Rgb::new(255, 15, 5), spot), globe, LIGHT)
}

/// Saturn: pale gold bands and a bright tilted ring around the equator. A dark
/// gap is on each side of the ring.
pub fn saturn(pos: Vec3, t: f32, params: &Params) -> Rgb {
    const BANDS: [Rgb; 3] = [
        Rgb::new(255, 205, 110),
        Rgb::new(230, 155, 50),
        Rgb::new(165, 95, 25),
    ];
    let globe = globe(pos, params);
    let point = surface(globe, t, params);
    let ripple = 0.10 * (spots(point, 3.0, params) - 0.5);
    let body = shade(gas(point.z + ripple, 5.0, BANDS), globe, LIGHT);
    let away = libm::fabsf(globe.dot(RING_NORMAL));
    let ring = step(0.17 - away, 0.0, 0.06);
    let grain = 0.75 + 0.25 * spots(point, 7.0, params);
    let ice = shade(dim(Rgb::new(255, 240, 215), grain), globe, LIGHT);
    let ice = add(ice, Rgb::new(50, 45, 38));
    blend(dim(body, step(away, 0.28, 0.08)), ice, ring)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effect::tests::golden;
    use crate::effects_space::tests::{check_front, check_motion, colours, front, light};

    /// Return the number of pixels in some frames for which `test` is true.
    fn count(effect: EffectFn, test: fn(&Rgb) -> bool) -> usize {
        let frames = (0..5).map(|k| colours(effect, k as f32 * 2.0, &front(0)));
        frames.map(|f| f.iter().filter(|c| test(c)).count()).sum()
    }

    fn blue(c: &Rgb) -> bool {
        c.b > 120 && c.r < 60 && c.g < 100
    }

    fn green(c: &Rgb) -> bool {
        c.g > 100 && c.r < 90 && c.b < 60
    }

    fn red(c: &Rgb) -> bool {
        c.r > 200 && c.g < 60 && c.b < 50
    }

    fn white(c: &Rgb) -> bool {
        c.r > 180 && c.g > 160 && c.b > 140
    }

    #[test]
    fn the_bodies_move_without_a_jump_and_follow_the_front() {
        for body in BODIES {
            check_motion(body);
            check_front(body);
        }
        check_motion(planets);
        check_front(planets);
    }

    #[test]
    fn each_body_has_its_colours() {
        assert!(count(earth, blue) > 100 && count(earth, green) > 60);
        assert!(count(earth, white) > 20);
        assert!(count(mars, red) > 60 && count(mars, blue) == 0);
        assert!(count(jupiter, red) > 20 && count(jupiter, green) == 0);
        assert!(count(saturn, white) > 40);
        let grey = |c: &Rgb| c.r.abs_diff(c.b) < 30;
        assert_eq!(count(moon, grey), 2500);
        let warm = |c: &Rgb| c.r > 130 && c.b < c.r;
        assert_eq!(count(sun, warm), 2500);
    }

    #[test]
    fn the_light_makes_day_and_night() {
        let side = |v: Vec3| Vec3::new(v.x * 500.0, v.y * -500.0, CENTER_MM);
        for body in [moon, earth, mars, jupiter, saturn] {
            let sum = |v: Vec3| {
                (0..20)
                    .map(|k| light(&[body(side(v), k as f32 * 100.0, &front(0))]))
                    .sum::<u32>()
            };
            assert!(sum(LIGHT) > 3 * sum(LIGHT * -1.0));
        }
    }

    #[test]
    fn the_night_moves_around_the_moon() {
        let pixel = Vec3::new(0.0, -400.0, CENTER_MM);
        let level = |k: i32| light(&[moon(pixel, k as f32, &front(0))]);
        let levels = || (0..10).map(level);
        assert!(levels().max().unwrap() > 5 * levels().min().unwrap());
    }

    #[test]
    fn a_crater_has_a_dark_floor_and_a_bright_rim() {
        let (centre, radius) = CRATERS[0];
        assert!(craters(centre) < 0.6);
        assert!(craters(centre + Vec3::new(-radius, 0.0, 0.0)) > 1.2);
        assert_eq!(craters(Vec3::new(0.0, 0.0, -1.0)), 1.0);
    }

    #[test]
    fn a_crater_rim_pixel_is_brighter_than_flat_ground() {
        // At the time 0, a point on the surface is the same point on the globe.
        let pixel = |d: Vec3, seed: u32| {
            let pos = Vec3::new(d.x * 500.0, d.y * -500.0, CENTER_MM + d.z * 500.0 / SQUASH);
            moon(pos, 0.0, &Params { seed, ..front(0) })
        };
        // Some seeds have no maria at the point. They give the brightest colour.
        let brightest = |d: Vec3| {
            let colors = (0..60).map(|seed| pixel(d, seed));
            colors.max_by_key(|c| light(&[*c])).unwrap()
        };
        let (centre, radius) = CRATERS[0];
        let rim = unit(centre + Vec3::new(-radius, 0.0, 0.0));
        let flat = unit(Vec3::new(-0.35, 0.80, 0.10));
        assert!(craters(rim) > 1.2 && craters(flat) == 1.0);
        let (rim, flat) = (brightest(rim), brightest(flat));
        assert!(rim.r > flat.r + 30 && rim.g > flat.g + 30 && rim.b > flat.b + 30);
        assert!(light(&[brightest(unit(centre))]) < light(&[flat]));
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
    fn scale_and_seed_change_the_surface() {
        let base = colours(earth, 0.0, &front(0));
        let scaled = Params {
            scale: 2000.0,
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
    fn golden_hashes() {
        let hashes = BODIES.map(golden);
        assert_eq!(
            hashes,
            [
                15314467870935351785,
                12496808880505845487,
                16253304120841343016,
                15344777507673939601,
                1151029382784875294,
                2167293618367147085
            ]
        );
        assert_eq!(golden(planets), 15314467870935351785);
    }
}
