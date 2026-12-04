//! The scan mode: a state machine that lights the pixels one by one for the
//! phone camera (PRD section 8).
//!
//! The sequence is: all off, white flash (sync mark), pixel 0 to N-1 each for
//! one slot, all off, white flash (end mark), off. `Scan::tick` gives the phase
//! for a time. The scan has no clock. The caller passes the time.

use core::fmt;

use crate::color::Rgb;
use crate::frame::Frame;

/// The default time of one pixel slot in milliseconds.
pub const DEFAULT_SLOT_MS: u16 = 120;
/// The shortest slot. A camera at 30 frames each second needs this time for one frame.
pub const MIN_SLOT_MS: u16 = 30;
/// The longest slot.
pub const MAX_SLOT_MS: u16 = 2000;
/// A scan stops by itself after this time.
pub const TIMEOUT_MS: u64 = 10 * 60 * 1000;
/// The pixel level in a scan, in percent. The power limiter does not change it.
pub const PIXEL_PERCENT: u8 = 20;

/// The time before the first flash.
const LEAD_OFF_MS: u64 = 1000;
/// The time of each flash.
const FLASH_MS: u64 = 500;
/// The time between the last pixel and the second flash.
pub const TAIL_OFF_MS: u64 = 500;

/// The phase of the scan.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScanPhase {
    /// No scan runs.
    #[default]
    Idle,
    /// All pixels are off before the first flash.
    LeadOff,
    /// All pixels are white. This is the sync mark at the start.
    StartFlash,
    /// One pixel is lit. The number is the pixel index.
    Pixel(u16),
    /// All pixels are off after the last pixel.
    TailOff,
    /// All pixels are white. This is the sync mark at the end.
    EndFlash,
}

impl ScanPhase {
    /// Return `true` for the two flashes.
    pub fn is_flash(self) -> bool {
        matches!(self, Self::StartFlash | Self::EndFlash)
    }
}

impl fmt::Display for ScanPhase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())?;
        match self {
            Self::Pixel(index) => write!(f, ":{index}"),
            _ => Ok(()),
        }
    }
}

impl ScanPhase {
    /// Return the name of the phase.
    fn label(self) -> &'static str {
        match self {
            Self::Idle => "off",
            Self::LeadOff => "lead_off",
            Self::StartFlash => "start_flash",
            later => later.late_label(),
        }
    }

    fn late_label(self) -> &'static str {
        match self {
            Self::Pixel(_) => "pixel",
            Self::TailOff => "tail_off",
            _ => "end_flash",
        }
    }
}

/// The data of a running scan.
#[derive(Clone, Copy, Debug)]
struct Run {
    start_ms: u64,
    slot_ms: u64,
    pixels: u64,
}

impl Run {
    /// The segments of the sequence. Each one has a length and a phase.
    fn segments(&self) -> [(u64, ScanPhase); 5] {
        [
            (LEAD_OFF_MS, ScanPhase::LeadOff),
            (FLASH_MS, ScanPhase::StartFlash),
            (self.slot_ms * self.pixels, ScanPhase::Pixel(0)),
            (TAIL_OFF_MS, ScanPhase::TailOff),
            (FLASH_MS, ScanPhase::EndFlash),
        ]
    }

    /// Return the phase `elapsed` milliseconds after the start.
    fn phase_at(&self, elapsed: u64) -> ScanPhase {
        let mut left = elapsed;
        for (length, phase) in self.segments() {
            if left < length {
                return self.inside(phase, left);
            }
            left -= length;
        }
        ScanPhase::Idle
    }

    /// Give the pixel index to the pixel phase. `left` is the time in the segment.
    fn inside(&self, phase: ScanPhase, left: u64) -> ScanPhase {
        match phase {
            ScanPhase::Pixel(_) => ScanPhase::Pixel((left / self.slot_ms) as u16),
            other => other,
        }
    }
}

/// The scan state machine.
#[derive(Clone, Copy, Debug, Default)]
pub struct Scan {
    run: Option<Run>,
    phase: ScanPhase,
}

impl Scan {
    /// Start a scan at `now_ms` for `pixels` pixels. `slot_ms` is the time of one
    /// pixel. The default is `DEFAULT_SLOT_MS`. The value is kept between
    /// `MIN_SLOT_MS` and `MAX_SLOT_MS`. A scan that runs is restarted.
    pub fn start(&mut self, now_ms: u64, slot_ms: Option<u16>, pixels: u16) {
        let slot = slot_ms
            .unwrap_or(DEFAULT_SLOT_MS)
            .clamp(MIN_SLOT_MS, MAX_SLOT_MS);
        self.run = Some(Run {
            start_ms: now_ms,
            slot_ms: u64::from(slot),
            pixels: u64::from(pixels),
        });
        self.phase = ScanPhase::LeadOff;
    }

    /// Stop the scan at once.
    pub fn stop(&mut self) {
        self.run = None;
        self.phase = ScanPhase::Idle;
    }

    /// Return the phase of the last `tick` or `start`.
    pub fn phase(&self) -> ScanPhase {
        self.phase
    }

    /// Return `true` when a scan runs.
    pub fn is_active(&self) -> bool {
        self.run.is_some()
    }

    /// Move the scan to the time `now_ms`. Return the new phase. The scan ends
    /// after the second flash and after `TIMEOUT_MS`.
    pub fn tick(&mut self, now_ms: u64) -> ScanPhase {
        if let Some(run) = self.run {
            let elapsed = now_ms.saturating_sub(run.start_ms);
            self.phase = if elapsed >= TIMEOUT_MS {
                ScanPhase::Idle
            } else {
                run.phase_at(elapsed)
            };
        }
        if self.phase == ScanPhase::Idle {
            self.run = None;
        }
        self.phase
    }
}

/// The white level of a pixel in a scan.
fn pixel_color() -> Rgb {
    let level = (u16::from(PIXEL_PERCENT) * 255 / 100) as u8;
    Rgb::new(level, level, level)
}

/// Draw the phase in the frame. A flash is full white. The caller applies the
/// brightness cap and the power limiter to a flash. A lit pixel has the level `PIXEL_PERCENT`.
pub fn fill_frame(frame: &mut Frame, phase: ScanPhase) {
    frame.fill(if phase.is_flash() {
        Rgb::WHITE
    } else {
        Rgb::BLACK
    });
    if let ScanPhase::Pixel(index) = phase
        && let Some(pixel) = frame.pixels_mut().get_mut(usize::from(index))
    {
        *pixel = pixel_color();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;

    const SLOT: u64 = DEFAULT_SLOT_MS as u64;

    fn started(pixels: u16, slot_ms: Option<u16>) -> Scan {
        let mut scan = Scan::default();
        scan.start(5000, slot_ms, pixels);
        scan
    }

    fn at(scan: &mut Scan, ms_after_start: u64) -> ScanPhase {
        scan.tick(5000 + ms_after_start)
    }

    #[test]
    fn a_new_scan_is_idle_and_start_gives_the_lead_phase() {
        let mut scan = Scan::default();
        assert_eq!(scan.phase(), ScanPhase::Idle);
        assert!(!scan.is_active());
        assert_eq!(scan.tick(100), ScanPhase::Idle);
        scan.start(0, None, 3);
        assert_eq!(scan.phase(), ScanPhase::LeadOff);
        assert!(scan.is_active());
    }

    #[test]
    fn the_phases_follow_the_sequence_with_the_right_lengths() {
        let mut scan = started(3, None);
        let cases = [
            (0, ScanPhase::LeadOff),
            (999, ScanPhase::LeadOff),
            (1000, ScanPhase::StartFlash),
            (1499, ScanPhase::StartFlash),
            (1500, ScanPhase::Pixel(0)),
            (1500 + SLOT - 1, ScanPhase::Pixel(0)),
            (1500 + SLOT, ScanPhase::Pixel(1)),
            (1500 + 3 * SLOT - 1, ScanPhase::Pixel(2)),
            (1500 + 3 * SLOT, ScanPhase::TailOff),
            (1999 + 3 * SLOT, ScanPhase::TailOff),
            (2000 + 3 * SLOT, ScanPhase::EndFlash),
            (2499 + 3 * SLOT, ScanPhase::EndFlash),
        ];
        for (ms, phase) in cases {
            assert_eq!(at(&mut scan, ms), phase, "{ms} ms after the start");
        }
        assert!(scan.is_active());
        assert_eq!(at(&mut scan, 2500 + 3 * SLOT), ScanPhase::Idle);
        assert!(!scan.is_active());
    }

    #[test]
    fn every_pixel_is_lit_once_in_order_for_the_slot_time() {
        let mut scan = started(20, Some(50));
        let mut seen: Vec<(u16, u64)> = Vec::new();
        for ms in 0..(1500 + 20 * 50 + 1000) {
            if let ScanPhase::Pixel(index) = at(&mut scan, ms) {
                match seen.last_mut() {
                    Some((last, count)) if *last == index => *count += 1,
                    _ => seen.push((index, 1)),
                }
            }
        }
        let expected: Vec<(u16, u64)> = (0..20).map(|i| (i, 50)).collect();
        assert_eq!(seen, expected);
    }

    #[test]
    fn the_slot_time_is_kept_in_range() {
        let mut slow = started(2, Some(60_000));
        assert_eq!(
            at(&mut slow, 1500 + u64::from(MAX_SLOT_MS)),
            ScanPhase::Pixel(1)
        );
        let mut fast = started(2, Some(1));
        assert_eq!(
            at(&mut fast, 1500 + u64::from(MIN_SLOT_MS)),
            ScanPhase::Pixel(1)
        );
    }

    #[test]
    fn stop_works_in_every_phase() {
        for ms in [0, 1200, 1600, 1500 + 3 * SLOT, 2200 + 3 * SLOT] {
            let mut scan = started(3, None);
            at(&mut scan, ms);
            scan.stop();
            assert_eq!(scan.phase(), ScanPhase::Idle);
            assert!(!scan.is_active());
            assert_eq!(at(&mut scan, ms + 10), ScanPhase::Idle);
        }
    }

    #[test]
    fn the_scan_stops_after_ten_minutes() {
        let mut scan = started(1000, Some(MAX_SLOT_MS));
        assert_eq!(at(&mut scan, TIMEOUT_MS - 1), ScanPhase::Pixel(299));
        assert_eq!(at(&mut scan, TIMEOUT_MS), ScanPhase::Idle);
        assert!(!scan.is_active());
    }

    #[test]
    fn a_scan_without_pixels_has_no_pixel_phase() {
        let mut scan = started(0, None);
        assert_eq!(at(&mut scan, 1500), ScanPhase::TailOff);
    }

    #[test]
    fn a_time_before_the_start_gives_the_lead_phase() {
        let mut scan = started(3, None);
        assert_eq!(scan.tick(10), ScanPhase::LeadOff);
    }

    #[test]
    fn the_phase_text_shows_the_phase_and_the_pixel() {
        let cases = [
            (ScanPhase::Idle, "off"),
            (ScanPhase::LeadOff, "lead_off"),
            (ScanPhase::StartFlash, "start_flash"),
            (ScanPhase::Pixel(17), "pixel:17"),
            (ScanPhase::TailOff, "tail_off"),
            (ScanPhase::EndFlash, "end_flash"),
        ];
        for (phase, text) in cases {
            assert_eq!(std::format!("{phase}"), text);
        }
    }

    #[test]
    fn fill_frame_draws_each_phase() {
        let mut frame = Frame::new(3).unwrap();
        fill_frame(&mut frame, ScanPhase::StartFlash);
        assert_eq!(frame.pixels(), [Rgb::WHITE; 3]);
        fill_frame(&mut frame, ScanPhase::TailOff);
        assert_eq!(frame.pixels(), [Rgb::BLACK; 3]);
        fill_frame(&mut frame, ScanPhase::Pixel(1));
        let lit = Rgb::new(51, 51, 51);
        assert_eq!(frame.pixels(), [Rgb::BLACK, lit, Rgb::BLACK]);
        fill_frame(&mut frame, ScanPhase::Pixel(9));
        assert_eq!(frame.pixels(), [Rgb::BLACK; 3]);
    }
}
