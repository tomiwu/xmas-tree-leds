//! Building and pouring 3D effects: `blocks` and `hourglass`.
//!
//! `blocks` drops glowing blocks from the top of the tree to build the full
//! cone from the bottom up. `hourglass` drains glowing sand from the top half
//! through a narrow waist into the bottom half. Both wrap seamlessly at 100 s.

use core::f32::consts::TAU;

use crate::color::{Hsv, Rgb, hsv_to_rgb};
use crate::effect::{Params, blend, fract, mix32};
use crate::effects_fireworks::{add, dim};
use crate::effects_more::{smooth, unit_hash};
use crate::effects_space::{glow, phase, sin_turns, size, view};
use crate::vec3::Vec3;

/// The height of the tree, in millimetres.
const TREE_H: f32 = 3000.0;

/// The number of stacked layers in `blocks`.
const LAYERS: usize = 10;

/// The number of angular blocks in each layer of `blocks`.
const SECTORS: usize = 3;

/// The total number of blocks that build the tree.
const TOTAL_BLOCKS: usize = LAYERS * SECTORS;

/// The height of one block layer, in millimetres.
const LAYER_H: f32 = TREE_H / LAYERS as f32;

/// The cycles of `blocks` in each effect cycle (~25 s per build at speed 0.25).
const BLOCKS_RATE: f32 = 0.16;

/// The end of the building phase in `blocks`. After this, the tree flashes and resets.
const BUILD_END: f32 = 0.86;

/// The height of the hourglass waist, in millimetres.
const WAIST_Z: f32 = 1550.0;

/// The cycles of `hourglass` in each effect cycle (~20 s per pour at speed 0.25).
const HOURGLASS_RATE: f32 = 0.20;

/// The end of the pouring phase in `hourglass`.
const POUR_END: f32 = 0.84;

/// Return `true` when the user kept the default white and black colours.
fn uses_default(params: &Params) -> bool {
    params.color_a == Rgb::WHITE && params.color_b == Rgb::BLACK
}

/// Return the colour of block `index`. Default uses vivid rainbow hues.
fn block_color(index: usize, params: &Params) -> Rgb {
    let hash = unit_hash(mix32(params.seed, index as u32));
    if uses_default(params) {
        let hue = fract(index as f32 * 0.19 + hash * 0.12);
        return hsv_to_rgb(Hsv::new(hue, 0.92, 1.0));
    }
    blend(params.color_a, params.color_b, hash)
}

/// Return the sector index (0..SECTORS) for a pixel in the view frame.
fn sector_of(v: Vec3) -> usize {
    let angle = fract(libm::atan2f(v.y, v.x) / TAU);
    ((angle * SECTORS as f32) as usize).min(SECTORS - 1)
}

/// Return the layer index (0..LAYERS) for height `z`.
fn layer_of(z: f32) -> usize {
    ((z / LAYER_H).clamp(0.0, (LAYERS - 1) as f32)) as usize
}

/// Return the stacked colour of a pixel when `done` blocks are locked in place.
fn stacked_color(v: Vec3, done: usize, params: &Params) -> Rgb {
    let layer = layer_of(v.z);
    let sector = sector_of(v);
    let index = layer * SECTORS + sector;
    if index >= done {
        return params.color_b;
    }
    let within = fract(v.z / LAYER_H);
    let seam = 0.72 + 0.28 * glow((within - 0.5).abs(), 0.48);
    dim(block_color(index, params), seam)
}

/// Return the falling block colour if the pixel is inside the active falling block.
fn falling_color(v: Vec3, done: usize, drop_t: f32, params: &Params) -> Rgb {
    if done >= TOTAL_BLOCKS || sector_of(v) != done % SECTORS {
        return Rgb::BLACK;
    }
    let target_z = (done / SECTORS) as f32 * LAYER_H;
    let fall = drop_t * drop_t;
    let bottom = TREE_H - (TREE_H - target_z) * fall;
    let center = bottom + LAYER_H * 0.5;
    let w = glow((v.z - center).abs(), LAYER_H * 0.85);
    let bright = blend(block_color(done, params), Rgb::WHITE, 0.45);
    dim(bright, w)
}

/// Falling glowing blocks that build the tree from the bottom up, flash and reset.
pub fn blocks(pos: Vec3, t: f32, params: &Params) -> Rgb {
    let v = view(pos, params);
    let u = fract(phase(t, params, BLOCKS_RATE) + 0.18);
    if u < BUILD_END {
        let step = (u / BUILD_END) * TOTAL_BLOCKS as f32;
        let done = (step as usize).min(TOTAL_BLOCKS);
        let stacked = stacked_color(v, done, params);
        let falling = falling_color(v, done, fract(step), params);
        return add(stacked, falling);
    }
    let full = stacked_color(v, TOTAL_BLOCKS, params);
    let tail = (u - BUILD_END) / (1.0 - BUILD_END);
    if tail < 0.65 {
        let pulse = 0.5 + 0.5 * sin_turns(tail * 4.0);
        return blend(full, Rgb::WHITE, 0.45 * pulse);
    }
    blend(full, params.color_b, smooth((tail - 0.65) / 0.35))
}

/// Return the sand colour of `hourglass`.
fn sand_color(params: &Params) -> Rgb {
    if params.color_a == Rgb::WHITE {
        Rgb::new(255, 190, 40)
    } else {
        params.color_a
    }
}

/// Return the brightness of the falling sand stream between `bot` and `WAIST_Z`.
fn stream_level(v: Vec3, bot: f32, t: f32, params: &Params) -> f32 {
    if v.z < bot || v.z > WAIST_Z {
        return 0.0;
    }
    let width = 110.0 * size(params).clamp(0.6, 1.6);
    let ribbon = glow(libm::fabsf(v.x), width);
    let grains = 0.65 + 0.35 * sin_turns(v.z / 240.0 + phase(t, params, 2.4));
    ribbon * grains
}

/// Return the hourglass sand brightness at `v` for fill fraction `fill` (0 to 1).
fn hourglass_level(v: Vec3, fill: f32, t: f32, params: &Params) -> f32 {
    let top_level = WAIST_Z + (TREE_H - WAIST_Z) * (1.0 - fill);
    let cone_peak = 160.0 * (1.0 - (libm::fabsf(v.x) / 650.0).clamp(0.0, 1.0));
    let bot_level = WAIST_Z * fill + cone_peak * smooth(fill);
    let in_top = if v.z >= WAIST_Z && v.z <= top_level {
        glow((v.z - top_level).max(0.0), 120.0) * 0.90
    } else {
        0.0
    };
    let in_bot = if v.z <= bot_level { 0.95 } else { 0.0 };
    let stream = stream_level(v, bot_level, t, params);
    in_top.max(in_bot).max(stream)
}

/// 3D hourglass: sand drains from the top chamber through a glowing waist and piles up.
pub fn hourglass(pos: Vec3, t: f32, params: &Params) -> Rgb {
    let v = view(pos, params);
    let u = fract(phase(t, params, HOURGLASS_RATE));
    let sand = sand_color(params);
    let waist = dim(
        Rgb::new(160, 220, 255),
        0.55 * glow((v.z - WAIST_Z).abs(), 85.0),
    );
    let fill = (u / POUR_END).clamp(0.0, 1.0);
    let level = hourglass_level(v, fill, t, params);
    let base = add(blend(params.color_b, sand, level), waist);
    if u < POUR_END {
        return base;
    }
    let tail = (u - POUR_END) / (1.0 - POUR_END);
    if tail < 0.60 {
        return blend(base, Rgb::WHITE, 0.35 * sin_turns(tail * 2.5).max(0.0));
    }
    let start = add(
        blend(params.color_b, sand, hourglass_level(v, 0.0, t, params)),
        waist,
    );
    blend(base, start, smooth((tail - 0.60) / 0.40))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effects_space::tests::{check_front, check_motion, colours, front, light};

    #[test]
    fn blocks_and_hourglass_move_and_wrap_cleanly() {
        check_motion(blocks);
        check_motion(hourglass);
    }

    #[test]
    fn blocks_and_hourglass_follow_the_front_angle() {
        check_front(blocks);
        check_front(hourglass);
    }

    #[test]
    fn blocks_builds_from_bottom_to_top_and_flashes() {
        let p = front(0);
        // Early in build: low light, later: much higher light.
        let early = light(&colours(blocks, 21.0, &p));
        let late = light(&colours(blocks, 15.0, &p));
        assert!(late > early * 3);
        // Custom colours work too.
        let custom = Params {
            color_a: Rgb::new(255, 0, 0),
            color_b: Rgb::new(0, 0, 255),
            ..p
        };
        assert!(light(&colours(blocks, 15.0, &custom)) > 1000);
        // Flash and fade phases near the end of the 25 s cycle (shifted by 4.5 s).
        let flash = light(&colours(blocks, 18.0, &p));
        let fade = light(&colours(blocks, 20.4, &p));
        assert!(flash > fade);
    }

    #[test]
    fn hourglass_drains_top_and_fills_bottom() {
        let p = front(0);
        let top = Vec3::new(0.0, -200.0, 2400.0);
        let bot = Vec3::new(0.0, -500.0, 300.0);
        // Near start: top has sand, bottom does not.
        assert!(light(&[hourglass(top, 0.5, &p)]) > light(&[hourglass(bot, 0.5, &p)]));
        // Near end of pour (u ~ 0.80 -> t ~ 16 s): bottom has sand, top is empty.
        assert!(light(&[hourglass(bot, 16.0, &p)]) > light(&[hourglass(top, 16.0, &p)]));
        // Custom sand colour and reset phase.
        let custom = Params {
            color_a: Rgb::new(0, 255, 180),
            ..p
        };
        assert!(light(&[hourglass(bot, 16.0, &custom)]) > 100);
        assert!(light(&colours(hourglass, 17.5, &p)) > light(&colours(hourglass, 19.9, &p)));
    }
}
