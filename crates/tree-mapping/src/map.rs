//! The public entry point: combine 1 to 4 views into pixel positions.

use tree_core::frame::PixelPos;
use tree_core::vec3::Vec3;

use crate::blob::Blob;
use crate::combine::{combine_views, usable};
use crate::cone::cone_points;
use crate::fill::{fill_gaps, mean_wire_error, remove_wrong};

/// The smallest number of views.
pub const MIN_VIEWS: usize = 1;
/// The largest number of views.
pub const MAX_VIEWS: usize = 4;

/// The blobs of one view.
#[derive(Clone, Copy, Debug)]
pub struct View<'a> {
    /// The direction from the tree centre to the camera, in degrees. It is
    /// measured counter-clockwise seen from above, from the +X axis.
    /// Use 0, 90, 180 and 270 for four views.
    pub angle_deg: f32,
    /// One entry for each pixel, in wire order. `None` means that the pixel was not found.
    pub blobs: &'a [Option<Blob>],
}

/// The size of the images and of the tree. Lengths are in millimetres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scene {
    /// The width of the image in pixels.
    pub width: u32,
    /// The height of the image in pixels.
    pub height: u32,
    /// The visible height of the tree. In each view, the lowest seen pixel is at
    /// Z = 0 and the highest seen pixel is at this height. The computed spiral
    /// of `tree-core` uses 3000 mm. This is an assumption until the tree is measured.
    pub tree_height_mm: f32,
    /// The distance from the camera to the tree axis. It must be positive.
    /// The one-view cone does not use it for the scale.
    pub camera_distance_mm: f32,
}

/// Why the mapping failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MapError {
    /// The number of views is not from 1 to 4.
    ViewCount,
    /// The views have different numbers of pixels, or fewer than 2 pixels.
    PixelCount,
    /// A view angle is not a finite number.
    BadAngle,
    /// An image side is 0, or a length is not a positive number.
    BadScene,
    /// No pixel was seen in two views that look in different directions.
    NothingSeen,
}

/// The number of pixels that one view found and missed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ViewReport {
    /// The number of pixels with a usable blob in this view.
    pub found: usize,
    /// The number of pixels without a usable blob in this view.
    pub missing: usize,
}

/// How good the result is.
#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    /// The number of pixels with a measured position.
    pub seen: usize,
    /// The number of pixels with a position from the gap fill.
    pub filled: usize,
    /// The mean difference between the wire step and the median wire step, in millimetres.
    pub mean_wire_error_mm: f32,
    /// The found and missing counts of each view, in the order of the views.
    pub views: Vec<ViewReport>,
}

/// The positions of all pixels and the quality report.
#[derive(Clone, Debug, PartialEq)]
pub struct Mapping {
    pub positions: Vec<PixelPos>,
    /// One entry for each pixel. `true` means a measured position. `false` means a gap fill.
    pub seen_mask: Vec<bool>,
    pub report: Report,
}

fn is_length(x: f32) -> bool {
    x.is_finite() && x > 0.0
}

fn validate_views(views: &[View]) -> Result<(), MapError> {
    if !(MIN_VIEWS..=MAX_VIEWS).contains(&views.len()) {
        return Err(MapError::ViewCount);
    }
    let count = views[0].blobs.len();
    if count < 2 || views.iter().any(|v| v.blobs.len() != count) {
        return Err(MapError::PixelCount);
    }
    Ok(())
}

fn validate_angles(views: &[View]) -> Result<(), MapError> {
    if views.iter().any(|v| !v.angle_deg.is_finite()) {
        return Err(MapError::BadAngle);
    }
    Ok(())
}

fn validate_scene(scene: &Scene) -> Result<(), MapError> {
    let sizes = scene.width > 0 && scene.height > 0;
    if !sizes || !is_length(scene.tree_height_mm) || !is_length(scene.camera_distance_mm) {
        return Err(MapError::BadScene);
    }
    Ok(())
}

fn to_pixel_pos(p: &Vec3) -> PixelPos {
    PixelPos::new(p.x.round() as i16, p.y.round() as i16, p.z.round() as i16)
}

fn view_report(scene: &Scene, view: &View) -> ViewReport {
    let found = view
        .blobs
        .iter()
        .filter(|b| usable(scene, b).is_some())
        .count();
    ViewReport {
        found,
        missing: view.blobs.len() - found,
    }
}

/// Find a point for each pixel. One view uses the cone model. Two to four
/// views use the view combiner.
fn raw_points(scene: &Scene, views: &[View]) -> Vec<Option<Vec3>> {
    match views {
        [one] => cone_points(scene, one),
        _ => combine_views(scene, views),
    }
}

/// Combine the views into one position for each pixel.
///
/// The origin is the base centre. Z is up. One view gives a map from a cone
/// model with the assumed tree height. A pixel that the views do not see, or
/// that the wire check removes, gets a position from the gap fill.
pub fn map_views(scene: &Scene, views: &[View]) -> Result<Mapping, MapError> {
    validate_views(views)?;
    validate_angles(views)?;
    validate_scene(scene)?;
    let mut points = raw_points(scene, views);
    remove_wrong(&mut points);
    let seen = points.iter().flatten().count();
    let filled_points = fill_gaps(&points).ok_or(MapError::NothingSeen)?;
    Ok(Mapping {
        seen_mask: points.iter().map(Option::is_some).collect(),
        report: Report {
            seen,
            filled: points.len() - seen,
            mean_wire_error_mm: mean_wire_error(&filled_points),
            views: views.iter().map(|v| view_report(scene, v)).collect(),
        },
        positions: filled_points.iter().map(to_pixel_pos).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blob::MIN_SCORE;

    fn scene() -> Scene {
        Scene {
            width: 100,
            height: 200,
            tree_height_mm: 1000.0,
            camera_distance_mm: 5000.0,
        }
    }

    fn view(angle_deg: f32, blobs: &[Option<Blob>]) -> View<'_> {
        View { angle_deg, blobs }
    }

    #[test]
    fn rejects_a_wrong_number_of_views() {
        let blobs = [None, None];
        assert_eq!(map_views(&scene(), &[]).unwrap_err(), MapError::ViewCount);
        let five = [view(0.0, &blobs); 5];
        assert_eq!(map_views(&scene(), &five).unwrap_err(), MapError::ViewCount);
    }

    #[test]
    fn rejects_views_of_different_length() {
        let (a, b) = ([None, None], [None, None, None]);
        let views = [view(0.0, &a), view(90.0, &b)];
        assert_eq!(
            map_views(&scene(), &views).unwrap_err(),
            MapError::PixelCount
        );
        let one = [None];
        let views = [view(0.0, &one), view(90.0, &one)];
        assert_eq!(
            map_views(&scene(), &views).unwrap_err(),
            MapError::PixelCount
        );
    }

    #[test]
    fn rejects_an_angle_that_is_not_a_number() {
        let blobs = [None, None];
        for bad in [f32::NAN, f32::INFINITY] {
            let views = [view(0.0, &blobs), view(bad, &blobs)];
            assert_eq!(map_views(&scene(), &views).unwrap_err(), MapError::BadAngle);
        }
    }

    #[test]
    fn rejects_a_bad_scene() {
        let blobs = [None, None];
        let views = [view(0.0, &blobs), view(90.0, &blobs)];
        let bad = [
            Scene {
                width: 0,
                ..scene()
            },
            Scene {
                height: 0,
                ..scene()
            },
            Scene {
                tree_height_mm: 0.0,
                ..scene()
            },
            Scene {
                camera_distance_mm: f32::NAN,
                ..scene()
            },
        ];
        for s in bad {
            assert_eq!(map_views(&s, &views).unwrap_err(), MapError::BadScene);
        }
    }

    #[test]
    fn reports_nothing_seen() {
        let blobs = [None, None];
        let views = [view(0.0, &blobs), view(90.0, &blobs)];
        assert_eq!(
            map_views(&scene(), &views).unwrap_err(),
            MapError::NothingSeen
        );
    }

    #[test]
    fn two_opposite_views_cannot_find_x() {
        let blobs = [
            Some(Blob {
                u: 50.0,
                v: 150.0,
                score: 20.0,
            }),
            Some(Blob {
                u: 50.0,
                v: 50.0,
                score: 20.0,
            }),
        ];
        let views = [view(0.0, &blobs), view(180.0, &blobs)];
        assert_eq!(
            map_views(&scene(), &views).unwrap_err(),
            MapError::NothingSeen
        );
    }

    fn cone_blobs() -> Vec<Option<Blob>> {
        let b = |u: f32, v: f32| Some(Blob { u, v, score: 20.0 });
        vec![
            None,
            None,
            b(50.0, 190.0),
            b(70.0, 150.0),
            None,
            b(30.0, 100.0),
            b(50.0, 50.0),
            b(60.0, 10.0),
        ]
    }

    #[test]
    fn one_view_is_allowed() {
        assert_eq!(MIN_VIEWS, 1);
        let blobs = cone_blobs();
        let mapping = map_views(&scene(), &[view(0.0, &blobs)]).unwrap();
        assert_eq!(mapping.positions.len(), blobs.len());
        assert_eq!(mapping.report.seen, 5);
        assert_eq!(mapping.report.filled, 3);
        assert_eq!(mapping.seen_mask.iter().filter(|&&s| s).count(), 5);
        assert_eq!(mapping.seen_mask.len(), blobs.len());
    }

    #[test]
    fn one_view_fills_a_missing_prefix_with_the_first_known_point() {
        let blobs = cone_blobs();
        let mapping = map_views(&scene(), &[view(0.0, &blobs)]).unwrap();
        let p = &mapping.positions;
        assert_eq!(p[0], p[2]);
        assert_eq!(p[1], p[2]);
        assert_eq!(p[2].z, 0);
    }

    #[test]
    fn one_view_without_blobs_sees_nothing() {
        let blobs = [None, None];
        assert_eq!(
            map_views(&scene(), &[view(0.0, &blobs)]).unwrap_err(),
            MapError::NothingSeen
        );
    }

    #[test]
    fn the_report_counts_found_and_missing_pixels_of_each_view() {
        let a = cone_blobs();
        let mut b = cone_blobs();
        b[3] = None;
        b[5] = Some(Blob {
            u: 30.0,
            v: 100.0,
            score: MIN_SCORE - 1.0,
        });
        b[6] = Some(Blob {
            u: 500.0,
            v: 50.0,
            score: 20.0,
        });
        let views = [view(0.0, &a), view(90.0, &b)];
        let report = map_views(&scene(), &views).unwrap().report;
        assert_eq!(
            report.views,
            [
                ViewReport {
                    found: 5,
                    missing: 3
                },
                ViewReport {
                    found: 2,
                    missing: 6
                }
            ]
        );
    }

    #[test]
    fn converts_a_point_to_millimetres() {
        assert_eq!(
            to_pixel_pos(&Vec3::new(1.4, -2.6, 40000.0)),
            PixelPos::new(1, -3, i16::MAX)
        );
    }
}
