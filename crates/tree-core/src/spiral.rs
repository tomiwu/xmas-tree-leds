//! The computed spiral position model for a cone-shaped tree.
//!
//! The wire goes up from the base to the top in one spiral. The turn spacing is
//! constant. The pixels sit at equal wire length from each other. The wire
//! length has no closed form, so a numeric sum finds it.

use core::f32::consts::TAU;

use crate::buf::{Bounded, Buf};
use crate::frame::{MAX_PIXELS, PixelPos};
use crate::vec3::Vec3;

/// The number of straight pieces that approximate the wire.
const STEPS: usize = 4096;

/// The largest number of turns. Each turn then has 64 or more pieces, so the
/// numeric sum stays accurate.
pub const MAX_TURNS: f32 = (STEPS / 64) as f32;

/// The largest height or diameter in millimetres. A `PixelPos` field is an
/// `i16`, so a larger value does not fit.
pub const MAX_LENGTH: f32 = i16::MAX as f32;

/// The positions of all pixels. Pixel 0 is the first item.
pub type Positions = Buf<PixelPos>;

/// An error from the spiral model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpiralError {
    /// The pixel count is below 2 or above `MAX_PIXELS`.
    BadCount,
    /// A length is not a finite number, it is not positive where it must be,
    /// it is above `MAX_LENGTH`, or the turns are more than `MAX_TURNS`.
    BadGeometry,
}

/// The size of the tree and the pixel count. All lengths are in millimetres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpiralParams {
    /// The number of pixels, from 2 to `MAX_PIXELS`.
    pub count: usize,
    /// The height of the tree. The last pixel has this Z.
    pub height: f32,
    /// The diameter of the cone at Z = 0.
    pub base_diameter: f32,
    /// The diameter of the cone at Z = height. It can be 0.
    pub top_diameter: f32,
    /// The height between two turns of the spiral.
    pub turn_spacing: f32,
}

impl SpiralParams {
    /// Return the number of turns of the spiral: height divided by turn spacing.
    pub fn turns(&self) -> f32 {
        self.height / self.turn_spacing
    }

    /// Check the parameters.
    pub fn validate(&self) -> Result<(), SpiralError> {
        if !(2..=MAX_PIXELS).contains(&self.count) {
            return Err(SpiralError::BadCount);
        }
        if self.geometry_is_valid() {
            Ok(())
        } else {
            Err(SpiralError::BadGeometry)
        }
    }

    fn geometry_is_valid(&self) -> bool {
        self.lengths_are_valid() && self.turns() <= MAX_TURNS
    }

    fn lengths_are_valid(&self) -> bool {
        is_positive(self.height)
            && is_positive(self.turn_spacing)
            && is_positive(self.base_diameter)
            && is_non_negative(self.top_diameter)
            && fits_i16(self)
    }

    /// Return the point of the wire at height `z`.
    fn point(&self, z: f32) -> Vec3 {
        let radius = self.radius(z);
        let angle = TAU * z / self.turn_spacing;
        Vec3::new(radius * libm::cosf(angle), radius * libm::sinf(angle), z)
    }

    /// Return the radius of the cone at height `z`.
    fn radius(&self, z: f32) -> f32 {
        let k = z / self.height;
        0.5 * (self.base_diameter + (self.top_diameter - self.base_diameter) * k)
    }

    /// Return the height of the end of piece `k`.
    fn step_z(&self, k: usize) -> f32 {
        self.height * (k as f32) / (STEPS as f32)
    }

    /// Return the length of straight piece `k` of the wire.
    fn piece_length(&self, k: usize) -> f32 {
        (self.point(self.step_z(k + 1)) - self.point(self.step_z(k))).length()
    }

    /// Return the total wire length. This is a numeric sum of the pieces.
    pub fn wire_length(&self) -> f32 {
        let mut sum = 0.0;
        for k in 0..STEPS {
            sum += self.piece_length(k);
        }
        sum
    }
}

fn is_positive(x: f32) -> bool {
    x.is_finite() && x > 0.0
}

fn is_non_negative(x: f32) -> bool {
    x.is_finite() && x >= 0.0
}

fn fits_i16(p: &SpiralParams) -> bool {
    p.height.max(p.base_diameter).max(p.top_diameter) <= MAX_LENGTH
}

/// A cursor that moves up the wire and finds the height for a wire length.
struct Cursor<'a> {
    params: &'a SpiralParams,
    piece: usize,
    start: f32,
    length: f32,
}

impl<'a> Cursor<'a> {
    fn new(params: &'a SpiralParams) -> Self {
        Self {
            params,
            piece: 0,
            start: 0.0,
            length: params.piece_length(0),
        }
    }

    /// Return the height at wire length `target`. Call it with growing targets.
    /// A target past the end of the wire gives the top of the tree.
    fn height_at(&mut self, target: f32) -> f32 {
        while self.start + self.length < target && self.piece + 1 < STEPS {
            self.start += self.length;
            self.piece += 1;
            self.length = self.params.piece_length(self.piece);
        }
        let t = ((target - self.start) / self.length).clamp(0.0, 1.0);
        self.params.step_z(self.piece) + t * self.params.step_z(1)
    }
}

fn to_pos(v: Vec3) -> PixelPos {
    PixelPos::new(round_mm(v.x), round_mm(v.y), round_mm(v.z))
}

fn round_mm(v: f32) -> i16 {
    libm::roundf(v) as i16
}

/// Compute the position of each pixel on a spiral around a cone.
///
/// Pixel 0 is at the base with Z = 0. The last pixel is at Z = height. The wire
/// length between two neighbours is the same for all pixels. The spiral turns
/// counter-clockwise when you look from above. Pixel 0 is on the +X axis.
pub fn spiral_positions(params: &SpiralParams) -> Result<Positions, SpiralError> {
    params.validate()?;
    let pitch = params.wire_length() / (params.count - 1) as f32;
    let mut cursor = Cursor::new(params);
    let mut out = Positions::new();
    for i in 0..params.count {
        let z = cursor.height_at(pitch * i as f32);
        out.push_bounded(to_pos(params.point(z)))
            .map_err(|_| SpiralError::BadCount)?;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree() -> SpiralParams {
        SpiralParams {
            count: 500,
            height: 3300.0,
            base_diameter: 1400.0,
            top_diameter: 200.0,
            turn_spacing: 250.0,
        }
    }

    fn positions(p: &SpiralParams) -> Positions {
        spiral_positions(p).unwrap()
    }

    fn distance(a: PixelPos, b: PixelPos) -> f32 {
        (a.to_vec3() - b.to_vec3()).length()
    }

    #[test]
    fn first_pixel_is_at_the_bottom_and_last_at_the_top() {
        let pos = positions(&tree());
        assert_eq!(pos.len(), 500);
        assert_eq!(pos[0].z, 0);
        assert!((i32::from(pos[499].z) - 3300).abs() <= 1);
        assert_eq!(pos[0], PixelPos::new(700, 0, 0));
    }

    #[test]
    fn height_never_goes_down() {
        let pos = positions(&tree());
        assert!(pos.windows(2).all(|w| w[0].z <= w[1].z));
    }

    #[test]
    fn number_of_turns_is_height_over_spacing() {
        let p = tree();
        assert!((p.turns() - 13.2).abs() < 1e-4);
        let pos = positions(&p);
        let mut angle = 0.0_f32;
        for w in pos.windows(2) {
            let a = libm::atan2f(f32::from(w[0].y), f32::from(w[0].x));
            let b = libm::atan2f(f32::from(w[1].y), f32::from(w[1].x));
            let mut step = b - a;
            if step < -core::f32::consts::PI {
                step += TAU;
            }
            angle += step;
        }
        assert!((angle / TAU - 13.2).abs() < 0.02, "turns {}", angle / TAU);
    }

    fn spread(distances: &[f32]) -> f32 {
        let mean = distances.iter().sum::<f32>() / distances.len() as f32;
        distances
            .iter()
            .map(|d| (d - mean).abs() / mean)
            .fold(0.0, f32::max)
    }

    #[test]
    fn neighbours_have_equal_distance_before_rounding() {
        let p = tree();
        let pitch = p.wire_length() / (p.count - 1) as f32;
        let mut cursor = Cursor::new(&p);
        let mut prev = p.point(cursor.height_at(0.0));
        let mut d: heapless::Vec<f32, MAX_PIXELS> = heapless::Vec::new();
        for i in 1..p.count {
            let q = p.point(cursor.height_at(pitch * i as f32));
            d.push((q - prev).length()).unwrap();
            prev = q;
        }
        assert!(spread(&d) < 0.02, "spread {}", spread(&d));
    }

    #[test]
    fn neighbours_have_equal_distance_after_rounding() {
        // One mm of rounding changes a 66 mm gap by up to about 2 %.
        let pos = positions(&tree());
        let d: heapless::Vec<f32, MAX_PIXELS> =
            pos.windows(2).map(|w| distance(w[0], w[1])).collect();
        assert!(spread(&d) < 0.03, "spread {}", spread(&d));
    }

    #[test]
    fn no_pixel_is_outside_the_cone() {
        let p = tree();
        for pos in positions(&p) {
            let r = libm::hypotf(f32::from(pos.x), f32::from(pos.y));
            let limit = p.radius(f32::from(pos.z));
            assert!(r <= limit + 1.5, "r {r} limit {limit} z {}", pos.z);
        }
    }

    #[test]
    fn a_pointed_top_works() {
        let p = SpiralParams {
            top_diameter: 0.0,
            ..tree()
        };
        let pos = positions(&p);
        assert!((i32::from(pos[499].z) - 3300).abs() <= 1);
        assert_eq!((pos[499].x, pos[499].y), (0, 0));
    }

    #[test]
    fn a_cylinder_works() {
        let p = SpiralParams {
            top_diameter: 1400.0,
            ..tree()
        };
        let pos = positions(&p);
        let r = libm::hypotf(f32::from(pos[250].x), f32::from(pos[250].y));
        assert!((r - 700.0).abs() < 1.5);
    }

    #[test]
    fn two_pixels_are_the_smallest_tree() {
        let p = SpiralParams { count: 2, ..tree() };
        let pos = positions(&p);
        assert_eq!((pos[0].z, pos[1].z), (0, 3300));
    }

    #[test]
    fn wire_length_of_a_flat_ring_is_known() {
        let p = SpiralParams {
            height: 1.0,
            base_diameter: 1000.0,
            top_diameter: 1000.0,
            turn_spacing: 1.0,
            ..tree()
        };
        let ring = core::f32::consts::PI * 1000.0;
        assert!((p.wire_length() - ring).abs() / ring < 0.001);
    }

    #[test]
    fn bad_count_is_an_error() {
        for count in [0, 1, MAX_PIXELS + 1] {
            let p = SpiralParams { count, ..tree() };
            assert_eq!(spiral_positions(&p), Err(SpiralError::BadCount));
        }
        let p = SpiralParams {
            count: MAX_PIXELS,
            ..tree()
        };
        assert_eq!(positions(&p).len(), MAX_PIXELS);
    }

    #[test]
    fn the_largest_valid_tree_works() {
        let p = SpiralParams {
            height: MAX_LENGTH,
            base_diameter: MAX_LENGTH,
            top_diameter: MAX_LENGTH,
            turn_spacing: MAX_LENGTH / MAX_TURNS,
            ..tree()
        };
        let pos = positions(&p);
        assert_eq!(pos[0], PixelPos::new(16384, 0, 0));
        assert!(i32::from(pos[499].z) >= 32766);
    }

    #[test]
    fn bad_geometry_is_an_error() {
        let bad = [
            SpiralParams {
                height: 0.0,
                ..tree()
            },
            SpiralParams {
                turn_spacing: -1.0,
                ..tree()
            },
            SpiralParams {
                base_diameter: 0.0,
                ..tree()
            },
            SpiralParams {
                top_diameter: -1.0,
                ..tree()
            },
            SpiralParams {
                height: f32::NAN,
                ..tree()
            },
            SpiralParams {
                top_diameter: f32::INFINITY,
                ..tree()
            },
            SpiralParams {
                height: 40_000.0,
                ..tree()
            },
            SpiralParams {
                base_diameter: 40_000.0,
                ..tree()
            },
            SpiralParams {
                top_diameter: 40_000.0,
                ..tree()
            },
            SpiralParams {
                turn_spacing: 1.0,
                ..tree()
            },
            SpiralParams {
                turn_spacing: 1e-40,
                ..tree()
            },
        ];
        for p in bad {
            assert_eq!(spiral_positions(&p), Err(SpiralError::BadGeometry));
        }
    }
}
