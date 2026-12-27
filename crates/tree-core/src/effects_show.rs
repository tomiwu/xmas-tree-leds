//! The looping light show `tree_show`.
//!
//! The effect plays the dynamic megatree show of the reference video in a
//! loop of 48 s. The patterns move all the time. Spiral ribbons turn around
//! the tree and change their direction. Colour fills wipe down from the top
//! and up from the base. The brightness pulses on each beat of the music.

use core::f32::consts::TAU;

use crate::color::Rgb;
use crate::effect::{Params, fract, mix32};
use crate::effects_fireworks::dim;
use crate::effects_more::{lerp, smooth, unit_hash};
use crate::speed::WRAP_SECONDS;
use crate::vec3::Vec3;

/// The length of one loop, in seconds.
const LOOP_S: f32 = 48.0;

/// The loops in each effect cycle. At the default speed 0.25, one loop is 48 s.
const LOOP_RATE: f32 = 1.0 / 12.0;

/// The end time of each scene, in seconds of the loop.
const ENDS: [f32; 12] = [
    8.0, 12.0, 16.0, 20.0, 24.0, 26.0, 29.0, 32.0, 39.0, 40.0, 44.0, 48.0,
];

/// The height of the tree, in millimetres.
const TREE_H: f32 = 3000.0;

/// The turns of a spiral ribbon around the tree, from the base to the top.
const TURNS: f32 = 1.5;

/// The turns of the chunky spiral bands, from the base to the top.
const CHUNKY_TURNS: f32 = 1.0;

/// The turns of the thin white and blue spirals, from the base to the top.
const THIN_TURNS: f32 = 2.0;

/// The turns of the ribbon rotation in one loop.
const SPIN_TURNS: f32 = 36.0;

/// The size of the direction change of the ribbon rotation, in turns.
const SWING: f32 = 1.8;

/// The direction changes of the ribbon rotation in one loop.
const SWINGS: f32 = 4.0;

/// The turns of the thin spiral rotation in one loop.
const THIN_SPIN_TURNS: f32 = 20.0;

/// The beats of the music in one loop. The tempo is 160 beats each minute.
const BEATS: f32 = 128.0;

/// The width of the thin spirals, as a part of one spiral period.
const THIN_WIDTH: f32 = 0.09;

/// The width of the soft edge of a wipe, as a part of the tree height.
const EDGE: f32 = 0.05;

/// The shimmer steps in each second of the loop.
const SHIMMER_HZ: f32 = 10.0;

const GREEN: Rgb = Rgb::new(0, 255, 30);
const ORANGE: Rgb = Rgb::new(255, 110, 0);
const RED: Rgb = Rgb::new(255, 0, 0);
const CYAN: Rgb = Rgb::new(0, 220, 200);
const INDIGO: Rgb = Rgb::new(70, 0, 230);
const DEEP_BLUE: Rgb = Rgb::new(0, 30, 255);
const BRIGHT_BLUE: Rgb = Rgb::new(0, 80, 255);
const BLUE_LINE: Rgb = Rgb::new(0, 50, 255);

/// Return the time in the loop, from 0 to 48 s. The loop count in one time
/// wrap is a whole number, thus the wrap gives no jump.
fn loop_time(t: f32, params: &Params) -> f32 {
    let loops = libm::roundf(params.speed * LOOP_RATE * WRAP_SECONDS);
    let slow = params.speed > 0.0 && loops < 1.0;
    let loops = if slow { 1.0 } else { loops };
    fract(t / WRAP_SECONDS * loops) * LOOP_S
}

/// Return the index of the scene at loop time `s`.
fn scene_at(s: f32) -> usize {
    let mut index = 0;
    while index < ENDS.len() - 1 && s >= ENDS[index] {
        index += 1;
    }
    index
}

/// Return the part of the way from time `a` to time `b`, from 0 to 1.
fn ramp(s: f32, a: f32, b: f32) -> f32 {
    ((s - a) / (b - a)).clamp(0.0, 1.0)
}

/// Return the height of `pos` on the tree, from 0 at the base to 1 at the top.
fn height(pos: Vec3) -> f32 {
    (pos.z / TREE_H).clamp(0.0, 1.0)
}

/// Return the brightness of a wipe. The lit part is above `level` when
/// `from_top` is true, and below `level` when it is false. The edge is soft.
fn wipe(h: f32, level: f32, from_top: bool) -> f32 {
    let side = if from_top { h - level } else { level - h };
    smooth((side / EDGE + 0.5).clamp(0.0, 1.0))
}

/// Return the rotation of the ribbons at loop time `s`, in turns. The
/// rotation goes forward, slows down, and goes back for a short time.
fn spin(s: f32) -> f32 {
    let u = s / LOOP_S;
    SPIN_TURNS * u + SWING * libm::sinf(TAU * SWINGS * u)
}

/// Return the spiral coordinate of `pos`, in periods. `wind` is 1 or -1 and
/// sets the handedness. On the front, wind -1 gives ribbons that rise to the right.
fn spiral_coord(pos: Vec3, turns: f32, wind: f32, phase: f32) -> f32 {
    let angle = libm::atan2f(pos.y, pos.x) / TAU;
    angle + wind * height(pos) * turns + phase
}

/// Return the distance to the centre of the nearest spiral line, in periods.
fn line_distance(coord: f32) -> f32 {
    (fract(coord) - 0.5).abs()
}

/// Return the brightness of a ribbon of width `width` on the spiral line.
fn ribbon(coord: f32, width: f32) -> f32 {
    let d = line_distance(coord);
    smooth(((width * 0.5 - d) / (width * 0.25) + 0.5).clamp(0.0, 1.0))
}

/// Return the brightness pulse of the music beat at loop time `s`. The pulse
/// is 1 on the beat and falls to 0.8 before the next beat.
fn beat_pulse(s: f32) -> f32 {
    let since = fract(s / LOOP_S * BEATS);
    0.8 + 0.2 * (1.0 - since) * (1.0 - since)
}

/// Add the colour `c` at brightness `k` to `base`. The result is the brighter
/// channel of the two colours.
fn add(base: Rgb, c: Rgb, k: f32) -> Rgb {
    let c = dim(c, k);
    Rgb::new(base.r.max(c.r), base.g.max(c.g), base.b.max(c.b))
}

/// The wind of the colour ribbons. On the front, they rise to the right.
const RIBBON_WIND: f32 = -1.0;

/// The wind of the white spiral. On the front, it falls to the right.
const WHITE_WIND: f32 = 1.0;

/// Return the band colour at spiral coordinate `u`, in periods. The bands
/// are `colours`, one after the other, and each band fills its period.
fn band_colour(u: f32, colours: &[Rgb]) -> Rgb {
    let n = colours.len();
    colours[(fract(u) * n as f32) as usize % n]
}

/// Return the opening scene: green rises from the base, then thick green,
/// orange and red spiral bands turn around the tree, and the bands go up to
/// the top and leave a green top.
fn opening(pos: Vec3, s: f32) -> Rgb {
    let h = height(pos);
    let rise = wipe(h, lerp(-EDGE, 1.0 + EDGE, smooth(ramp(s, 0.0, 1.6))), false);
    let leave = wipe(h, lerp(-EDGE, 1.0 + EDGE, smooth(ramp(s, 6.2, 8.0))), true);
    let bands = band_colour(
        spiral_coord(pos, TURNS, RIBBON_WIND, spin(s)),
        &[GREEN, ORANGE, RED],
    );
    let top = dim(GREEN, wipe(h, 0.8, true));
    add(dim(bands, rise * leave), top, ramp(s, 6.6, 8.0))
}

/// Return a fill that wipes down from the top and then goes up again.
/// `colour` is the fill colour.
fn top_fill(pos: Vec3, s: f32, colour: Rgb, times: [f32; 4]) -> Rgb {
    let down = ramp(s, times[0], times[1]);
    let up = ramp(s, times[2], times[3]);
    let level = lerp(1.0 + EDGE, -EDGE, smooth(down)) + (1.0 + 2.0 * EDGE) * smooth(up);
    dim(colour, wipe(height(pos), level, true))
}

/// Return the level of the cyan wipe at loop time `s`. The wipe goes down
/// from the top between 8 s and 11.5 s.
fn cyan_level(s: f32) -> f32 {
    lerp(1.0 + EDGE, -EDGE, smooth(ramp(s, 8.0, 11.5)))
}

/// Return the cyan scene. The cyan fill wipes down from the top, over the
/// green top of the opening scene.
fn cyan_scene(pos: Vec3, s: f32) -> Rgb {
    let h = height(pos);
    let cyan = dim(CYAN, wipe(h, cyan_level(s), true));
    let green_top = dim(GREEN, wipe(h, 0.8, true) * (1.0 - ramp(s, 8.0, 9.0)));
    add(cyan, green_top, 1.0)
}

/// Return the indigo scene. The indigo fill goes on down, then goes up to the top.
fn indigo_scene(pos: Vec3, s: f32) -> Rgb {
    let colour = crate::effect::blend(CYAN, INDIGO, ramp(s, 12.0, 12.6));
    let down = smooth(ramp(s, 11.5, 13.2));
    let up = smooth(ramp(s, 14.6, 16.0));
    let level = cyan_level(11.5) - (cyan_level(11.5) + EDGE) * down + (1.0 + 2.0 * EDGE) * up;
    dim(colour, wipe(height(pos), level, true))
}

/// Return the two colours of the two-colour spiral scenes.
fn pair(scene: usize) -> [Rgb; 2] {
    match scene {
        4 => [GREEN, DEEP_BLUE],
        5 => [RED, DEEP_BLUE],
        6 => [ORANGE, DEEP_BLUE],
        _ => [GREEN, RED],
    }
}

/// Return a two-colour spiral scene. Thick bands of the two colours turn
/// around the tree. In the green and red scene, the bands grow from the top.
fn two_colour(pos: Vec3, s: f32, scene: usize) -> Rgb {
    let grow = if scene == 3 {
        wipe(
            height(pos),
            lerp(1.0 + EDGE, -EDGE, smooth(ramp(s, 16.2, 18.0))),
            true,
        )
    } else {
        1.0
    };
    let bands = band_colour(spiral_coord(pos, TURNS, RIBBON_WIND, spin(s)), &pair(scene));
    dim(bands, grow)
}

/// Return the deep blue scene. The blue fill wipes down from the top over
/// the orange and blue bands, and then goes up again.
fn deep_blue_scene(pos: Vec3, s: f32) -> Rgb {
    let blue = top_fill(pos, s, DEEP_BLUE, [29.0, 30.6, 31.2, 32.0]);
    let bands = dim(two_colour(pos, s, 6), 1.0 - ramp(s, 29.0, 30.2));
    add(bands, blue, 1.0)
}

/// Return a hash key of a position in millimetres.
fn position_key(pos: Vec3) -> u32 {
    let x = mix32(pos.x as i32 as u32, pos.y as i32 as u32);
    mix32(x, pos.z as i32 as u32)
}

/// Return the shimmer level of the white spiral at `pos` and loop time `s`.
fn shimmer(pos: Vec3, s: f32, params: &Params) -> f32 {
    let step = libm::floorf(s * SHIMMER_HZ) as i32 as u32;
    let hash = mix32(mix32(params.seed, step), position_key(pos));
    0.5 + 0.5 * unit_hash(hash)
}

/// Return the thin white spiral with shimmer. A thin blue spiral winds the
/// other way around the dark tree. The spirals turn, and they fade out at the end.
fn white_spiral(pos: Vec3, s: f32, params: &Params) -> Rgb {
    let phase = THIN_SPIN_TURNS * s / LOOP_S;
    let fade = wipe(
        height(pos),
        lerp(-EDGE, 1.0 + EDGE, ramp(s, 37.5, 39.0)),
        true,
    ) * ramp(s, 32.0, 32.6);
    let white = ribbon(
        spiral_coord(pos, THIN_TURNS, WHITE_WIND, -phase),
        THIN_WIDTH,
    );
    let blue = ribbon(
        spiral_coord(pos, THIN_TURNS, RIBBON_WIND, phase),
        THIN_WIDTH,
    );
    let lines = dim(BLUE_LINE, blue * fade);
    add(lines, Rgb::WHITE, white * shimmer(pos, s, params) * fade)
}

/// Return the chunky scene. Very thick red and green bands rise from the
/// base and turn around the tree.
fn chunky(pos: Vec3, s: f32) -> Rgb {
    let rise = wipe(
        height(pos),
        lerp(-EDGE, 1.0 + EDGE, smooth(ramp(s, 41.2, 43.2))),
        false,
    );
    let bands = band_colour(
        spiral_coord(pos, CHUNKY_TURNS, RIBBON_WIND, spin(s)),
        &[GREEN, RED],
    );
    dim(bands, rise)
}

/// Return the bright blue scene. The blue fill wipes down from the top over
/// the chunky bands, and it goes dark before the loop starts again.
fn bright_blue_scene(pos: Vec3, s: f32) -> Rgb {
    let blue = top_fill(pos, s, BRIGHT_BLUE, [44.0, 45.6, 47.2, 48.0]);
    let bands = dim(chunky(pos, s), 1.0 - ramp(s, 44.0, 45.2));
    add(bands, blue, 1.0)
}

/// Return the colour of `pos` in a scene from 0 to 2 at loop time `s`.
fn early_scene(pos: Vec3, s: f32, scene: usize) -> Rgb {
    match scene {
        0 => opening(pos, s),
        1 => cyan_scene(pos, s),
        _ => indigo_scene(pos, s),
    }
}

/// Return the colour of `pos` in a scene from 3 to 7 at loop time `s`.
fn middle_scene(pos: Vec3, s: f32, scene: usize) -> Rgb {
    if scene == 7 {
        deep_blue_scene(pos, s)
    } else {
        two_colour(pos, s, scene)
    }
}

/// Return the colour of `pos` in a scene from 8 to 11 at loop time `s`.
fn late_scene(pos: Vec3, s: f32, scene: usize, params: &Params) -> Rgb {
    match scene {
        8 => white_spiral(pos, s, params),
        10 => chunky(pos, s),
        11 => bright_blue_scene(pos, s),
        _ => Rgb::BLACK,
    }
}

/// Return the colour of `pos` in `scene` at loop time `s`, before the beat pulse.
fn scene_color(pos: Vec3, s: f32, scene: usize, params: &Params) -> Rgb {
    if scene <= 2 {
        early_scene(pos, s, scene)
    } else if scene <= 7 {
        middle_scene(pos, s, scene)
    } else {
        late_scene(pos, s, scene, params)
    }
}

/// The looping megatree light show: 12 dynamic scenes in 48 s.
pub fn tree_show(pos: Vec3, t: f32, params: &Params) -> Rgb {
    let s = loop_time(t, params);
    let colour = scene_color(pos, s, scene_at(s), params);
    dim(colour, beat_pulse(s))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Return the clock time that gives loop time `s` at the default speed.
    /// The wrap of 100 s holds 2 loops, thus the clock runs 50/48 of the loop time.
    fn clock(s: f32) -> f32 {
        s * 50.0 / 48.0
    }

    fn show(pos: Vec3, s: f32) -> Rgb {
        tree_show(pos, clock(s), &Params::default())
    }

    fn lit(c: Rgb) -> bool {
        c != Rgb::BLACK
    }

    const LOW: Vec3 = Vec3::new(300.0, -400.0, 300.0);
    const MID: Vec3 = Vec3::new(200.0, -500.0, 1500.0);
    const HIGH: Vec3 = Vec3::new(-100.0, -400.0, 2700.0);

    /// Return the pixels of a ring around the tree at height `z`.
    fn ring(z: f32) -> std::vec::Vec<Vec3> {
        (0..48)
            .map(|j| {
                let ang = j as f32 / 48.0 * TAU;
                Vec3::new(500.0 * libm::cosf(ang), 500.0 * libm::sinf(ang), z)
            })
            .collect()
    }

    #[test]
    fn loop_time_follows_the_default_speed() {
        let p = Params::default();
        assert!((loop_time(clock(5.0), &p) - 5.0).abs() < 0.01);
        assert!((loop_time(clock(5.0) + 50.0, &p) - 5.0).abs() < 0.01);
        let still = Params { speed: 0.0, ..p };
        assert_eq!(loop_time(30.0, &still), 0.0);
    }

    #[test]
    fn loop_time_has_no_jump_at_the_time_wrap() {
        for speed in [0.01, 0.25, 0.37, 1.0] {
            let p = Params {
                speed,
                ..Params::default()
            };
            let a = loop_time(0.0, &p);
            let b = loop_time(WRAP_SECONDS, &p);
            assert!((a - b).abs() < 0.01, "speed {speed}: {a} {b}");
        }
    }

    #[test]
    fn slow_speeds_still_move_the_show() {
        let p = Params {
            speed: 0.01,
            ..Params::default()
        };
        assert!(loop_time(50.0, &p) > 1.0);
    }

    #[test]
    fn scene_at_finds_each_scene() {
        let mids = [
            4.0, 10.0, 14.0, 18.0, 22.0, 25.0, 27.5, 30.5, 35.0, 39.5, 42.0, 46.0,
        ];
        for (i, s) in mids.iter().enumerate() {
            assert_eq!(scene_at(*s), i);
        }
        assert_eq!(scene_at(8.0), 1);
        assert_eq!(scene_at(48.0), 11);
    }

    #[test]
    fn the_show_starts_and_ends_dark_and_has_a_blackout() {
        for pos in [LOW, MID, HIGH] {
            assert_eq!(show(pos, 0.0), Rgb::BLACK);
            assert_eq!(show(pos, 39.5), Rgb::BLACK);
            assert_eq!(show(pos, 40.8), Rgb::BLACK);
            assert_eq!(show(pos, 47.99), Rgb::BLACK);
        }
    }

    #[test]
    fn green_rises_from_the_base_in_the_opening() {
        assert!(lit(show(LOW, 0.6)));
        assert!(!lit(show(HIGH, 0.6)));
        assert!(lit(show(HIGH, 2.0)));
    }

    #[test]
    fn the_opening_has_green_orange_and_red_bands() {
        let colours: std::vec::Vec<Rgb> = ring(1500.0).iter().map(|p| show(*p, 4.0)).collect();
        let has = |f: fn(Rgb) -> bool| colours.iter().any(|c| f(*c));
        assert!(has(|c| c.g > 150 && c.r < 60));
        assert!(has(|c| c.r > 150 && c.g > 60 && c.g < 160 && c.b < 40));
        assert!(has(|c| c.r > 150 && c.g < 40));
    }

    #[test]
    fn the_opening_goes_up_and_leaves_a_green_top() {
        assert!(!lit(show(LOW, 7.9)));
        let top = show(HIGH, 7.9);
        assert!(top.g > top.r && top.g > 100, "{top:?}");
    }

    #[test]
    fn cyan_and_blue_fills_wipe_down_from_the_top() {
        assert!(lit(show(HIGH, 9.2)) && !lit(show(LOW, 9.2)));
        assert!(lit(show(LOW, 11.5)));
        let cyan = show(MID, 11.5);
        assert!(cyan.g > 120 && cyan.b > 120 && cyan.r < 40, "{cyan:?}");
        let indigo = show(MID, 13.5);
        assert!(indigo.b > 120 && indigo.b > indigo.g * 2, "{indigo:?}");
        assert!(!lit(show(LOW, 15.9)));
        let low = show(LOW, 29.4);
        assert!(lit(show(HIGH, 29.4)) && lit(low) && !(low.b > low.r && low.b > low.g));
        assert!(lit(show(LOW, 30.9)));
        let low = show(LOW, 44.4);
        assert!(lit(show(HIGH, 44.4)) && lit(low) && !(low.b > low.r && low.b > low.g));
        assert!(lit(show(LOW, 46.0)));
    }

    #[test]
    fn two_colour_spirals_use_their_pairs() {
        let hue = |c: Rgb| {
            if c.b > c.r && c.b > c.g {
                2
            } else if c.g > c.r {
                0
            } else if c.r > 150 && c.g > 50 {
                3
            } else {
                1
            }
        };
        let kinds = |s: f32| {
            let mut k: std::vec::Vec<i32> = ring(1500.0).iter().map(|p| hue(show(*p, s))).collect();
            k.sort_unstable();
            k.dedup();
            k
        };
        assert_eq!(kinds(19.0), [0, 1]);
        assert_eq!(kinds(22.0), [0, 2]);
        assert_eq!(kinds(25.0), [1, 2]);
        assert_eq!(kinds(27.5), [2, 3]);
        assert_eq!(kinds(43.6), [0, 1]);
    }

    #[test]
    fn the_spiral_bands_turn_fast_and_change_direction() {
        let changes = |a: f32, b: f32| {
            ring(1500.0)
                .iter()
                .filter(|p| show(**p, a) != show(**p, b))
                .count()
        };
        assert!(changes(3.0, 3.3) > 4);
        assert!(changes(21.0, 21.3) > 4);
        // Near 6 s and 18 s the rotation goes back for a short time.
        let forward = spin(2.2) - spin(2.0);
        let back = spin(6.1) - spin(5.9);
        assert!(forward > 0.0 && back < 0.0, "{forward} {back}");
    }

    #[test]
    fn white_spiral_crosses_a_blue_spiral_and_shimmers() {
        let (mut white, mut blue, mut dark) = (0, 0, 0);
        let mut changed = false;
        for i in 0..120 {
            let z = i as f32 * 25.0;
            for pos in ring(z) {
                let c = show(pos, 35.0);
                if c == Rgb::BLACK {
                    dark += 1;
                } else if c.b > c.r && c.b > c.g {
                    blue += 1;
                } else {
                    white += 1;
                    changed |= show(pos, 35.1) != c;
                }
            }
        }
        assert!(white > 0 && blue > 0 && dark > white + blue);
        assert!(changed);
        let moved = ring(1500.0)
            .iter()
            .filter(|p| (show(**p, 34.0) == Rgb::BLACK) != (show(**p, 35.0) == Rgb::BLACK))
            .count();
        assert!(moved > 2);
    }

    #[test]
    fn colour_bands_rise_to_the_right_and_white_falls_to_the_right() {
        // On the front (-y), the viewer right is +x. The angle atan2(y, x)
        // grows to the viewer right.
        let p = Vec3::new(0.0, -500.0, 500.0);
        let q = Vec3::new(0.0, -500.0, 900.0);
        let stripe =
            spiral_coord(q, TURNS, RIBBON_WIND, 0.0) - spiral_coord(p, TURNS, RIBBON_WIND, 0.0);
        let white = spiral_coord(q, THIN_TURNS, WHITE_WIND, 0.0)
            - spiral_coord(p, THIN_TURNS, WHITE_WIND, 0.0);
        assert!(stripe < 0.0 && white > 0.0);
    }

    #[test]
    fn the_brightness_pulses_on_each_beat() {
        let beat = LOOP_S / BEATS;
        assert!((beat_pulse(0.0) - 1.0).abs() < 1e-4);
        assert!(beat_pulse(beat * 0.9) < 0.81);
        assert!((beat_pulse(beat) - 1.0).abs() < 1e-3);
        assert!((beat_pulse(LOOP_S) - beat_pulse(0.0)).abs() < 1e-3);
    }

    #[test]
    fn chunky_bands_rise_from_the_base_and_are_wider() {
        assert!(ring(300.0).iter().any(|p| lit(show(*p, 42.0))));
        assert!(ring(2700.0).iter().all(|p| !lit(show(*p, 42.0))));
        let changes = |s: f32| {
            let mut n = 0;
            let mut last = show(Vec3::new(500.0, 0.0, 0.0), s);
            for i in 1..=300 {
                let c = show(Vec3::new(500.0, 0.0, i as f32 * 10.0), s);
                n += usize::from(c != last);
                last = c;
            }
            n
        };
        assert!(changes(43.6) < changes(19.0));
    }

    /// Return the colour of `pos` before the beat pulse, at loop time `s`.
    fn raw(pos: Vec3, s: f32) -> Rgb {
        scene_color(pos, s, scene_at(s), &Params::default())
    }

    fn sum(c: Rgb) -> i32 {
        i32::from(c.r) + i32::from(c.g) + i32::from(c.b)
    }

    #[test]
    fn scene_changes_do_not_flash_to_black() {
        for edge in [8.0, 12.0, 16.0, 20.0, 24.0, 26.0, 29.0, 44.0] {
            for pos in ring(300.0)
                .into_iter()
                .chain(ring(1500.0))
                .chain(ring(2700.0))
            {
                let before = raw(pos, edge - 0.01);
                let after = raw(pos, edge + 0.01);
                let drop = sum(before) - sum(after);
                assert!(
                    drop < 90 && (sum(before) < 8) == (sum(after) < 8),
                    "edge {edge} at {pos:?}: {before:?} {after:?}"
                );
            }
        }
    }

    #[test]
    fn the_loop_seam_is_dark_on_both_sides() {
        for pos in ring(1500.0) {
            assert_eq!(raw(pos, 47.999), Rgb::BLACK);
            assert_eq!(raw(pos, 0.0), Rgb::BLACK);
        }
    }

    #[test]
    fn the_green_top_stays_until_cyan_covers_it() {
        let top = raw(HIGH, 8.1);
        assert!(top.g > top.b && top.g > 100, "{top:?}");
        let top = raw(HIGH, 9.5);
        assert!(top.b > top.r && top.g > 100, "{top:?}");
    }
}
