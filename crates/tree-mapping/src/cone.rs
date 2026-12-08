//! Build the 3D points from one view with a cone model of the tree.
//!
//! One view gives the lateral value and the height of each pixel. It does not
//! give the depth. The model supplies the depth: the tree is a cone around a
//! vertical axis. The scale comes from the tree height. The lowest seen pixel is
//! at Z = 0. The highest seen pixel is at the tree height.
//!
//! The first pass is orthographic. The next passes use the depth of each pixel
//! from the last pass to correct the perspective. The camera distance is used
//! only for this correction. It does not set the scale.
//!
//! Steps of one pass:
//! 1. Convert *u* and *v* to a lateral value and a height in millimetres.
//!    The tree axis in the image is the median of the lateral values.
//! 2. Fit a linear radius *R(Z)* to the envelope of the lateral values in
//!    height bands. The envelope and a second fit ignore a lead or tail off the cone.
//! 3. The depth magnitude is `sqrt(max(R(Z)^2 - x^2, 0))`. A point outside the
//!    cone gets depth 0.
//! 4. Walk the wire in index order. The side of the depth changes each time
//!    the wire touches the silhouette. The first point is on the camera side.
//!    A touch counts only on the other edge from the last touch, because a
//!    spiral goes from one edge to the other edge between two touches.
//!
//! The view axes use the same convention as `combine.rs`. The camera is at the
//! direction `(cos, sin)`. The image right side is `(-sin, cos)`.

use tree_core::vec3::Vec3;

use crate::combine::{Dir, Obs, Sample, direction, update_depths, usable, view_samples};
use crate::fill::median;
use crate::map::{Scene, View};

/// The number of height bands for the radius fit.
const BANDS: usize = 12;
/// The envelope of a band is this percentile of the lateral values. It ignores the outer few pixels.
const ENVELOPE_PERCENT: usize = 95;
/// A band is off the cone when its envelope is above this multiple of the radius.
const OFF_CONE: f32 = 1.15;
/// A touch needs a lateral distance of at least this part of the radius.
const NEAR: f32 = 0.7;
/// A touch is the farthest point among this number of known points on each side.
const WINDOW: usize = 5;
/// The number of passes. The first pass is orthographic.
const PASSES: usize = 3;
/// The smallest spread of band heights for a line fit, in millimetres squared.
const MIN_SPREAD: f32 = 1e-3;

/// A point in the view plane. Lengths are in millimetres.
#[derive(Clone, Copy)]
struct Flat {
    /// The lateral value. It is positive on the image right side of the axis.
    x: f32,
    /// The height above the lowest seen pixel.
    z: f32,
}

/// The radius of the tree: `r0 + slope * z`.
struct Cone {
    r0: f32,
    slope: f32,
}

impl Cone {
    fn radius(&self, z: f32) -> f32 {
        (self.r0 + self.slope * z).max(0.0)
    }

    /// The distance of a point from the view plane through the axis. It is 0 outside the cone.
    fn depth(&self, p: &Flat) -> f32 {
        let r = self.radius(p.z);
        (r * r - p.x * p.x).max(0.0).sqrt()
    }
}

/// The lateral value of a point (its sign gives the edge) and the radius at its height.
type Reach = (f32, f32);

/// Is the point at `i` the farthest from the axis in its window of known points?
/// The earlier points must be strictly nearer. This gives one peak for equal values.
fn is_peak(reach: &[Reach], i: usize) -> bool {
    let (lo, hi) = (i.saturating_sub(WINDOW), (i + WINDOW + 1).min(reach.len()));
    let a = reach[i].0.abs();
    reach[lo..i].iter().all(|p| p.0.abs() < a) && reach[i + 1..hi].iter().all(|p| p.0.abs() <= a)
}

fn is_touch(reach: &[Reach], i: usize) -> bool {
    let (x, r) = reach[i];
    i > 0 && x.abs() >= NEAR * r && is_peak(reach, i)
}

/// Mark the points where the wire touches the silhouette. A touch is a peak of
/// the lateral distance from the axis, near the radius of the cone. The wire
/// turns back there. The first point is never a touch, because the wire did not come from a side.
///
/// A touch on the same edge as the last touch does not count. Noise near an
/// edge can give a second peak there. After a missed touch, this rule also
/// skips the next touch, so the side is correct again after one half turn.
fn touches(reach: &[Reach]) -> Vec<bool> {
    let mut last_edge = 0.0;
    (0..reach.len())
        .map(|i| {
            let edge = reach[i].0.signum();
            let touch = edge != last_edge && is_touch(reach, i);
            if touch {
                last_edge = edge;
            }
            touch
        })
        .collect()
}

/// The side of each point: +1 or -1. The first point is on the camera side.
/// The side changes at each touch, because the wire goes to the other side of the tree.
fn sides(touch: &[bool]) -> Vec<f32> {
    let mut side = 1.0;
    touch
        .iter()
        .map(|t| {
            if *t {
                side = -side;
            }
            side
        })
        .collect()
}

/// The lateral values and the heights of one pass. The axis is the median lateral value.
fn flatten(samples: &[Option<Sample>]) -> Vec<Option<Flat>> {
    let lateral: Vec<f32> = samples.iter().flatten().map(|s| s.a).collect();
    let axis = median(&lateral);
    samples
        .iter()
        .map(|s| {
            s.map(|s| Flat {
                x: s.a - axis,
                z: s.z,
            })
        })
        .collect()
}

fn band_of(z: f32, height: f32) -> usize {
    ((z / height * BANDS as f32) as usize).min(BANDS - 1)
}

/// The height of the centre of a band.
fn band_centre(band: usize, height: f32) -> f32 {
    (band as f32 + 0.5) * height / BANDS as f32
}

fn percentile(sorted: &[f32]) -> f32 {
    sorted[(sorted.len() - 1) * ENVELOPE_PERCENT / 100]
}

/// The height and the envelope of the lateral values for each band that has points.
fn envelopes(points: &[Flat], height: f32) -> Vec<(f32, f32)> {
    let mut bands: Vec<Vec<f32>> = vec![Vec::new(); BANDS];
    for p in points {
        bands[band_of(p.z, height)].push(p.x.abs());
    }
    let mut out = Vec::new();
    for (i, band) in bands.iter_mut().enumerate() {
        band.sort_by(f32::total_cmp);
        if !band.is_empty() {
            out.push((band_centre(i, height), percentile(band)));
        }
    }
    out
}

/// The least squares line through the points. One point gives a cylinder.
fn fit_line(points: &[(f32, f32)]) -> Cone {
    let n = points.len().max(1) as f32;
    let mean_x = points.iter().map(|p| p.0).sum::<f32>() / n;
    let mean_y = points.iter().map(|p| p.1).sum::<f32>() / n;
    let spread: f32 = points.iter().map(|p| (p.0 - mean_x).powi(2)).sum();
    let cross: f32 = points.iter().map(|p| (p.0 - mean_x) * (p.1 - mean_y)).sum();
    let slope = if spread > MIN_SPREAD {
        cross / spread
    } else {
        0.0
    };
    Cone {
        r0: mean_y - slope * mean_x,
        slope,
    }
}

/// Fit the cone twice. The second fit leaves out the bands that are far outside
/// the first cone. A lead or a tail off the cone makes such a band.
fn fit_cone(flats: &[Option<Flat>], height: f32) -> Cone {
    let points: Vec<Flat> = flats.iter().flatten().copied().collect();
    let bands = envelopes(&points, height);
    let first = fit_line(&bands);
    let inside: Vec<(f32, f32)> = bands
        .into_iter()
        .filter(|(z, e)| *e <= OFF_CONE * first.radius(*z))
        .collect();
    fit_line(&inside)
}

/// Turn the lateral value, the depth and the height into a point.
fn to_world(view: &View, p: &Flat, depth: f32) -> Vec3 {
    let (sin, cos) = view.angle_deg.to_radians().sin_cos();
    Vec3::new(-sin * p.x + cos * depth, cos * p.x + sin * depth, p.z)
}

fn lift(view: &View, flats: &[Option<Flat>], cone: &Cone) -> Vec<Option<Vec3>> {
    let known: Vec<Flat> = flats.iter().flatten().copied().collect();
    let depths: Vec<f32> = known.iter().map(|p| cone.depth(p)).collect();
    let reach: Vec<Reach> = known.iter().map(|p| (p.x, cone.radius(p.z))).collect();
    let sides = sides(&touches(&reach));
    let mut k = 0;
    flats
        .iter()
        .map(|p| {
            p.map(|p| {
                let point = to_world(view, &p, sides[k] * depths[k]);
                k += 1;
                point
            })
        })
        .collect()
}

/// One pass: fit the cone to the samples and find a point for each pixel.
fn run_pass(scene: &Scene, view: &View, obs: &[Option<Obs>], depths: &[f32]) -> Vec<Option<Vec3>> {
    let flats = flatten(&view_samples(scene, obs, depths));
    let cone = fit_cone(&flats, scene.tree_height_mm);
    lift(view, &flats, &cone)
}

/// Compute a point for each pixel from one view. A pixel without a usable blob gets `None`.
///
/// All pixels get `None` when the usable blobs have no height span.
pub fn cone_points(scene: &Scene, view: &View) -> Vec<Option<Vec3>> {
    let obs: Vec<Option<Obs>> = view.blobs.iter().map(|b| usable(scene, b)).collect();
    let dir: [Dir; 1] = [direction(view)];
    let mut depths = [vec![scene.camera_distance_mm; obs.len()]];
    let mut points = run_pass(scene, view, &obs, &depths[0]);
    for _ in 1..PASSES {
        update_depths(scene, &dir, &points, &mut depths);
        points = run_pass(scene, view, &obs, &depths[0]);
    }
    points
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blob::Blob;

    fn scene() -> Scene {
        Scene {
            width: 100,
            height: 200,
            tree_height_mm: 1000.0,
            camera_distance_mm: 5000.0,
        }
    }

    fn blob(u: f32, v: f32) -> Option<Blob> {
        Some(Blob { u, v, score: 20.0 })
    }

    fn view(angle_deg: f32, blobs: &[Option<Blob>]) -> View<'_> {
        View { angle_deg, blobs }
    }

    #[test]
    fn depth_is_zero_outside_the_cone() {
        let cone = Cone {
            r0: 100.0,
            slope: -0.1,
        };
        let at = |x: f32, z: f32| cone.depth(&Flat { x, z });
        assert_eq!(at(0.0, 0.0), 100.0);
        assert!((at(60.0, 0.0) - 80.0).abs() < 1e-3);
        assert_eq!(at(100.0, 0.0), 0.0);
        assert_eq!(at(-130.0, 0.0), 0.0);
        assert_eq!(at(0.0, 2000.0), 0.0);
    }

    fn reach(values: &[f32]) -> Vec<Reach> {
        values.iter().map(|a| (*a, 100.0)).collect()
    }

    fn marked(out: &[bool]) -> Vec<usize> {
        (0..out.len()).filter(|i| out[*i]).collect()
    }

    #[test]
    fn a_touch_is_a_peak_of_the_distance_near_the_radius() {
        let values = [
            10.0, 40.0, 90.0, 99.0, 95.0, 60.0, 30.0, -20.0, -50.0, -100.0, -98.0,
        ];
        assert_eq!(marked(&touches(&reach(&values))), [3, 9]);
    }

    #[test]
    fn a_peak_far_from_the_radius_is_no_touch() {
        let out = touches(&reach(&[10.0, 30.0, 50.0, 30.0, 10.0]));
        assert!(marked(&out).is_empty());
    }

    #[test]
    fn equal_values_give_one_touch_and_the_start_gives_none() {
        let values = [50.0, 90.0, 80.0, 90.0, 99.0, 99.0, 99.0, 90.0, 80.0];
        assert_eq!(marked(&touches(&reach(&values))), [4]);
        let start = [99.0, 50.0, 40.0, 30.0];
        assert!(marked(&touches(&reach(&start))).is_empty());
        assert!(touches(&[]).is_empty());
    }

    #[test]
    fn a_second_touch_on_the_same_edge_does_not_count() {
        let values = [
            10.0, 90.0, 99.0, 90.0, 80.0, 75.0, 80.0, 85.0, 90.0, 95.0, 90.0, 50.0, 10.0, -10.0,
            -40.0, -60.0, -97.0, -60.0, -10.0,
        ];
        let peaks: Vec<usize> = (0..values.len())
            .filter(|i| is_touch(&reach(&values), *i))
            .collect();
        assert_eq!(peaks, [2, 9, 16]);
        assert_eq!(marked(&touches(&reach(&values))), [2, 16]);
    }

    #[test]
    fn the_side_starts_positive_and_changes_at_each_touch() {
        let out = sides(&[false, false, true, false, true, false]);
        assert_eq!(out, [1.0, 1.0, -1.0, -1.0, 1.0, 1.0]);
    }

    #[test]
    fn flatten_puts_the_axis_at_the_median() {
        let sample = |a, z| Some(Sample { a, z, w: 1.0 });
        let out = flatten(&[
            sample(10.0, 1.0),
            None,
            sample(30.0, 2.0),
            sample(20.0, 3.0),
        ]);
        let x: Vec<f32> = out.iter().flatten().map(|p| p.x).collect();
        assert_eq!(x, [-10.0, 10.0, 0.0]);
        assert!(out[1].is_none() && out[3].unwrap().z == 3.0);
    }

    #[test]
    fn envelopes_skip_empty_bands_and_ignore_a_thin_outlier() {
        let mut points: Vec<Flat> = (0..40)
            .map(|i| Flat {
                x: if i % 2 == 0 { 50.0 } else { -50.0 },
                z: 10.0,
            })
            .collect();
        points.push(Flat { x: 900.0, z: 10.0 });
        points.push(Flat { x: 40.0, z: 990.0 });
        let out = envelopes(&points, 1000.0);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].1, 50.0);
        assert_eq!(out[1].1, 40.0);
    }

    #[test]
    fn line_fit_finds_a_cone_a_cylinder_and_nothing() {
        let cone = fit_line(&[(0.0, 100.0), (500.0, 50.0), (1000.0, 0.0)]);
        assert!((cone.r0 - 100.0).abs() < 1e-3);
        assert!((cone.slope + 0.1).abs() < 1e-5);
        let one = fit_line(&[(300.0, 80.0)]);
        assert_eq!((one.r0, one.slope), (80.0, 0.0));
        let none = fit_line(&[]);
        assert_eq!((none.r0, none.slope), (0.0, 0.0));
        assert_eq!(none.radius(10.0), 0.0);
    }

    #[test]
    fn the_cone_fit_leaves_out_a_band_off_the_cone() {
        let mut flats: Vec<Option<Flat>> = (0..12)
            .flat_map(|band| {
                let z = (band as f32 + 0.5) * 100.0;
                let r = 600.0 - 0.3 * z;
                [Some(Flat { x: r, z }), Some(Flat { x: -r, z })]
            })
            .collect();
        flats.extend([Some(Flat { x: 2000.0, z: 10.0 }); 10]);
        let cone = fit_cone(&flats, 1200.0);
        assert!((cone.r0 - 600.0).abs() < 2.0, "r0 {}", cone.r0);
        assert!((cone.slope + 0.3).abs() < 0.01, "slope {}", cone.slope);
    }

    #[test]
    fn a_view_without_span_gives_no_points() {
        let blobs = [blob(10.0, 20.0), blob(30.0, 20.0), None];
        let out = cone_points(&scene(), &view(0.0, &blobs));
        assert_eq!(out.len(), 3);
        assert!(out.iter().all(Option::is_none));
    }

    #[test]
    fn the_view_angle_turns_lateral_and_depth() {
        let p = Flat { x: 10.0, z: 5.0 };
        let at_0 = to_world(&view(0.0, &[]), &p, 30.0);
        assert!((at_0.x - 30.0).abs() < 1e-4 && (at_0.y - 10.0).abs() < 1e-4);
        let at_90 = to_world(&view(90.0, &[]), &p, 30.0);
        assert!((at_90.x + 10.0).abs() < 1e-4 && (at_90.y - 30.0).abs() < 1e-4);
        assert_eq!(at_90.z, 5.0);
    }
}
