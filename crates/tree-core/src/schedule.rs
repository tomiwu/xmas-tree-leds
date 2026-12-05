//! The daily schedule: the tree turns on and off at fixed local times.
//! The schedule needs the wall-clock time. Without it, the engine ignores the schedule.

use core::fmt;

use crate::ports::{KvStore, StoreError};

/// The key of the saved schedule in the `KvStore`.
pub const SCHEDULE_KEY: &str = "schedule";

/// The length of the saved schedule in bytes: two minutes of the day, 16 bits each.
pub const SCHEDULE_LEN: usize = 4;

/// The POSIX time zone of the tree: Europe/Warsaw with summer time.
pub const TIME_ZONE: &str = "CET-1CEST,M3.5.0,M10.5.0/3";

/// The number of minutes in one day.
pub const MINUTES_PER_DAY: u16 = 24 * 60;

/// A clock that has not been set shows the year 1970. Each year before this one
/// means that the time source did not set the clock.
const FIRST_VALID_YEAR: i32 = 2024;

/// A daily schedule. The times are minutes after local midnight.
/// The tree is on from `on` to `off`. When `off` is before `on`, the window
/// crosses midnight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Schedule {
    on: u16,
    off: u16,
}

impl Schedule {
    /// Make a schedule. Each time must be in the day. The two times must differ.
    pub fn new(on: u16, off: u16) -> Option<Self> {
        let in_day = on < MINUTES_PER_DAY && off < MINUTES_PER_DAY;
        (in_day && on != off).then_some(Self { on, off })
    }

    /// Return true when the tree must be on at `minute` (minutes after midnight).
    pub fn is_on_at(self, minute: u16) -> bool {
        if self.on < self.off {
            (self.on..self.off).contains(&minute)
        } else {
            minute >= self.on || minute < self.off
        }
    }

    /// Return the saved form of the schedule.
    pub fn encode(self) -> [u8; SCHEDULE_LEN] {
        let [on0, on1] = self.on.to_le_bytes();
        let [off0, off1] = self.off.to_le_bytes();
        [on0, on1, off0, off1]
    }

    /// Read a saved schedule. A wrong length or a wrong time gives `None`.
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let [on0, on1, off0, off1] = *bytes else {
            return None;
        };
        Self::new(
            u16::from_le_bytes([on0, on1]),
            u16::from_le_bytes([off0, off1]),
        )
    }
}

struct Time(u16);

impl fmt::Display for Time {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:02}:{:02}", self.0 / 60, self.0 % 60)
    }
}

impl fmt::Display for Schedule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}-{}", Time(self.on), Time(self.off))
    }
}

/// The schedule state that `status` shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScheduleStatus {
    /// The tree has no schedule.
    None,
    /// The schedule works.
    Active(Schedule),
    /// The tree has a schedule but no time source. The engine does not use the schedule.
    NoTime(Schedule),
}

impl ScheduleStatus {
    /// Return the state for a schedule and the state of the time source.
    pub fn new(schedule: Option<Schedule>, time_known: bool) -> Self {
        match schedule {
            None => Self::None,
            Some(schedule) if time_known => Self::Active(schedule),
            Some(schedule) => Self::NoTime(schedule),
        }
    }
}

impl fmt::Display for ScheduleStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::None => f.write_str("none"),
            Self::Active(schedule) => write!(f, "{schedule}"),
            Self::NoTime(schedule) => write!(f, "{schedule}/no-time"),
        }
    }
}

/// Parse a number of one or two digits.
fn small_number(text: &str) -> Option<u16> {
    let digits = (1..=2).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit());
    digits.then(|| text.parse().ok()).flatten()
}

/// Parse a time of day as `h:mm` or `hh:mm`. Return the minutes after midnight.
pub fn parse_time(word: &str) -> Option<u16> {
    let (hours, minutes) = word.split_once(':')?;
    let (hours, minutes) = (small_number(hours)?, small_number(minutes)?);
    (hours < 24 && minutes < 60).then_some(hours * 60 + minutes)
}

/// Return the minutes after local midnight for a local date and time. The result
/// is `None` when the year is too early. Then the time source did not set the clock.
pub fn minute_of_day(year: i32, hour: u8, minute: u8) -> Option<u16> {
    let valid = year >= FIRST_VALID_YEAR && hour < 24 && minute < 60;
    valid.then(|| u16::from(hour) * 60 + u16::from(minute))
}

/// Read the saved schedule. A missing or damaged record gives `None`.
pub fn load_schedule<K: KvStore>(store: &K) -> Option<Schedule> {
    let mut buf = [0u8; SCHEDULE_LEN];
    let len = store.get(SCHEDULE_KEY, &mut buf)?;
    Schedule::decode(buf.get(..len)?)
}

/// Save the schedule. `None` deletes the saved schedule.
pub fn save_schedule<K: KvStore>(
    store: &mut K,
    schedule: Option<Schedule>,
) -> Result<(), StoreError> {
    match schedule {
        Some(schedule) => store.set(SCHEDULE_KEY, &schedule.encode()),
        None => store.remove(SCHEDULE_KEY),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeStore;

    fn at(hours: u16, minutes: u16) -> u16 {
        hours * 60 + minutes
    }

    #[test]
    fn a_schedule_needs_two_different_times_in_the_day() {
        assert!(Schedule::new(0, 1).is_some());
        assert!(Schedule::new(1439, 0).is_some());
        assert_eq!(Schedule::new(600, 600), None);
        assert_eq!(Schedule::new(1440, 0), None);
        assert_eq!(Schedule::new(0, 1440), None);
    }

    #[test]
    fn a_window_in_one_day() {
        let schedule = Schedule::new(at(18, 0), at(23, 30)).unwrap();
        assert!(!schedule.is_on_at(at(17, 59)));
        assert!(schedule.is_on_at(at(18, 0)));
        assert!(schedule.is_on_at(at(23, 29)));
        assert!(!schedule.is_on_at(at(23, 30)));
        assert!(!schedule.is_on_at(0));
    }

    #[test]
    fn a_window_across_midnight() {
        let schedule = Schedule::new(at(22, 0), at(6, 30)).unwrap();
        assert!(!schedule.is_on_at(at(21, 59)));
        assert!(schedule.is_on_at(at(22, 0)));
        assert!(schedule.is_on_at(at(23, 59)));
        assert!(schedule.is_on_at(0));
        assert!(schedule.is_on_at(at(6, 29)));
        assert!(!schedule.is_on_at(at(6, 30)));
        assert!(!schedule.is_on_at(at(12, 0)));
    }

    #[test]
    fn the_saved_form_round_trips() {
        let schedule = Schedule::new(at(18, 5), at(1, 0)).unwrap();
        assert_eq!(Schedule::decode(&schedule.encode()), Some(schedule));
        assert_eq!(Schedule::decode(&[1, 2, 3]), None);
        assert_eq!(Schedule::decode(&[1, 2, 3, 4, 5]), None);
        assert_eq!(Schedule::decode(&[0, 0, 0, 0]), None);
        assert_eq!(Schedule::decode(&[0xff, 0xff, 0, 0]), None);
    }

    #[test]
    fn times_have_one_or_two_digits() {
        assert_eq!(parse_time("18:30"), Some(at(18, 30)));
        assert_eq!(parse_time("7:05"), Some(at(7, 5)));
        assert_eq!(parse_time("0:0"), Some(0));
        assert_eq!(parse_time("23:59"), Some(1439));
        for bad in [
            "", "1830", "24:00", "12:60", "+1:00", "1:+5", "001:00", "1:002", "a:b", ":", "1:",
            ":30", "-1:00", "1:2:3",
        ] {
            assert_eq!(parse_time(bad), None, "time {bad:?}");
        }
    }

    #[test]
    fn the_minute_of_day_needs_a_set_clock() {
        assert_eq!(minute_of_day(2026, 7, 5), Some(at(7, 5)));
        assert_eq!(minute_of_day(2024, 23, 59), Some(1439));
        assert_eq!(minute_of_day(1970, 0, 1), None);
        assert_eq!(minute_of_day(2026, 24, 0), None);
        assert_eq!(minute_of_day(2026, 0, 60), None);
    }

    #[test]
    fn the_text_forms() {
        let schedule = Schedule::new(at(7, 5), at(23, 0)).unwrap();
        assert_eq!(std::format!("{schedule}"), "07:05-23:00");
        let texts = [
            (ScheduleStatus::new(None, true), "none"),
            (ScheduleStatus::new(None, false), "none"),
            (ScheduleStatus::new(Some(schedule), true), "07:05-23:00"),
            (
                ScheduleStatus::new(Some(schedule), false),
                "07:05-23:00/no-time",
            ),
        ];
        for (status, text) in texts {
            assert_eq!(std::format!("{status}"), text);
        }
    }

    #[test]
    fn the_store_keeps_the_schedule() {
        let mut store = FakeStore::default();
        assert_eq!(load_schedule(&store), None);
        let schedule = Schedule::new(at(18, 0), at(22, 0)).unwrap();
        save_schedule(&mut store, Some(schedule)).unwrap();
        assert_eq!(load_schedule(&store), Some(schedule));
        save_schedule(&mut store, None).unwrap();
        assert_eq!(load_schedule(&store), None);
        assert!(!store.entries.contains_key(SCHEDULE_KEY));
    }

    #[test]
    fn a_damaged_record_gives_no_schedule() {
        let mut store = FakeStore::default();
        store.entries.insert(SCHEDULE_KEY.into(), std::vec![1, 2]);
        assert_eq!(load_schedule(&store), None);
    }

    #[test]
    fn a_store_failure_is_reported() {
        let mut store = FakeStore {
            fail: true,
            ..FakeStore::default()
        };
        let schedule = Schedule::new(0, 60);
        assert_eq!(save_schedule(&mut store, schedule), Err(StoreError::Io));
        assert_eq!(save_schedule(&mut store, None), Err(StoreError::Io));
    }
}
