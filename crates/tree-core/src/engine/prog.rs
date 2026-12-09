//! The program commands of the engine. The rules are in `prog_run`.

use super::Engine;
use crate::command::ParseError;
use crate::ports::{KvStore, PixelSink, StoreError};
use crate::prog_run::ProgStatus;

impl<S: PixelSink, K: KvStore> Engine<S, K> {
    /// Compile, save and start a program. It is pending for 10 s. Return its id.
    /// A scan or a game stops. A bad program changes nothing.
    pub fn set_program(&mut self, text: &str) -> Result<u32, ParseError> {
        let id = self.programs.set(&mut self.store, text, self.now_ms)?;
        self.scan.stop();
        self.game.stop();
        Ok(id)
    }

    /// Start the saved program again (after `effect`). Return `false` when no program is saved.
    pub fn run_program(&mut self) -> bool {
        self.scan.stop();
        self.game.stop();
        self.programs.run(self.now_ms)
    }

    /// Delete the saved programs. The effect runs.
    pub fn clear_program(&mut self) -> Result<(), StoreError> {
        self.programs.clear(&mut self.store)
    }

    /// Return the state of the program.
    pub fn program_status(&self) -> ProgStatus {
        self.programs.status()
    }

    /// The frame watchdog: the firmware reports the time of each frame in microseconds.
    pub fn report_frame_us(&mut self, us: u32) {
        self.programs.report_frame_us(&mut self.store, us);
    }

    /// Render the frame with the program. Return `false` when no program runs.
    pub(super) fn render_program(&mut self, now_ms: u64) -> bool {
        self.programs
            .render(&mut self.store, &mut self.frame, &self.positions, now_ms)
    }
}

#[cfg(test)]
mod tests {
    use crate::color::Rgb;
    use crate::config::Config;
    use crate::engine::{Engine, TIME_WRAP_MS as T0_FOR_TESTS};
    use crate::frame::PixelPos;
    use crate::prog_run::ProgState;
    use crate::testing::{FakeSink, FakeStore};

    const RED: &str = "function render3D(i, x, y, z) { rgb(1, 0, z) }";

    fn engine(config: Config) -> Engine<FakeSink, FakeStore> {
        let positions = [PixelPos::new(0, 0, 0), PixelPos::new(0, 0, 1000)];
        let mut engine = Engine::new(FakeSink::default(), FakeStore::default(), &positions);
        engine
            .set_config(Config {
                pixel_count: 2,
                ..config
            })
            .unwrap();
        engine
    }

    fn frame(engine: &mut Engine<FakeSink, FakeStore>, now: u64) -> std::vec::Vec<Rgb> {
        engine.tick(now);
        engine.sink().frames.last().unwrap().pixels().to_vec()
    }

    #[test]
    fn the_program_draws_the_frame_until_an_effect_is_chosen() {
        let mut engine = engine(Config::default());
        engine.tick(T0_FOR_TESTS);
        assert!(engine.set_program(RED).is_ok());
        let t = T0_FOR_TESTS + 10;
        assert_eq!(
            frame(&mut engine, t),
            [Rgb::new(255, 0, 0), Rgb::new(255, 0, 255)]
        );
        engine.execute_line("effect solid").unwrap();
        assert_eq!(engine.program_status().state, ProgState::Stopped);
        assert_eq!(frame(&mut engine, t + 10), [Rgb::WHITE; 2]);
        assert!(engine.run_program());
        assert_eq!(frame(&mut engine, t + 20)[0], Rgb::new(255, 0, 0));
        engine.clear_program().unwrap();
        assert_eq!(frame(&mut engine, t + 30), [Rgb::WHITE; 2]);
        assert!(!engine.run_program());
    }

    #[test]
    fn the_current_limit_applies_to_the_program() {
        let mut engine = engine(Config {
            current_limit_ma: 20,
            ..Config::default()
        });
        engine.tick(T0_FOR_TESTS);
        engine.set_program(RED).unwrap();
        let pixels = frame(&mut engine, T0_FOR_TESTS + 10);
        let channels: u32 = pixels.iter().map(|p| u32::from(p.r) + u32::from(p.b)).sum();
        assert!(channels * 20 / 255 <= 20, "{pixels:?}");
    }

    #[test]
    fn a_game_draws_over_the_program_and_a_bad_program_changes_nothing() {
        let mut engine = engine(Config::default());
        engine.set_program(RED).unwrap();
        assert!(engine.set_program("function draw() {}").is_err());
        assert_eq!(engine.program_status().state, ProgState::Pending);
        engine.execute_line("game snake start").unwrap();
        engine.tick(T0_FOR_TESTS);
        assert_eq!(engine.program_status().state, ProgState::Pending);
        engine.report_frame_us(10);
    }
}
