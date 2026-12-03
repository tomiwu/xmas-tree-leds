//! Pixel positions and the fixed-size frame buffer.

use crate::color::Rgb;
use crate::vec3::Vec3;

/// The largest number of pixels that the firmware supports.
pub const MAX_PIXELS: usize = 1024;

/// The position of one pixel in millimetres. The origin is the centre of the tree base. Z is up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PixelPos {
    pub x: i16,
    pub y: i16,
    pub z: i16,
}

impl PixelPos {
    /// Make a position from three values in millimetres.
    pub const fn new(x: i16, y: i16, z: i16) -> Self {
        Self { x, y, z }
    }

    /// Convert the position to a vector in millimetres.
    pub fn to_vec3(self) -> Vec3 {
        Vec3::new(self.x as f32, self.y as f32, self.z as f32)
    }
}

/// An error from the frame buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameError {
    /// The pixel count is above `MAX_PIXELS`.
    TooManyPixels,
}

/// A frame of pixel colours. It holds up to `MAX_PIXELS` pixels and does not allocate.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Frame {
    pixels: heapless::Vec<Rgb, MAX_PIXELS>,
}

impl Frame {
    /// Make a black frame with `len` pixels.
    pub fn new(len: usize) -> Result<Self, FrameError> {
        let mut pixels = heapless::Vec::new();
        pixels
            .resize(len, Rgb::BLACK)
            .map_err(|_| FrameError::TooManyPixels)?;
        Ok(Self { pixels })
    }

    /// Return the pixels.
    pub fn pixels(&self) -> &[Rgb] {
        &self.pixels
    }

    /// Return the pixels for writing.
    pub fn pixels_mut(&mut self) -> &mut [Rgb] {
        &mut self.pixels
    }

    /// Set all pixels to one colour.
    pub fn fill(&mut self, color: Rgb) {
        self.pixels.fill(color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_frame_is_black() {
        let f = Frame::new(500).unwrap();
        assert_eq!(f.pixels().len(), 500);
        assert!(f.pixels().iter().all(|p| *p == Rgb::BLACK));
    }

    #[test]
    fn max_size_is_allowed_and_more_is_not() {
        assert!(Frame::new(MAX_PIXELS).is_ok());
        assert_eq!(Frame::new(MAX_PIXELS + 1), Err(FrameError::TooManyPixels));
    }

    #[test]
    fn fill_and_write() {
        let mut f = Frame::new(3).unwrap();
        f.fill(Rgb::new(9, 8, 7));
        f.pixels_mut()[1] = Rgb::WHITE;
        assert_eq!(
            f.pixels(),
            [Rgb::new(9, 8, 7), Rgb::WHITE, Rgb::new(9, 8, 7)]
        );
    }

    #[test]
    fn default_frame_is_empty() {
        assert!(Frame::default().pixels().is_empty());
    }

    #[test]
    fn position_converts_to_vec3() {
        let p = PixelPos::new(-10, 20, 3300);
        assert_eq!(p.to_vec3(), Vec3::new(-10.0, 20.0, 3300.0));
        assert_eq!(PixelPos::default(), PixelPos::new(0, 0, 0));
    }
}
