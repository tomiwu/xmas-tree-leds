use super::*;
use crate::color::Rgb;
use crate::testing::FakeStore;

const RED: &str = "function render3D(i, x, y, z) { rgb(1, 0, 0) }";
const BLUE: &str = "function render3D(i, x, y, z) { rgb(0, 0, 1) }";

fn positions() -> [PixelPos; 2] {
    [PixelPos::new(0, 0, 0), PixelPos::new(0, 0, 1000)]
}

fn draw_one(programs: &mut Programs, store: &mut FakeStore, now: u64) -> Option<Rgb> {
    let mut frame = Frame::new(2).unwrap();
    programs
        .render(store, &mut frame, &positions(), now)
        .then(|| frame.pixels()[0])
}

fn id(text: &str) -> Option<u32> {
    Some(crc32(text.as_bytes()))
}

#[test]
fn a_new_program_is_pending_and_good_after_ten_seconds() {
    let mut store = FakeStore::default();
    let mut programs = Programs::load(&mut store, 0);
    assert_eq!(programs.status(), ProgStatus::default());
    assert_eq!(draw_one(&mut programs, &mut store, 0), None);
    assert_eq!(programs.set(&mut store, RED, 1000).map(Some), Ok(id(RED)));
    assert_eq!(programs.status().state, ProgState::Pending);
    assert_eq!(
        draw_one(&mut programs, &mut store, 10_999),
        Some(Rgb::new(255, 0, 0))
    );
    assert_eq!(programs.status().good, None);
    draw_one(&mut programs, &mut store, 11_000);
    let status = programs.status();
    assert_eq!(
        (status.state, status.id, status.good),
        (ProgState::Good, id(RED), id(RED))
    );
    assert_eq!(store.entries[STATE_KEY], [STATE_VERSION, 0, NO_KEY]);
    assert_eq!(programs.source_key(), Some("prog0"));
}

#[test]
fn a_restart_while_pending_reverts_to_the_good_program() {
    let mut store = FakeStore::default();
    let mut programs = Programs::load(&mut store, 0);
    programs.set(&mut store, RED, 0).unwrap();
    draw_one(&mut programs, &mut store, GOOD_AFTER_MS);
    programs.set(&mut store, BLUE, 20_000).unwrap();
    assert_eq!(store.entries[STATE_KEY], [STATE_VERSION, 0, 1]);
    let mut programs = Programs::load(&mut store, 0);
    let status = programs.status();
    assert_eq!(status.state, ProgState::Good);
    assert_eq!((status.id, status.failed), (id(RED), id(BLUE)));
    assert_eq!(
        draw_one(&mut programs, &mut store, 5),
        Some(Rgb::new(255, 0, 0))
    );
    assert_eq!(store.entries[STATE_KEY], [STATE_VERSION, 0, NO_KEY]);
}

#[test]
fn a_run_time_error_reverts_at_once() {
    let mut store = FakeStore::default();
    let mut programs = Programs::load(&mut store, 0);
    programs.set(&mut store, RED, 0).unwrap();
    programs.slots[0].prog = Program::broken();
    assert_eq!(draw_one(&mut programs, &mut store, 5), None);
    assert_eq!(programs.status().state, ProgState::None);
    assert_eq!(programs.status().failed, id(RED));
    assert!(!programs.run(10));
}

#[test]
fn slow_frames_in_a_row_revert_the_program() {
    let mut store = FakeStore::default();
    let mut programs = Programs::load(&mut store, 0);
    programs.set(&mut store, RED, 0).unwrap();
    draw_one(&mut programs, &mut store, GOOD_AFTER_MS);
    programs.set(&mut store, BLUE, GOOD_AFTER_MS).unwrap();
    for _ in 1..SLOW_FRAMES_MAX {
        programs.report_frame_us(&mut store, SLOW_FRAME_US + 1);
    }
    draw_one(&mut programs, &mut store, 3 * GOOD_AFTER_MS);
    assert_eq!(
        programs.status().state,
        ProgState::Pending,
        "slow frames wait"
    );
    programs.report_frame_us(&mut store, SLOW_FRAME_US);
    programs.report_frame_us(&mut store, SLOW_FRAME_US + 1);
    assert_eq!(
        programs.status().state,
        ProgState::Pending,
        "a fast frame resets the count"
    );
    for _ in 0..SLOW_FRAMES_MAX {
        programs.report_frame_us(&mut store, u32::MAX);
    }
    let status = programs.status();
    assert_eq!(
        (status.state, status.id, status.failed),
        (ProgState::Good, id(RED), id(BLUE))
    );
}

#[test]
fn errors_change_nothing_and_clear_deletes_all() {
    let mut store = FakeStore::default();
    let mut programs = Programs::load(&mut store, 0);
    programs.set(&mut store, RED, 0).unwrap();
    let error = programs.set(&mut store, "var", 0).unwrap_err();
    assert!(matches!(error, ParseError::Program(e) if e.kind == ErrorKind::Unexpected));
    store.fail = true;
    assert_eq!(
        programs.set(&mut store, BLUE, 0),
        Err(ParseError::StoreFailed)
    );
    assert_eq!(programs.status().id, id(RED));
    assert_eq!(programs.clear(&mut store), Err(StoreError::Io));
    store.fail = false;
    programs.set(&mut store, RED, 0).unwrap();
    programs.stop();
    assert_eq!(programs.status().state, ProgState::Stopped);
    programs.clear(&mut store).unwrap();
    assert!(store.entries.is_empty());
    assert_eq!(programs.status(), ProgStatus::default());
}

#[test]
fn a_damaged_state_record_or_source_loads_nothing() {
    let mut store = FakeStore::default();
    store
        .entries
        .insert(STATE_KEY.into(), [9, 0, NO_KEY].to_vec());
    assert_eq!(
        Programs::load(&mut store, 0).status(),
        ProgStatus::default()
    );
    store
        .entries
        .insert(STATE_KEY.into(), [STATE_VERSION, 0, NO_KEY].to_vec());
    store.entries.insert("prog0".into(), b"var".to_vec());
    assert_eq!(
        Programs::load(&mut store, 0).status(),
        ProgStatus::default()
    );
    assert_eq!(store.entries[STATE_KEY], [STATE_VERSION, NO_KEY, NO_KEY]);
    store
        .entries
        .insert(STATE_KEY.into(), [STATE_VERSION, 0, NO_KEY].to_vec());
    store
        .entries
        .insert("prog0".into(), RED.as_bytes().to_vec());
    assert_eq!(
        Programs::load(&mut store, 0).status().state,
        ProgState::Good
    );
}
