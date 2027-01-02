//! The schedule in the engine. The engine follows the schedule when it has a time.

use super::Engine;
use crate::command::ParseError;
use crate::ports::{KvStore, PixelSink, WallClock};
use crate::schedule::{Schedule, save_schedule};

impl<S: PixelSink, K: KvStore> Engine<S, K> {
    /// Read the wall clock and follow the schedule. Call this about two times
    /// each second. The schedule changes the power state only when the wanted
    /// state changes. A command `on` or `off` between two changes stays active.
    /// A new schedule applies at the next call. Without a time, nothing changes.
    pub fn apply_wall_clock(&mut self, wall: &impl WallClock) {
        let minute = wall.minute_of_day();
        self.time_known = minute.is_some();
        let wanted = self
            .schedule
            .zip(minute)
            .map(|(schedule, minute)| schedule.is_on_at(minute));
        self.follow(wanted);
    }

    fn follow(&mut self, wanted: Option<bool>) {
        let Some(wanted) = wanted else {
            return;
        };
        if self.scheduled_on != Some(wanted) {
            self.on = wanted;
            self.scheduled_on = Some(wanted);
        }
    }

    /// Use a new schedule, or none, and save it. When the save fails, the change
    /// stays active until the next restart.
    pub(super) fn set_schedule(&mut self, schedule: Option<Schedule>) -> Result<(), ParseError> {
        self.schedule = schedule;
        self.scheduled_on = None;
        Ok(save_schedule(&mut self.store, schedule)?)
    }

    /// Return the daily schedule.
    pub fn schedule(&self) -> Option<Schedule> {
        self.schedule
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{Reply, Status};
    use crate::schedule::{SCHEDULE_KEY, ScheduleStatus};
    use crate::testing::{FakeSink, FakeStore, FakeWallClock};

    type TestEngine = Engine<FakeSink, FakeStore>;

    fn engine() -> TestEngine {
        let mut engine = Engine::new(FakeSink::default(), FakeStore::default(), &[]);
        engine.on = true;
        engine
    }

    fn status(engine: &mut TestEngine) -> Status {
        match engine.execute_line("status") {
            Ok(Reply::Status(status)) => status,
            other => panic!("no status: {other:?}"),
        }
    }

    fn at(hours: u16, minutes: u16) -> u16 {
        hours * 60 + minutes
    }

    #[test]
    fn the_tree_follows_a_window_in_one_day() {
        let (mut engine, clock) = (engine(), FakeWallClock::default());
        engine.execute_line("schedule on 18:00 off 23:00").unwrap();
        let steps = [
            (at(17, 59), false),
            (at(18, 0), true),
            (at(22, 59), true),
            (at(23, 0), false),
        ];
        for (minute, on) in steps {
            clock.set(minute);
            engine.apply_wall_clock(&clock);
            assert_eq!(status(&mut engine).on, on, "minute {minute}");
        }
    }

    #[test]
    fn the_window_crosses_midnight_and_the_day_changes() {
        let (mut engine, clock) = (engine(), FakeWallClock::default());
        engine.execute_line("schedule on 22:00 off 06:00").unwrap();
        clock.set(at(21, 0));
        let mut seen = std::vec::Vec::new();
        for _ in 0..(2 * 24 * 60 / 30) {
            engine.apply_wall_clock(&clock);
            seen.push(status(&mut engine).on);
            clock.advance_minutes(30);
        }
        let expected: std::vec::Vec<bool> = (0..seen.len() as u32)
            .map(|step| {
                let minute = (at(21, 0) as u32 + step * 30) % 1440;
                !(360..1320).contains(&minute)
            })
            .collect();
        assert_eq!(seen, expected);
        assert!(seen.iter().any(|on| *on) && seen.iter().any(|on| !*on));
    }

    #[test]
    fn a_command_between_two_changes_stays() {
        let (mut engine, clock) = (engine(), FakeWallClock::default());
        engine.execute_line("schedule on 18:00 off 23:00").unwrap();
        clock.set(at(19, 0));
        engine.apply_wall_clock(&clock);
        engine.execute_line("off").unwrap();
        clock.advance_minutes(30);
        engine.apply_wall_clock(&clock);
        assert!(!status(&mut engine).on);
        clock.set(at(23, 0));
        engine.apply_wall_clock(&clock);
        clock.set(at(18, 0));
        engine.apply_wall_clock(&clock);
        assert!(status(&mut engine).on);
    }

    #[test]
    fn without_a_time_the_schedule_is_not_used() {
        let (mut engine, clock) = (engine(), FakeWallClock::default());
        engine.execute_line("schedule on 18:00 off 23:00").unwrap();
        engine.apply_wall_clock(&clock);
        let shown = status(&mut engine);
        assert!(shown.on);
        assert_eq!(std::format!("{}", shown.schedule), "18:00-23:00/no-time");
        assert!(std::format!("{shown}").ends_with(
            "schedule=18:00-23:00/no-time walls=off scale=1000 seed=0 palette=custom prog=none remote=off"
        ));
        clock.set(at(12, 0));
        engine.apply_wall_clock(&clock);
        assert!(!status(&mut engine).on);
        clock.clear();
        engine.execute_line("on").unwrap();
        engine.apply_wall_clock(&clock);
        let shown = status(&mut engine);
        assert!(shown.on);
        assert!(matches!(shown.schedule, ScheduleStatus::NoTime(_)));
    }

    #[test]
    fn a_new_schedule_applies_at_once_and_clear_stops_it() {
        let (mut engine, clock) = (engine(), FakeWallClock::default());
        clock.set(at(12, 0));
        engine.apply_wall_clock(&clock);
        assert_eq!(status(&mut engine).schedule, ScheduleStatus::None);
        engine.execute_line("schedule on 18:00 off 23:00").unwrap();
        assert!(engine.schedule().is_some());
        engine.apply_wall_clock(&clock);
        assert!(!status(&mut engine).on);
        engine.execute_line("schedule clear").unwrap();
        engine.execute_line("on").unwrap();
        engine.apply_wall_clock(&clock);
        assert!(status(&mut engine).on);
        assert_eq!(engine.schedule(), None);
    }

    #[test]
    fn the_schedule_is_saved_and_loaded() {
        let mut engine = engine();
        engine.execute_line("schedule on 18:00 off 23:00").unwrap();
        let saved = engine.store.entries[SCHEDULE_KEY].clone();
        let mut store = FakeStore::default();
        store.entries.insert(SCHEDULE_KEY.into(), saved);
        let again = TestEngine::new(FakeSink::default(), store, &[]);
        assert_eq!(again.schedule(), engine.schedule());
        engine.execute_line("schedule clear").unwrap();
        assert!(!engine.store.entries.contains_key(SCHEDULE_KEY));
    }

    #[test]
    fn a_store_failure_is_reported() {
        for line in ["schedule on 18:00 off 23:00", "schedule clear"] {
            let mut engine = engine();
            engine.store.fail = true;
            assert_eq!(engine.execute_line(line), Err(ParseError::StoreFailed));
        }
    }
}
