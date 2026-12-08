//! Find the sync flashes in a series of frame mean values.

/// The smallest rise of the mean (in gray levels) that counts as a flash.
pub const FLASH_MIN_STEP: f32 = 2.0;
/// A dip of this number of frames or fewer does not split one flash.
const MAX_GAP: usize = 2;
/// A single flash counts as the end flash when it starts in the last seconds of the video.
const END_WINDOW_S: f64 = 3.0;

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
    let runs = longest_two(flashes(means)?);
    match runs.as_slice() {
        [first, second] => Some((first.1, second.0)),
        _ => None,
    }
}

/// Find the end flash of a video that has no start flash.
///
/// Return the index of the first frame of the flash. `times` are the frame times in
/// seconds. The flash must start after the first frame. It must also start in the last
/// 3 s of the video, or after the mid time of the video. When the video has more than
/// one flash, the last of the longest flashes is the end flash. Return `None` when the
/// series has no such flash.
pub fn find_end_flash(means: &[f32], times: &[f64]) -> Option<usize> {
    let runs = flashes(means)?;
    let longest = runs.iter().max_by_key(|run| run.1 - run.0)?;
    Some(longest.0).filter(|&index| index > 0 && is_late(times, index))
}

/// Return true when the frame `index` is in the last 3 s or after the mid time.
fn is_late(times: &[f64], index: usize) -> bool {
    let (Some(&first), Some(&last), Some(&time)) = (times.first(), times.last(), times.get(index))
    else {
        return false;
    };
    time >= (last - END_WINDOW_S).min((first + last) / 2.0)
}

/// Return the flash runs of a series. Return `None` when the series has no flash.
fn flashes(means: &[f32]) -> Option<Vec<(usize, usize)>> {
    let median = median(means)?;
    let peak = means.iter().copied().fold(median, f32::max);
    if peak - median < FLASH_MIN_STEP {
        return None;
    }
    Some(flash_runs(means, median + (peak - median) / 2.0))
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

    /// Frame times at 30 frames each second.
    fn times(count: usize) -> Vec<f64> {
        (0..count).map(|n| n as f64 / 30.0).collect()
    }

    #[test]
    fn finds_one_end_flash() {
        let mut means = vec![10.0; 150];
        means[100..115].fill(60.0);
        assert_eq!(find_end_flash(&means, &times(150)), Some(100));
    }

    #[test]
    fn a_flash_after_the_mid_time_of_a_long_video_is_the_end_flash() {
        let mut means = vec![10.0; 600];
        means[400..415].fill(60.0);
        assert_eq!(find_end_flash(&means, &times(600)), Some(400));
    }

    #[test]
    fn a_flash_in_the_first_half_of_a_long_video_is_not_the_end_flash() {
        let mut means = vec![10.0; 600];
        means[30..45].fill(60.0);
        assert_eq!(find_end_flash(&means, &times(600)), None);
    }

    #[test]
    fn a_flash_in_the_last_3_s_of_a_long_video_is_the_end_flash() {
        let mut means = vec![10.0; 600];
        means[520..535].fill(60.0);
        assert_eq!(find_end_flash(&means, &times(600)), Some(520));
    }

    #[test]
    fn the_longest_flash_is_the_end_flash() {
        let mut means = vec![10.0; 300];
        means[200] = 60.0;
        means[250..265].fill(60.0);
        assert_eq!(find_end_flash(&means, &times(300)), Some(250));
    }

    #[test]
    fn a_flash_on_the_first_frame_is_refused() {
        let mut means = vec![10.0; 100];
        means[..15].fill(60.0);
        assert_eq!(find_end_flash(&means, &times(100)), None);
    }

    #[test]
    fn no_end_flash_without_flash_or_times() {
        let mut means = vec![10.0; 100];
        assert_eq!(find_end_flash(&means, &times(100)), None);
        means[50..60].fill(60.0);
        assert_eq!(find_end_flash(&means, &[]), None);
        assert_eq!(find_end_flash(&[], &[]), None);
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
