//! Host preview of a program for the bot. It renders some frames of a program
//! on a map with the real engine and writes one PPM image: one front view
//! (x to the right, z up) for each frame, side by side.
//!
//! Run: `cargo run -p tree-core --features std,alloc --example prog_preview -- \
//!   <program.js> <out.ppm> [map.bin] [frames] [step_ms]`
//! Without a map file, the tree uses the computed spiral with 800 pixels.

use std::fs;

use tree_core::testing::{FakeSink, FakeStore};
use tree_core::{Config, Engine, MAX_PIXELS, PixelPos, Rgb, decode_positions, default_positions};

const TILE_W: usize = 120;
const TILE_H: usize = 180;
const MARGIN: usize = 6;
/// The time of the first frame: after the soft start of the engine.
const START_MS: u64 = 100_000;

fn positions(map: Option<&String>) -> Vec<PixelPos> {
    let Some(path) = map else {
        return default_positions(800).to_vec();
    };
    let bytes = fs::read(path).expect("the map file can be read");
    let mut buf = vec![PixelPos::default(); MAX_PIXELS];
    let count = decode_positions(&bytes, &mut buf).expect("the map file is valid");
    buf.truncate(count);
    buf
}

fn arg<T: std::str::FromStr>(args: &[String], index: usize, default: T) -> T {
    args.get(index)
        .and_then(|a| a.parse().ok())
        .unwrap_or(default)
}

/// The place of each pixel in a tile.
fn places(positions: &[PixelPos]) -> Vec<(usize, usize)> {
    let xs = positions.iter().map(|p| f32::from(p.x));
    let zs = positions.iter().map(|p| f32::from(p.z));
    let (x0, x1) = xs.fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v), b.max(v)));
    let (z0, z1) = zs.fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v), b.max(v)));
    let scale = |v: f32, lo: f32, hi: f32, size: usize| {
        let span = (hi - lo).max(1.0);
        MARGIN + ((v - lo) / span * (size - 2 * MARGIN) as f32) as usize
    };
    positions
        .iter()
        .map(|p| {
            let x = scale(f32::from(p.x), x0, x1, TILE_W);
            let z = scale(f32::from(p.z), z0, z1, TILE_H);
            (x, TILE_H - 1 - z)
        })
        .collect()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let source = fs::read_to_string(&args[1]).expect("the program file can be read");
    let out = &args[2];
    let positions = positions(args.get(3).filter(|a| !a.is_empty()));
    let frames: usize = arg(&args, 4, 8);
    let step_ms: u64 = arg(&args, 5, 500);
    let mut engine = Engine::new(FakeSink::default(), FakeStore::default(), &positions);
    let config = Config {
        pixel_count: positions.len() as u16,
        current_limit_ma: 20_000,
        ..Config::default()
    };
    engine.set_config(config).expect("the pixel count is valid");
    engine.tick(START_MS);
    if let Err(error) = engine.set_program(&source) {
        eprintln!("the program does not compile: {error:?}");
        std::process::exit(1);
    }
    let places = places(&positions);
    let width = TILE_W * frames;
    let mut image = vec![Rgb::BLACK; width * TILE_H];
    for frame in 0..frames {
        engine.tick(START_MS + frame as u64 * step_ms);
        let pixels = engine.sink().frames.last().expect("a frame").pixels();
        for ((x, y), color) in places.iter().zip(pixels) {
            image[y * width + frame * TILE_W + x] = *color;
        }
    }
    let mut ppm = format!("P6\n{width} {TILE_H}\n255\n").into_bytes();
    ppm.extend(image.iter().flat_map(|c| [c.r, c.g, c.b]));
    fs::write(out, ppm).expect("the image can be written");
    println!(
        "{frames} frames, {} pixels, {:?}",
        positions.len(),
        engine.program_status()
    );
}
