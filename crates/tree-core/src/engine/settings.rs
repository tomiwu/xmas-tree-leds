//! The setting commands: pixel count, colour order, data speed, current limit,
//! "forget map" and "forget Wi-Fi". They change the `Config` or the saved data.

use super::Engine;
use crate::command::{Command, ParseError};
use crate::map::{clear_map, default_positions};
use crate::net::{CREDENTIALS_KEY, Credentials, save_credentials};
use crate::ports::{KvStore, PixelSink};

impl<S: PixelSink, K: KvStore> Engine<S, K> {
    /// Do a setting command. Return `None` when the command is not a setting.
    pub(super) fn apply_setting(&mut self, command: Command) -> Option<Result<(), ParseError>> {
        match command {
            Command::Pixels(count) => Some(self.set_pixels(count)),
            Command::Schedule(schedule) => Some(self.set_schedule(schedule)),
            Command::ForgetMap => Some(self.clear_map().map_err(Into::into)),
            Command::ForgetWifi => Some(self.forget_wifi()),
            other => self.apply_wire_setting(other),
        }
    }

    fn apply_wire_setting(&mut self, command: Command) -> Option<Result<(), ParseError>> {
        match command {
            Command::Order(order) => Some(self.change_config(|c| c.color_order = order)),
            Command::Data(speed) => Some(self.change_config(|c| c.data_speed = speed)),
            Command::Current(ma) => Some(self.change_config(|c| c.current_limit_ma = ma)),
            other => self.apply_switch_setting(other),
        }
    }

    fn apply_switch_setting(&mut self, command: Command) -> Option<Result<(), ParseError>> {
        match command {
            Command::Wifi(credentials) => Some(self.set_wifi(credentials)),
            Command::Captive(on) => Some(self.change_config(|c| c.captive_portal = on)),
            Command::SnakeWalls(on) => Some(self.change_config(|c| c.snake_walls = on)),
            other => self.apply_text_setting(other),
        }
    }

    fn apply_text_setting(&mut self, command: Command) -> Option<Result<(), ParseError>> {
        match command {
            Command::Text(text) => Some(self.set_text(text)),
            Command::TextLayout(change) => Some(self.set_layout(change)),
            other => self.apply_look(other),
        }
    }

    /// Change the `Config` and save it. When the save fails, the change stays
    /// active until the next restart.
    fn change_config(&mut self, change: impl FnOnce(&mut crate::Config)) -> Result<(), ParseError> {
        change(&mut self.config);
        Ok(self.save_config()?)
    }

    /// Use a new pixel count. A new count deletes the saved map, because the
    /// map has one position for each pixel. The same count changes nothing.
    fn set_pixels(&mut self, count: u16) -> Result<(), ParseError> {
        if count == self.config.pixel_count {
            return Ok(());
        }
        let mut config = self.config.clone();
        config.pixel_count = count;
        self.set_config(config)
            .map_err(|_| ParseError::OutOfRange)?;
        self.positions = default_positions(count);
        self.save_config()?;
        Ok(clear_map(&mut self.store)?)
    }

    /// Delete the saved Wi-Fi data. The caller restarts the controller (see
    /// `take_restart_request`). It then makes the hotspot.
    fn forget_wifi(&mut self) -> Result<(), ParseError> {
        self.store.remove(CREDENTIALS_KEY)?;
        self.restart_pending = true;
        Ok(())
    }

    /// Save the home Wi-Fi data. The caller restarts the controller (see
    /// `take_restart_request`). It then tries to join the network.
    fn set_wifi(&mut self, credentials: Credentials) -> Result<(), ParseError> {
        save_credentials(&mut self.store, &credentials)?;
        self.restart_pending = true;
        Ok(())
    }

    /// Return true once after a command that needs a restart of the controller.
    pub fn take_restart_request(&mut self) -> bool {
        core::mem::take(&mut self.restart_pending)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Config, DataSpeed};
    use crate::frame::PixelPos;
    use crate::map::{MAP_KEY, load_positions};
    use crate::order::ColorOrder;
    use crate::storage::{decode_config, encode_positions, positions_len};
    use crate::testing::{FakeSink, FakeStore};

    type TestEngine = Engine<FakeSink, FakeStore>;

    fn map_record(count: usize) -> std::vec::Vec<u8> {
        let positions: std::vec::Vec<PixelPos> =
            (0..count as i16).map(|i| PixelPos::new(i, i, i)).collect();
        let mut buf = std::vec![0u8; positions_len(count)];
        encode_positions(&positions, &mut buf).unwrap();
        buf
    }

    /// An engine with 3 pixels and a saved map.
    fn engine() -> TestEngine {
        let mut engine = Engine::new(FakeSink::default(), FakeStore::default(), &[]);
        let config = Config {
            pixel_count: 3,
            ..Config::default()
        };
        engine.set_config(config).unwrap();
        engine.on = true;
        engine.save_map(&map_record(3)).unwrap();
        engine
    }

    fn saved_config(engine: &TestEngine) -> Config {
        decode_config(&engine.store.entries["config"]).unwrap()
    }

    #[test]
    fn a_new_pixel_count_resizes_the_frame_and_deletes_the_map() {
        let mut engine = engine();
        assert_eq!(
            engine.execute_line("pixels 5"),
            Ok(super::super::Reply::Done)
        );
        engine.tick(200_000);
        assert_eq!(engine.frame().pixels().len(), 5);
        assert_eq!(engine.config().pixel_count, 5);
        assert_eq!(saved_config(&engine).pixel_count, 5);
        assert!(!engine.store.entries.contains_key(MAP_KEY));
        assert_eq!(engine.positions(), default_positions(5));
        assert_eq!(load_positions(&engine.store, 5), default_positions(5));
    }

    #[test]
    fn the_same_pixel_count_keeps_the_map() {
        let mut engine = engine();
        engine.execute_line("pixels 3").unwrap();
        assert!(engine.store.entries.contains_key(MAP_KEY));
        assert_eq!(engine.positions()[2], PixelPos::new(2, 2, 2));
    }

    #[test]
    fn a_pixel_count_above_the_maximum_is_refused() {
        let mut engine = engine();
        assert_eq!(
            engine.execute(Command::Pixels(1025)),
            Err(ParseError::OutOfRange)
        );
        assert_eq!(engine.config().pixel_count, 3);
        assert!(engine.store.entries.contains_key(MAP_KEY));
    }

    #[test]
    fn the_wire_settings_change_the_config_and_are_saved() {
        let mut engine = engine();
        for line in ["order grb", "data 400", "current 3500", "captive off"] {
            engine.execute_line(line).unwrap();
        }
        let expected = (ColorOrder::Grb, DataSpeed::Khz400, 3500);
        for config in [engine.config().clone(), saved_config(&engine)] {
            let found = (
                config.color_order,
                config.data_speed,
                config.current_limit_ma,
            );
            assert_eq!(found, expected);
        }
        assert!(!engine.config().captive_portal);
        assert!(!saved_config(&engine).captive_portal);
        assert!(engine.store.entries.contains_key(MAP_KEY));
    }

    #[test]
    fn the_walls_setting_is_saved_and_restart_safe() {
        let mut engine = engine();
        assert!(!engine.config().snake_walls);
        engine.execute_line("game snake walls on").unwrap();
        assert!(engine.config().snake_walls);
        assert!(saved_config(&engine).snake_walls);
        engine.execute_line("game snake walls off").unwrap();
        assert!(!saved_config(&engine).snake_walls);
    }

    #[test]
    fn forget_map_uses_the_spiral() {
        let mut engine = engine();
        engine.execute_line("forget map").unwrap();
        assert!(!engine.store.entries.contains_key(MAP_KEY));
        assert_eq!(engine.positions(), default_positions(3));
    }

    #[test]
    fn forget_wifi_deletes_the_credentials_and_asks_for_a_restart() {
        let mut engine = engine();
        engine
            .store
            .entries
            .insert(CREDENTIALS_KEY.into(), std::vec![1]);
        assert!(!engine.take_restart_request());
        engine.execute_line("forget wifi").unwrap();
        assert!(!engine.store.entries.contains_key(CREDENTIALS_KEY));
        assert!(engine.take_restart_request());
        assert!(!engine.take_restart_request());
    }

    #[test]
    fn a_store_failure_is_reported() {
        for line in [
            "pixels 5",
            "order bgr",
            "data 400",
            "current 900",
            "captive off",
            "game snake walls on",
            "forget map",
            "forget wifi",
        ] {
            let mut engine = engine();
            engine.store.fail = true;
            assert_eq!(
                engine.execute_line(line),
                Err(ParseError::StoreFailed),
                "{line}"
            );
        }
    }

    #[test]
    fn a_failed_forget_wifi_does_not_restart() {
        let mut engine = engine();
        engine.store.fail = true;
        engine.execute_line("forget wifi").unwrap_err();
        assert!(!engine.take_restart_request());
    }

    #[test]
    fn wifi_saves_the_credentials_and_asks_for_a_restart() {
        let mut engine = engine();
        assert!(!engine.take_restart_request());
        engine.execute_line("wifi IoT secret pass").unwrap();
        let saved = crate::net::load_credentials(&engine.store).unwrap();
        assert_eq!((saved.ssid(), saved.password()), ("IoT", "secret pass"));
        assert!(engine.take_restart_request());
        assert!(!engine.take_restart_request());
    }

    #[test]
    fn a_failed_wifi_does_not_restart_and_a_bad_wifi_saves_nothing() {
        let mut engine = engine();
        engine.store.fail = true;
        assert_eq!(
            engine.execute_line("wifi IoT secret-pass"),
            Err(ParseError::StoreFailed)
        );
        assert!(!engine.take_restart_request());
        engine.store.fail = false;
        assert_eq!(
            engine.execute_line("wifi IoT short"),
            Err(ParseError::BadPassword)
        );
        assert!(!engine.store.entries.contains_key(CREDENTIALS_KEY));
        assert!(!engine.take_restart_request());
    }
}
