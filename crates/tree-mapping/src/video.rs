//! Pure helpers for the video reader: frame size and gray conversion.

/// The longest side of a frame that the page keeps, in pixels.
pub const MAX_LONG_SIDE: u32 = 960;
/// The shortest side of a frame that the page keeps, in pixels.
pub const MAX_SHORT_SIDE: u32 = 540;

/// Return the size of a frame after the scale down. The frame fits in 540 x 960 (or
/// 960 x 540 for a landscape video). A small frame keeps its size. A side is at least 1.
pub fn fit_size(width: u32, height: u32) -> (u32, u32) {
    let (long, short) = (width.max(height), width.min(height));
    let scale = (f64::from(MAX_LONG_SIDE) / f64::from(long.max(1)))
        .min(f64::from(MAX_SHORT_SIDE) / f64::from(short.max(1)))
        .min(1.0);
    let side = |x: u32| ((f64::from(x) * scale).round() as u32).max(1);
    (side(width), side(height))
}

/// Convert RGBA bytes to gray levels with the integer luma weights 77, 150 and 29.
pub fn rgba_to_gray(rgba: &[u8]) -> Vec<u8> {
    rgba.as_chunks::<4>()
        .0
        .iter()
        .map(|p| ((77 * u32::from(p[0]) + 150 * u32::from(p[1]) + 29 * u32::from(p[2])) >> 8) as u8)
        .collect()
}

/// Return the mean gray level. An empty frame gives 0.
pub fn mean_gray(gray: &[u8]) -> f32 {
    let sum: u64 = gray.iter().map(|&x| u64::from(x)).sum();
    sum as f32 / gray.len().max(1) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_big_portrait_frame_is_scaled_to_fit() {
        assert_eq!(fit_size(1080, 1920), (540, 960));
        assert_eq!(fit_size(2160, 3840), (540, 960));
    }

    #[test]
    fn a_landscape_frame_is_scaled_to_fit() {
        assert_eq!(fit_size(1920, 1080), (960, 540));
    }

    #[test]
    fn the_short_side_can_limit_the_scale() {
        assert_eq!(fit_size(1000, 1000), (540, 540));
    }

    #[test]
    fn a_small_frame_keeps_its_size() {
        assert_eq!(fit_size(320, 240), (320, 240));
        assert_eq!(fit_size(0, 0), (1, 1));
    }

    #[test]
    fn gray_uses_the_luma_weights() {
        let rgba = [
            255, 255, 255, 255, 0, 0, 0, 255, 255, 0, 0, 255, 0, 255, 0, 255,
        ];
        assert_eq!(rgba_to_gray(&rgba), vec![255, 0, 76, 149]);
        assert_eq!(rgba_to_gray(&[1, 2, 3]), Vec::<u8>::new());
    }

    #[test]
    fn the_mean_of_a_frame() {
        assert_eq!(mean_gray(&[0, 10, 20, 30]), 15.0);
        assert_eq!(mean_gray(&[]), 0.0);
    }
}
