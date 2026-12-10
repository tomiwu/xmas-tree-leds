//! The plane of the text: it turns the place of a pixel into the coordinates
//! of the text.
//!
//! The text lies on a plane that the viewer sees. `u` goes to the right of the
//! viewer and `v` goes up. The place `u = 0, v = 0` is the default centre of the
//! text: on the axis of the tree, 600 mm above the base. The offset of the layout
//! moves the text. The front angle turns the viewer around the tree.
//!
//! The surface `front` is the plane in front of the tree. A pixel behind the
//! plane (on the back side) has no place: it is dark. The surface `around`
//! wraps the plane around the tree, so every pixel has a place and `u` is the
//! arc length around the tree.

use crate::layout::{Layout, Surface};
use crate::vec3::Vec3;

/// The height of the default centre of the text above the base, in millimetres.
pub const CENTER_MM: f32 = 600.0;

/// The radius that turns an angle around the tree into the arc length `u`, in millimetres.
pub const AROUND_RADIUS_MM: f32 = 450.0;

/// The length of one turn around the tree on the plane, in millimetres.
pub const AROUND_TURN_MM: f32 = 2.0 * core::f32::consts::PI * AROUND_RADIUS_MM;

/// Return the angle in radians for an angle in whole degrees.
pub fn radians(degrees: u16) -> f32 {
    f32::from(degrees) * core::f32::consts::PI / 180.0
}

/// Return the place `(u, v)` of a pixel on the plane of the text, or `None`
/// for a pixel behind the plane.
pub fn plane(pos: Vec3, layout: &Layout) -> Option<(f32, f32)> {
    let (sin, cos) = libm::sincosf(radians(layout.front_deg));
    let depth = pos.x * sin - pos.y * cos;
    let side = pos.x * cos + pos.y * sin;
    let u = match layout.surface {
        Surface::Front if depth <= 0.0 => return None,
        Surface::Front => side,
        Surface::Around => AROUND_RADIUS_MM * libm::atan2f(side, depth),
    };
    Some((
        u - f32::from(layout.x_mm),
        pos.z - CENTER_MM - f32::from(layout.z_mm),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: (f32, f32), b: (f32, f32)) -> bool {
        (a.0 - b.0).abs() < 0.01 && (a.1 - b.1).abs() < 0.01
    }

    #[test]
    fn the_front_is_the_minus_y_side_with_x_to_the_right() {
        let layout = Layout::default();
        assert!(close(
            plane(Vec3::new(120.0, -300.0, 700.0), &layout).unwrap(),
            (120.0, 100.0)
        ));
        assert_eq!(plane(Vec3::new(0.0, 0.0, 700.0), &layout), None);
        assert_eq!(plane(Vec3::new(0.0, 300.0, 700.0), &layout), None);
    }

    #[test]
    fn the_offset_moves_the_text() {
        let layout = Layout {
            x_mm: 100,
            z_mm: -50,
            ..Layout::default()
        };
        let place = plane(Vec3::new(120.0, -300.0, 700.0), &layout).unwrap();
        assert!(close(place, (20.0, 150.0)));
    }

    #[test]
    fn the_front_angle_turns_the_viewer_around_the_tree() {
        let layout = Layout {
            front_deg: 90,
            ..Layout::default()
        };
        // The viewer stands on the +X side and looks at the tree. His right is +Y.
        assert!(close(
            plane(Vec3::new(300.0, 80.0, 600.0), &layout).unwrap(),
            (80.0, 0.0)
        ));
        assert_eq!(plane(Vec3::new(-300.0, 80.0, 600.0), &layout), None);
        let back = Layout {
            front_deg: 180,
            ..Layout::default()
        };
        assert!(close(
            plane(Vec3::new(50.0, 300.0, 600.0), &back).unwrap(),
            (-50.0, 0.0)
        ));
        assert_eq!(plane(Vec3::new(50.0, -300.0, 600.0), &back), None);
    }

    #[test]
    fn around_gives_every_pixel_a_place_with_the_arc_length() {
        let layout = Layout {
            surface: Surface::Around,
            ..Layout::default()
        };
        let front = plane(Vec3::new(0.0, -400.0, 600.0), &layout).unwrap();
        assert!(close(front, (0.0, 0.0)));
        let side = plane(Vec3::new(400.0, 0.0, 600.0), &layout).unwrap();
        assert!((side.0 - AROUND_TURN_MM / 4.0).abs() < 0.5);
        let back = plane(Vec3::new(-1.0, 400.0, 600.0), &layout).unwrap();
        assert!((back.0.abs() - AROUND_TURN_MM / 2.0).abs() < 2.0);
        assert!(plane(Vec3::new(0.0, 0.0, 0.0), &layout).is_some());
    }
}
