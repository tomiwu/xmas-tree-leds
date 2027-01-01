//! The look commands: `scale`, `seed`, `palette` and the colours. They change the
//! `Look`, the effect parameters and the saved `look` record.

use super::Engine;
use crate::color::Rgb;
use crate::command::{Command, ParseError, Slot};
use crate::layout::{LayoutChange, save_layout};
use crate::look::{Look, save_look};
use crate::ports::{KvStore, PixelSink};
use crate::text::{Text, save_text};

impl<S: PixelSink, K: KvStore> Engine<S, K> {
    /// Do a look command. Return `None` when the command is not a look command.
    pub(super) fn apply_look(&mut self, command: Command) -> Option<Result<(), ParseError>> {
        match command {
            Command::Scale(mm) => Some(self.change_look(|l| l.scale_mm = mm)),
            Command::Seed(seed) => Some(self.change_look(|l| l.seed = seed)),
            Command::Palette(palette) => Some(self.change_look(|l| l.palette = palette)),
            Command::Color(slot, color) => Some(self.set_color(slot, color)),
            _ => None,
        }
    }

    /// Copy the scale, the seed and the colours of a palette to the effect parameters.
    /// The colours of `custom` stay as they are.
    pub(super) fn sync_look(&mut self) {
        self.params.scale = f32::from(self.look.scale_mm);
        self.params.seed = self.look.seed;
        if let Some(palette) = self.look.palette {
            self.params.color_a = palette.color_a;
            self.params.color_b = palette.color_b;
        }
    }

    /// Change the text of the text effects and save it. The same text does not
    /// write the flash. When the save fails, the text stays active until the next restart.
    pub(super) fn set_text(&mut self, text: Text) -> Result<(), ParseError> {
        if self.params.text == text {
            return Ok(());
        }
        self.params.text = text;
        Ok(save_text(&mut self.store, &text)?)
    }

    /// Change the place or the motion of the text and save the layout. The same
    /// layout does not write the flash.
    pub(super) fn set_layout(&mut self, change: LayoutChange) -> Result<(), ParseError> {
        let layout = self.params.layout.with(change);
        if layout == self.params.layout {
            return Ok(());
        }
        self.params.layout = layout;
        Ok(save_layout(&mut self.store, &layout)?)
    }

    /// Change one colour. The palette becomes `custom`.
    fn set_color(&mut self, slot: Slot, color: Rgb) -> Result<(), ParseError> {
        match slot {
            Slot::A => self.params.color_a = color,
            Slot::B => self.params.color_b = color,
        }
        self.change_look(|l| l.palette = None)
    }

    /// Change the `Look` and save it. A change that does nothing does not write the
    /// flash. When the save fails, the change stays active until the next restart.
    fn change_look(&mut self, change: impl FnOnce(&mut Look)) -> Result<(), ParseError> {
        let before = self.look;
        change(&mut self.look);
        self.sync_look();
        if self.look == before {
            return Ok(());
        }
        Ok(save_look(&mut self.store, &self.look)?)
    }

    /// Return the look of the effects.
    pub fn look(&self) -> &Look {
        &self.look
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::engine::{Reply, TIME_WRAP_MS};
    use crate::frame::PixelPos;
    use crate::layout::{Layout, TextMode};
    use crate::look::{LOOK_KEY, find_palette, load_look};
    use crate::std::string::ToString;
    use crate::testing::{FakeSink, FakeStore};

    type TestEngine = Engine<FakeSink, FakeStore>;

    /// A time after the soft start. The effect time is zero here.
    const T0: u64 = TIME_WRAP_MS;

    /// Three pixels at 0 mm, 300 mm and 900 mm. The second one gives
    /// a different hue for the scale 500 and for the scale 1000.
    fn engine_with(store: FakeStore) -> TestEngine {
        let positions = [
            PixelPos::new(0, 0, 0),
            PixelPos::new(0, 0, 300),
            PixelPos::new(0, 0, 900),
        ];
        let mut engine = Engine::new(FakeSink::default(), store, &positions);
        let config = Config {
            pixel_count: 3,
            ..Config::default()
        };
        engine.set_config(config).unwrap();
        engine.on = true;
        engine
    }

    fn engine() -> TestEngine {
        engine_with(FakeStore::default())
    }

    fn frame_of(engine: &mut TestEngine, effect: &str, lines: &[&str]) -> [Rgb; 3] {
        engine
            .execute_line(&std::format!("effect {effect}"))
            .unwrap();
        for line in lines {
            engine.execute_line(line).unwrap();
        }
        engine.tick(T0);
        engine.frame().pixels().try_into().unwrap()
    }

    #[test]
    fn a_new_scale_changes_the_frame_of_rainbow_height() {
        let wide = frame_of(&mut engine(), "rainbow_height", &["scale 1000"]);
        let narrow = frame_of(&mut engine(), "rainbow_height", &["scale 500"]);
        assert_ne!(wide, narrow);
        assert_eq!(wide[0], narrow[0]);
    }

    /// Return the `sparkle` frame of 100 pixels for this seed. One pixel in 16
    /// is lit, so 3 pixels are not enough to see a new seed.
    fn sparkle_frame(seed: u32) -> std::vec::Vec<Rgb> {
        let positions: std::vec::Vec<PixelPos> =
            (0..100).map(|i| PixelPos::new(i * 10, 0, i * 20)).collect();
        let mut engine = Engine::new(FakeSink::default(), FakeStore::default(), &positions);
        let config = Config {
            pixel_count: 100,
            ..Config::default()
        };
        engine.set_config(config).unwrap();
        engine.on = true;
        for line in ["effect sparkle", "color a ffffff", "color b 000000"] {
            engine.execute_line(line).unwrap();
        }
        engine.execute_line(&std::format!("seed {seed}")).unwrap();
        engine.tick(T0);
        engine.frame().pixels().to_vec()
    }

    #[test]
    fn a_new_seed_changes_the_frame_of_sparkle() {
        assert_eq!(sparkle_frame(0), sparkle_frame(0));
        assert_ne!(sparkle_frame(7), sparkle_frame(0));
    }

    #[test]
    fn a_palette_sets_both_colours_and_a_colour_makes_it_custom() {
        let mut engine = engine();
        engine.execute_line("palette ice").unwrap();
        let ice = find_palette("ice").unwrap();
        let status = engine.status();
        assert_eq!((status.color_a, status.color_b), (ice.color_a, ice.color_b));
        assert_eq!(status.palette, "ice");
        engine.execute_line("color a ff0000").unwrap();
        let status = engine.status();
        assert_eq!(status.palette, "custom");
        assert_eq!(status.color_a, Rgb::new(255, 0, 0));
        assert_eq!(status.color_b, ice.color_b);
    }

    #[test]
    fn palette_custom_keeps_the_colours() {
        let mut engine = engine();
        engine.execute_line("palette warm").unwrap();
        engine.execute_line("palette custom").unwrap();
        let warm = find_palette("warm").unwrap();
        assert_eq!(engine.status().color_a, warm.color_a);
        assert_eq!(engine.status().palette, "custom");
    }

    #[test]
    fn the_status_text_ends_with_the_look() {
        let mut engine = engine();
        engine.execute_line("scale 500").unwrap();
        engine.execute_line("seed 7").unwrap();
        engine.execute_line("palette gold").unwrap();
        let Ok(Reply::Status(status)) = engine.execute_line("status") else {
            panic!("no status");
        };
        assert!(
            status
                .to_string()
                .ends_with(" scale=500 seed=7 palette=gold prog=none remote=off")
        );
    }

    #[test]
    fn the_look_survives_a_restart() {
        let mut engine = engine();
        engine.execute_line("scale 750").unwrap();
        engine.execute_line("seed 99").unwrap();
        engine.execute_line("palette candy").unwrap();
        let store = FakeStore {
            entries: engine.store.entries.clone(),
            ..FakeStore::default()
        };
        let restarted = engine_with(store);
        assert_eq!(restarted.look(), engine.look());
        let candy = find_palette("candy").unwrap();
        assert_eq!(restarted.status().color_a, candy.color_a);
        assert_eq!(restarted.params.scale, 750.0);
        assert_eq!(restarted.params.seed, 99);
    }

    #[test]
    fn a_damaged_record_gives_the_default_look() {
        let mut engine = engine();
        engine.execute_line("scale 750").unwrap();
        let mut entries = engine.store.entries.clone();
        entries.get_mut(LOOK_KEY).unwrap()[3] ^= 0x40;
        let restarted = engine_with(FakeStore {
            entries,
            ..FakeStore::default()
        });
        assert_eq!(restarted.look(), &Look::default());
        assert_eq!(restarted.params.scale, 1000.0);
    }

    #[test]
    fn a_command_that_changes_nothing_does_not_write_the_store() {
        let mut engine = engine();
        engine.execute_line("color a ff0000").unwrap();
        engine.execute_line("scale 1000").unwrap();
        assert!(!engine.store.entries.contains_key(LOOK_KEY));
        engine.execute_line("scale 1001").unwrap();
        assert_eq!(load_look(&engine.store).scale_mm, 1001);
    }

    #[test]
    fn a_colour_change_after_a_palette_saves_custom() {
        let mut engine = engine();
        engine.execute_line("palette ice").unwrap();
        engine.execute_line("color b 123456").unwrap();
        assert_eq!(load_look(&engine.store).palette, None);
    }

    #[test]
    fn a_failed_save_gives_store_failed_and_keeps_the_change() {
        let store = FakeStore {
            fail: true,
            ..FakeStore::default()
        };
        let mut engine = Engine::new(FakeSink::default(), store, &[]);
        assert_eq!(engine.execute_line("seed 5"), Err(ParseError::StoreFailed));
        assert_eq!(engine.status().seed, 5);
    }

    #[test]
    fn other_commands_are_not_look_commands() {
        assert!(engine().apply_look(Command::On).is_none());
    }

    #[test]
    fn the_text_has_a_default_and_survives_a_restart() {
        let mut engine = engine();
        assert_eq!(engine.params.text.as_str(), "Wesołych Świąt 🎄");
        engine.execute_line("text Dobry wieczór").unwrap();
        assert_eq!(engine.status().text.as_str(), "Dobry wieczór");
        let store = FakeStore {
            entries: engine.store.entries.clone(),
            ..FakeStore::default()
        };
        assert_eq!(engine_with(store).params.text.as_str(), "Dobry wieczór");
    }

    #[test]
    fn a_damaged_text_record_gives_the_default_text() {
        let mut engine = engine();
        engine.execute_line("text Dobry wieczór").unwrap();
        let mut entries = engine.store.entries.clone();
        entries.get_mut("text").unwrap()[3] ^= 0xFF;
        let restarted = engine_with(FakeStore {
            entries,
            ..FakeStore::default()
        });
        assert_eq!(restarted.params.text.as_str(), "Wesołych Świąt 🎄");
    }

    #[test]
    fn the_same_text_does_not_write_the_flash_and_a_failed_save_keeps_the_text() {
        let mut engine = engine();
        engine.store.fail = true;
        assert_eq!(
            engine.execute_line("text Wesołych Świąt 🎄"),
            Ok(Reply::Done)
        );
        assert_eq!(
            engine.execute_line("text Hej"),
            Err(ParseError::StoreFailed)
        );
        assert_eq!(engine.status().text.as_str(), "Hej");
    }

    #[test]
    fn the_text_effect_shows_the_text_of_the_command() {
        // The pixels are on the front of the tree (negative Y).
        let positions = [
            PixelPos::new(0, -100, 300),
            PixelPos::new(0, -100, 600),
            PixelPos::new(0, -100, 900),
        ];
        let mut engine = Engine::new(FakeSink::default(), FakeStore::default(), &positions);
        let config = Config {
            pixel_count: 3,
            ..Config::default()
        };
        engine.set_config(config).unwrap();
        engine.on = true;
        engine.execute_line("effect text").unwrap();
        engine.execute_line("speed 0").unwrap();
        engine.execute_line("text I").unwrap();
        engine.tick(T0);
        let one: std::vec::Vec<Rgb> = engine.frame().pixels().to_vec();
        engine.execute_line("text L").unwrap();
        engine.tick(T0);
        assert_ne!(engine.frame().pixels(), one.as_slice());
        assert!(one.iter().any(|c| *c != Rgb::BLACK));
    }

    #[test]
    fn the_layout_has_a_default_and_survives_a_restart() {
        let mut engine = engine();
        assert_eq!(engine.params.layout, Layout::default());
        for line in [
            "textmode scroll",
            "textpos -50 70",
            "textdir 90",
            "textspin on",
        ] {
            engine.execute_line(line).unwrap();
        }
        let restarted = engine_with(FakeStore {
            entries: engine.store.entries.clone(),
            ..FakeStore::default()
        });
        let layout = restarted.params.layout;
        assert_eq!(layout.mode, TextMode::Scroll);
        assert_eq!((layout.x_mm, layout.z_mm, layout.dir_deg), (-50, 70, 90));
        assert!(layout.spin);
        assert_eq!(restarted.status().layout, layout);
    }

    #[test]
    fn a_damaged_layout_record_gives_the_default_layout() {
        let mut engine = engine();
        engine.execute_line("textmode scroll").unwrap();
        let mut entries = engine.store.entries.clone();
        entries.get_mut("layout").unwrap()[4] ^= 0xFF;
        let restarted = engine_with(FakeStore {
            entries,
            ..FakeStore::default()
        });
        assert_eq!(restarted.params.layout, Layout::default());
    }

    #[test]
    fn the_same_layout_does_not_write_the_flash_and_a_failed_save_keeps_the_layout() {
        let mut engine = engine();
        engine.store.fail = true;
        assert_eq!(engine.execute_line("textmode letters"), Ok(Reply::Done));
        assert_eq!(
            engine.execute_line("textmode scroll"),
            Err(ParseError::StoreFailed)
        );
        assert_eq!(engine.status().layout.mode, TextMode::Scroll);
    }
}
