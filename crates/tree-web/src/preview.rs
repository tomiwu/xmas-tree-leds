//! The 3D preview. It runs the same `Engine` as the controller, so the frame is the same.

use tree_core::{
    Config, Engine, Frame, KvStore, MAX_PIXELS, ParseError, PixelPos, PixelSink, Rgb, SpiralParams,
    StoreError, Vec3, decode_positions, spiral_positions,
};
use wasm_bindgen::prelude::*;

use crate::projection::Camera;

/// The model tree for a tree that has no saved map. Lengths are in millimetres.
const MODEL_HEIGHT: f32 = 2000.0;
const MODEL_BASE: f32 = 1200.0;
const MODEL_TURN_SPACING: f32 = 250.0;

/// The number of values for each dot: x, y, size, red, green, blue.
const DOT_VALUES: usize = 6;

/// A pixel sink that keeps the last frame.
#[derive(Default)]
struct LastFrame(Frame);

impl PixelSink for LastFrame {
    fn write_frame(&mut self, frame: &Frame) {
        self.0.clone_from(frame);
    }
}

/// The preview saves nothing.
struct NoStore;

impl KvStore for NoStore {
    fn get(&self, _key: &str, _buf: &mut [u8]) -> Option<usize> {
        None
    }

    fn set(&mut self, _key: &str, _value: &[u8]) -> Result<(), StoreError> {
        Ok(())
    }

    fn remove(&mut self, _key: &str) -> Result<(), StoreError> {
        Ok(())
    }
}

/// Return the computed spiral for `count` pixels. A bad count gives no positions.
fn spiral(count: usize) -> Vec<PixelPos> {
    let params = SpiralParams {
        count: count.clamp(2, MAX_PIXELS),
        height: MODEL_HEIGHT,
        base_diameter: MODEL_BASE,
        top_diameter: 0.0,
        turn_spacing: MODEL_TURN_SPACING,
    };
    spiral_positions(&params).map_or_else(|_| Vec::new(), |p| p.to_vec())
}

/// Read the positions from a saved map. An empty or bad map gives `None`.
fn saved_positions(map: &[u8]) -> Option<Vec<PixelPos>> {
    let mut buf = vec![PixelPos::default(); MAX_PIXELS];
    let count = decode_positions(map, &mut buf).ok().filter(|n| *n > 0)?;
    buf.truncate(count);
    Some(buf)
}

/// Return the centre and the radius of the points. The radius is at least 1 mm.
fn bounds(positions: &[PixelPos]) -> (Vec3, f32) {
    let axis = |get: fn(&PixelPos) -> i16| {
        let min = positions.iter().map(get).min().unwrap_or(0);
        let max = positions.iter().map(get).max().unwrap_or(0);
        (f32::from(min) + f32::from(max)) / 2.0
    };
    let centre = Vec3::new(axis(|p| p.x), axis(|p| p.y), axis(|p| p.z));
    let radius = positions
        .iter()
        .map(|p| distance(p.to_vec3(), centre))
        .fold(1.0, f32::max);
    (centre, radius)
}

fn distance(a: Vec3, b: Vec3) -> f32 {
    Vec3::new(a.x - b.x, a.y - b.y, a.z - b.z).length()
}

/// Move the points so that the centre is zero and the radius is one.
fn normalise(positions: &[PixelPos]) -> Vec<Vec3> {
    let (centre, radius) = bounds(positions);
    let unit = |p: &PixelPos| {
        let v = p.to_vec3();
        Vec3::new(
            (v.x - centre.x) / radius,
            (v.y - centre.y) / radius,
            (v.z - centre.z) / radius,
        )
    };
    positions.iter().map(unit).collect()
}

/// The 3D preview of the tree.
#[wasm_bindgen]
pub struct Preview {
    engine: Engine<LastFrame, NoStore>,
    points: Vec<Vec3>,
    camera: Camera,
}

impl Preview {
    fn dot_values(&self, width: f32, height: f32) -> Vec<(f32, [f32; DOT_VALUES])> {
        let pixels = self.engine.sink().0.pixels();
        let place = |(point, color): (&Vec3, &Rgb)| {
            let dot = self.camera.project(*point, width, height)?;
            let rgb = [color.r, color.g, color.b].map(f32::from);
            Some((dot.depth, [dot.x, dot.y, dot.size, rgb[0], rgb[1], rgb[2]]))
        };
        self.points.iter().zip(pixels).filter_map(place).collect()
    }
}

#[wasm_bindgen]
impl Preview {
    /// Make a preview. `map` is a saved position table (`/api/map`). When it is empty or
    /// not valid, the preview uses the computed spiral with `pixels` pixels. The frame
    /// always has `pixels` pixels (at most `MAX_PIXELS`), the same as the tree.
    #[wasm_bindgen(constructor)]
    pub fn new(map: &[u8], pixels: usize) -> Preview {
        let positions = saved_positions(map).unwrap_or_else(|| spiral(pixels));
        let mut engine = Engine::new(LastFrame::default(), NoStore, &positions);
        let config = Config {
            pixel_count: pixels.min(MAX_PIXELS) as u16,
            ..Config::default()
        };
        // The count is at most `MAX_PIXELS`, thus this cannot fail.
        let _ = engine.set_config(config);
        // The preview has no saved show. It starts on, so it shows the effect.
        let _ = engine.execute_line("on");
        Preview {
            engine,
            points: normalise(&positions),
            camera: Camera::default(),
        }
    }

    /// Do one text command, for example `effect rainbow_height`. Return false when it is not valid.
    pub fn run(&mut self, line: &str) -> bool {
        self.engine.execute_line(line).is_ok()
    }

    /// Compile and start a program, the same as `prog set` on the tree. Return
    /// an empty text when it runs, else the error with its line and column.
    pub fn program(&mut self, source: &str) -> String {
        match self.engine.set_program(source) {
            Ok(_) => String::new(),
            Err(ParseError::Program(error)) => crate::program::error_text(error),
            Err(error) => format!("{error:?}"),
        }
    }

    /// Render the frame for the time `now_ms`. It is the time of the tree since its boot.
    pub fn tick(&mut self, now_ms: f64) {
        self.engine.tick(now_ms.max(0.0) as u64);
    }

    /// Turn the view for a drag of `dx` and `dy` CSS pixels. The turn is the same on all screens.
    pub fn drag(&mut self, dx: f32, dy: f32) {
        self.camera.drag(dx, dy);
    }

    /// Multiply the zoom by `factor`.
    pub fn zoom(&mut self, factor: f32) {
        self.camera.zoom_by(factor);
    }

    /// Return the colours as bytes, red, green and blue for each pixel. This is the
    /// same format as `/api/frame`.
    pub fn frame_bytes(&self) -> Vec<u8> {
        let pixels = self.engine.sink().0.pixels();
        pixels.iter().flat_map(|c| [c.r, c.g, c.b]).collect()
    }

    /// Return the dots to draw. Each dot has six numbers: x, y, size, red, green, blue.
    /// The far dots come first.
    pub fn dots(&self, width: f32, height: f32) -> Vec<f32> {
        let mut dots = self.dot_values(width, height);
        dots.sort_by(|a, b| b.0.total_cmp(&a.0));
        dots.into_iter().flat_map(|(_, values)| values).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tree_core::encode_positions;

    const T0: f64 = 100_000.0;

    fn map_of(positions: &[PixelPos]) -> Vec<u8> {
        let mut out = vec![0u8; tree_core::positions_len(positions.len())];
        let len = encode_positions(positions, &mut out).unwrap();
        out.truncate(len);
        out
    }

    fn square() -> Vec<PixelPos> {
        vec![
            PixelPos::new(-100, 0, 0),
            PixelPos::new(100, 0, 0),
            PixelPos::new(0, 100, 400),
        ]
    }

    #[test]
    fn spiral_has_the_asked_pixel_count() {
        assert_eq!(spiral(120).len(), 120);
        assert_eq!(spiral(0).len(), 2);
        assert_eq!(spiral(100_000).len(), MAX_PIXELS);
    }

    #[test]
    fn saved_map_is_used() {
        let mut preview = Preview::new(&map_of(&square()), 3);
        preview.run("effect solid");
        preview.tick(T0);
        assert_eq!(preview.frame_bytes().len(), 9);
        assert_eq!(preview.dots(400.0, 300.0).len(), 3 * DOT_VALUES);
    }

    #[test]
    fn frame_has_the_pixel_count_of_the_tree() {
        let mut preview = Preview::new(&map_of(&square()), 5);
        preview.run("effect solid");
        preview.tick(T0);
        let bytes = preview.frame_bytes();
        assert_eq!(bytes.len(), 15);
        assert!(bytes[9..].iter().all(|b| *b == 0));
        assert_eq!(preview.dots(400.0, 300.0).len(), 3 * DOT_VALUES);
        let mut big = Preview::new(&[], 100_000);
        big.tick(T0);
        assert_eq!(big.frame_bytes().len(), 3 * MAX_PIXELS);
    }

    #[test]
    fn empty_or_bad_map_gives_the_spiral() {
        assert_eq!(saved_positions(&[]), None);
        assert_eq!(saved_positions(&[1, 2, 3]), None);
        assert_eq!(saved_positions(&map_of(&[])), None);
        let mut preview = Preview::new(&[], 200);
        preview.tick(T0);
        assert_eq!(preview.frame_bytes().len(), 600);
    }

    #[test]
    fn bounds_of_no_points_are_safe() {
        assert_eq!(bounds(&[]), (Vec3::new(0.0, 0.0, 0.0), 1.0));
        assert!(normalise(&[]).is_empty());
    }

    #[test]
    fn normalised_points_fit_in_the_unit_sphere() {
        let points = normalise(&square());
        assert!(points.iter().all(|p| p.length() <= 1.0 + 1e-6));
        assert!(points.iter().any(|p| p.length() > 0.99));
    }

    #[test]
    fn a_program_draws_the_preview_on_the_map() {
        let mut preview = Preview::new(&map_of(&square()), 3);
        assert_eq!(
            preview.program("function render3D(i, x, y, z) { rgb(x, 0, z) }"),
            ""
        );
        preview.tick(T0);
        assert_eq!(preview.frame_bytes(), [0, 0, 0, 255, 0, 0, 128, 0, 255]);
        assert_eq!(
            preview.program("var a = b"),
            "UnknownName at line 1, column 9"
        );
        assert!(preview.run("prog clear"));
        let too_long = " ".repeat(tree_core::prog::SOURCE_MAX + 1);
        assert_eq!(preview.program(&too_long), "TooLong at line 1, column 1");
    }

    #[test]
    fn commands_change_the_frame() {
        let mut preview = Preview::new(&[], 50);
        assert!(preview.run("effect solid"));
        assert!(preview.run("color a 00ff00"));
        assert!(!preview.run("effect nothing"));
        preview.tick(T0);
        assert_eq!(&preview.frame_bytes()[..3], &[0, 255, 0]);
        assert!(preview.run("off"));
        preview.tick(T0);
        assert!(preview.frame_bytes().iter().all(|b| *b == 0));
    }

    #[test]
    fn the_game_runs_in_the_preview() {
        let mut preview = Preview::new(&[], 200);
        preview.tick(T0);
        assert!(preview.run("game snake start"));
        preview.tick(T0 + 1.0);
        let lit = |p: &Preview| p.frame_bytes().iter().filter(|b| **b > 0).count();
        let at_start = preview.frame_bytes();
        assert!(lit(&preview) > 0);
        assert!(preview.run("game snake up"));
        preview.tick(T0 + 1000.0);
        assert_ne!(preview.frame_bytes(), at_start);
        assert!(!preview.run("game snake jump"));
    }

    #[test]
    fn a_negative_time_is_zero() {
        let mut early = Preview::new(&[], 50);
        let mut negative = Preview::new(&[], 50);
        early.tick(0.0);
        negative.tick(-5.0);
        assert_eq!(early.frame_bytes(), negative.frame_bytes());
    }

    #[test]
    fn dots_have_six_values_and_far_dots_come_first() {
        let mut preview = Preview::new(&map_of(&square()), 3);
        preview.run("effect solid");
        preview.tick(T0);
        let dots = preview.dots(400.0, 300.0);
        assert_eq!(dots.len(), 3 * DOT_VALUES);
        let sizes: Vec<f32> = dots.chunks(DOT_VALUES).map(|d| d[2]).collect();
        assert!(sizes.windows(2).all(|w| w[0] <= w[1]));
    }

    #[test]
    fn drag_and_zoom_move_the_dots() {
        let mut preview = Preview::new(&[], 50);
        preview.tick(T0);
        let before = preview.dots(400.0, 300.0);
        preview.drag(80.0, 20.0);
        assert_ne!(preview.dots(400.0, 300.0), before);
        let turned = preview.dots(400.0, 300.0);
        preview.zoom(2.0);
        assert_ne!(preview.dots(400.0, 300.0), turned);
    }

    #[test]
    fn no_store_keeps_nothing() {
        let mut store = NoStore;
        assert_eq!(store.set("key", &[1]), Ok(()));
        assert_eq!(store.get("key", &mut [0u8; 4]), None);
    }
}
