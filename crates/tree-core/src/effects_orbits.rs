//! The effect `orbits`: a glowing Sun and three planets on tilted 3D orbits.
//!
//! The viewer looks at the front of the tree. Each body is a sphere in the view
//! frame. A pixel looks along the depth axis. It shows the sphere that is
//! nearest to the viewer. The back of the tree shows the same picture, but dim.
//! Colour B is the sky. Dim stars twinkle in the sky. The seed changes the
//! places of the stars. Colour A is not used. `scale` sets the size of the
//! bodies and of the orbits.

use crate::color::Rgb;
use crate::effect::{Params, blend};
use crate::effects_fireworks::{add, dim};
use crate::effects_more::smooth;
use crate::effects_space::{cos_turns, glow, noise3, phase, sin_turns, size, view};
use crate::vec3::Vec3;

/// The centre of the Sun in the view frame, in millimetres.
const SUN_CENTER: Vec3 = Vec3::new(0.0, 0.0, 750.0);

/// The radius of the Sun, in millimetres.
const SUN_RADIUS: f32 = 270.0;

/// The glow around the Sun goes this far from its centre, in millimetres.
const HALO_MM: f32 = 460.0;

/// The colour of the brightest star. The stars are dim, so the Sun and the
/// planets stay the focal point.
const STAR: Rgb = Rgb::new(42, 46, 60);

/// The size of one cell of the star noise, in millimetres.
const STAR_CELL_MM: f32 = 45.0;

/// A star is at a place where the noise is above this limit.
const STAR_LIMIT: f32 = 0.76;

/// The brightness of the back of the tree.
const BACK: f32 = 0.10;

/// The direction to the light for the planets. The length is 1.
const LIGHT: Vec3 = Vec3::new(-0.48, 0.64, 0.60);

/// The direction between the light and the viewer. It gives the bright point.
const SHINE: Vec3 = Vec3::new(-0.265, 0.906, 0.331);

/// One planet and its orbit.
struct Planet {
    /// The radius of the planet, in millimetres.
    radius: f32,
    /// The radius of the orbit, in millimetres.
    orbit: f32,
    /// The sine and the cosine of the tilt of the orbit.
    tilt: (f32, f32),
    /// The turns in each effect cycle.
    rate: f32,
    /// The place on the orbit at the time 0, in turns.
    start: f32,
    /// The two colours of the bands.
    colors: [Rgb; 2],
}

/// The planets: Earth, Mars and Jupiter.
const PLANETS: [Planet; 3] = [
    Planet {
        radius: 150.0,
        orbit: 560.0,
        tilt: (-0.766, 0.643),
        rate: 0.6,
        start: 0.40,
        colors: [Rgb::new(0, 60, 255), Rgb::new(0, 230, 90)],
    },
    Planet {
        radius: 130.0,
        orbit: 430.0,
        tilt: (0.50, 0.866),
        rate: 0.88,
        start: 0.05,
        colors: [Rgb::new(255, 20, 0), Rgb::new(255, 50, 5)],
    },
    Planet {
        radius: 180.0,
        orbit: 465.0,
        tilt: (0.970, 0.243),
        rate: 0.36,
        start: 0.75,
        colors: [Rgb::new(255, 190, 90), Rgb::new(200, 85, 10)],
    },
];

/// Return the centre of a planet in the view frame.
fn centre(planet: &Planet, t: f32, params: &Params) -> Vec3 {
    let turns = phase(t, params, planet.rate) + planet.start;
    let side = cos_turns(turns);
    let (sin, cos) = planet.tilt;
    let place = Vec3::new(side * cos, sin_turns(turns), side * sin);
    SUN_CENTER + place * (planet.orbit * size(params))
}

/// Return the normal and the depth of the front of a sphere at a pixel. The
/// result is `None` when the pixel is beside the sphere.
fn hit(v: Vec3, centre: Vec3, radius: f32) -> Option<(Vec3, f32)> {
    let (x, z) = (v.x - centre.x, v.z - centre.z);
    let rest = radius * radius - x * x - z * z;
    if rest <= 0.0 {
        return None;
    }
    let bulge = libm::sqrtf(rest);
    Some((Vec3::new(x, bulge, z) * (1.0 / radius), centre.y + bulge))
}

/// Return the colour of the Sun. It is white hot in the middle.
fn sun_color(normal: Vec3) -> Rgb {
    let middle = normal.y * normal.y;
    blend(Rgb::new(255, 90, 0), Rgb::new(255, 225, 120), middle)
}

/// Return the colour of a planet with diffuse light and a bright point.
fn planet_color(planet: &Planet, normal: Vec3) -> Rgb {
    let band = 0.5 + 0.5 * sin_turns(normal.z * 1.3);
    let color = blend(planet.colors[0], planet.colors[1], band);
    let diffuse = dim(color, 0.12 + 0.88 * normal.dot(LIGHT).max(0.0));
    let shine = normal.dot(SHINE).max(0.0);
    let shine = shine * shine * shine * shine;
    let shine = shine * shine * shine * shine;
    add(diffuse, dim(Rgb::WHITE, 0.6 * shine))
}

/// Return the light of the stars at a pixel. Most of the sky has no star.
fn stars(v: Vec3, t: f32, params: &Params) -> Rgb {
    let noise = noise3(params.seed, v * (1.0 / STAR_CELL_MM));
    let level = smooth(((noise - STAR_LIMIT) / 0.1).clamp(0.0, 1.0));
    // The noise value is different for each star. Thus the stars do not blink together.
    let wave = sin_turns(phase(t, params, 1.2) + 40.0 * noise);
    dim(STAR, level * (0.6 + 0.4 * wave))
}

/// Return the light of the Sun and the sky at a pixel, and the depth.
fn background(v: Vec3, t: f32, params: &Params) -> (Rgb, f32) {
    let size = size(params);
    if let Some((normal, depth)) = hit(v, SUN_CENTER, SUN_RADIUS * size) {
        return (sun_color(normal), depth);
    }
    let away = Vec3::new(v.x, 0.0, v.z - SUN_CENTER.z).length();
    let halo = 0.45 * glow(away, HALO_MM * size);
    let sky = add(params.color_b, stars(v, t, params));
    let color = add(sky, dim(Rgb::new(255, 80, 0), halo));
    (color, f32::NEG_INFINITY)
}

/// A glowing Sun is near the lower middle of the tree. Three planets move around
/// it. A planet goes in front of the Sun and behind it.
pub fn orbits(pos: Vec3, t: f32, params: &Params) -> Rgb {
    let v = view(pos, params);
    let mut nearest = background(v, t, params);
    for planet in &PLANETS {
        let front = hit(v, centre(planet, t, params), planet.radius * size(params));
        if let Some((normal, depth)) = front.filter(|front| front.1 > nearest.1) {
            nearest = (planet_color(planet, normal), depth);
        }
    }
    dim(nearest.0, if v.y < 0.0 { BACK } else { 1.0 })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effect::tests::golden;
    use crate::effects_space::tests::{check_front, check_motion, colours, front, light};

    /// Return the colour that the viewer sees at the centre of the Sun.
    fn at_sun(t: f32) -> Rgb {
        orbits(Vec3::new(0.0, -500.0, SUN_CENTER.z), t, &front(0))
    }

    /// Return the time when a planet is at this place of its orbit.
    fn time_at(planet: &Planet, place: f32) -> f32 {
        let turns = phase(1.0, &front(0), planet.rate);
        crate::effect::fract(place - planet.start) / turns
    }

    #[test]
    fn it_moves_without_a_jump_and_follows_the_front() {
        check_motion(orbits);
        check_front(orbits);
    }

    #[test]
    fn a_planet_passes_in_front_of_the_sun_and_behind_it() {
        let sun = sun_color(Vec3::new(0.0, 1.0, 0.0));
        let mars = &PLANETS[1];
        let before = at_sun(time_at(mars, 0.25));
        assert_ne!(before, sun);
        let behind = time_at(mars, 0.75);
        let place = centre(mars, behind, &front(0)) - SUN_CENTER;
        assert!(place.y < -400.0 && place.x.abs() < 5.0 && place.z.abs() < 5.0);
        // In some of these turns, the other planets are not in front of the Sun.
        let turn = 1.0 / phase(1.0, &front(0), mars.rate);
        assert!((0..10).any(|k| at_sun(behind + k as f32 * turn) == sun));
    }

    #[test]
    fn a_planet_has_a_light_side_and_a_dark_side() {
        for planet in &PLANETS {
            let level = |n: Vec3| light(&[planet_color(planet, n)]);
            assert!(level(LIGHT) > 2 * level(Vec3::new(0.7, 0.1, -0.7)));
            assert!(level(SHINE) > level(Vec3::new(0.0, 0.8, 0.6)));
        }
    }

    #[test]
    fn jupiter_stays_inside_the_cone_of_the_default_tree() {
        // The default tree is 3000 mm high and 1000 mm wide at the base.
        let (height, base) = (3000.0, 500.0);
        let slope = libm::sqrtf(1.0 + (base / height) * (base / height));
        let jupiter = &PLANETS[2];
        for k in 0..100 {
            let place = centre(jupiter, k as f32 * 0.2, &front(0));
            let side = base * (1.0 - place.z / height) - place.x.abs();
            assert!(side / slope >= jupiter.radius, "{place:?}");
        }
    }

    #[test]
    fn the_stars_are_sparse_and_dim_and_they_twinkle() {
        let sky = |t: f32| -> std::vec::Vec<Rgb> {
            let positions = crate::effect::tests::tree_positions();
            let upper = positions.iter().filter(|p| p.z > 1500);
            upper
                .map(|p| stars(view(p.to_vec3(), &front(0)), t, &front(0)))
                .collect()
        };
        let (first, later) = (sky(0.0), sky(1.5));
        let lit = first.iter().filter(|c| light(&[**c]) > 15).count();
        assert!(lit * 50 > first.len() && lit * 10 < first.len(), "{lit}");
        assert!(first.iter().all(|c| c.b <= STAR.b));
        assert_ne!(first, later);
    }

    #[test]
    fn a_sphere_has_an_edge() {
        let ball = |x: f32| hit(Vec3::new(x, 0.0, 0.0), Vec3::default(), 100.0);
        assert_eq!(ball(0.0), Some((Vec3::new(0.0, 1.0, 0.0), 100.0)));
        assert!(ball(99.0).unwrap().1 < 20.0);
        assert_eq!(ball(100.0), None);
    }

    #[test]
    fn the_back_is_dim_and_the_sky_is_colour_b() {
        let p = Params {
            color_b: Rgb::new(0, 0, 40),
            ..front(0)
        };
        // There is no star at this place.
        let far = |y: f32| orbits(Vec3::new(0.0, y, 2600.0), 0.0, &p);
        assert_eq!(
            (far(-9.0), far(9.0)),
            (Rgb::new(0, 0, 40), Rgb::new(0, 0, 4))
        );
        let half = |deg: u16| {
            let all = colours(orbits, 2.0, &front(deg));
            let positions = crate::effect::tests::tree_positions();
            let front: std::vec::Vec<Rgb> = (0..all.len())
                .filter(|i| positions[*i].y < 0)
                .map(|i| all[i])
                .collect();
            light(&front)
        };
        assert!(half(0) > 5 * half(180));
    }

    #[test]
    fn golden_hash_orbits() {
        assert_eq!(golden(orbits), 7648518371438320040);
    }
}
