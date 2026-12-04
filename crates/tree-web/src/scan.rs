//! The video reader of the mapping page.
//!
//! The page gives each video frame to a `Scanner`. The scanner keeps the time, the mean and
//! the blob of each frame. It does not keep the pictures, except the darkest one. At the end
//! it cuts the slots and gives one blob for each pixel.

use tree_mapping::{FrameInfo, GrayImage, cut_slots, find_blob, fit_size, mean_gray, rgba_to_gray};
use wasm_bindgen::prelude::*;

/// The darkest frame so far. The finder subtracts it from each frame.
struct Dark {
    mean: f32,
    pixels: Vec<u8>,
}

/// Reads the frames of one scan video.
#[wasm_bindgen]
pub struct Scanner {
    pixels: usize,
    slot_ms: u16,
    size: Option<(usize, usize)>,
    dark: Option<Dark>,
    frames: Vec<FrameInfo>,
}

#[wasm_bindgen]
impl Scanner {
    /// Make a scanner for a scan of `pixels` pixels with the slot time `slot_ms`.
    #[wasm_bindgen(constructor)]
    pub fn new(pixels: u32, slot_ms: u32) -> Scanner {
        Scanner {
            pixels: pixels as usize,
            slot_ms: slot_ms.min(u32::from(u16::MAX)) as u16,
            size: None,
            dark: None,
            frames: Vec::new(),
        }
    }

    /// Give one frame. `rgba` has 4 bytes for each pixel (canvas `getImageData`).
    /// `time_s` is `metadata.mediaTime`. Return `false` when the frame is not valid.
    pub fn push_rgba(&mut self, time_s: f64, width: u32, height: u32, rgba: &[u8]) -> bool {
        let gray = rgba_to_gray(rgba);
        let size = (width as usize, height as usize);
        match GrayImage::new(size.0, size.1, &gray) {
            Some(image) if *self.size.get_or_insert(size) == size => {
                self.add_frame(time_s, &image, &gray);
                true
            }
            _ => false,
        }
    }

    /// The number of frames that the scanner holds.
    pub fn frame_count(&self) -> usize {
        self.frames.len()
    }

    /// The size of the frames after the scale down: width, then height.
    pub fn fit(width: u32, height: u32) -> Vec<u32> {
        let (w, h) = fit_size(width, height);
        vec![w, h]
    }

    /// The width and the height of the frames, or an empty list before the first frame.
    pub fn frame_size(&self) -> Vec<u32> {
        self.size
            .map_or_else(Vec::new, |(w, h)| vec![w as u32, h as u32])
    }

    /// Cut the slots. Return `u`, `v` and `score` for each pixel. A pixel that was not
    /// found has the score 0. An error gives a text for the page.
    pub fn finish(&self) -> Result<Vec<f32>, String> {
        let slots =
            cut_slots(&self.frames, self.pixels, self.slot_ms).map_err(|e| e.text().to_string())?;
        Ok(slots
            .iter()
            .flat_map(|slot| slot.map_or([0.0; 3], |b| [b.u, b.v, b.score]))
            .collect())
    }
}

impl Scanner {
    fn add_frame(&mut self, time_s: f64, image: &GrayImage, gray: &[u8]) {
        let mean = mean_gray(gray);
        let blob = self.find(image);
        self.keep_dark(mean, gray);
        self.frames.push(FrameInfo { time_s, mean, blob });
    }

    /// Find the blob of a frame against the darkest frame so far. The first frame has no
    /// blob. The mean does not stop the search: the camera exposure can drift during the
    /// scan. `cut_slots` does not use the frames of the flashes.
    fn find(&self, image: &GrayImage) -> Option<tree_mapping::Blob> {
        let dark = self.dark.as_ref()?;
        let (w, h) = self.size?;
        find_blob(&GrayImage::new(w, h, &dark.pixels)?, image)
    }

    fn keep_dark(&mut self, mean: f32, gray: &[u8]) {
        if self.dark.as_ref().is_none_or(|d| mean < d.mean) {
            self.dark = Some(Dark {
                mean,
                pixels: gray.to_vec(),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: u32 = 64;
    const H: u32 = 48;
    const FPS: f64 = 30.0;

    /// An RGBA frame with a gray background and, when `spot` is set, a bright spot.
    fn frame(level: u8, spot: Option<(u32, u32)>) -> Vec<u8> {
        let mut rgba = Vec::new();
        for y in 0..H {
            for x in 0..W {
                let near = spot.is_some_and(|(sx, sy)| x.abs_diff(sx) <= 1 && y.abs_diff(sy) <= 1);
                let v = if near { 255 } else { level };
                rgba.extend([v, v, v, 255]);
            }
        }
        rgba
    }

    /// Play a scan of `pixels` pixels. Pixel `i` is at (10 + i, 20 + i).
    fn play(scanner: &mut Scanner, pixels: u32, slot_ms: u32) {
        play_with_levels(scanner, pixels, slot_ms, 8);
    }

    /// Play a scan. The background has the level 8 before the first flash and the level
    /// `slot_level` after it.
    fn play_with_levels(scanner: &mut Scanner, pixels: u32, slot_ms: u32, slot_level: u8) {
        let slot = f64::from(slot_ms) / 1000.0;
        let flash_end = 1.5;
        let end_start = flash_end + f64::from(pixels) * slot + 0.5;
        for n in 0..((end_start + 1.5) * FPS) as u32 {
            let t = f64::from(n) / FPS;
            let flash = (1.0..flash_end).contains(&t) || (end_start..end_start + 0.5).contains(&t);
            let index = ((t - flash_end) / slot).floor();
            let spot = (0.0..f64::from(pixels))
                .contains(&index)
                .then(|| (10 + index as u32, 20 + index as u32));
            let level = match (flash, t < 1.0) {
                (true, _) => 200,
                (false, true) => 8,
                (false, false) => slot_level,
            };
            let rgba = frame(level, spot);
            assert!(scanner.push_rgba(t, W, H, &rgba));
        }
    }

    #[test]
    fn a_scan_of_20_pixels_gives_20_points() {
        let mut scanner = Scanner::new(20, 120);
        play(&mut scanner, 20, 120);
        let result = scanner.finish().unwrap();
        assert_eq!(result.len(), 60);
        for (i, point) in result.chunks(3).enumerate() {
            assert!((point[0] - (10 + i) as f32).abs() < 0.5, "u of pixel {i}");
            assert!((point[1] - (20 + i) as f32).abs() < 0.5, "v of pixel {i}");
            assert!(point[2] > 0.0, "score of pixel {i}");
        }
    }

    #[test]
    fn an_exposure_drift_does_not_hide_the_pixels() {
        let mut scanner = Scanner::new(20, 120);
        play_with_levels(&mut scanner, 20, 120, 14);
        let result = scanner.finish().unwrap();
        assert!(result.chunks(3).all(|point| point[2] > 0.0));
    }

    #[test]
    fn the_scanner_reports_frames_and_size() {
        let mut scanner = Scanner::new(20, 120);
        assert!(scanner.frame_size().is_empty());
        play(&mut scanner, 20, 120);
        assert_eq!(scanner.frame_size(), vec![W, H]);
        assert!(scanner.frame_count() > 100);
    }

    #[test]
    fn a_frame_of_another_size_is_refused() {
        let mut scanner = Scanner::new(20, 120);
        assert!(scanner.push_rgba(0.0, W, H, &frame(8, None)));
        assert!(!scanner.push_rgba(0.1, W - 1, H, &frame(8, None)[..(4 * (W - 1) * H) as usize]));
        assert_eq!(scanner.frame_count(), 1);
    }

    #[test]
    fn a_bad_buffer_is_refused() {
        let mut scanner = Scanner::new(20, 120);
        assert!(!scanner.push_rgba(0.0, W, H, &[0; 12]));
        assert!(!scanner.push_rgba(0.0, 0, 0, &[]));
    }

    #[test]
    fn a_video_without_a_scan_gives_an_error() {
        let mut scanner = Scanner::new(20, 120);
        for n in 0..30 {
            scanner.push_rgba(f64::from(n) / FPS, W, H, &frame(8, None));
        }
        assert!(scanner.finish().unwrap_err().contains("flashes"));
    }

    #[test]
    fn a_huge_slot_time_is_clamped() {
        assert_eq!(Scanner::new(1, u32::MAX).slot_ms, u16::MAX);
    }

    #[test]
    fn fit_gives_the_scaled_size() {
        assert_eq!(Scanner::fit(1080, 1920), vec![540, 960]);
    }
}
