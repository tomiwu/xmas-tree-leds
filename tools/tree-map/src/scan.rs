//! Read the frames of one scan video and cut them into one blob for each pixel.
//!
//! This is the host version of the scanner in `tree-web`: it keeps the time, the mean and
//! the blob of each frame, and the darkest frame so far.

use tree_mapping::{Blob, FrameInfo, GrayImage, cut_slots, find_blob, mean_gray};

/// The darkest frame so far. The finder subtracts it from each frame.
struct Dark {
    mean: f32,
    pixels: Vec<u8>,
}

/// Reads the gray frames of one video. All frames have the same size.
pub struct Scanner {
    size: (usize, usize),
    dark: Option<Dark>,
    frames: Vec<FrameInfo>,
}

impl Scanner {
    pub fn new(size: (usize, usize)) -> Self {
        Self {
            size,
            dark: None,
            frames: Vec::new(),
        }
    }

    /// Give one frame. `gray` has one byte for each pixel.
    pub fn push(&mut self, time_s: f64, gray: &[u8]) {
        let mean = mean_gray(gray);
        let blob = self.find(gray);
        self.keep_dark(mean, gray);
        self.frames.push(FrameInfo { time_s, mean, blob });
    }

    /// Find the blob of a frame against the darkest frame so far. The first frame has no
    /// blob. `cut_slots` does not use the frames of the flashes.
    fn find(&self, gray: &[u8]) -> Option<Blob> {
        let dark = self.dark.as_ref()?;
        let (w, h) = self.size;
        find_blob(
            &GrayImage::new(w, h, &dark.pixels)?,
            &GrayImage::new(w, h, gray)?,
        )
    }

    fn keep_dark(&mut self, mean: f32, gray: &[u8]) {
        if self.dark.as_ref().is_none_or(|d| mean < d.mean) {
            self.dark = Some(Dark {
                mean,
                pixels: gray.to_vec(),
            });
        }
    }

    /// Cut the slots. Return one entry for each pixel, or a text when the cut fails.
    pub fn finish(&self, pixels: usize, slot_ms: u16) -> Result<Vec<Option<Blob>>, String> {
        cut_slots(&self.frames, pixels, slot_ms).map_err(|e| e.text().to_string())
    }

    /// The number of frames that the scanner holds.
    #[cfg(test)]
    pub fn frame_count(&self) -> usize {
        self.frames.len()
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub const W: usize = 64;
    pub const H: usize = 48;
    const FPS: f64 = 30.0;

    fn frame(level: u8, spot: Option<(usize, usize)>) -> Vec<u8> {
        let mut gray = vec![level; W * H];
        if let Some((sx, sy)) = spot {
            for y in sy - 1..=sy + 1 {
                gray[y * W + sx - 1..=y * W + sx + 1].fill(255);
            }
        }
        gray
    }

    /// Play a scan of `pixels` pixels. The video starts after the first `hidden` slots, so
    /// it has no start flash. Pixel `i` is at (10 + i, 10 + i).
    pub fn play_late_scan(pixels: usize, hidden: usize, slot_ms: u16) -> Scanner {
        let slot = f64::from(slot_ms) / 1000.0;
        let base = 0.3 - hidden as f64 * slot;
        let end_start = base + pixels as f64 * slot + 0.5;
        let mut scanner = Scanner::new((W, H));
        for n in 0..((end_start + 1.5) * FPS) as usize {
            let t = n as f64 / FPS;
            let index = ((t - base) / slot).floor();
            let spot = (hidden as f64..pixels as f64)
                .contains(&index)
                .then(|| (10 + index as usize, 10 + index as usize));
            let flash = (end_start..end_start + 0.5).contains(&t);
            scanner.push(t, &frame(if flash { 200 } else { 8 }, spot));
        }
        scanner
    }

    #[test]
    fn a_late_scan_gives_a_slot_for_each_pixel() {
        let blobs = play_late_scan(20, 15, 120).finish(20, 120).unwrap();
        assert_eq!(blobs.len(), 20);
        assert!(blobs[..15].iter().all(Option::is_none));
        for (i, blob) in blobs.iter().enumerate().skip(15) {
            let blob = blob.unwrap();
            assert!((blob.u - (10 + i) as f32).abs() < 0.5, "u of pixel {i}");
        }
    }

    #[test]
    fn a_video_without_a_scan_gives_a_text() {
        let mut scanner = Scanner::new((W, H));
        for n in 0..30 {
            scanner.push(f64::from(n) / FPS, &frame(8, None));
        }
        assert!(scanner.finish(20, 120).unwrap_err().contains("flashes"));
    }

    #[test]
    fn a_frame_of_the_wrong_size_gives_no_blob() {
        let mut scanner = Scanner::new((W, H));
        scanner.push(0.0, &frame(8, None));
        scanner.push(0.1, &[1, 2, 3]);
        assert_eq!(scanner.frames[1].blob, None);
    }
}
