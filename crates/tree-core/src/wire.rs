//! The WS2811 wire format: bit pulses, frame time and the render step.
//!
//! The firmware turns the tick counts of this module into RMT pulses. All
//! functions here are pure. Thus the host tests check the timing.

use crate::config::DataSpeed;
use crate::engine::Engine;
use crate::ports::{KvStore, WireSink};

/// The RMT tick rate in hertz. One tick is 50 ns. All datasheet times below
/// are whole multiples of 50 ns, thus the encoding has no rounding error.
pub const RMT_TICK_HZ: u32 = 20_000_000;

/// The length of one RMT tick in nanoseconds.
const TICK_NS: u32 = 50;

/// The ticks in one microsecond.
const TICKS_PER_US: u32 = RMT_TICK_HZ / 1_000_000;

/// The data bits that one pixel needs (three bytes).
const BITS_PER_PIXEL: u32 = 24;

/// The low time after the last bit, in microseconds. The WS2811 datasheet
/// needs more than 50 us. Newer chip revisions need more, thus we use 300 us.
pub const RESET_US: u32 = 300;

/// The frame rate of the render task.
pub const FRAME_RATE_FPS: u32 = 30;

/// The shortest time between two frames in milliseconds.
pub const FRAME_PERIOD_MS: u32 = 1000 / FRAME_RATE_FPS;

/// The largest value of one RMT pulse duration (15 bits).
pub const MAX_PULSE_TICKS: u16 = 0x7FFF;

/// The allowed error of a pulse time, from the datasheet: plus or minus 150 ns.
#[cfg(test)]
const TOLERANCE_NS: u32 = 150;

/// The pulse times of the two bit values, in nanoseconds.
struct BitTimes {
    zero_high: u32,
    zero_low: u32,
    one_high: u32,
    one_low: u32,
}

/// The times for 800 kHz (fast mode) from the WS2811 datasheet (Worldsemi),
/// table "Data transfer time": T0H 0.25 us, T0L 1.0 us, T1H 0.6 us, T1L 0.65 us.
const FAST: BitTimes = BitTimes {
    zero_high: 250,
    zero_low: 1000,
    one_high: 600,
    one_low: 650,
};

/// The times for 400 kHz (low speed mode) from the same datasheet table:
/// T0H 0.5 us, T0L 2.0 us, T1H 1.2 us, T1L 1.3 us.
const SLOW: BitTimes = BitTimes {
    zero_high: 500,
    zero_low: 2000,
    one_high: 1200,
    one_low: 1300,
};

fn times(speed: DataSpeed) -> &'static BitTimes {
    match speed {
        DataSpeed::Khz800 => &FAST,
        DataSpeed::Khz400 => &SLOW,
    }
}

fn ns_to_ticks(ns: u32) -> u16 {
    (ns / TICK_NS) as u16
}

/// Return the pulse of one data bit as `(high_ticks, low_ticks)`.
/// The line is high first, then low.
pub fn encode_bit(speed: DataSpeed, bit: bool) -> (u16, u16) {
    let t = times(speed);
    if bit {
        (ns_to_ticks(t.one_high), ns_to_ticks(t.one_low))
    } else {
        (ns_to_ticks(t.zero_high), ns_to_ticks(t.zero_low))
    }
}

/// Return the length of the reset gap in ticks.
pub fn reset_ticks() -> u16 {
    (RESET_US * TICKS_PER_US) as u16
}

/// The bit of the second level in an RMT word. Bits 16 to 30 hold its duration.
const LEVEL1_SHIFT: u32 = 31;

/// The bit of the first level in an RMT word. Bits 0 to 14 hold its duration.
const LEVEL0_SHIFT: u32 = 15;

/// The shift of the second duration in an RMT word.
const DURATION1_SHIFT: u32 = 16;

/// Return one RMT word (`rmt_item32_t` of the legacy driver). The line has
/// level `high0` for `ticks0`, then level `high1` for `ticks1`. A tick count
/// above `MAX_PULSE_TICKS` is cut to 15 bits.
pub fn rmt_word(high0: bool, ticks0: u16, high1: bool, ticks1: u16) -> u32 {
    let d0 = u32::from(ticks0 & MAX_PULSE_TICKS);
    let d1 = u32::from(ticks1 & MAX_PULSE_TICKS);
    d0 | (u32::from(high0) << LEVEL0_SHIFT)
        | (d1 << DURATION1_SHIFT)
        | (u32::from(high1) << LEVEL1_SHIFT)
}

/// Return the RMT word of one data bit: high first, then low.
pub fn bit_word(speed: DataSpeed, bit: bool) -> u32 {
    let (high, low) = encode_bit(speed, bit);
    rmt_word(true, high, false, low)
}

/// Return the RMT word of the reset gap. The line is low for two gaps.
pub fn reset_word() -> u32 {
    let gap = reset_ticks();
    rmt_word(false, gap, false, gap)
}

/// Return the number of RMT words for a frame of `bytes` wire bytes: one
/// word for each bit and one reset word.
pub fn frame_words_len(bytes: usize) -> usize {
    bytes * 8 + 1
}

/// Return the RMT words of the wire bytes, most significant bit first. The
/// last word is the reset gap.
pub fn frame_words(speed: DataSpeed, bytes: &[u8]) -> impl Iterator<Item = u32> + '_ {
    let zero = bit_word(speed, false);
    let one = bit_word(speed, true);
    bytes
        .iter()
        .flat_map(|byte| (0..8).rev().map(move |shift| (byte >> shift) & 1 == 1))
        .map(move |bit| if bit { one } else { zero })
        .chain(core::iter::once(reset_word()))
}

/// Encode a full frame into `out` before the send. Return the number of
/// words written. When `out` is shorter than `frame_words_len`, the frame is
/// cut. The firmware sends the words from memory, thus the RMT interrupt
/// only copies words and does no encoding.
pub fn encode_frame(speed: DataSpeed, bytes: &[u8], out: &mut [u32]) -> usize {
    let mut written = 0;
    for (slot, word) in out.iter_mut().zip(frame_words(speed, bytes)) {
        *slot = word;
        written += 1;
    }
    written
}

/// Return the time of one data bit in nanoseconds.
fn bit_period_ns(speed: DataSpeed) -> u32 {
    let t = times(speed);
    t.zero_high + t.zero_low
}

/// Return the time to send one frame in microseconds, with the reset gap.
/// The result saturates at `u32::MAX` for a very large pixel count.
pub fn frame_airtime_us(speed: DataSpeed, pixels: usize) -> u32 {
    let bits = (pixels as u64).saturating_mul(u64::from(BITS_PER_PIXEL));
    let data_us = bits.saturating_mul(u64::from(bit_period_ns(speed))) / 1000;
    u32::try_from(data_us)
        .unwrap_or(u32::MAX)
        .saturating_add(RESET_US)
}

/// Return the time between two frames in milliseconds. It is the frame
/// limiter: 30 frames each second, or slower when the pixels need more time.
pub fn frame_period_ms(speed: DataSpeed, pixels: usize) -> u32 {
    FRAME_PERIOD_MS.max(frame_airtime_us(speed, pixels) / 1000 + 1)
}

/// Do one step of the render task. Give the wire settings of the `Config` to
/// the sink, render one frame and return the time to wait in milliseconds.
pub fn render_step<S: WireSink, K: KvStore>(engine: &mut Engine<S, K>, now_ms: u64) -> u32 {
    let config = engine.config();
    let (order, speed, count) = (config.color_order, config.data_speed, config.pixel_count);
    engine.sink_mut().set_wire(order, speed);
    engine.tick(now_ms);
    frame_period_ms(speed, usize::from(count))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::order::ColorOrder;
    use crate::testing::{FakeSink, FakeStore};

    #[test]
    fn rmt_word_has_the_legacy_bit_layout() {
        assert_eq!(rmt_word(true, 5, false, 20), 5 | (1 << 15) | (20 << 16));
        assert_eq!(rmt_word(false, 1, true, 2), 1 | (2 << 16) | (1 << 31));
        assert_eq!(rmt_word(false, 0xFFFF, false, 0), 0x7FFF);
    }

    #[test]
    fn frame_words_are_msb_first_with_the_reset_last() {
        let zero = bit_word(DataSpeed::Khz800, false);
        let one = bit_word(DataSpeed::Khz800, true);
        let mut out = [0u32; 17];
        let written = encode_frame(DataSpeed::Khz800, &[0x80, 0x01], &mut out);
        assert_eq!(written, frame_words_len(2));
        assert_eq!(out[0], one);
        assert!(out[1..15].iter().all(|w| *w == zero));
        assert_eq!(out[15], one);
        assert_eq!(out[16], reset_word());
        assert_eq!(reset_word(), rmt_word(false, 6000, false, 6000));
    }

    #[test]
    fn a_short_buffer_cuts_the_frame() {
        let mut out = [0u32; 3];
        assert_eq!(encode_frame(DataSpeed::Khz400, &[0xFF], &mut out), 3);
        assert_eq!(out, [bit_word(DataSpeed::Khz400, true); 3]);
    }

    #[test]
    fn eight_hundred_pixels_need_19201_words() {
        assert_eq!(frame_words_len(800 * 3), 19_201);
        assert_eq!(frame_words(DataSpeed::Khz800, &[0; 2400]).count(), 19_201);
    }

    fn assert_near(ticks: u16, nominal_ns: u32) {
        let ns = u32::from(ticks) * TICK_NS;
        assert!(
            ns.abs_diff(nominal_ns) <= TOLERANCE_NS,
            "{ns} ns is not near {nominal_ns} ns"
        );
    }

    #[test]
    fn fast_bits_match_the_datasheet() {
        let (h, l) = encode_bit(DataSpeed::Khz800, false);
        assert_near(h, 250);
        assert_near(l, 1000);
        let (h, l) = encode_bit(DataSpeed::Khz800, true);
        assert_near(h, 600);
        assert_near(l, 650);
    }

    #[test]
    fn slow_bits_match_the_datasheet() {
        let (h, l) = encode_bit(DataSpeed::Khz400, false);
        assert_near(h, 500);
        assert_near(l, 2000);
        let (h, l) = encode_bit(DataSpeed::Khz400, true);
        assert_near(h, 1200);
        assert_near(l, 1300);
    }

    #[test]
    fn bit_period_is_the_data_speed() {
        for (speed, period_ns) in [(DataSpeed::Khz800, 1250), (DataSpeed::Khz400, 2500)] {
            for bit in [false, true] {
                let (h, l) = encode_bit(speed, bit);
                assert_eq!(u32::from(h + l) * TICK_NS, period_ns, "{speed:?} {bit}");
            }
        }
    }

    #[test]
    fn a_one_bit_is_longer_high_than_a_zero_bit() {
        for speed in [DataSpeed::Khz800, DataSpeed::Khz400] {
            assert!(encode_bit(speed, true).0 > encode_bit(speed, false).0);
        }
    }

    #[test]
    fn all_ticks_fit_one_rmt_pulse() {
        for speed in [DataSpeed::Khz800, DataSpeed::Khz400] {
            for bit in [false, true] {
                let (h, l) = encode_bit(speed, bit);
                assert!((1..=MAX_PULSE_TICKS).contains(&h));
                assert!((1..=MAX_PULSE_TICKS).contains(&l));
            }
        }
        assert!((1..=MAX_PULSE_TICKS).contains(&reset_ticks()));
    }

    #[test]
    fn reset_gap_is_at_least_300_microseconds() {
        assert!(u32::from(reset_ticks()) * TICK_NS >= 300_000);
    }

    #[test]
    fn airtime_of_500_pixels_matches_the_prd() {
        let fast = frame_airtime_us(DataSpeed::Khz800, 500);
        let slow = frame_airtime_us(DataSpeed::Khz400, 500);
        assert_eq!(fast, 15_300);
        assert_eq!(slow, 30_300);
    }

    #[test]
    fn airtime_does_not_overflow() {
        assert_eq!(frame_airtime_us(DataSpeed::Khz400, usize::MAX), u32::MAX);
        assert!(frame_period_ms(DataSpeed::Khz400, 100_000) > 6_000);
    }

    #[test]
    fn period_is_30_fps_when_the_pixels_are_fast_enough() {
        assert_eq!(frame_period_ms(DataSpeed::Khz800, 500), 33);
        assert_eq!(frame_period_ms(DataSpeed::Khz400, 500), 33);
    }

    #[test]
    fn period_grows_when_the_pixels_are_slow() {
        assert_eq!(frame_period_ms(DataSpeed::Khz400, 1024), 62);
    }

    fn engine_with(config: Config) -> Engine<FakeSink, FakeStore> {
        let mut engine = Engine::new(FakeSink::default(), FakeStore::default(), &[]);
        engine.set_config(config).unwrap();
        engine
    }

    #[test]
    fn render_step_sets_the_wire_and_sends_one_frame() {
        let mut engine = engine_with(Config {
            pixel_count: 4,
            color_order: ColorOrder::Grb,
            data_speed: DataSpeed::Khz400,
            ..Config::default()
        });
        let wait = render_step(&mut engine, 1000);
        assert_eq!(wait, 33);
        assert_eq!(engine.sink().frames.len(), 1);
        assert_eq!(engine.sink().frames[0].pixels().len(), 4);
        assert_eq!(
            engine.sink().wire,
            Some((ColorOrder::Grb, DataSpeed::Khz400))
        );
    }

    #[test]
    fn render_step_follows_a_config_change() {
        let mut engine = engine_with(Config {
            pixel_count: 1024,
            data_speed: DataSpeed::Khz400,
            ..Config::default()
        });
        assert_eq!(render_step(&mut engine, 0), 62);
        let config = Config {
            pixel_count: 2,
            ..engine.config().clone()
        };
        engine.set_config(config).unwrap();
        assert_eq!(render_step(&mut engine, 33), 33);
        assert_eq!(engine.sink().frames[1].pixels().len(), 2);
    }
}
