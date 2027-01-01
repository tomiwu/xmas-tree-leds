//! The effect engine: effect functions, the effect table and `render`.
//!
//! An effect is a pure function. It gets a position and a time. It returns a
//! colour. It holds no state, it does no I/O and it does not read a clock.
//! Time is an argument. All lengths are in millimetres.

use core::f32::consts::TAU;

use crate::color::{Hsv, Rgb, hsv_to_rgb};
pub use crate::effects_blocks::{blocks, hourglass};
pub use crate::effects_fireworks::fireworks;
pub use crate::effects_fluid::{bouncing_balls, lava_lamp, tornado};
pub use crate::effects_kmb::kmb;
pub use crate::effects_more::{aurora, candy, fire, snow, sweep, twinkle};
pub use crate::effects_orbits::orbits;
pub use crate::effects_planets::{earth, jupiter, mars, moon, planets, saturn, sun};
pub use crate::effects_show::tree_show;
pub use crate::effects_text::{emoji_all, text, text_rainbow};
pub use crate::effects_volume::{helix, shockwaves, tilt_plane};
use crate::frame::{Frame, PixelPos};
use crate::layout::Layout;
use crate::text::Text;
use crate::vec3::Vec3;

/// The type of an effect function: position, time in seconds, parameters.
pub type EffectFn = fn(Vec3, f32, &Params) -> Rgb;

/// The sparkle pattern changes this many times for each speed unit.
const SPARKLE_STEPS: f32 = 8.0;

/// One sparkle pixel in this many is lit.
const SPARKLE_ODDS: u32 = 16;

/// The parameters that all effects share.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Params {
    /// The cycles of the effect in each second.
    pub speed: f32,
    /// The main colour.
    pub color_a: Rgb,
    /// The second colour.
    pub color_b: Rgb,
    /// The length of the spatial pattern, in millimetres.
    pub scale: f32,
    /// The seed for the random effects.
    pub seed: u32,
    /// The text of the effects `text` and `text_rainbow`.
    pub text: Text,
    /// The place and the motion of the text.
    pub layout: Layout,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            speed: 0.25,
            color_a: Rgb::WHITE,
            color_b: Rgb::BLACK,
            scale: 1000.0,
            seed: 0,
            text: Text::default(),
            layout: Layout::default(),
        }
    }
}

/// A named effect.
#[derive(Clone, Copy, Debug)]
pub struct Effect {
    /// The name that the command language uses.
    pub name: &'static str,
    /// The effect function.
    pub func: EffectFn,
}

/// All effects. The command language uses the names.
pub static EFFECTS: [Effect; 34] = [
    Effect {
        name: "solid",
        func: solid,
    },
    Effect {
        name: "rainbow_height",
        func: rainbow_height,
    },
    Effect {
        name: "spiral_chase",
        func: spiral_chase,
    },
    Effect {
        name: "rotating_plane",
        func: rotating_plane,
    },
    Effect {
        name: "sparkle",
        func: sparkle,
    },
    Effect {
        name: "breathe",
        func: breathe,
    },
    Effect {
        name: "fire",
        func: fire,
    },
    Effect {
        name: "snow",
        func: snow,
    },
    Effect {
        name: "twinkle",
        func: twinkle,
    },
    Effect {
        name: "aurora",
        func: aurora,
    },
    Effect {
        name: "sweep",
        func: sweep,
    },
    Effect {
        name: "candy",
        func: candy,
    },
    Effect {
        name: "planets",
        func: planets,
    },
    Effect {
        name: "sun",
        func: sun,
    },
    Effect {
        name: "moon",
        func: moon,
    },
    Effect {
        name: "earth",
        func: earth,
    },
    Effect {
        name: "mars",
        func: mars,
    },
    Effect {
        name: "jupiter",
        func: jupiter,
    },
    Effect {
        name: "saturn",
        func: saturn,
    },
    Effect {
        name: "orbits",
        func: orbits,
    },
    Effect {
        name: "helix",
        func: helix,
    },
    Effect {
        name: "shockwaves",
        func: shockwaves,
    },
    Effect {
        name: "tilt_plane",
        func: tilt_plane,
    },
    Effect {
        name: "blocks",
        func: blocks,
    },
    Effect {
        name: "lava_lamp",
        func: lava_lamp,
    },
    Effect {
        name: "hourglass",
        func: hourglass,
    },
    Effect {
        name: "tornado",
        func: tornado,
    },
    Effect {
        name: "bouncing_balls",
        func: bouncing_balls,
    },
    Effect {
        name: "tree_show",
        func: tree_show,
    },
    Effect {
        name: "kmb",
        func: kmb,
    },
    Effect {
        name: "fireworks",
        func: fireworks,
    },
    Effect {
        name: "text",
        func: text,
    },
    Effect {
        name: "text_rainbow",
        func: text_rainbow,
    },
    Effect {
        name: "emoji",
        func: emoji_all,
    },
];

/// Return the effect with this name, if it exists.
pub fn find_effect(name: &str) -> Option<&'static Effect> {
    EFFECTS.iter().find(|effect| effect.name == name)
}

/// Return the effect after `current` in the playlist. The playlist goes through
/// all effects except `solid` and then starts again. The effect after `solid`
/// is the second effect.
pub fn next_effect(current: &Effect) -> &'static Effect {
    let index = EFFECTS
        .iter()
        .position(|effect| effect.name == current.name)
        .unwrap_or(0);
    &EFFECTS[1 + index % (EFFECTS.len() - 1)]
}

/// Render one frame. Pixel `i` gets the colour of `effect` at `positions[i]`.
/// When the lengths differ, the shorter one decides. The other pixels stay as
/// they are. This function does not allocate.
pub fn render(
    frame: &mut Frame,
    positions: &[PixelPos],
    effect: EffectFn,
    t: f32,
    params: &Params,
) {
    for (pixel, pos) in frame.pixels_mut().iter_mut().zip(positions) {
        *pixel = effect(pos.to_vec3(), t, params);
    }
}

/// Return the part of `x` after the decimal point. The result is 0 to 1. A very
/// small negative `x` can give exactly 1 because of rounding.
pub(crate) fn fract(x: f32) -> f32 {
    x - libm::floorf(x)
}

/// Return `x` divided by the scale. A scale below 1 mm counts as 1 mm.
pub(crate) fn per_scale(x: f32, params: &Params) -> f32 {
    x / params.scale.max(1.0)
}

/// Blend from `a` to `b`. `k` = 0 gives `a` and `k` = 1 gives `b`. A `k` outside
/// 0 to 1 is clamped. A `k` that is not a number gives black.
pub(crate) fn blend(a: Rgb, b: Rgb, k: f32) -> Rgb {
    let k = k.clamp(0.0, 1.0);
    let channel = |from: u8, to: u8| (from as f32 + (to as f32 - from as f32) * k + 0.5) as u8;
    Rgb::new(channel(a.r, b.r), channel(a.g, b.g), channel(a.b, b.b))
}

/// Mix one value into a hash.
pub(crate) fn mix32(hash: u32, value: u32) -> u32 {
    let x = (hash ^ value).wrapping_mul(0x9E37_79B1);
    (x ^ (x >> 15)).wrapping_mul(0x85EB_CA6B)
}

/// All pixels have colour A.
pub fn solid(_pos: Vec3, _t: f32, params: &Params) -> Rgb {
    params.color_a
}

/// The hue follows the height. One hue cycle is one `scale`. The colours move
/// up the tree with time. Colour A and colour B are not used.
pub fn rainbow_height(pos: Vec3, t: f32, params: &Params) -> Rgb {
    let hue = per_scale(pos.z, params) + t * params.speed;
    hsv_to_rgb(Hsv::new(hue, 1.0, 1.0))
}

/// An arm of colour A turns around the tree and goes up like a spiral. Between
/// the arms the colour fades to colour B. One arm turn takes `scale` of height.
pub fn spiral_chase(pos: Vec3, t: f32, params: &Params) -> Rgb {
    let turn = libm::atan2f(pos.y, pos.x) / TAU;
    let phase = turn + per_scale(pos.z, params) - t * params.speed;
    blend(params.color_b, params.color_a, fract(phase))
}

/// A plane of colour A turns around the Z axis. The plane is `scale` thick on
/// each side. Away from the plane the colour is colour B.
pub fn rotating_plane(pos: Vec3, t: f32, params: &Params) -> Rgb {
    let angle = TAU * fract(t * params.speed);
    let normal = Vec3::new(-libm::sinf(angle), libm::cosf(angle), 0.0);
    let closeness = 1.0 - per_scale(libm::fabsf(pos.dot(normal)), params);
    blend(params.color_b, params.color_a, closeness)
}

/// A few pixels are colour A. The others are colour B. The seed, the position
/// and the time decide which pixels are lit.
pub fn sparkle(pos: Vec3, t: f32, params: &Params) -> Rgb {
    let step = libm::floorf(t * params.speed * SPARKLE_STEPS) as i32;
    let mut hash = mix32(params.seed, pos.x as i32 as u32);
    hash = mix32(hash, pos.y as i32 as u32);
    hash = mix32(hash, pos.z as i32 as u32);
    hash = mix32(hash, step as u32);
    let lit = (hash >> 8).is_multiple_of(SPARKLE_ODDS);
    if lit { params.color_a } else { params.color_b }
}

/// All pixels fade between colour B and colour A with a smooth wave.
pub fn breathe(_pos: Vec3, t: f32, params: &Params) -> Rgb {
    let wave = 0.5 - 0.5 * libm::cosf(TAU * t * params.speed);
    blend(params.color_b, params.color_a, wave)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::spiral::{SpiralParams, spiral_positions};
    use proptest::prelude::*;

    pub(crate) const A: Rgb = Rgb::new(200, 100, 0);
    pub(crate) const B: Rgb = Rgb::new(0, 0, 100);

    pub(crate) fn params() -> Params {
        Params {
            speed: 1.0,
            color_a: A,
            color_b: B,
            scale: 1000.0,
            seed: 7,
            text: Text::default(),
            layout: crate::layout::Layout::default(),
        }
    }

    fn at(effect: EffectFn, x: f32, y: f32, z: f32, t: f32) -> Rgb {
        effect(Vec3::new(x, y, z), t, &params())
    }

    pub(crate) fn tree_positions() -> crate::spiral::Positions {
        spiral_positions(&SpiralParams {
            count: 500,
            height: 3500.0,
            base_diameter: 1500.0,
            top_diameter: 0.0,
            turn_spacing: 250.0,
        })
        .unwrap()
    }

    pub(crate) fn frame_hash(frame: &Frame) -> u64 {
        let mut hash = 0xcbf2_9ce4_8422_2325_u64;
        for pixel in frame.pixels() {
            for byte in [pixel.r, pixel.g, pixel.b] {
                hash = (hash ^ byte as u64).wrapping_mul(0x0000_0100_0000_01b3);
            }
        }
        hash
    }

    pub(crate) fn golden(effect: EffectFn) -> u64 {
        let positions = tree_positions();
        let mut frame = Frame::new(500).unwrap();
        render(&mut frame, &positions, effect, 1.3, &params());
        frame_hash(&frame)
    }

    /// Return the number of tree pixels that have colour A in the golden frame.
    pub(crate) fn lit_count(effect: EffectFn) -> usize {
        let mut frame = Frame::new(500).unwrap();
        render(&mut frame, &tree_positions(), effect, 1.3, &params());
        frame.pixels().iter().filter(|c| **c == A).count()
    }

    #[test]
    fn table_has_the_unique_names() {
        let names: [&str; 34] = core::array::from_fn(|i| EFFECTS[i].name);
        assert_eq!(
            names,
            [
                "solid",
                "rainbow_height",
                "spiral_chase",
                "rotating_plane",
                "sparkle",
                "breathe",
                "fire",
                "snow",
                "twinkle",
                "aurora",
                "sweep",
                "candy",
                "planets",
                "sun",
                "moon",
                "earth",
                "mars",
                "jupiter",
                "saturn",
                "orbits",
                "helix",
                "shockwaves",
                "tilt_plane",
                "blocks",
                "lava_lamp",
                "hourglass",
                "tornado",
                "bouncing_balls",
                "tree_show",
                "kmb",
                "fireworks",
                "text",
                "text_rainbow",
                "emoji"
            ]
        );
    }

    #[test]
    fn the_playlist_skips_solid_and_wraps() {
        let mut effect = &EFFECTS[0];
        let mut names = std::vec::Vec::new();
        for _ in 0..EFFECTS.len() {
            effect = next_effect(effect);
            names.push(effect.name);
        }
        assert_eq!(names[0], "rainbow_height");
        assert_eq!(names[EFFECTS.len() - 5], "fireworks");
        assert_eq!(names[EFFECTS.len() - 4], "text");
        assert_eq!(names[EFFECTS.len() - 3], "text_rainbow");
        assert_eq!(names[EFFECTS.len() - 2], "emoji");
        assert_eq!(names[EFFECTS.len() - 1], "rainbow_height");
        assert!(!names.contains(&"solid"));
    }

    #[test]
    fn find_effect_by_name() {
        let found = find_effect("breathe").unwrap();
        assert_eq!(found.name, "breathe");
        assert!(find_effect("nothing").is_none());
    }

    #[test]
    fn default_params() {
        let p = Params::default();
        assert_eq!((p.color_a, p.color_b, p.seed), (Rgb::WHITE, Rgb::BLACK, 0));
        assert!(p.speed > 0.0 && p.scale > 0.0);
    }

    #[test]
    fn solid_gives_color_a() {
        assert_eq!(at(solid, 1.0, 2.0, 3.0, 4.0), A);
    }

    #[test]
    fn rainbow_height_table() {
        assert_eq!(at(rainbow_height, 0.0, 0.0, 0.0, 0.0), Rgb::new(255, 0, 0));
        assert_eq!(
            at(rainbow_height, 9.0, 9.0, 500.0, 0.0),
            Rgb::new(0, 255, 255)
        );
        assert_eq!(
            at(rainbow_height, 0.0, 0.0, 0.0, 0.5),
            Rgb::new(0, 255, 255)
        );
        assert_eq!(
            at(rainbow_height, 0.0, 0.0, 1000.0, 0.0),
            Rgb::new(255, 0, 0)
        );
    }

    #[test]
    fn spiral_chase_table() {
        assert_eq!(at(spiral_chase, 1000.0, 0.0, 0.0, 0.0), B);
        assert_eq!(
            at(spiral_chase, 1000.0, 0.0, 0.0, 0.25),
            Rgb::new(150, 75, 25)
        );
        assert_eq!(
            at(spiral_chase, 0.0, 1000.0, 0.0, 0.0),
            Rgb::new(50, 25, 75)
        );
        assert_eq!(
            at(spiral_chase, 1000.0, 0.0, 500.0, 0.0),
            Rgb::new(100, 50, 50)
        );
    }

    #[test]
    fn rotating_plane_table() {
        assert_eq!(at(rotating_plane, 1000.0, 0.0, 0.0, 0.0), A);
        assert_eq!(
            at(rotating_plane, 0.0, 500.0, 0.0, 0.0),
            Rgb::new(100, 50, 50)
        );
        assert_eq!(at(rotating_plane, 0.0, 1000.0, 0.0, 0.0), B);
        assert_eq!(at(rotating_plane, 0.0, 1000.0, 0.0, 0.25), A);
        assert_eq!(at(rotating_plane, -1000.0, 0.0, 0.0, 0.25), B);
    }

    #[test]
    fn breathe_table() {
        assert_eq!(at(breathe, 0.0, 0.0, 0.0, 0.0), B);
        assert_eq!(at(breathe, 0.0, 0.0, 0.0, 0.5), A);
        assert_eq!(at(breathe, 5.0, 5.0, 5.0, 0.25), Rgb::new(100, 50, 50));
    }

    #[test]
    fn sparkle_is_repeatable_and_sparse() {
        let positions = tree_positions();
        let lit = |seed: u32, t: f32| {
            let p = Params { seed, ..params() };
            positions
                .iter()
                .map(|pos| sparkle(pos.to_vec3(), t, &p))
                .collect::<heapless::Vec<Rgb, 1024>>()
        };
        let first = lit(1, 0.0);
        assert_eq!(first, lit(1, 0.0));
        assert_ne!(first, lit(2, 0.0));
        assert_ne!(first, lit(1, 0.5));
        assert_eq!(first, lit(1, 0.01));
        let count = first.iter().filter(|c| **c == A).count();
        assert!((10..=60).contains(&count), "lit pixels: {count}");
        assert!(first.iter().all(|c| *c == A || *c == B));
    }

    #[test]
    fn blend_clamps_and_survives_nan() {
        assert_eq!(blend(A, B, -1.0), A);
        assert_eq!(blend(A, B, 2.0), B);
        assert_eq!(blend(A, B, f32::NAN), Rgb::BLACK);
    }

    #[test]
    fn scale_below_one_does_not_divide_by_zero() {
        let p = Params {
            scale: 0.0,
            ..params()
        };
        assert_eq!(per_scale(5.0, &p), 5.0);
    }

    #[test]
    fn render_writes_each_pixel_from_its_position() {
        let positions = [PixelPos::new(0, 0, 0), PixelPos::new(0, 0, 500)];
        let mut frame = Frame::new(3).unwrap();
        frame.fill(Rgb::WHITE);
        render(&mut frame, &positions, rainbow_height, 0.0, &params());
        assert_eq!(
            frame.pixels(),
            [Rgb::new(255, 0, 0), Rgb::new(0, 255, 255), Rgb::WHITE]
        );
    }

    #[test]
    fn render_stops_at_the_shorter_input() {
        let positions = [PixelPos::new(0, 0, 0); 4];
        let mut frame = Frame::new(2).unwrap();
        render(&mut frame, &positions, solid, 0.0, &params());
        assert_eq!(frame.pixels(), [A, A]);
    }

    #[test]
    fn every_effect_survives_bad_numbers() {
        let bad = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1e30, -1e30, 0.0];
        for effect in &EFFECTS {
            for &v in &bad {
                let p = Params {
                    speed: v,
                    scale: v,
                    ..params()
                };
                let _ = (effect.func)(Vec3::new(v, v, v), v, &p);
            }
        }
    }

    proptest! {
        #[test]
        fn every_effect_never_panics(
            x in any::<f32>(), y in any::<f32>(), z in any::<f32>(),
            t in any::<f32>(), speed in any::<f32>(), scale in any::<f32>(),
            seed in any::<u32>(),
        ) {
            let p = Params { speed, scale, seed, ..params() };
            for effect in &EFFECTS {
                let _ = (effect.func)(Vec3::new(x, y, z), t, &p);
            }
        }
    }

    /// Return true when each channel of `c` is between the channels of `a` and `b`.
    pub(crate) fn between(c: Rgb, a: Rgb, b: Rgb) -> bool {
        let inside = |v: u8, x: u8, y: u8| x.min(y) <= v && v <= x.max(y);
        inside(c.r, a.r, b.r) && inside(c.g, a.g, b.g) && inside(c.b, a.b, b.b)
    }

    proptest! {
        #[test]
        fn every_effect_gives_valid_output_for_real_inputs(
            x in any::<i16>(), y in any::<i16>(), z in any::<i16>(),
            t in 0.0f32..100_000.0, speed in -10.0f32..10.0, scale in 1.0f32..10_000.0,
            seed in any::<u32>(),
        ) {
            let p = Params { speed, scale, seed, ..params() };
            let pos = PixelPos::new(x, y, z).to_vec3();
            prop_assert_eq!(solid(pos, t, &p), A);
            let s = sparkle(pos, t, &p);
            prop_assert!(s == A || s == B);
            for effect in [spiral_chase, rotating_plane, breathe] {
                prop_assert!(between(effect(pos, t, &p), A, B));
            }
            let r = rainbow_height(pos, t, &p);
            let (lo, hi) = (r.r.min(r.g).min(r.b), r.r.max(r.g).max(r.b));
            prop_assert_eq!((lo, hi), (0, 255));
        }
    }

    #[test]
    fn golden_hash_solid() {
        assert_eq!(golden(solid), 2879532435832612965);
    }

    #[test]
    fn golden_hash_rainbow_height() {
        assert_eq!(golden(rainbow_height), 15732383991706625676);
    }

    #[test]
    fn golden_hash_spiral_chase() {
        assert_eq!(golden(spiral_chase), 5411191493572974053);
    }

    #[test]
    fn golden_hash_rotating_plane() {
        assert_eq!(golden(rotating_plane), 18285411536523748684);
    }

    #[test]
    fn golden_hash_sparkle() {
        assert_eq!(golden(sparkle), 12018461512752718565);
    }

    #[test]
    fn golden_hash_breathe() {
        assert_eq!(golden(breathe), 16636580958116950801);
    }
}
