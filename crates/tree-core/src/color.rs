//! Colour types and the conversions between them.

/// An 8-bit colour with red, green and blue channels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const BLACK: Rgb = Rgb::new(0, 0, 0);
    pub const WHITE: Rgb = Rgb::new(255, 255, 255);

    /// Make a colour from three channel values.
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }
}

/// A colour with hue, saturation and value.
///
/// Hue is in turns: 0.0 is red and 1.0 is red again. Saturation and value are 0.0 to 1.0.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hsv {
    pub h: f32,
    pub s: f32,
    pub v: f32,
}

impl Hsv {
    /// Make a colour from hue, saturation and value.
    pub const fn new(h: f32, s: f32, v: f32) -> Self {
        Self { h, s, v }
    }
}

/// Convert a value from 0.0 to 1.0 to a byte. Out of range and NaN values do not panic.
fn unit_to_u8(x: f32) -> u8 {
    (x * 255.0 + 0.5) as u8
}

/// Return one channel of the HSV colour. `n` is 5 for red, 3 for green and 1 for blue.
fn hsv_channel(h: f32, s: f32, v: f32, n: f32) -> f32 {
    let x = n + h * 6.0;
    let k = x - 6.0 * libm::floorf(x / 6.0);
    let t = k.min(4.0 - k).clamp(0.0, 1.0);
    v - v * s * t
}

/// Convert HSV to RGB. Inputs out of range do not panic. Hue wraps. Saturation and value clamp.
pub fn hsv_to_rgb(hsv: Hsv) -> Rgb {
    let s = hsv.s.clamp(0.0, 1.0);
    let v = hsv.v.clamp(0.0, 1.0);
    let channel = |n| unit_to_u8(hsv_channel(hsv.h, s, v, n));
    Rgb::new(channel(5.0), channel(3.0), channel(1.0))
}

/// Return the hue in turns for channels from 0.0 to 1.0.
fn hue_turns(r: f32, g: f32, b: f32, max: f32, delta: f32) -> f32 {
    if delta == 0.0 {
        return 0.0;
    }
    let sector = if max == r {
        (g - b) / delta
    } else if max == g {
        2.0 + (b - r) / delta
    } else {
        4.0 + (r - g) / delta
    };
    let turns = sector / 6.0;
    turns - libm::floorf(turns)
}

/// Convert RGB to HSV.
pub fn rgb_to_hsv(rgb: Rgb) -> Hsv {
    let (r, g, b) = (
        rgb.r as f32 / 255.0,
        rgb.g as f32 / 255.0,
        rgb.b as f32 / 255.0,
    );
    let max = r.max(g).max(b);
    let delta = max - r.min(g).min(b);
    let s = if max == 0.0 { 0.0 } else { delta / max };
    Hsv::new(hue_turns(r, g, b, max, delta), s, max)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn hsv_to_rgb_known_values() {
        let table = [
            (Hsv::new(0.0, 1.0, 1.0), Rgb::new(255, 0, 0)),
            (Hsv::new(1.0 / 6.0, 1.0, 1.0), Rgb::new(255, 255, 0)),
            (Hsv::new(1.0 / 3.0, 1.0, 1.0), Rgb::new(0, 255, 0)),
            (Hsv::new(0.5, 1.0, 1.0), Rgb::new(0, 255, 255)),
            (Hsv::new(2.0 / 3.0, 1.0, 1.0), Rgb::new(0, 0, 255)),
            (Hsv::new(5.0 / 6.0, 1.0, 1.0), Rgb::new(255, 0, 255)),
            (Hsv::new(0.3, 0.0, 1.0), Rgb::WHITE),
            (Hsv::new(0.3, 1.0, 0.0), Rgb::BLACK),
            (Hsv::new(0.0, 0.0, 0.5), Rgb::new(128, 128, 128)),
        ];
        for (hsv, rgb) in table {
            assert_eq!(hsv_to_rgb(hsv), rgb, "{hsv:?}");
        }
    }

    #[test]
    fn hue_wraps_and_inputs_clamp() {
        assert_eq!(hsv_to_rgb(Hsv::new(1.0, 1.0, 1.0)), Rgb::new(255, 0, 0));
        assert_eq!(
            hsv_to_rgb(Hsv::new(-1.0 / 3.0, 1.0, 1.0)),
            Rgb::new(0, 0, 255)
        );
        assert_eq!(hsv_to_rgb(Hsv::new(0.0, 5.0, 5.0)), Rgb::new(255, 0, 0));
        assert_eq!(hsv_to_rgb(Hsv::new(0.0, -1.0, -1.0)), Rgb::BLACK);
    }

    #[test]
    fn rgb_to_hsv_known_values() {
        let table = [
            (Rgb::new(255, 0, 0), Hsv::new(0.0, 1.0, 1.0)),
            (Rgb::new(0, 255, 0), Hsv::new(1.0 / 3.0, 1.0, 1.0)),
            (Rgb::new(0, 0, 255), Hsv::new(2.0 / 3.0, 1.0, 1.0)),
            (Rgb::new(255, 0, 255), Hsv::new(5.0 / 6.0, 1.0, 1.0)),
            (Rgb::WHITE, Hsv::new(0.0, 0.0, 1.0)),
            (Rgb::BLACK, Hsv::new(0.0, 0.0, 0.0)),
        ];
        for (rgb, hsv) in table {
            let got = rgb_to_hsv(rgb);
            assert!((got.h - hsv.h).abs() < 1e-5, "{rgb:?} {got:?}");
            assert_eq!((got.s, got.v), (hsv.s, hsv.v), "{rgb:?}");
        }
    }

    proptest! {
        #[test]
        fn hsv_to_rgb_never_panics(h in any::<f32>(), s in any::<f32>(), v in any::<f32>()) {
            let _ = hsv_to_rgb(Hsv::new(h, s, v));
        }

        #[test]
        fn rgb_round_trip(r in any::<u8>(), g in any::<u8>(), b in any::<u8>()) {
            let rgb = Rgb::new(r, g, b);
            prop_assert_eq!(hsv_to_rgb(rgb_to_hsv(rgb)), rgb);
        }
    }
}
