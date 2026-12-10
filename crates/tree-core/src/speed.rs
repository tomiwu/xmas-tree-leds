//! The speed slider curve. The eye sees speed on a log scale, thus the slider
//! position maps to the effect speed with an exponential curve.

/// The effect time wraps after this number of seconds (`engine::TIME_WRAP_MS`).
pub(crate) const WRAP_SECONDS: f32 = 100.0;

/// The effect cycles in one time wrap at slider position 1 (0.01 cycles each second).
const MIN_CYCLES: f32 = 1.0;

/// The effect cycles in one time wrap at slider position 100 (1.0 cycle each second).
const MAX_CYCLES: f32 = 100.0;

/// The highest slider position.
const TOP: u8 = 100;

/// Return the effect speed in cycles each second for the slider position
/// `percent` (0 to 100; a higher value counts as 100). Position 0 stops the
/// effect. Positions 1 to 100 follow an exponential curve from 0.01 to 1.0.
/// The value is a whole number of cycles in one time wrap, thus the wrap
/// gives no jump.
pub fn speed_from_percent(percent: u8) -> f32 {
    let position = percent.min(TOP);
    if position == 0 {
        return 0.0;
    }
    let part = f32::from(position - 1) / f32::from(TOP - 1);
    let cycles = MIN_CYCLES * libm::powf(MAX_CYCLES / MIN_CYCLES, part);
    libm::roundf(cycles) / WRAP_SECONDS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn position_zero_stops_the_effect() {
        assert_eq!(speed_from_percent(0), 0.0);
    }

    #[test]
    fn the_ends_are_one_hundredth_and_one() {
        assert_eq!(speed_from_percent(1), 0.01);
        assert_eq!(speed_from_percent(100), 1.0);
        assert_eq!(speed_from_percent(255), 1.0);
    }

    #[test]
    fn the_curve_does_not_go_down() {
        for p in 1..=100u8 {
            assert!(speed_from_percent(p) >= speed_from_percent(p - 1), "{p}");
        }
    }

    #[test]
    fn each_value_is_whole_cycles_in_the_wrap() {
        for p in 0..=100u8 {
            let cycles = speed_from_percent(p) * WRAP_SECONDS;
            assert!(
                (cycles - libm::roundf(cycles)).abs() < 1e-3,
                "{p}: {cycles}"
            );
        }
    }

    #[test]
    fn the_low_half_has_fine_steps() {
        // The old linear slider gave 0.5 at 50 % and 0.1 at 10 %.
        assert!(speed_from_percent(50) < 0.15);
        assert!(speed_from_percent(10) <= 0.02);
        assert_eq!(speed_from_percent(70), 0.25);
    }
}
