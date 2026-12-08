//! Check the points against the wire and fill the gaps.
//!
//! The wire has about the same length between two neighbours. A point that is
//! far from its neighbours on the wire is wrong. The check removes it. The gap
//! fill then puts each missing point on a straight line between the nearest
//! known points on the wire.

use tree_core::vec3::Vec3;

/// A step on the wire is wrong when it is longer than this multiple of the median step.
pub const WIRE_LIMIT: f32 = 2.5;

/// The index and the point of a pixel that has a point.
type Known = (usize, Vec3);

fn known_points(points: &[Option<Vec3>]) -> Vec<Known> {
    points
        .iter()
        .enumerate()
        .filter_map(|(i, p)| p.map(|p| (i, p)))
        .collect()
}

/// The median of the values. It is 0 for no values.
pub(crate) fn median(values: &[f32]) -> f32 {
    let mut sorted = values.to_vec();
    sorted.sort_by(f32::total_cmp);
    sorted.get(sorted.len() / 2).copied().unwrap_or(0.0)
}

/// The length of the wire step between two known points, for one pixel step.
fn step_length(a: &Known, b: &Known) -> f32 {
    (b.1 - a.1).length() / (b.0 - a.0) as f32
}

fn step_lengths(known: &[Known]) -> Vec<f32> {
    known
        .windows(2)
        .map(|w| step_length(&w[0], &w[1]))
        .collect()
}

/// For each step between known points: is the step too long?
fn long_steps(steps: &[f32]) -> Vec<bool> {
    let limit = WIRE_LIMIT * median(steps);
    steps.iter().map(|s| *s > limit).collect()
}

/// A point is wrong when all its steps are too long. An end point has one step.
fn is_wrong(long: &[bool], k: usize) -> bool {
    let before = k == 0 || long[k - 1];
    let after = k == long.len() || long[k];
    before && after
}

/// Remove the points that are far from their neighbours on the wire.
/// Return the number of removed points.
pub fn remove_wrong(points: &mut [Option<Vec3>]) -> usize {
    let known = known_points(points);
    if known.len() < 3 {
        return 0;
    }
    let long = long_steps(&step_lengths(&known));
    let wrong: Vec<usize> = (0..known.len())
        .filter(|k| is_wrong(&long, *k))
        .map(|k| known[k].0)
        .collect();
    for i in &wrong {
        points[*i] = None;
    }
    wrong.len()
}

fn lerp(a: &Known, b: &Known, i: usize) -> Vec3 {
    let span = b.0 - a.0;
    if span == 0 {
        return a.1;
    }
    a.1 + (b.1 - a.1) * ((i - a.0) as f32 / span as f32)
}

fn position_at(known: &[Known], i: usize) -> Option<Vec3> {
    let next = known.partition_point(|k| k.0 < i);
    if let Some(&(k, p)) = known.get(next)
        && k == i
    {
        return Some(p);
    }
    let after = known.get(next);
    let before = next.checked_sub(1).and_then(|j| known.get(j));
    Some(lerp(before.or(after)?, after.or(before)?, i))
}

/// Give each pixel without a point a point on the wire line between its known
/// neighbours. Pixels before the first or after the last known point get the
/// nearest known point. Return `None` when no point is known.
pub fn fill_gaps(points: &[Option<Vec3>]) -> Option<Vec<Vec3>> {
    let known = known_points(points);
    (0..points.len()).map(|i| position_at(&known, i)).collect()
}

/// The mean difference between the step length and the median step length, in millimetres.
pub fn mean_wire_error(points: &[Vec3]) -> f32 {
    let steps: Vec<f32> = points.windows(2).map(|w| (w[1] - w[0]).length()).collect();
    let m = median(&steps);
    let sum: f32 = steps.iter().map(|s| (s - m).abs()).sum();
    sum / steps.len().max(1) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(n: usize) -> Vec<Option<Vec3>> {
        (0..n)
            .map(|i| Some(Vec3::new(0.0, 0.0, i as f32 * 10.0)))
            .collect()
    }

    #[test]
    fn median_of_empty_and_filled_input() {
        assert_eq!(median(&[]), 0.0);
        assert_eq!(median(&[5.0, 1.0, 3.0]), 3.0);
    }

    #[test]
    fn step_length_uses_the_pixel_distance() {
        let a = (2, Vec3::new(0.0, 0.0, 0.0));
        let b = (4, Vec3::new(0.0, 0.0, 20.0));
        assert_eq!(step_length(&a, &b), 10.0);
    }

    #[test]
    fn clean_wire_has_no_wrong_points() {
        let mut points = line(20);
        assert_eq!(remove_wrong(&mut points), 0);
        assert!(points.iter().all(Option::is_some));
    }

    #[test]
    fn a_far_point_is_removed() {
        let mut points = line(20);
        points[7] = Some(Vec3::new(500.0, 0.0, 70.0));
        assert_eq!(remove_wrong(&mut points), 1);
        assert!(points[7].is_none());
        assert!(points[6].is_some() && points[8].is_some());
    }

    #[test]
    fn a_far_end_point_is_removed() {
        let mut points = line(20);
        points[0] = Some(Vec3::new(500.0, 0.0, 0.0));
        points[19] = Some(Vec3::new(500.0, 0.0, 190.0));
        assert_eq!(remove_wrong(&mut points), 2);
        assert!(points[0].is_none() && points[19].is_none());
    }

    #[test]
    fn too_few_points_are_kept() {
        let mut points = vec![None, Some(Vec3::new(1.0, 2.0, 3.0)), None];
        assert_eq!(remove_wrong(&mut points), 0);
        assert!(points[1].is_some());
    }

    #[test]
    fn a_gap_in_the_data_is_not_a_wrong_step() {
        let mut points = line(20);
        for p in &mut points[5..9] {
            *p = None;
        }
        assert_eq!(remove_wrong(&mut points), 0);
    }

    #[test]
    fn fill_interpolates_and_holds_the_ends() {
        let mut points = line(10);
        points[0] = None;
        points[4] = None;
        points[5] = None;
        points[9] = None;
        let out = fill_gaps(&points).unwrap();
        assert_eq!(out.len(), 10);
        assert_eq!(out[0].z, 10.0);
        assert!((out[4].z - 40.0).abs() < 1e-4);
        assert!((out[5].z - 50.0).abs() < 1e-4);
        assert_eq!(out[9].z, 80.0);
        assert_eq!(out[3].z, 30.0);
    }

    #[test]
    fn fill_fails_without_known_points() {
        assert!(fill_gaps(&[None, None]).is_none());
        assert_eq!(fill_gaps(&[]), Some(Vec::new()));
    }

    #[test]
    fn wire_error_is_zero_for_equal_steps() {
        let points: Vec<Vec3> = line(10).into_iter().flatten().collect();
        assert_eq!(mean_wire_error(&points), 0.0);
        assert_eq!(mean_wire_error(&points[..1]), 0.0);
    }

    #[test]
    fn wire_error_grows_with_a_long_step() {
        let mut points: Vec<Vec3> = line(10).into_iter().flatten().collect();
        points[5].x = 50.0;
        assert!(mean_wire_error(&points) > 5.0);
    }
}
