//! The playlist: the engine changes the effect every N seconds (`auto`).

/// The largest number of seconds for `auto`.
pub const MAX_AUTO_SECONDS: u16 = 3600;

/// The timer of the playlist. The engine gives it the time. It reads no clock.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Playlist {
    seconds: Option<u16>,
    last_ms: u64,
}

impl Playlist {
    /// Start the playlist with a new interval, or stop it with `None`. The
    /// interval starts at `now_ms`.
    pub fn set(&mut self, seconds: Option<u16>, now_ms: u64) {
        self.seconds = seconds;
        self.last_ms = now_ms;
    }

    /// Start the interval again at `now_ms`. The engine does this when a user
    /// chooses an effect.
    pub fn restart(&mut self, now_ms: u64) {
        self.last_ms = now_ms;
    }

    /// Return the interval in seconds. It is `None` when the playlist is off.
    pub fn seconds(&self) -> Option<u16> {
        self.seconds
    }

    /// Return true when the interval is over at `now_ms`. Then the next interval
    /// starts. A long gap gives one change only.
    pub fn poll(&mut self, now_ms: u64) -> bool {
        let elapsed = now_ms.saturating_sub(self.last_ms);
        let due = self
            .seconds
            .is_some_and(|seconds| elapsed >= u64::from(seconds) * 1000);
        if due {
            self.last_ms = now_ms;
        }
        due
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_never_changes() {
        let mut playlist = Playlist::default();
        assert_eq!(playlist.seconds(), None);
        assert!(!playlist.poll(0));
        assert!(!playlist.poll(u64::MAX));
    }

    #[test]
    fn it_changes_after_each_interval() {
        let mut playlist = Playlist::default();
        playlist.set(Some(5), 1000);
        assert_eq!(playlist.seconds(), Some(5));
        assert!(!playlist.poll(1000));
        assert!(!playlist.poll(5999));
        assert!(playlist.poll(6000));
        assert!(!playlist.poll(10_999));
        assert!(playlist.poll(11_000));
    }

    #[test]
    fn a_long_gap_gives_one_change() {
        let mut playlist = Playlist::default();
        playlist.set(Some(1), 0);
        assert!(playlist.poll(60_000));
        assert!(!playlist.poll(60_500));
    }

    #[test]
    fn restart_moves_the_start_and_set_off_stops() {
        let mut playlist = Playlist::default();
        playlist.set(Some(2), 0);
        playlist.restart(1500);
        assert!(!playlist.poll(2000));
        assert!(playlist.poll(3500));
        playlist.set(None, 4000);
        assert!(!playlist.poll(u64::MAX));
    }

    #[test]
    fn time_going_back_does_not_change_the_effect() {
        let mut playlist = Playlist::default();
        playlist.set(Some(1), 5000);
        assert!(!playlist.poll(100));
    }
}
