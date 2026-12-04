//! The camera of the 3D preview. All maths is pure and runs on the host.
//!
//! The camera turns around the centre of the tree. Lengths are in units of the
//! tree radius. The camera looks along the Y axis and sits in front of the tree.

use tree_core::Vec3;

/// The distance from the camera to the centre of the tree, in radii.
const DISTANCE: f32 = 3.0;

/// A point nearer to the camera than this is not drawn.
const NEAR: f32 = 0.1;

/// The focal length for the zoom 1, as a part of the short side of the canvas.
const FOCAL: f32 = 1.3;

/// The diameter of one pixel dot, in radii.
const DOT: f32 = 0.025;

/// The smallest dot size on the canvas, in canvas pixels.
const MIN_DOT: f32 = 1.5;

/// The turn of the camera for each canvas pixel of a drag, in radians.
const RADIANS_PER_PX: f32 = 0.01;

/// The camera does not look more steeply than this angle, in radians.
const MAX_PITCH: f32 = 1.4;

/// The zoom limits.
const ZOOM_MIN: f32 = 0.4;
const ZOOM_MAX: f32 = 6.0;

/// The place of one pixel dot on the canvas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dot {
    pub x: f32,
    pub y: f32,
    /// The diameter in canvas pixels.
    pub size: f32,
    /// The distance from the camera. A large value is far.
    pub depth: f32,
}

/// The view angles and the zoom.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    /// The turn around the Z axis, in radians.
    pub yaw: f32,
    /// The angle above the horizon, in radians.
    pub pitch: f32,
    pub zoom: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            yaw: 0.0,
            pitch: 0.15,
            zoom: 1.0,
        }
    }
}

impl Camera {
    /// Turn the camera for a drag of `dx` and `dy` pixels. A value that is not a
    /// finite number does nothing, so that the view cannot become `NaN`.
    pub fn drag(&mut self, dx: f32, dy: f32) {
        if !(dx.is_finite() && dy.is_finite()) {
            return;
        }
        self.yaw = (self.yaw + dx * RADIANS_PER_PX) % core::f32::consts::TAU;
        self.pitch = (self.pitch + dy * RADIANS_PER_PX).clamp(-MAX_PITCH, MAX_PITCH);
    }

    /// Multiply the zoom by `factor`. A factor that is not a positive number does nothing.
    pub fn zoom_by(&mut self, factor: f32) {
        if factor.is_finite() && factor > 0.0 {
            self.zoom = (self.zoom * factor).clamp(ZOOM_MIN, ZOOM_MAX);
        }
    }

    /// Turn a point into the view frame. X is right, Z is up, Y is away.
    pub fn rotate(&self, p: Vec3) -> Vec3 {
        let (sin_yaw, cos_yaw) = self.yaw.sin_cos();
        let (sin_pitch, cos_pitch) = self.pitch.sin_cos();
        let x = p.x * cos_yaw - p.y * sin_yaw;
        let y = p.x * sin_yaw + p.y * cos_yaw;
        Vec3::new(
            x,
            y * cos_pitch - p.z * sin_pitch,
            y * sin_pitch + p.z * cos_pitch,
        )
    }

    /// Return the place of a point on a canvas of `width` by `height` pixels.
    /// A point behind the camera gives `None`.
    pub fn project(&self, p: Vec3, width: f32, height: f32) -> Option<Dot> {
        let r = self.rotate(p);
        let depth = DISTANCE + r.y;
        if depth < NEAR {
            return None;
        }
        let scale = FOCAL * self.zoom * width.min(height) / depth;
        Some(Dot {
            x: width / 2.0 + r.x * scale,
            y: height / 2.0 - r.z * scale,
            size: (DOT * scale).max(MIN_DOT),
            depth,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: f32 = 400.0;
    const H: f32 = 300.0;

    fn flat() -> Camera {
        Camera {
            yaw: 0.0,
            pitch: 0.0,
            zoom: 1.0,
        }
    }

    #[test]
    fn centre_is_at_the_middle_of_the_canvas() {
        let dot = flat().project(Vec3::new(0.0, 0.0, 0.0), W, H).unwrap();
        assert_eq!((dot.x, dot.y, dot.depth), (200.0, 150.0, DISTANCE));
    }

    #[test]
    fn up_is_up_and_right_is_right() {
        let dot = flat().project(Vec3::new(0.5, 0.0, 0.5), W, H).unwrap();
        assert!(dot.x > 200.0 && dot.y < 150.0);
    }

    #[test]
    fn near_points_are_larger_and_shift_more() {
        let near = flat().project(Vec3::new(0.5, -1.0, 0.0), W, H).unwrap();
        let far = flat().project(Vec3::new(0.5, 1.0, 0.0), W, H).unwrap();
        assert!(near.depth < far.depth);
        assert!(near.size > far.size);
        assert!(near.x - 200.0 > far.x - 200.0);
    }

    #[test]
    fn point_behind_the_camera_is_hidden() {
        assert_eq!(flat().project(Vec3::new(0.0, -3.0, 0.0), W, H), None);
    }

    #[test]
    fn quarter_turn_moves_the_front_to_the_side() {
        let mut camera = flat();
        camera.yaw = core::f32::consts::FRAC_PI_2;
        let dot = camera.project(Vec3::new(0.0, -1.0, 0.0), W, H).unwrap();
        assert!((dot.depth - DISTANCE).abs() < 1e-5);
        assert!((dot.x - 200.0).abs() > 10.0);
    }

    #[test]
    fn high_camera_sees_the_top_nearer() {
        let mut camera = flat();
        camera.pitch = 0.5;
        let top = camera.project(Vec3::new(0.0, 0.0, 1.0), W, H).unwrap();
        let bottom = camera.project(Vec3::new(0.0, 0.0, -1.0), W, H).unwrap();
        assert!(top.depth < bottom.depth);
    }

    #[test]
    fn drag_turns_and_clamps_the_pitch() {
        let mut camera = flat();
        camera.drag(100.0, 0.0);
        assert!((camera.yaw - 1.0).abs() < 1e-6);
        camera.drag(0.0, 10_000.0);
        assert_eq!(camera.pitch, MAX_PITCH);
        camera.drag(0.0, -100_000.0);
        assert_eq!(camera.pitch, -MAX_PITCH);
    }

    #[test]
    fn drag_ignores_bad_values() {
        let mut camera = flat();
        for (dx, dy) in [(f32::NAN, 0.0), (0.0, f32::NAN), (f32::INFINITY, 1.0)] {
            camera.drag(dx, dy);
            assert_eq!(camera, flat());
        }
    }

    #[test]
    fn yaw_stays_below_one_turn() {
        let mut camera = flat();
        camera.drag(10_000.0, 0.0);
        assert!(camera.yaw.abs() < core::f32::consts::TAU);
    }

    #[test]
    fn zoom_is_clamped_and_ignores_bad_factors() {
        let mut camera = flat();
        camera.zoom_by(100.0);
        assert_eq!(camera.zoom, ZOOM_MAX);
        camera.zoom_by(0.0001);
        assert_eq!(camera.zoom, ZOOM_MIN);
        for bad in [0.0, -2.0, f32::NAN, f32::INFINITY] {
            camera.zoom_by(bad);
            assert_eq!(camera.zoom, ZOOM_MIN);
        }
    }

    #[test]
    fn zoom_makes_the_picture_larger() {
        let mut camera = flat();
        let p = Vec3::new(0.5, 0.0, 0.0);
        let before = camera.project(p, W, H).unwrap();
        camera.zoom_by(2.0);
        let after = camera.project(p, W, H).unwrap();
        assert!(after.x - 200.0 > before.x - 200.0);
    }
}
