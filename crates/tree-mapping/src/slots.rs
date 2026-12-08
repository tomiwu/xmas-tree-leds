//! Cut the frames of a scan video into one slot for each pixel.
//!
//! The ESP32 shows a flash, then one pixel at a time, a short dark time and a second
//! flash (`tree_core::scan`). The camera gives frames with a time stamp. This module
//! finds the flashes in the frame means and gives the best blob of each slot.

use tree_core::scan::TAIL_OFF_MS;

use crate::blob::Blob;
use crate::sync::{find_end_flash, find_sync};

/// The part of a slot, at each end, that the cutter ignores. The camera may show the
/// change of a pixel one frame late.
const GUARD: f64 = 0.25;
/// The span of the scan may differ from the plan by this part of a slot (and at least
/// `MIN_TOLERANCE_S`) before the cutter gives up.
const SPAN_TOLERANCE: f64 = 0.5;
const MIN_TOLERANCE_S: f64 = 0.1;

/// What the page knows about one video frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameInfo {
    /// The time of the frame in seconds (`metadata.mediaTime`).
    pub time_s: f64,
    /// The mean gray level of the frame.
    pub mean: f32,
    /// The blob of the frame. `None` when the frame shows no lit pixel.
    pub blob: Option<Blob>,
}

/// Why the cutter gave no slots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotError {
    /// The pixel count or the slot time is zero.
    BadPlan,
    /// The video has no sync flash: no two flashes and no end flash.
    NoSync,
    /// The time between the flashes does not fit the pixel count and the slot time.
    SpanMismatch,
}

impl SlotError {
    /// A short text for the page.
    pub fn text(self) -> &'static str {
        match self {
            Self::BadPlan => "The pixel count or the slot time is not valid.",
            Self::NoSync => "The white flashes were not found in the video.",
            Self::SpanMismatch => "The video length does not fit the pixel count.",
        }
    }
}

/// Return the time of the change between frame `i - 1` and frame `i`.
fn edge_time(frames: &[FrameInfo], i: usize) -> f64 {
    (frames[i - 1].time_s + frames[i].time_s) / 2.0
}

/// Return the measured slot time in seconds between the two flash edges.
fn measured_slot(span_s: f64, pixels: usize, slot_ms: u16) -> Result<f64, SlotError> {
    let slot_s = f64::from(slot_ms) / 1000.0;
    let tail_s = TAIL_OFF_MS as f64 / 1000.0;
    let planned = pixels as f64 * slot_s + tail_s;
    if (span_s - planned).abs() > (slot_s * SPAN_TOLERANCE).max(MIN_TOLERANCE_S) {
        return Err(SlotError::SpanMismatch);
    }
    Ok((span_s - tail_s) / pixels as f64)
}

/// Return the best blob of the frames in `from..to` (seconds). The frames are in time order.
fn best_blob(frames: &[FrameInfo], from: f64, to: f64) -> Option<Blob> {
    let first = frames.partition_point(|f| f.time_s < from);
    let last = frames.partition_point(|f| f.time_s <= to);
    frames[first..last.max(first)]
        .iter()
        .filter_map(|f| f.blob)
        .max_by(|a, b| a.score.total_cmp(&b.score))
}

/// Return the best blob of each of `pixels` slots. The slot 0 starts at `t0` (seconds).
fn collect_slots(frames: &[FrameInfo], pixels: usize, t0: f64, slot: f64) -> Vec<Option<Blob>> {
    (0..pixels)
        .map(|i| {
            let from = t0 + (i as f64 + GUARD) * slot;
            best_blob(frames, from, from + (1.0 - 2.0 * GUARD) * slot)
        })
        .collect()
}

/// Cut the frames between a start flash and an end flash.
fn two_flash_slots(
    frames: &[FrameInfo],
    (start, end): (usize, usize),
    pixels: usize,
    slot_ms: u16,
) -> Result<Vec<Option<Blob>>, SlotError> {
    let t0 = edge_time(frames, start);
    let slot = measured_slot(edge_time(frames, end) - t0, pixels, slot_ms)?;
    Ok(collect_slots(frames, pixels, t0, slot))
}

/// Cut the frames from the end flash alone. The planned slot time places the slots
/// back from the end flash. A slot before the first frame of the video gives `None`.
fn end_flash_slots(
    frames: &[FrameInfo],
    means: &[f32],
    pixels: usize,
    slot_ms: u16,
) -> Result<Vec<Option<Blob>>, SlotError> {
    let times: Vec<f64> = frames.iter().map(|f| f.time_s).collect();
    let end = find_end_flash(means, &times).ok_or(SlotError::NoSync)?;
    let slot = f64::from(slot_ms) / 1000.0;
    let t0 = edge_time(frames, end) - TAIL_OFF_MS as f64 / 1000.0 - pixels as f64 * slot;
    Ok(collect_slots(frames, pixels, t0, slot))
}

/// Cut the frames into `pixels` slots and return the best blob of each slot.
///
/// `frames` are in time order. `slot_ms` is the planned slot time. With two flashes,
/// the slot time that the cutter uses comes from the measured time between the flashes.
/// With one end flash, the cutter uses the planned slot time and counts back from the
/// end flash. The result has one entry for each pixel, also when the video is short.
pub fn cut_slots(
    frames: &[FrameInfo],
    pixels: usize,
    slot_ms: u16,
) -> Result<Vec<Option<Blob>>, SlotError> {
    if pixels == 0 || slot_ms == 0 {
        return Err(SlotError::BadPlan);
    }
    let means: Vec<f32> = frames.iter().map(|f| f.mean).collect();
    match find_sync(&means) {
        Some(sync) => two_flash_slots(frames, sync, pixels, slot_ms),
        None => end_flash_slots(frames, &means, pixels, slot_ms),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FPS: f64 = 30.0;

    fn blob(score: f32) -> Blob {
        Blob {
            u: score,
            v: 0.0,
            score,
        }
    }

    /// A scan video: lead-in, flash, `pixels` slots, tail, flash, lead-out.
    /// Pixel `i` gives a blob with the score `i + 10` in the frames of its slot.
    /// `skip` removes the pixels from the list of lit pixels.
    fn video(pixels: usize, slot_ms: f64, skip: &[usize]) -> Vec<FrameInfo> {
        let slot = slot_ms / 1000.0;
        let flash_end = 1.5;
        let tail_start = flash_end + pixels as f64 * slot;
        let end_start = tail_start + 0.5;
        let total = end_start + 1.0;
        let count = (total * FPS) as usize;
        (0..count)
            .map(|n| {
                let t = n as f64 / FPS;
                let flash =
                    (1.0..flash_end).contains(&t) || (end_start..end_start + 0.5).contains(&t);
                let index = ((t - flash_end) / slot).floor();
                let lit =
                    (0.0..pixels as f64).contains(&index) && !skip.contains(&(index as usize));
                FrameInfo {
                    time_s: t,
                    mean: if flash { 60.0 } else { 10.0 },
                    blob: lit.then(|| blob(index as f32 + 10.0)),
                }
            })
            .collect()
    }

    /// A scan video with no start flash. The video holds the last `visible` of
    /// `pixels` slots, the tail and the end flash. The first visible slot starts at 0.3 s.
    fn end_video(pixels: usize, slot_ms: f64, visible: usize) -> Vec<FrameInfo> {
        let slot = slot_ms / 1000.0;
        let hidden = (pixels - visible) as f64;
        let base = 0.3 - hidden * slot;
        let end_start = base + pixels as f64 * slot + 0.5;
        let count = ((end_start + 1.5) * FPS) as usize;
        (0..count)
            .map(|n| {
                let t = n as f64 / FPS;
                let flash = (end_start..end_start + 0.5).contains(&t);
                let index = ((t - base) / slot).floor();
                let lit = index >= hidden && index < pixels as f64;
                FrameInfo {
                    time_s: t,
                    mean: if flash { 60.0 } else { 10.0 },
                    blob: lit.then(|| blob(index as f32 + 10.0)),
                }
            })
            .collect()
    }

    #[test]
    fn the_end_flash_alone_gives_every_pixel_in_wire_order() {
        let slots = cut_slots(&end_video(20, 120.0, 20), 20, 120).unwrap();
        assert_eq!(slots.len(), 20);
        for (i, slot) in slots.iter().enumerate() {
            assert_eq!(slot.map(|b| b.score), Some(i as f32 + 10.0), "slot {i}");
        }
    }

    #[test]
    fn a_late_video_gives_the_last_pixels_and_none_before() {
        let slots = cut_slots(&end_video(20, 120.0, 5), 20, 120).unwrap();
        assert_eq!(slots.len(), 20);
        assert!(slots[..15].iter().all(Option::is_none));
        for (i, slot) in slots.iter().enumerate().skip(15) {
            assert_eq!(slot.map(|b| b.score), Some(i as f32 + 10.0), "slot {i}");
        }
    }

    #[test]
    fn the_end_flash_path_does_not_check_the_span() {
        let slots = cut_slots(&end_video(20, 120.0, 5), 40, 120).unwrap();
        assert_eq!(slots.len(), 40);
        assert_eq!(slots.iter().flatten().count(), 5);
    }

    #[test]
    fn a_start_flash_alone_gives_no_sync() {
        let mut frames = video(20, 240.0, &[]);
        frames
            .iter_mut()
            .filter(|f| f.time_s > 2.0)
            .for_each(|f| f.mean = 10.0);
        assert_eq!(cut_slots(&frames, 20, 240), Err(SlotError::NoSync));
    }

    #[test]
    fn every_pixel_gets_its_own_blob() {
        let slots = cut_slots(&video(20, 120.0, &[]), 20, 120).unwrap();
        assert_eq!(slots.len(), 20);
        for (i, slot) in slots.iter().enumerate() {
            assert_eq!(slot.map(|b| b.score), Some(i as f32 + 10.0), "slot {i}");
        }
    }

    #[test]
    fn a_pixel_without_a_blob_gives_none() {
        let slots = cut_slots(&video(20, 120.0, &[7]), 20, 120).unwrap();
        assert_eq!(slots[7], None);
        assert_eq!(slots.iter().flatten().count(), 19);
    }

    #[test]
    fn a_time_offset_does_not_matter() {
        let mut frames = video(20, 120.0, &[]);
        frames.iter_mut().for_each(|f| f.time_s += 1000.0);
        let slots = cut_slots(&frames, 20, 120).unwrap();
        assert_eq!(slots.iter().flatten().count(), 20);
    }

    #[test]
    fn the_best_blob_of_a_slot_wins() {
        let mut frames = video(20, 240.0, &[]);
        let first = frames.iter().position(|f| f.blob.is_some()).unwrap();
        frames[first + 3].blob = Some(blob(99.0));
        let slots = cut_slots(&frames, 20, 240).unwrap();
        assert_eq!(slots[0].map(|b| b.score), Some(99.0));
    }

    #[test]
    fn a_wrong_pixel_count_gives_a_span_error() {
        let frames = video(20, 120.0, &[]);
        assert_eq!(cut_slots(&frames, 25, 120), Err(SlotError::SpanMismatch));
    }

    #[test]
    fn a_video_without_flashes_gives_no_sync() {
        let frames: Vec<FrameInfo> = (0..100)
            .map(|n| FrameInfo {
                time_s: n as f64 / FPS,
                mean: 10.0,
                blob: None,
            })
            .collect();
        assert_eq!(cut_slots(&frames, 20, 120), Err(SlotError::NoSync));
    }

    #[test]
    fn a_zero_plan_is_refused() {
        let frames = video(20, 120.0, &[]);
        assert_eq!(cut_slots(&frames, 0, 120), Err(SlotError::BadPlan));
        assert_eq!(cut_slots(&frames, 20, 0), Err(SlotError::BadPlan));
    }

    #[test]
    fn a_window_without_frames_gives_none() {
        assert_eq!(best_blob(&[], 1.0, 2.0), None);
        assert_eq!(best_blob(&video(5, 120.0, &[]), 5.0, 4.0), None);
    }

    #[test]
    fn every_error_has_a_text() {
        for error in [
            SlotError::BadPlan,
            SlotError::NoSync,
            SlotError::SpanMismatch,
        ] {
            assert!(!error.text().is_empty());
        }
    }
}
