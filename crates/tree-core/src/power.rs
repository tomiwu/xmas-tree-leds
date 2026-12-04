//! The power limiter and the soft start.
//!
//! A pixel channel draws a current in proportion to its value. The limiter
//! adds the estimated current of all channels. When the sum is above the
//! limit, it scales all channels down by the same ratio. The limiter never
//! raises a value. It uses integer math only.

use crate::frame::Frame;

/// The time in milliseconds that the brightness takes to rise from 0 to full
/// after the boot.
pub const SOFT_START_MS: u64 = 1000;

/// The highest channel value. A channel at this value draws the full current.
const CHANNEL_MAX: u64 = 255;

/// Return the sum of all channel values in the frame.
fn channel_sum(frame: &Frame) -> u64 {
    frame
        .pixels()
        .iter()
        .map(|p| u64::from(p.r) + u64::from(p.g) + u64::from(p.b))
        .sum()
}

/// Return the estimated current of the frame in milliamperes. The value is
/// rounded down. `ma_per_channel_full` is the current of one channel at value 255.
pub fn estimate_ma(frame: &Frame, ma_per_channel_full: u16) -> u32 {
    let ma = channel_sum(frame) * u64::from(ma_per_channel_full) / CHANNEL_MAX;
    u32::try_from(ma).unwrap_or(u32::MAX)
}

/// Scale all channels of the frame so that the estimated current is at most
/// `max_ma`. A frame that is already within the limit does not change.
pub fn limit_power(frame: &mut Frame, ma_per_channel_full: u16, max_ma: u16) {
    let sum = channel_sum(frame);
    let draw = sum * u64::from(ma_per_channel_full);
    let allowed = u64::from(max_ma) * CHANNEL_MAX;
    if draw <= allowed {
        return;
    }
    for pixel in frame.pixels_mut() {
        let scale = |v: u8| (u64::from(v) * allowed / draw) as u8;
        pixel.r = scale(pixel.r);
        pixel.g = scale(pixel.g);
        pixel.b = scale(pixel.b);
    }
}

/// Return the soft start level in percent, `ms_since_boot` after the boot.
pub fn soft_start_percent(ms_since_boot: u64) -> u8 {
    (ms_since_boot.min(SOFT_START_MS) * 100 / SOFT_START_MS) as u8
}

/// Return the brightness in percent after the user brightness, the cap and the
/// soft start. The result is at most 100.
pub fn effective_percent(brightness: u8, cap: u8, ms_since_boot: u64) -> u8 {
    let level = u16::from(brightness.min(cap).min(100));
    (level * u16::from(soft_start_percent(ms_since_boot)) / 100) as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::Rgb;
    use proptest::prelude::*;

    const MA: u16 = 20;

    fn frame_of(color: Rgb, len: usize) -> Frame {
        let mut frame = Frame::new(len).unwrap();
        frame.fill(color);
        frame
    }

    #[test]
    fn estimate_is_in_proportion_to_the_channels() {
        assert_eq!(estimate_ma(&frame_of(Rgb::WHITE, 500), MA), 30_000);
        assert_eq!(estimate_ma(&frame_of(Rgb::new(255, 0, 0), 10), MA), 200);
        assert_eq!(estimate_ma(&frame_of(Rgb::BLACK, 500), MA), 0);
    }

    #[test]
    fn estimate_does_not_overflow() {
        let frame = frame_of(Rgb::WHITE, 1024);
        assert_eq!(estimate_ma(&frame, u16::MAX), 1024 * 3 * 65_535);
    }

    #[test]
    fn full_white_is_scaled_down_to_the_limit() {
        let mut frame = frame_of(Rgb::WHITE, 500);
        limit_power(&mut frame, MA, 2000);
        assert_eq!(frame.pixels()[0], Rgb::new(17, 17, 17));
        assert!(estimate_ma(&frame, MA) <= 2000);
        assert!(estimate_ma(&frame, MA) > 1900);
    }

    #[test]
    fn dark_frame_is_not_scaled() {
        let mut frame = frame_of(Rgb::BLACK, 500);
        limit_power(&mut frame, MA, 0);
        assert_eq!(frame, frame_of(Rgb::BLACK, 500));
    }

    #[test]
    fn frame_at_the_exact_limit_is_not_scaled() {
        let mut frame = frame_of(Rgb::WHITE, 1);
        limit_power(&mut frame, MA, 60);
        assert_eq!(frame, frame_of(Rgb::WHITE, 1));
        limit_power(&mut frame, MA, 59);
        assert_ne!(frame, frame_of(Rgb::WHITE, 1));
        assert!(estimate_ma(&frame, MA) <= 59);
    }

    #[test]
    fn scaling_keeps_the_ratio_of_the_channels() {
        let mut frame = frame_of(Rgb::new(200, 100, 0), 100);
        limit_power(&mut frame, MA, 100);
        let Rgb { r, g, b } = frame.pixels()[0];
        assert_eq!((r, g, b), (8, 4, 0));
    }

    #[test]
    fn limit_zero_gives_a_black_frame() {
        let mut frame = frame_of(Rgb::WHITE, 5);
        limit_power(&mut frame, MA, 0);
        assert_eq!(frame, frame_of(Rgb::BLACK, 5));
    }

    #[test]
    fn soft_start_ramps_from_zero_to_full_in_one_second() {
        assert_eq!(soft_start_percent(0), 0);
        assert_eq!(soft_start_percent(250), 25);
        assert_eq!(soft_start_percent(500), 50);
        assert_eq!(soft_start_percent(999), 99);
        assert_eq!(soft_start_percent(1000), 100);
        assert_eq!(soft_start_percent(u64::MAX), 100);
    }

    #[test]
    fn effective_percent_uses_the_lowest_limit() {
        assert_eq!(effective_percent(80, 100, 1000), 80);
        assert_eq!(effective_percent(80, 50, 1000), 50);
        assert_eq!(effective_percent(200, 200, 1000), 100);
        assert_eq!(effective_percent(80, 100, 500), 40);
        assert_eq!(effective_percent(80, 100, 0), 0);
    }

    proptest! {
        #[test]
        fn limiter_never_raises_a_value(
            raw in proptest::collection::vec(any::<(u8, u8, u8)>(), 0..64),
            ma in any::<u16>(),
            max_ma in any::<u16>(),
        ) {
            let mut frame = Frame::new(raw.len()).unwrap();
            for (pixel, (r, g, b)) in frame.pixels_mut().iter_mut().zip(&raw) {
                *pixel = Rgb::new(*r, *g, *b);
            }
            let before = frame.clone();
            limit_power(&mut frame, ma, max_ma);
            for (after, old) in frame.pixels().iter().zip(before.pixels()) {
                prop_assert!(after.r <= old.r && after.g <= old.g && after.b <= old.b);
            }
            prop_assert!(estimate_ma(&frame, ma) <= u32::from(max_ma));
        }
    }
}
