//! Find the two sync flashes in a series of frame mean values.

/// The smallest rise of the mean (in gray levels) that counts as a flash.
pub const FLASH_MIN_STEP: f32 = 2.0;
/// A dip of this number of frames or fewer does not split one flash.
const MAX_GAP: usize = 2;

/// Find the two sync flashes in a series of frame mean values.
///
/// Return `(start, end)`. `start` is the index of the first frame after the first
/// flash. `end` is the index of the first frame of the second flash. The slots of the
/// pixels lie in `start..end`. Return `None` when the series has no two flashes.
///
/// The threshold is half way between the median and the maximum. The median follows
/// a slow drift of the camera exposure. Dips of up to two frames inside a flash do not
/// split it. Missing frames do not matter because the result uses the frame indexes.
pub fn find_sync(means: &[f32]) -> Option<(usize, usize)> {
    let median = median(means)?;
    let peak = means.iter().copied().fold(median, f32::max);
    if peak - median < FLASH_MIN_STEP {
        return None;
    }
    let runs = longest_two(flash_runs(means, median + (peak - median) / 2.0));
    match runs.as_slice() {
        [first, second] => Some((first.1, second.0)),
        _ => None,
    }
}

fn median(values: &[f32]) -> Option<f32> {
    let mut sorted: Vec<f32> = values.iter().copied().filter(|x| !x.is_nan()).collect();
    sorted.sort_by(f32::total_cmp);
    sorted.get(sorted.len() / 2).copied()
}

/// Runs of frames above the threshold as `(first, one past last)`.
fn flash_runs(means: &[f32], threshold: f32) -> Vec<(usize, usize)> {
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for (i, _) in means.iter().enumerate().filter(|&(_, &m)| m > threshold) {
        add_to_runs(&mut runs, i);
    }
    runs
}

fn add_to_runs(runs: &mut Vec<(usize, usize)>, i: usize) {
    match runs.last_mut() {
        Some(last) if i - last.1 <= MAX_GAP => last.1 = i + 1,
        _ => runs.push((i, i + 1)),
    }
}

/// Keep the two longest runs in time order. The earlier run wins a tie.
fn longest_two(mut runs: Vec<(usize, usize)>) -> Vec<(usize, usize)> {
    runs.sort_by_key(|run| std::cmp::Reverse(run.1 - run.0));
    runs.truncate(2);
    runs.sort();
    runs
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Dark lead-in, flash, slots, flash. Gives the series and the expected result.
    fn series(lead: usize, flash: usize, slots: usize, drift: f32) -> (Vec<f32>, (usize, usize)) {
        let mut out = vec![10.0; lead];
        out.extend(std::iter::repeat_n(60.0, flash));
        out.extend((0..slots).map(|i| 10.5 + drift * i as f32));
        out.extend(std::iter::repeat_n(60.0, flash));
        out.extend(vec![10.0; lead]);
        (out, (lead + flash, lead + flash + slots))
    }

    #[test]
    fn finds_both_flashes() {
        let (means, expected) = series(30, 15, 200, 0.0);
        assert_eq!(find_sync(&means), Some(expected));
    }

    #[test]
    fn finds_flashes_with_a_drift() {
        let (means, expected) = series(30, 15, 200, 0.04);
        assert_eq!(find_sync(&means), Some(expected));
    }

    #[test]
    fn a_dropped_frame_inside_a_flash_does_not_split_it() {
        let (mut means, expected) = series(30, 15, 200, 0.0);
        means[38] = 10.0;
        means[39] = 11.0;
        assert_eq!(find_sync(&means), Some(expected));
    }

    #[test]
    fn removed_frames_move_the_second_flash_closer() {
        let (mut means, (start, end)) = series(30, 15, 200, 0.0);
        means.drain(100..110);
        assert_eq!(find_sync(&means), Some((start, end - 10)));
    }

    #[test]
    fn a_short_spike_between_the_flashes_is_ignored() {
        let (mut means, expected) = series(30, 15, 200, 0.0);
        means[150] = 70.0;
        assert_eq!(find_sync(&means), Some(expected));
    }

    #[test]
    fn one_flash_gives_none() {
        let mut means = vec![10.0; 100];
        means[40..55].fill(60.0);
        assert_eq!(find_sync(&means), None);
    }

    #[test]
    fn a_flat_series_gives_none() {
        assert_eq!(find_sync(&[10.0; 50]), None);
    }

    #[test]
    fn an_empty_series_gives_none() {
        assert_eq!(find_sync(&[]), None);
        assert_eq!(find_sync(&[f32::NAN]), None);
    }
}
