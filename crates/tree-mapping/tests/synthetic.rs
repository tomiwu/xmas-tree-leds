//! Synthetic scenes: a known spiral is seen by a pinhole camera from several sides.

use tree_core::frame::PixelPos;
use tree_core::spiral::{SpiralParams, spiral_positions};
use tree_core::vec3::Vec3;
use tree_mapping::{Blob, MapError, Mapping, Scene, View, map_views};

const HEIGHT: f32 = 3500.0;
const DISTANCE: f32 = 5000.0;
const WIDTH_PX: u32 = 540;
const HEIGHT_PX: u32 = 960;
const FOCAL_PX: f32 = 1100.0;
/// The tree is not at the image centre. The combiner must find the axis.
const AXIS_SHIFT_PX: f32 = 25.0;
const NOISE_PX: f32 = 2.0;
const SCORE: f32 = 30.0;

/// A small deterministic random generator.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f32 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }

    /// A value with a standard deviation of 1. It is the sum of 12 uniform values.
    fn gauss(&mut self) -> f32 {
        (0..12).map(|_| self.next()).sum::<f32>() - 6.0
    }
}

fn truth() -> Vec<PixelPos> {
    let params = SpiralParams {
        count: 500,
        height: HEIGHT,
        base_diameter: 1400.0,
        top_diameter: 200.0,
        turn_spacing: 250.0,
    };
    spiral_positions(&params).unwrap().to_vec()
}

fn scene() -> Scene {
    Scene {
        width: WIDTH_PX,
        height: HEIGHT_PX,
        tree_height_mm: HEIGHT,
        camera_distance_mm: DISTANCE,
    }
}

/// Project a point with a level pinhole camera that looks at the tree axis.
/// The camera stands at `DISTANCE * (cos, sin)`. It looks to the origin.
/// The image right side is `forward x up`.
fn project(p: &PixelPos, angle_deg: f32, rng: &mut Rng) -> Blob {
    let (sin, cos) = angle_deg.to_radians().sin_cos();
    let camera = Vec3::new(DISTANCE * cos, DISTANCE * sin, HEIGHT / 2.0);
    let forward = Vec3::new(-cos, -sin, 0.0);
    let right = Vec3::new(forward.y, -forward.x, 0.0);
    let rel = p.to_vec3() - camera;
    let depth = rel.dot(forward);
    let lateral = rel.dot(right);
    let u = WIDTH_PX as f32 / 2.0 + AXIS_SHIFT_PX + FOCAL_PX * lateral / depth;
    let v = HEIGHT_PX as f32 / 2.0 - FOCAL_PX * rel.z / depth;
    Blob {
        u: u + NOISE_PX * rng.gauss(),
        v: v + NOISE_PX * rng.gauss(),
        score: SCORE,
    }
}

fn blobs(truth: &[PixelPos], angle_deg: f32, miss: f32, rng: &mut Rng) -> Vec<Option<Blob>> {
    truth
        .iter()
        .map(|p| {
            let b = project(p, angle_deg, rng);
            (rng.next() >= miss).then_some(b)
        })
        .collect()
}

fn run(angles: &[f32], seed: u64) -> (Vec<PixelPos>, Mapping) {
    let truth = truth();
    let mut rng = Rng(seed);
    let all: Vec<_> = angles
        .iter()
        .map(|a| blobs(&truth, *a, 0.05, &mut rng))
        .collect();
    let views: Vec<View> = angles
        .iter()
        .zip(&all)
        .map(|(a, b)| View {
            angle_deg: *a,
            blobs: b,
        })
        .collect();
    let mapping = map_views(&scene(), &views).unwrap();
    (truth, mapping)
}

fn errors(truth: &[PixelPos], got: &[PixelPos]) -> Vec<f32> {
    truth
        .iter()
        .zip(got)
        .map(|(a, b)| (a.to_vec3() - b.to_vec3()).length())
        .collect()
}

/// Return the mean error and the 95th percentile error in millimetres.
fn stats(mut errs: Vec<f32>) -> (f32, f32) {
    let mean = errs.iter().sum::<f32>() / errs.len() as f32;
    errs.sort_by(f32::total_cmp);
    (mean, errs[errs.len() * 95 / 100])
}

fn check(angles: &[f32], factor: f32) {
    for seed in 1..=5 {
        let (truth, mapping) = run(angles, seed);
        let (mean, p95) = stats(errors(&truth, &mapping.positions));
        assert!(mean <= 50.0 * factor, "seed {seed}: mean {mean}");
        assert!(p95 <= 150.0 * factor, "seed {seed}: p95 {p95}");
        let r = mapping.report;
        assert_eq!(r.seen + r.filled, truth.len());
        assert!(
            r.seen as f32 >= 0.85 * truth.len() as f32,
            "seed {seed}: seen {}",
            r.seen
        );
    }
}

#[test]
fn four_views_meet_the_error_limits() {
    check(&[0.0, 90.0, 180.0, 270.0], 1.0);
}

#[test]
fn two_views_meet_the_doubled_error_limits() {
    check(&[0.0, 90.0], 2.0);
}

#[test]
fn three_views_meet_the_error_limits() {
    check(&[0.0, 90.0, 180.0], 1.0);
}

#[test]
fn four_views_are_more_exact_than_two() {
    let (t, four) = run(&[0.0, 90.0, 180.0, 270.0], 7);
    let (_, two) = run(&[0.0, 90.0], 7);
    let (m4, _) = stats(errors(&t, &four.positions));
    let (m2, _) = stats(errors(&t, &two.positions));
    assert!(m4 < m2);
}

#[test]
fn a_wrong_blob_is_replaced_by_the_gap_fill() {
    let truth = truth();
    let mut rng = Rng(3);
    let mut a = blobs(&truth, 0.0, 0.0, &mut rng);
    let b = blobs(&truth, 90.0, 0.0, &mut rng);
    a[200] = a[200].map(|x| Blob {
        u: x.u + 120.0,
        ..x
    });
    let views = [
        View {
            angle_deg: 0.0,
            blobs: &a,
        },
        View {
            angle_deg: 90.0,
            blobs: &b,
        },
    ];
    let mapping = map_views(&scene(), &views).unwrap();
    assert_eq!(mapping.report.filled, 1);
    let err = (truth[200].to_vec3() - mapping.positions[200].to_vec3()).length();
    assert!(err < 100.0, "error {err}");
    assert!(mapping.report.mean_wire_error_mm < 20.0);
}

#[test]
fn views_on_one_line_find_nothing() {
    let truth = truth();
    let mut rng = Rng(5);
    let a = blobs(&truth, 0.0, 0.0, &mut rng);
    let b = blobs(&truth, 180.0, 0.0, &mut rng);
    let views = [
        View {
            angle_deg: 0.0,
            blobs: &a,
        },
        View {
            angle_deg: 180.0,
            blobs: &b,
        },
    ];
    assert_eq!(
        map_views(&scene(), &views).unwrap_err(),
        MapError::NothingSeen
    );
}

#[test]
fn a_wrong_blob_at_the_image_edge_does_not_change_the_scale() {
    let truth = truth();
    let mut rng = Rng(4);
    let mut a = blobs(&truth, 0.0, 0.0, &mut rng);
    let b = blobs(&truth, 90.0, 0.0, &mut rng);
    a[250] = Some(Blob {
        u: 5.0,
        v: 5.0,
        score: SCORE,
    });
    let views = [
        View {
            angle_deg: 0.0,
            blobs: &a,
        },
        View {
            angle_deg: 90.0,
            blobs: &b,
        },
    ];
    let mapping = map_views(&scene(), &views).unwrap();
    let (mean, p95) = stats(errors(&truth, &mapping.positions));
    assert!(mean <= 100.0, "mean {mean}");
    assert!(p95 <= 300.0, "p95 {p95}");
    assert_eq!(mapping.report.filled, 1);
}
