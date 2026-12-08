//! Turn the blobs of several views into one 3D point for each pixel.
//!
//! Camera model: the camera stands on the ground plane at distance D from the
//! tree axis. It looks at the axis and it is level. The view angle is the
//! direction from the tree centre to the camera. It is measured counter-clockwise
//! seen from above, from the +X axis. The image right side is the direction
//! (-sin, cos) in the XY plane.
//!
//! Method: each view gives a lateral value and a height for each pixel. The scale
//! comes from the tree height. The first pass is orthographic (all depths equal D).
//! The next passes correct the depth of each pixel with the position from the
//! last pass. Before each next pass, the wire check removes wrong points. Their
//! blobs then do not change the scale and the axis of a view.
//! The lateral values of all views give X and Y by weighted least squares.
//! The heights give Z by a weighted mean.

use tree_core::vec3::Vec3;

use crate::blob::{Blob, MIN_SCORE};
use crate::fill::remove_wrong;
use crate::map::{Scene, View};

/// The number of passes. The first pass is orthographic.
const PASSES: usize = 3;
/// The smallest normalised determinant of the XY equations. It rejects views that look along the same line.
const MIN_DET: f32 = 0.02;
/// The smallest height span in the image, in scaled pixels.
const MIN_SPAN: f32 = 1e-3;
/// The smallest depth in millimetres. It stops a divide by zero.
const MIN_DEPTH: f32 = 1.0;

/// A usable blob.
#[derive(Clone, Copy)]
pub(crate) struct Obs {
    pub(crate) u: f32,
    pub(crate) v: f32,
    pub(crate) w: f32,
}

/// The direction of one view.
#[derive(Clone, Copy)]
pub(crate) struct Dir {
    sin: f32,
    cos: f32,
}

/// The lateral value, the height and the weight of one pixel in one view. Lengths are in millimetres.
#[derive(Clone, Copy)]
pub(crate) struct Sample {
    pub(crate) a: f32,
    pub(crate) z: f32,
    pub(crate) w: f32,
}

/// The scale and the offsets of one view.
struct Fit {
    u0: f32,
    h_min: f32,
    k: f32,
}

fn inside(scene: &Scene, blob: &Blob) -> bool {
    blob.u >= 0.0 && blob.u < scene.width as f32 && blob.v >= 0.0 && blob.v < scene.height as f32
}

pub(crate) fn usable(scene: &Scene, blob: &Option<Blob>) -> Option<Obs> {
    let b = (*blob)?;
    (b.score >= MIN_SCORE && b.score.is_finite() && inside(scene, &b)).then_some(Obs {
        u: b.u,
        v: b.v,
        w: b.score,
    })
}

pub(crate) fn extent(values: impl Iterator<Item = f32>) -> Option<(f32, f32)> {
    values.fold(None, |acc, x| match acc {
        None => Some((x, x)),
        Some((lo, hi)) => Some((lo.min(x), hi.max(x))),
    })
}

/// The height of a blob above the image centre row, multiplied by the depth.
fn height_num(scene: &Scene, o: &Obs, depth: f32) -> f32 {
    (scene.height as f32 / 2.0 - o.v) * depth
}

fn fit_view(scene: &Scene, obs: &[Option<Obs>], depth: &[f32]) -> Option<Fit> {
    let (u_lo, u_hi) = extent(obs.iter().flatten().map(|o| o.u))?;
    let nums = obs
        .iter()
        .zip(depth)
        .filter_map(|(o, d)| o.map(|o| height_num(scene, &o, *d)));
    let (lo, hi) = extent(nums)?;
    let span = hi - lo;
    (span > MIN_SPAN).then(|| Fit {
        u0: (u_lo + u_hi) / 2.0,
        h_min: lo,
        k: scene.tree_height_mm / span,
    })
}

fn sample(scene: &Scene, fit: &Fit, o: &Obs, depth: f32) -> Sample {
    Sample {
        a: (o.u - fit.u0) * depth * fit.k,
        z: (height_num(scene, o, depth) - fit.h_min) * fit.k,
        w: o.w,
    }
}

pub(crate) fn view_samples(
    scene: &Scene,
    obs: &[Option<Obs>],
    depth: &[f32],
) -> Vec<Option<Sample>> {
    let Some(fit) = fit_view(scene, obs, depth) else {
        return vec![None; obs.len()];
    };
    obs.iter()
        .zip(depth)
        .map(|(o, d)| o.map(|o| sample(scene, &fit, &o, *d)))
        .collect()
}

/// The normal equations for X and Y, and the sums for Z.
#[derive(Default)]
struct Normal {
    m00: f32,
    m01: f32,
    m11: f32,
    b0: f32,
    b1: f32,
    w_sum: f32,
    z_sum: f32,
    count: usize,
}

impl Normal {
    fn add(&mut self, dir: &Dir, s: &Sample) {
        let (nx, ny) = (-dir.sin, dir.cos);
        self.m00 += s.w * nx * nx;
        self.m01 += s.w * nx * ny;
        self.m11 += s.w * ny * ny;
        self.b0 += s.w * s.a * nx;
        self.b1 += s.w * s.a * ny;
        self.w_sum += s.w;
        self.z_sum += s.w * s.z;
        self.count += 1;
    }

    fn solve(&self) -> Option<Vec3> {
        let det = self.m00 * self.m11 - self.m01 * self.m01;
        if self.count < 2 || det <= MIN_DET * self.w_sum * self.w_sum {
            return None;
        }
        let x = (self.m11 * self.b0 - self.m01 * self.b1) / det;
        let y = (self.m00 * self.b1 - self.m01 * self.b0) / det;
        Some(Vec3::new(x, y, self.z_sum / self.w_sum))
    }
}

fn fuse_pixel(dirs: &[Dir], samples: &[Vec<Option<Sample>>], pixel: usize) -> Option<Vec3> {
    let mut normal = Normal::default();
    for (dir, view) in dirs.iter().zip(samples) {
        if let Some(s) = view[pixel] {
            normal.add(dir, &s);
        }
    }
    normal.solve()
}

fn run_pass(
    scene: &Scene,
    dirs: &[Dir],
    obs: &[Vec<Option<Obs>>],
    depths: &[Vec<f32>],
) -> Vec<Option<Vec3>> {
    let samples: Vec<_> = obs
        .iter()
        .zip(depths)
        .map(|(o, d)| view_samples(scene, o, d))
        .collect();
    (0..obs[0].len())
        .map(|p| fuse_pixel(dirs, &samples, p))
        .collect()
}

/// The distance from the camera to the point along the view axis. The camera
/// stands at `D * (cos, sin)`, so a point on the camera side is nearer.
fn depth_of(scene: &Scene, dir: &Dir, p: &Vec3) -> f32 {
    (scene.camera_distance_mm - (p.x * dir.cos + p.y * dir.sin)).max(MIN_DEPTH)
}

pub(crate) fn update_depths(
    scene: &Scene,
    dirs: &[Dir],
    points: &[Option<Vec3>],
    depths: &mut [Vec<f32>],
) {
    for (view, dir) in depths.iter_mut().zip(dirs) {
        for (slot, point) in view.iter_mut().zip(points) {
            if let Some(p) = point {
                *slot = depth_of(scene, dir, p);
            }
        }
    }
}

/// Remove the blobs of pixels without a point. Their depth is unknown or their
/// blob is wrong, so they must not change the scale of a view.
fn mask_unsolved(obs: &mut [Vec<Option<Obs>>], points: &[Option<Vec3>]) {
    for view in obs.iter_mut() {
        for (o, p) in view.iter_mut().zip(points) {
            if p.is_none() {
                *o = None;
            }
        }
    }
}

pub(crate) fn direction(view: &View) -> Dir {
    let (sin, cos) = view.angle_deg.to_radians().sin_cos();
    Dir { sin, cos }
}

/// Compute a point for each pixel. A pixel without two usable views gets `None`.
///
/// All views must have the same number of pixels, and there must be at least one pixel.
pub fn combine_views(scene: &Scene, views: &[View]) -> Vec<Option<Vec3>> {
    let dirs: Vec<Dir> = views.iter().map(direction).collect();
    let mut obs: Vec<Vec<Option<Obs>>> = views
        .iter()
        .map(|v| v.blobs.iter().map(|b| usable(scene, b)).collect())
        .collect();
    let mut depths = vec![vec![scene.camera_distance_mm; obs[0].len()]; views.len()];
    let mut points = run_pass(scene, &dirs, &obs, &depths);
    for _ in 1..PASSES {
        remove_wrong(&mut points);
        update_depths(scene, &dirs, &points, &mut depths);
        mask_unsolved(&mut obs, &points);
        points = run_pass(scene, &dirs, &obs, &depths);
    }
    points
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene() -> Scene {
        Scene {
            width: 100,
            height: 200,
            tree_height_mm: 1000.0,
            camera_distance_mm: 5000.0,
        }
    }

    fn blob(u: f32, v: f32, score: f32) -> Option<Blob> {
        Some(Blob { u, v, score })
    }

    #[test]
    fn usable_rejects_missing_weak_and_outside_blobs() {
        let s = scene();
        assert!(usable(&s, &None).is_none());
        assert!(usable(&s, &blob(10.0, 10.0, MIN_SCORE - 1.0)).is_none());
        assert!(usable(&s, &blob(10.0, 10.0, f32::INFINITY)).is_none());
        assert!(usable(&s, &blob(f32::NAN, 10.0, 20.0)).is_none());
        assert!(usable(&s, &blob(-1.0, 10.0, 20.0)).is_none());
        assert!(usable(&s, &blob(100.0, 10.0, 20.0)).is_none());
        assert!(usable(&s, &blob(10.0, -1.0, 20.0)).is_none());
        assert!(usable(&s, &blob(10.0, 200.0, 20.0)).is_none());
        let o = usable(&s, &blob(10.0, 20.0, 20.0)).unwrap();
        assert_eq!((o.u, o.v, o.w), (10.0, 20.0, 20.0));
    }

    #[test]
    fn extent_of_empty_and_filled_input() {
        assert_eq!(extent([].into_iter()), None);
        assert_eq!(extent([3.0, 1.0, 2.0].into_iter()), Some((1.0, 3.0)));
    }

    #[test]
    fn view_without_height_span_gives_no_samples() {
        let s = scene();
        let o = usable(&s, &blob(10.0, 20.0, 20.0));
        let samples = view_samples(&s, &[o, o], &[5000.0, 5000.0]);
        assert!(samples.iter().all(Option::is_none));
        assert!(view_samples(&s, &[None], &[5000.0])[0].is_none());
    }

    #[test]
    fn view_samples_scale_the_height_span_to_the_tree_height() {
        let s = scene();
        let obs = [
            usable(&s, &blob(40.0, 150.0, 20.0)),
            usable(&s, &blob(60.0, 50.0, 20.0)),
            None,
        ];
        let out = view_samples(&s, &obs, &[5000.0; 3]);
        let (low, high) = (out[0].unwrap(), out[1].unwrap());
        assert!(low.z.abs() < 1e-3);
        assert!((high.z - 1000.0).abs() < 1e-2);
        assert!((low.a + high.a).abs() < 1e-2);
        assert!(out[2].is_none());
    }

    #[test]
    fn solve_needs_two_different_directions() {
        let s = Sample {
            a: 10.0,
            z: 5.0,
            w: 1.0,
        };
        let front = Dir { sin: 0.0, cos: 1.0 };
        let back = Dir {
            sin: 0.0,
            cos: -1.0,
        };
        let mut normal = Normal::default();
        assert!(normal.solve().is_none());
        normal.add(&front, &s);
        assert!(normal.solve().is_none());
        normal.add(&back, &s);
        assert!(normal.solve().is_none());
    }

    #[test]
    fn solve_finds_x_y_and_z() {
        let front = Dir { sin: 0.0, cos: 1.0 };
        let side = Dir { sin: 1.0, cos: 0.0 };
        let mut normal = Normal::default();
        let at = |a: f32| Sample { a, z: 7.0, w: 2.0 };
        normal.add(&front, &at(30.0));
        normal.add(&side, &at(-20.0));
        let p = normal.solve().unwrap();
        assert!((p.x - 20.0).abs() < 1e-3);
        assert!((p.y - 30.0).abs() < 1e-3);
        assert!((p.z - 7.0).abs() < 1e-3);
    }

    #[test]
    fn depth_shrinks_when_the_point_is_near_the_camera() {
        let s = scene();
        let on_x = Dir { sin: 0.0, cos: 1.0 };
        assert_eq!(depth_of(&s, &on_x, &Vec3::new(100.0, 0.0, 0.0)), 4900.0);
        assert_eq!(depth_of(&s, &on_x, &Vec3::new(-100.0, 0.0, 0.0)), 5100.0);
        assert_eq!(depth_of(&s, &on_x, &Vec3::new(9000.0, 0.0, 0.0)), MIN_DEPTH);
    }

    #[test]
    fn mask_removes_blobs_of_unsolved_pixels() {
        let o = Some(Obs {
            u: 1.0,
            v: 2.0,
            w: 3.0,
        });
        let mut obs = vec![vec![o, o], vec![o, o]];
        mask_unsolved(&mut obs, &[None, Some(Vec3::default())]);
        assert!(obs.iter().all(|v| v[0].is_none() && v[1].is_some()));
    }

    #[test]
    fn update_depths_skips_pixels_without_a_point() {
        let s = scene();
        let dirs = [Dir { sin: 0.0, cos: 1.0 }];
        let points = [Some(Vec3::new(50.0, 0.0, 0.0)), None];
        let mut depths = vec![vec![5000.0, 5000.0]];
        update_depths(&s, &dirs, &points, &mut depths);
        assert_eq!(depths[0], vec![4950.0, 5000.0]);
    }
}
