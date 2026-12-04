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
