//! The engine: it holds the state and renders one frame for each tick.

use core::fmt;

use crate::auth::{Auth, AuthError};
use crate::color::Rgb;
use crate::command::{Command, ParseError};
use crate::config::Config;
use crate::effect::{EFFECTS, Effect, Params, find_effect, next_effect, render};
use crate::frame::{Frame, FrameError, MAX_PIXELS, PixelPos};
use crate::game::{Game, GameKind, GamePhase};
use crate::layout::{Layout, load_layout};
use crate::look::{Look, load_look};
use crate::map::{MapError, clear_map, default_positions, load_positions, save_map};
use crate::net_info::NetInfo;
use crate::notes::Notes;
use crate::playlist::Playlist;
use crate::ports::{KvStore, PixelSink, StoreError};
use crate::power::{effective_percent, limit_power};
use crate::prog_run::{ProgStatus, Programs};
use crate::remote_state::RemoteState;
use crate::scan::{Scan, ScanPhase, fill_frame};
use crate::schedule::{Schedule, ScheduleStatus, load_schedule};
use crate::show::{Show, ShowSaver, effect_name, load_show, save_show};
use crate::speed::speed_from_percent;
use crate::spiral::Positions;
use crate::storage::{CONFIG_LEN, decode_config, encode_config};
use crate::text::{Text, load_text};

mod look;
mod prog;
mod remote;
mod schedule;
mod settings;

/// The key of the saved `Config` in the `KvStore`.
pub const CONFIG_KEY: &str = "config";

/// The default slider position. It gives 0.25 cycles each second (`speed_from_percent`).
const DEFAULT_SPEED: u8 = 70;

/// The estimated current of one channel at value 255, in milliamperes. This is
/// an estimate for a WS2811 pixel. Tomasz measures the real value in issue 31.
const MA_PER_CHANNEL_FULL: u16 = 20;

/// The engine wraps the time at this period. At each slider position, an
/// effect does a whole number of cycles in the period (`speed_from_percent`),
/// thus the wrap gives no jump. A small time keeps the `f32` precision high.
/// Without the wrap, the time step becomes more than one frame after some days.
const TIME_WRAP_MS: u64 = 100_000;

/// The state that the `status` command shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Status {
    pub on: bool,
    pub effect: &'static str,
    pub brightness: u8,
    pub speed: u8,
    pub color_a: Rgb,
    pub color_b: Rgb,
    pub scanning: bool,
    /// The seconds between two effect changes. `None` means the playlist is off.
    pub auto: Option<u16>,
    /// The phase of the scan. The pixel index is in `ScanPhase::Pixel`.
    pub scan: ScanPhase,
    pub game: GamePhase,
    /// The game that runs. `None` means no game runs.
    pub play: Option<GameKind>,
    /// The lives of the Breakout game. It is 0 when Breakout does not run.
    pub lives: u8,
    /// The Snake walls setting.
    pub walls: bool,
    /// The score of the game that runs. It is 0 when no game runs.
    pub score: u16,
    /// The daily schedule. It says when the tree has no time source.
    pub schedule: ScheduleStatus,
    /// The length of the spatial pattern in millimetres.
    pub scale_mm: u16,
    /// The seed of the random effects.
    pub seed: u32,
    /// The palette name, or `custom`.
    pub palette: &'static str,
    /// The state of the saved program.
    pub program: ProgStatus,
    /// The state of the remote link.
    pub remote: RemoteState,
    /// The text of the text effects.
    pub text: Text,
    /// The place and the motion of the text.
    pub layout: Layout,
}

fn on_off(flag: bool) -> &'static str {
    if flag { "on" } else { "off" }
}

pub(crate) fn hex(c: Rgb) -> impl fmt::Display {
    struct Hex(Rgb);
    impl fmt::Display for Hex {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            write!(f, "{:02x}{:02x}{:02x}", self.0.r, self.0.g, self.0.b)
        }
    }
    Hex(c)
}

/// The text of the playlist interval: the seconds or `off`.
struct Auto(Option<u16>);

impl fmt::Display for Auto {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            Some(seconds) => write!(f, "{seconds}"),
            None => f.write_str("off"),
        }
    }
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "power={} effect={} brightness={} speed={} a={} b={} auto={} scan={} game={} score={} schedule={} walls={} scale={} seed={} palette={} prog={} remote={}",
            on_off(self.on),
            self.effect,
            self.brightness,
            self.speed,
            hex(self.color_a),
            hex(self.color_b),
            Auto(self.auto),
            self.scan,
            self.game,
            self.score,
            self.schedule,
            on_off(self.walls),
            self.scale_mm,
            self.seed,
            self.palette,
            self.program,
            self.remote,
        )
    }
}

/// The answer to a command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reply {
    /// The engine did the command.
    Done,
    /// The answer to `status`.
    Status(Status),
}

/// Return `true` for a command that does not end a running game.
fn keeps_game(command: Command) -> bool {
    matches!(
        command,
        Command::On
            | Command::Off
            | Command::Brightness(_)
            | Command::GameStart(_)
            | Command::GameTurn(_)
            | Command::PaddleHold(_)
            | Command::PaddleRelease
            | Command::GameStop
            | Command::SnakeWalls(_)
    )
}

/// Return `c` with all channels scaled to `percent` of their value.
fn scale(c: Rgb, percent: u8) -> Rgb {
    let part = |v: u8| (u16::from(v) * u16::from(percent) / 100) as u8;
    Rgb::new(part(c.r), part(c.g), part(c.b))
}

/// Return the effect time in seconds for `now_ms`, wrapped at `TIME_WRAP_MS`.
fn effect_seconds(now_ms: u64) -> f32 {
    (now_ms % TIME_WRAP_MS) as f32 / 1000.0
}

/// Read the saved `Config`. A missing or damaged record gives the default.
fn load_config<K: KvStore>(store: &K) -> Config {
    let mut buf = [0u8; CONFIG_LEN];
    store
        .get(CONFIG_KEY, &mut buf)
        .and_then(|len| buf.get(..len))
        .and_then(|bytes| decode_config(bytes).ok())
        .unwrap_or_default()
}

/// The engine holds the state of the tree and the ports.
pub struct Engine<S: PixelSink, K: KvStore> {
    sink: S,
    store: K,
    config: Config,
    positions: Positions,
    frame: Frame,
    effect: &'static Effect,
    params: Params,
    look: Look,
    on: bool,
    brightness: u8,
    speed: u8,
    scan: Scan,
    game: Game,
    playlist: Playlist,
    notes: Notes,
    auth: Auth,
    schedule: Option<Schedule>,
    /// True when the last wall-clock reading had a time.
    time_known: bool,
    /// The state that the schedule asked for at the last reading. A new
    /// reading changes `on` only when this state changes.
    scheduled_on: Option<bool>,
    now_ms: u64,
    restart_pending: bool,
    /// The state that the remote task wrote last.
    remote: RemoteState,
    /// The Wi-Fi state and the station IP address that the main loop wrote last.
    network: NetInfo,
    /// The saved programs of the program language.
    programs: Programs,
    /// The delayed save of the show.
    saver: ShowSaver,
    /// The reset reason and the boot count that the firmware set.
    boot: BootInfo,
}

/// The reset reason and the boot count of the board. The firmware sets them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BootInfo {
    /// The name of the reset reason, for example `poweron` or `brownout`.
    pub reset: &'static str,
    /// The number of boots, this boot included.
    pub boots: u32,
}

impl Default for BootInfo {
    fn default() -> Self {
        Self {
            reset: "unknown",
            boots: 0,
        }
    }
}

impl<S: PixelSink, K: KvStore> Engine<S, K> {
    /// Make an engine. It loads the `Config` from `store`. It uses at most
    /// `MAX_PIXELS` of `positions`.
    pub fn new(sink: S, mut store: K, positions: &[PixelPos]) -> Self {
        let config = load_config(&store);
        let auth = Auth::load(&store);
        let schedule = load_schedule(&store);
        let look = load_look(&store);
        let frame = Frame::new(usize::from(config.pixel_count)).unwrap_or_default();
        let programs = Programs::load(&mut store, 0);
        let mut engine = Self {
            sink,
            store,
            config,
            positions: Positions::default(),
            frame,
            effect: &EFFECTS[0],
            params: Params::default(),
            look,
            on: true,
            brightness: 100,
            speed: DEFAULT_SPEED,
            scan: Scan::default(),
            game: Game::default(),
            playlist: Playlist::default(),
            notes: Notes::default(),
            auth,
            schedule,
            time_known: false,
            scheduled_on: None,
            now_ms: 0,
            restart_pending: false,
            remote: RemoteState::default(),
            network: NetInfo::default(),
            programs,
            saver: ShowSaver::new(Show::boot_default()),
            boot: BootInfo::default(),
        };
        engine
            .positions
            .extend(positions.iter().copied().take(MAX_PIXELS));
        engine.params.text = load_text(&engine.store);
        engine.params.layout = load_layout(&engine.store);
        engine.set_speed(DEFAULT_SPEED);
        engine.sync_look();
        engine.restore_show();
        engine.saver = ShowSaver::new(engine.current_show());
        engine
    }

    /// Make an engine for the boot. It loads the `Config` and the positions from
    /// `store`. A missing or damaged record gives the default `Config` or the
    /// computed spiral.
    pub fn from_store(sink: S, store: K) -> Self {
        let count = load_config(&store).pixel_count;
        let positions = load_positions(&store, count);
        Self::new(sink, store, &positions)
    }

    /// Return the store. Tests use it to read and break the saved data.
    #[cfg(test)]
    pub(crate) fn store_mut(&mut self) -> &mut K {
        &mut self.store
    }

    /// Return the API tokens.
    pub fn auth(&self) -> &Auth {
        &self.auth
    }

    /// Set the token of the build. An empty text means no token.
    pub fn set_default_token(&mut self, text: &str) -> Result<(), AuthError> {
        self.auth.set_default(text)
    }

    /// Save the token of the page. An empty text deletes the saved token.
    pub fn set_token(&mut self, text: &str) -> Result<(), AuthError> {
        self.auth.set_saved(&mut self.store, text)
    }

    /// Return the pixel positions.
    pub fn positions(&self) -> &[PixelPos] {
        &self.positions
    }

    /// Check a map record, save it and use its positions.
    /// The record must have one position for each pixel.
    pub fn save_map(&mut self, bytes: &[u8]) -> Result<(), MapError> {
        self.positions = save_map(&mut self.store, bytes, self.config.pixel_count)?;
        Ok(())
    }

    /// Delete the saved map and use the computed spiral.
    pub fn clear_map(&mut self) -> Result<(), StoreError> {
        clear_map(&mut self.store)?;
        self.positions = default_positions(self.config.pixel_count);
        Ok(())
    }

    /// Return the time of the last `tick` in milliseconds since the boot. It is 0
    /// before the first tick.
    pub fn now_ms(&self) -> u64 {
        self.now_ms
    }

    /// Return the current `Config`.
    pub fn config(&self) -> &Config {
        &self.config
    }

    /// Use a new `Config`. The frame gets the new pixel count.
    pub fn set_config(&mut self, config: Config) -> Result<(), FrameError> {
        self.frame = Frame::new(usize::from(config.pixel_count))?;
        self.config = config;
        Ok(())
    }

    /// Save the current `Config` in the `KvStore`.
    pub fn save_config(&mut self) -> Result<(), StoreError> {
        let mut buf = [0u8; CONFIG_LEN];
        let len = encode_config(&self.config, &mut buf).map_err(|_| StoreError::Io)?;
        self.store.set(CONFIG_KEY, &buf[..len])
    }

    /// Return the last rendered frame. The API reads it for `/api/frame`.
    pub fn frame(&self) -> &Frame {
        &self.frame
    }

    /// Return the sink. Tests use it to read the frames.
    pub fn sink(&self) -> &S {
        &self.sink
    }

    /// Return the sink for writing. The render task sets the wire settings with it.
    pub fn sink_mut(&mut self) -> &mut S {
        &mut self.sink
    }

    /// Return the state for the `status` command.
    pub fn status(&self) -> Status {
        Status {
            on: self.on,
            effect: self.effect.name,
            brightness: self.brightness,
            speed: self.speed,
            color_a: self.params.color_a,
            color_b: self.params.color_b,
            scanning: self.scan.is_active(),
            auto: self.playlist.seconds(),
            scan: self.scan.phase(),
            game: self.game.phase(),
            play: self.game.kind(),
            lives: self.game.lives(),
            walls: self.config.snake_walls,
            score: self.game.score(),
            schedule: ScheduleStatus::new(self.schedule, self.time_known),
            scale_mm: self.look.scale_mm,
            seed: self.look.seed,
            palette: self.look.palette_name(),
            program: self.programs.status(),
            remote: self.remote,
            text: self.params.text,
            layout: self.params.layout,
        }
    }

    fn set_speed(&mut self, percent: u8) {
        self.speed = percent.min(100);
        self.params.speed = speed_from_percent(self.speed);
    }

    fn set_effect(&mut self, name: &str) -> Result<(), ParseError> {
        self.effect = find_effect(name).ok_or(ParseError::UnknownEffect)?;
        self.programs.stop();
        self.playlist.restart(self.now_ms);
        Ok(())
    }

    /// Do one command. Return the reply.
    pub fn execute(&mut self, command: Command) -> Result<Reply, ParseError> {
        if let Command::Note(note) = command {
            self.notes.add(note, self.now_ms);
            return Ok(Reply::Done);
        }
        if command == Command::Status {
            return Ok(Reply::Status(self.shown_status()));
        }
        self.scan.stop();
        if !keeps_game(command) {
            self.game.stop();
        }
        self.apply(command)?;
        Ok(Reply::Done)
    }

    fn apply(&mut self, command: Command) -> Result<(), ParseError> {
        if let Command::Effect(name) = command {
            return self.set_effect(name);
        }
        if let Some(result) = self.apply_setting(command) {
            return result;
        }
        self.apply_value(command);
        Ok(())
    }

    fn apply_value(&mut self, command: Command) {
        match command {
            Command::Brightness(p) => self.brightness = p.min(100),
            Command::Speed(p) => self.set_speed(p),
            other => self.apply_flag(other),
        }
    }

    fn apply_flag(&mut self, command: Command) {
        match command {
            Command::On => self.on = true,
            Command::Off => self.on = false,
            Command::ScanStart(slot_ms) => self.start_scan(slot_ms),
            Command::Auto(seconds) => self.playlist.set(seconds, self.now_ms),
            other => self.apply_game(other),
        }
    }

    fn apply_game(&mut self, command: Command) {
        match command {
            Command::GameStart(kind) => {
                self.game.start(kind, &self.positions, self.now_ms);
            }
            Command::GameStop => self.game.stop(),
            other => self.apply_control(other),
        }
    }

    /// Do a command for the controls of a running game.
    fn apply_control(&mut self, command: Command) {
        match command {
            Command::GameTurn(dir) => self.game.turn(dir),
            Command::PaddleHold(dir) => self.game.hold(dir, self.now_ms),
            Command::PaddleRelease => self.game.release(),
            _ => {}
        }
    }

    fn start_scan(&mut self, slot_ms: Option<u16>) {
        self.scan
            .start(self.now_ms, slot_ms, self.config.pixel_count);
    }

    /// Parse one line of text and do the command.
    pub fn execute_line(&mut self, line: &str) -> Result<Reply, ParseError> {
        if let Some(command) = crate::command::parse_prog(line) {
            return self.execute_prog(command?);
        }
        self.execute(crate::command::parse(line)?)
    }

    /// Apply `brightness`, the cap and the soft start. Then apply the power
    /// limiter. `now_ms` is the time since the boot.
    fn limit_output(&mut self, brightness: u8, now_ms: u64) {
        let percent = effective_percent(brightness, self.config.brightness_cap, now_ms);
        for pixel in self.frame.pixels_mut() {
            *pixel = scale(*pixel, percent);
        }
        limit_power(
            &mut self.frame,
            MA_PER_CHANNEL_FULL,
            self.config.current_limit_ma,
        );
    }

    /// Render one frame for the time `now_ms` and send it to the sink. The time
    /// is the number of milliseconds since the boot. The soft start uses it.
    pub fn tick(&mut self, now_ms: u64) {
        self.now_ms = now_ms;
        self.game.tick(now_ms, self.config.snake_walls);
        if self.playlist.poll(now_ms) {
            self.effect = next_effect(self.effect);
        }
        match self.scan.tick(now_ms) {
            ScanPhase::Idle => self.render_effect(now_ms),
            phase => self.render_scan(phase, now_ms),
        }
        self.sink.write_frame(&self.frame);
        self.save_show_if_due(now_ms);
    }

    /// Return the show of the tree now.
    fn current_show(&self) -> Show {
        let (effect, effect_len) = effect_name(self.effect.name);
        Show {
            effect,
            effect_len,
            program: self.programs.is_active(),
            speed: self.speed,
            brightness: self.brightness,
            on: self.on,
            color_a: self.params.color_a,
            color_b: self.params.color_b,
        }
    }

    /// Restore the saved show at the boot. Without a saved show, the tree
    /// starts off, so the boot does not light all LEDs white.
    fn restore_show(&mut self) {
        let Some(show) = load_show(&self.store) else {
            self.on = false;
            return;
        };
        if let Some(effect) = find_effect(show.effect_name()) {
            self.effect = effect;
        }
        if !show.program {
            self.programs.stop();
        }
        self.brightness = show.brightness;
        self.on = show.on;
        self.set_speed(show.speed);
        if self.look.palette.is_none() {
            self.params.color_a = show.color_a;
            self.params.color_b = show.color_b;
        }
    }

    /// Save the show when the delayed save is due. A failed save tries again later.
    fn save_show_if_due(&mut self, now_ms: u64) {
        let current = self.current_show();
        let Some(show) = self.saver.poll(current, now_ms) else {
            return;
        };
        if save_show(&mut self.store, &show).is_ok() {
            self.saver.mark_saved(show);
        } else {
            self.saver.mark_failed(now_ms);
        }
    }

    /// Save the show now if it changed. The firmware calls this before a planned restart.
    pub fn save_show_now(&mut self) {
        let current = self.current_show();
        if self.saver.differs_from_saved(current) && save_show(&mut self.store, &current).is_ok() {
            self.saver.mark_saved(current);
        }
    }

    /// Set the reset reason and the boot count for `/api/state`.
    pub fn set_boot_info(&mut self, boot: BootInfo) {
        self.boot = boot;
    }

    /// Return the reset reason and the boot count.
    pub fn boot_info(&self) -> BootInfo {
        self.boot
    }

    /// Render a scan phase. A flash ignores the user brightness. It obeys the
    /// brightness cap and the power limiter. The pixel level of
    /// the scan is low, thus it ignores all of them.
    fn render_scan(&mut self, phase: ScanPhase, now_ms: u64) {
        fill_frame(&mut self.frame, phase);
        if phase.is_flash() {
            self.limit_output(100, now_ms);
        }
    }

    fn render_effect(&mut self, now_ms: u64) {
        if !self.on {
            self.frame.fill(Rgb::BLACK);
            return;
        }
        if self.game.phase() != GamePhase::Off {
            self.game.draw(&mut self.frame);
        } else if !self.render_program(now_ms) {
            render(
                &mut self.frame,
                &self.positions,
                self.effect.func,
                effect_seconds(now_ms),
                &self.params,
            );
        }
        self.notes.draw(&mut self.frame, &self.positions, now_ms);
        self.limit_output(self.brightness, now_ms);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::power::estimate_ma;
    use crate::testing::{FakeSink, FakeStore};
    use proptest::prelude::*;

    /// A time after the soft start. The effect time is zero here.
    const T0: u64 = TIME_WRAP_MS;

    fn positions() -> [PixelPos; 3] {
        [
            PixelPos::new(0, 0, 0),
            PixelPos::new(0, 0, 500),
            PixelPos::new(0, 0, 900),
        ]
    }

    fn engine() -> Engine<FakeSink, FakeStore> {
        let mut engine = Engine::new(FakeSink::default(), FakeStore::default(), &positions());
        let config = Config {
            pixel_count: 3,
            ..Config::default()
        };
        engine.set_config(config).unwrap();
        engine.on = true;
        engine
    }

    fn last_frame(engine: &Engine<FakeSink, FakeStore>) -> &[Rgb] {
        engine.sink().frames.last().unwrap().pixels()
    }

    #[test]
    fn changing_the_effect_changes_the_frame() {
        let mut engine = engine();
        engine.execute_line("color a ff0000").unwrap();
        engine.tick(T0);
        assert_eq!(last_frame(&engine), [Rgb::new(255, 0, 0); 3]);
        engine.execute_line("effect rainbow_height").unwrap();
        engine.tick(T0);
        let rainbow = last_frame(&engine).to_vec();
        assert_eq!(rainbow[0], Rgb::new(255, 0, 0));
        assert_ne!(rainbow[1], rainbow[0]);
        assert_eq!(engine.sink().frames.len(), 2);
    }

    #[test]
    fn brightness_scales_and_off_gives_black() {
        let mut engine = engine();
        engine.execute_line("brightness 50").unwrap();
        engine.tick(T0);
        assert_eq!(last_frame(&engine), [Rgb::new(127, 127, 127); 3]);
        engine.execute_line("off").unwrap();
        engine.tick(T0 + 10);
        assert_eq!(last_frame(&engine), [Rgb::BLACK; 3]);
        engine.execute_line("on").unwrap();
        engine.tick(T0 + 20);
        assert_eq!(last_frame(&engine)[0], Rgb::new(127, 127, 127));
    }

    fn engine_with(config: Config) -> Engine<FakeSink, FakeStore> {
        let mut engine = engine();
        engine
            .set_config(Config {
                pixel_count: 3,
                ..config
            })
            .unwrap();
        engine
    }

    #[test]
    fn the_power_limiter_scales_the_frame_before_the_output() {
        let mut engine = engine_with(Config {
            current_limit_ma: 20,
            ..Config::default()
        });
        engine.tick(T0);
        let pixel = last_frame(&engine)[0];
        assert_eq!(pixel, Rgb::new(28, 28, 28));
        assert!(estimate_ma(engine.sink().frames.last().unwrap(), MA_PER_CHANNEL_FULL) <= 20);
    }

    #[test]
    fn the_brightness_cap_limits_the_user_brightness() {
        let mut engine = engine_with(Config {
            brightness_cap: 40,
            ..Config::default()
        });
        engine.tick(T0);
        assert_eq!(last_frame(&engine)[0], Rgb::new(102, 102, 102));
        engine.execute_line("brightness 20").unwrap();
        engine.tick(T0 + 10);
        assert_eq!(last_frame(&engine)[0], Rgb::new(51, 51, 51));
    }

    #[test]
    fn the_soft_start_raises_the_brightness_in_one_second() {
        let mut engine = engine();
        for now in [0, 500, 1000, 2000] {
            engine.tick(now);
        }
        let levels: std::vec::Vec<u8> = engine
            .sink()
            .frames
            .iter()
            .map(|f| f.pixels()[0].r)
            .collect();
        assert_eq!(levels, [0, 127, 255, 255]);
    }

    #[test]
    fn speed_changes_the_time_scale() {
        let mut engine = engine();
        engine.execute_line("effect rainbow_height").unwrap();
        engine.execute_line("speed 0").unwrap();
        engine.tick(T0);
        engine.tick(T0 + 5000);
        assert_eq!(engine.sink().frames[0], engine.sink().frames[1]);
        engine.execute_line("speed 100").unwrap();
        engine.tick(T0 + 250);
        assert_ne!(engine.sink().frames[2], engine.sink().frames[0]);
    }

    #[test]
    fn time_wrap_gives_no_jump() {
        let mut engine = engine();
        engine.execute_line("effect breathe").unwrap();
        engine.execute_line("speed 37").unwrap();
        engine.tick(1234);
        engine.tick(1234 + 7 * TIME_WRAP_MS);
        let frames = &engine.sink().frames;
        assert_eq!(frames[0], frames[1]);
    }

    #[test]
    fn frames_still_change_after_thirty_days() {
        let mut engine = engine();
        engine.execute_line("effect rainbow_height").unwrap();
        engine.execute_line("speed 100").unwrap();
        let start = 30 * 24 * 3600 * 1000;
        engine.tick(start);
        engine.tick(start + 20);
        let frames = &engine.sink().frames;
        assert_ne!(frames[0], frames[1]);
    }

    #[test]
    fn the_status_text_ends_with_the_remote_state() {
        let mut engine = engine();
        for state in [
            RemoteState::Off,
            RemoteState::Connecting,
            RemoteState::Connected,
            RemoteState::Offline,
        ] {
            engine.set_remote_state(state);
            let text = std::format!("{}", engine.status());
            assert!(text.ends_with(&std::format!(" prog=none remote={}", state.name())));
        }
    }

    #[test]
    fn status_shows_the_state() {
        let mut engine = engine();
        for line in [
            "effect breathe",
            "speed 40",
            "brightness 70",
            "color b 00ff10",
            "scan start",
        ] {
            assert_eq!(engine.execute_line(line), Ok(Reply::Done));
        }
        let Ok(Reply::Status(status)) = engine.execute_line("status") else {
            panic!("no status");
        };
        assert_eq!(
            std::format!("{status}"),
            "power=on effect=breathe brightness=70 speed=40 a=ffffff b=00ff10 auto=off scan=lead_off game=off score=0 schedule=none walls=off scale=1000 seed=0 palette=custom prog=none remote=off"
        );
        assert!(engine.status().scanning);
        engine.execute_line("scan stop").unwrap();
        engine.execute_line("off").unwrap();
        assert!(!engine.status().scanning && !engine.status().on);
    }

    fn effect_after(engine: &mut Engine<FakeSink, FakeStore>, now: u64) -> &'static str {
        engine.tick(now);
        engine.status().effect
    }

    #[test]
    fn auto_changes_the_effect_every_n_seconds() {
        let mut engine = engine();
        engine.tick(T0);
        assert_eq!(engine.execute_line("auto 2"), Ok(Reply::Done));
        assert_eq!(engine.status().auto, Some(2));
        assert_eq!(effect_after(&mut engine, T0 + 1999), "solid");
        assert_eq!(effect_after(&mut engine, T0 + 2000), "rainbow_height");
        assert_eq!(effect_after(&mut engine, T0 + 3999), "rainbow_height");
        assert_eq!(effect_after(&mut engine, T0 + 4000), "spiral_chase");
        let frames = engine.sink().frames.len();
        assert_eq!(frames, 5);
    }

    #[test]
    fn auto_goes_through_all_effects_and_never_shows_solid_again() {
        let mut engine = engine();
        engine.tick(T0);
        engine.execute_line("auto 1").unwrap();
        let names: std::vec::Vec<&str> = (1..=EFFECTS.len() as u64)
            .map(|n| effect_after(&mut engine, T0 + n * 1000))
            .collect();
        assert_eq!(names[EFFECTS.len() - 5], "fireworks");
        assert_eq!(names[EFFECTS.len() - 3], "text_rainbow");
        assert_eq!(names[EFFECTS.len() - 2], "emoji");
        assert_eq!(names[EFFECTS.len() - 1], "rainbow_height");
        assert!(!names.contains(&"solid"));
    }

    #[test]
    fn auto_off_stops_the_playlist() {
        let mut engine = engine();
        engine.tick(T0);
        engine.execute_line("auto 1").unwrap();
        engine.execute_line("auto off").unwrap();
        assert_eq!(engine.status().auto, None);
        assert_eq!(effect_after(&mut engine, T0 + 60_000), "solid");
    }

    #[test]
    fn a_chosen_effect_restarts_the_interval_and_keeps_auto_on() {
        let mut engine = engine();
        engine.tick(T0);
        engine.execute_line("auto 2").unwrap();
        engine.tick(T0 + 1500);
        engine.execute_line("effect breathe").unwrap();
        assert_eq!(effect_after(&mut engine, T0 + 3000), "breathe");
        assert_eq!(effect_after(&mut engine, T0 + 3500), "fire");
        assert_eq!(engine.status().auto, Some(2));
    }

    #[test]
    fn a_wrong_effect_name_does_not_restart_the_interval() {
        let mut engine = engine();
        engine.tick(T0);
        engine.execute_line("auto 2").unwrap();
        engine.tick(T0 + 1500);
        assert!(engine.execute_line("effect nothing").is_err());
        assert_eq!(effect_after(&mut engine, T0 + 2000), "rainbow_height");
    }

    #[test]
    fn status_shows_the_interval() {
        let mut engine = engine();
        engine.execute_line("auto 30").unwrap();
        assert!(std::format!("{}", engine.status()).contains(" auto=30 "));
    }

    fn scan_levels(engine: &Engine<FakeSink, FakeStore>) -> std::vec::Vec<u8> {
        let frame = engine.sink().frames.last().unwrap();
        frame.pixels().iter().map(|p| p.r).collect()
    }

    #[test]
    fn a_scan_lights_each_pixel_in_order_and_ends_with_the_effect() {
        let mut engine = engine();
        engine.execute_line("color a 400000").unwrap();
        engine.tick(T0);
        engine.execute_line("scan start 100").unwrap();
        let cases = [
            (0, [0, 0, 0]),
            (1000, [255, 255, 255]),
            (1500, [51, 0, 0]),
            (1600, [0, 51, 0]),
            (1700, [0, 0, 51]),
            (1800, [0, 0, 0]),
            (2300, [255, 255, 255]),
            (2799, [255, 255, 255]),
            (2800, [64, 64, 64]),
        ];
        for (ms, levels) in cases {
            engine.tick(T0 + ms);
            assert_eq!(scan_levels(&engine), levels, "{ms} ms after the start");
        }
        assert!(!engine.status().scanning);
    }

    #[test]
    fn status_shows_the_scan_phase_and_the_pixel() {
        let mut engine = engine();
        engine.tick(T0);
        engine.execute_line("scan start 100").unwrap();
        engine.tick(T0 + 1600);
        assert!(std::format!("{}", engine.status()).contains("scan=pixel:1 "));
        engine.execute_line("scan stop").unwrap();
        assert!(std::format!("{}", engine.status()).contains("scan=off "));
    }

    #[test]
    fn scan_stop_and_any_new_command_stop_the_scan_at_once() {
        for line in ["scan stop", "off", "brightness 50", "effect breathe"] {
            let mut engine = engine();
            engine.tick(T0);
            engine.execute_line("scan start").unwrap();
            engine.tick(T0 + 1600);
            engine.execute_line(line).unwrap();
            assert!(!engine.status().scanning, "{line}");
            engine.tick(T0 + 1610);
            assert_ne!(scan_levels(&engine), [51, 0, 0], "{line}");
        }
    }

    #[test]
    fn status_and_a_wrong_line_do_not_stop_the_scan() {
        let mut engine = engine();
        engine.execute_line("scan start").unwrap();
        engine.execute_line("status").unwrap();
        assert!(engine.status().scanning);
        assert!(engine.execute_line("scan now").is_err());
        assert!(engine.status().scanning);
        engine.execute_line("scan start 50").unwrap();
        assert!(engine.status().scanning);
    }

    #[test]
    fn a_flash_obeys_the_cap_and_the_limiter_and_a_pixel_ignores_them() {
        let mut engine = engine_with(Config {
            current_limit_ma: 2,
            brightness_cap: 50,
            ..Config::default()
        });
        engine.execute_line("brightness 10").unwrap();
        engine.execute_line("off").unwrap();
        engine.tick(T0);
        engine.execute_line("scan start 100").unwrap();
        engine.tick(T0 + 1000);
        assert_eq!(scan_levels(&engine), [2, 2, 2]);
        engine.tick(T0 + 1500);
        assert_eq!(scan_levels(&engine), [51, 0, 0]);
    }

    #[test]
    fn a_flash_ignores_the_user_brightness_and_obeys_the_cap() {
        let mut engine = engine_with(Config {
            brightness_cap: 50,
            ..Config::default()
        });
        engine.execute_line("brightness 10").unwrap();
        engine.tick(T0);
        engine.execute_line("scan start 100").unwrap();
        engine.tick(T0 + 1000);
        assert_eq!(scan_levels(&engine), [127, 127, 127]);
    }

    #[test]
    fn the_scan_stops_after_ten_minutes() {
        let mut engine = engine();
        engine
            .set_config(Config {
                pixel_count: 500,
                ..Config::default()
            })
            .unwrap();
        engine.tick(T0);
        engine.execute_line("scan start 2000").unwrap();
        engine.tick(T0 + 1);
        assert!(engine.status().scanning);
        engine.tick(T0 + 599_999);
        assert!(engine.status().scanning);
        engine.tick(T0 + 600_000);
        assert!(!engine.status().scanning);
    }

    #[test]
    fn bad_line_and_unknown_effect_give_errors() {
        let mut engine = engine();
        assert_eq!(
            engine.execute_line("dance"),
            Err(ParseError::UnknownCommand)
        );
        assert_eq!(
            engine.execute(Command::Effect("nothing")),
            Err(ParseError::UnknownEffect)
        );
        assert_eq!(engine.status().effect, "solid");
    }

    #[test]
    fn a_flag_change_ignores_other_commands() {
        let mut engine = engine();
        let before = engine.status();
        engine.apply_flag(Command::Status);
        assert_eq!(engine.status(), before);
    }

    #[test]
    fn out_of_range_values_are_clamped() {
        let mut engine = engine();
        engine.execute(Command::Brightness(200)).unwrap();
        engine.execute(Command::Speed(200)).unwrap();
        assert_eq!(
            (engine.status().brightness, engine.status().speed),
            (100, 100)
        );
    }

    #[test]
    fn config_is_saved_and_loaded() {
        let mut engine = engine();
        engine.save_config().unwrap();
        let store = FakeStore {
            entries: engine.store.entries.clone(),
            fail: false,
        };
        let loaded = Engine::new(FakeSink::default(), store, &positions());
        assert_eq!(loaded.config(), engine.config());
        assert_eq!(loaded.config().pixel_count, 3);
    }

    #[test]
    fn damaged_or_missing_config_gives_the_default() {
        let mut store = FakeStore::default();
        store.entries.insert(CONFIG_KEY.into(), std::vec![1, 2, 3]);
        let engine = Engine::new(FakeSink::default(), store, &[]);
        assert_eq!(engine.config(), &Config::default());
    }

    #[test]
    fn save_errors_come_from_the_store_and_the_config() {
        let mut engine = engine();
        engine.store.fail = true;
        assert_eq!(engine.save_config(), Err(StoreError::Io));
        engine.config.pixel_count = MAX_PIXELS as u16 + 1;
        assert_eq!(engine.save_config(), Err(StoreError::Io));
        let big = Config {
            pixel_count: MAX_PIXELS as u16 + 1,
            ..Config::default()
        };
        assert_eq!(engine.set_config(big), Err(FrameError::TooManyPixels));
    }

    fn map_record(count: usize) -> std::vec::Vec<u8> {
        let positions = std::vec![PixelPos::new(1, 2, 3); count];
        let mut buf = std::vec![0u8; crate::storage::positions_len(count)];
        crate::storage::encode_positions(&positions, &mut buf).unwrap();
        buf
    }

    #[test]
    fn boot_with_an_empty_store_gives_defaults() {
        let engine = Engine::from_store(FakeSink::default(), FakeStore::default());
        assert_eq!(engine.config(), &Config::default());
        assert_eq!(engine.positions(), default_positions(500).as_slice());
    }

    #[test]
    fn boot_with_damaged_data_gives_defaults() {
        let mut store = FakeStore::default();
        store.entries.insert(CONFIG_KEY.into(), std::vec![9; 20]);
        store
            .entries
            .insert(crate::MAP_KEY.into(), std::vec![9; 20]);
        let engine = Engine::from_store(FakeSink::default(), store);
        assert_eq!(engine.config(), &Config::default());
        assert_eq!(engine.positions(), default_positions(500).as_slice());
    }

    #[test]
    fn boot_loads_the_saved_config_and_map() {
        let mut engine = engine();
        engine.save_config().unwrap();
        engine.save_map(&map_record(3)).unwrap();
        let store = FakeStore {
            entries: engine.store.entries.clone(),
            fail: false,
        };
        let booted = Engine::from_store(FakeSink::default(), store);
        assert_eq!(booted.config().pixel_count, 3);
        assert_eq!(booted.positions(), [PixelPos::new(1, 2, 3); 3]);
    }

    #[test]
    fn a_saved_map_replaces_the_positions_and_a_delete_restores_the_spiral() {
        let mut engine = engine();
        assert_eq!(engine.save_map(&map_record(3)), Ok(()));
        assert_eq!(engine.positions(), [PixelPos::new(1, 2, 3); 3]);
        assert_eq!(engine.clear_map(), Ok(()));
        assert_eq!(engine.positions(), default_positions(3).as_slice());
        assert!(engine.store.entries.is_empty());
    }

    #[test]
    fn a_bad_map_does_not_change_the_positions() {
        let mut engine = engine();
        assert_eq!(engine.save_map(&map_record(2)), Err(MapError::WrongCount));
        assert_eq!(engine.positions(), positions().as_slice());
        engine.store.fail = true;
        assert_eq!(
            engine.save_map(&map_record(3)),
            Err(MapError::Store(StoreError::Io))
        );
        assert_eq!(engine.clear_map(), Err(StoreError::Io));
        assert_eq!(engine.positions(), positions().as_slice());
    }

    #[test]
    fn more_positions_than_the_maximum_are_cut() {
        let many = std::vec![PixelPos::default(); MAX_PIXELS + 5];
        let engine = Engine::new(FakeSink::default(), FakeStore::default(), &many);
        assert_eq!(engine.positions.len(), MAX_PIXELS);
    }

    /// An engine with a computed spiral of 200 pixels.
    fn spiral_engine() -> Engine<FakeSink, FakeStore> {
        let positions = default_positions(200);
        let mut engine = Engine::new(FakeSink::default(), FakeStore::default(), &positions);
        engine.set_config(Config::default()).unwrap();
        engine.on = true;
        engine.tick(T0);
        engine
    }

    fn game_status(engine: &Engine<FakeSink, FakeStore>) -> GamePhase {
        engine.status().game
    }

    #[test]
    fn a_game_shows_the_snake_and_the_status_names_it() {
        let mut engine = spiral_engine();
        engine.execute_line("game snake start").unwrap();
        engine.tick(T0 + 1);
        assert_eq!(game_status(&engine), GamePhase::Playing);
        assert!(last_frame(&engine).iter().any(|p| p.g > 0 && p.r == 0));
        assert!(std::format!("{}", engine.status()).ends_with(
            "game=playing score=0 schedule=none walls=off scale=1000 seed=0 palette=custom prog=none remote=off"
        ));
    }

    #[test]
    fn the_snake_moves_with_the_time_and_turns_with_commands() {
        let mut engine = spiral_engine();
        engine.execute_line("game snake start").unwrap();
        engine.tick(T0 + 1);
        let before = last_frame(&engine).to_vec();
        engine.execute_line("game snake up").unwrap();
        engine.tick(T0 + 2000);
        assert_ne!(last_frame(&engine), before.as_slice());
    }

    #[test]
    fn the_game_ends_at_the_wall_and_a_new_start_restarts_it() {
        let mut engine = spiral_engine();
        engine.execute_line("game snake start").unwrap();
        engine.execute_line("game snake up").unwrap();
        for step in 1..=20 {
            engine.tick(T0 + step * 1000);
        }
        assert_eq!(game_status(&engine), GamePhase::Over);
        assert!(last_frame(&engine).iter().any(|p| p.r > 0 && p.g == 0));
        engine.execute_line("game snake start").unwrap();
        assert_eq!(game_status(&engine), GamePhase::Playing);
        assert_eq!(engine.status().score, 0);
    }

    #[test]
    fn an_effect_command_a_scan_and_stop_end_the_game() {
        for line in [
            "effect solid",
            "scan start",
            "game snake stop",
            "pixels 100",
        ] {
            let mut engine = spiral_engine();
            engine.execute_line("game snake start").unwrap();
            engine.execute_line(line).unwrap();
            assert_eq!(game_status(&engine), GamePhase::Off, "{line}");
        }
    }

    #[test]
    fn brightness_and_power_keep_the_game() {
        let mut engine = spiral_engine();
        engine.execute_line("game snake start").unwrap();
        engine.execute_line("brightness 50").unwrap();
        engine.execute_line("off").unwrap();
        engine.tick(T0 + 1);
        assert_eq!(game_status(&engine), GamePhase::Playing);
        assert!(last_frame(&engine).iter().all(|p| *p == Rgb::BLACK));
        engine.execute_line("on").unwrap();
        engine.tick(T0 + 2);
        assert!(last_frame(&engine).iter().any(|p| *p != Rgb::BLACK));
    }

    #[test]
    fn the_game_grid_comes_from_the_positions() {
        let frame_for = |positions: &[PixelPos]| {
            let mut engine = Engine::new(FakeSink::default(), FakeStore::default(), positions);
            engine.set_config(Config::default()).unwrap();
            engine.on = true;
            engine.tick(T0);
            engine.execute_line("game snake start").unwrap();
            engine.tick(T0 + 1);
            last_frame(&engine).to_vec()
        };
        // All pixels in one place are in one cell: they have one colour.
        let flat = frame_for(&std::vec![PixelPos::new(1, 2, 3); 500]);
        assert!(flat.iter().all(|p| *p == flat[0]));
        // A tree has a lit snake and a dark rest.
        let tree = frame_for(&default_positions(500));
        assert!(tree.contains(&Rgb::BLACK));
        assert!(tree.iter().any(|p| *p != Rgb::BLACK));
    }

    #[test]
    fn the_walls_command_keeps_the_game_and_shows_in_the_status() {
        let mut engine = spiral_engine();
        assert!(!engine.status().walls);
        engine.execute_line("game snake start").unwrap();
        engine.execute_line("game snake walls on").unwrap();
        assert!(engine.status().walls);
        assert_eq!(game_status(&engine), GamePhase::Playing);
        assert!(std::format!("{}", engine.status()).contains(" walls=on "));
        engine.execute_line("game snake walls off").unwrap();
        assert!(!engine.status().walls);
        assert_eq!(game_status(&engine), GamePhase::Playing);
    }

    #[test]
    fn walls_on_end_the_game_at_the_side_edge_and_walls_off_wrap() {
        for (walls, phase) in [("on", GamePhase::Over), ("off", GamePhase::Playing)] {
            let mut engine = spiral_engine();
            engine.execute_line("game snake start").unwrap();
            engine
                .execute_line(&std::format!("game snake walls {walls}"))
                .unwrap();
            for step in 1..=30 {
                engine.tick(T0 + step * 1000);
            }
            assert_eq!(game_status(&engine), phase, "walls {walls}");
        }
    }

    #[test]
    fn a_stopped_game_gives_the_effect_back() {
        let mut engine = spiral_engine();
        engine.execute_line("effect solid").unwrap();
        engine.execute_line("color a ff0000").unwrap();
        engine.execute_line("game snake start").unwrap();
        engine.execute_line("game snake stop").unwrap();
        engine.tick(T0 + 1);
        assert!(
            last_frame(&engine)
                .iter()
                .take(200)
                .all(|p| p.r > 0 && p.g == 0)
        );
    }

    /// An engine that has 750 pixels. The time of the start is even.
    fn big_engine() -> Engine<FakeSink, FakeStore> {
        let mut engine = spiral_engine();
        engine.execute_line("pixels 750").unwrap();
        engine.tick(T0 + 10);
        engine
    }

    fn play(engine: &Engine<FakeSink, FakeStore>) -> Option<GameKind> {
        engine.status().play
    }

    #[test]
    fn breakout_starts_with_lives_and_shows_the_paddle() {
        let mut engine = big_engine();
        engine.execute_line("game breakout start").unwrap();
        engine.tick(T0 + 11);
        let status = engine.status();
        assert_eq!(
            (status.game, status.play),
            (GamePhase::Playing, Some(GameKind::Breakout))
        );
        assert_eq!((status.lives, status.score), (3, 0));
        assert!(last_frame(&engine).iter().any(|p| p.b > p.r && p.b > 0));
    }

    /// Return the pixels with the colour of the paddle.
    fn paddle_pixels(engine: &Engine<FakeSink, FakeStore>) -> std::vec::Vec<usize> {
        let blue = |p: &Rgb| p.b > p.r && p.b > p.g;
        let found = last_frame(engine)
            .iter()
            .enumerate()
            .filter(|(_, p)| blue(p));
        found.map(|(index, _)| index).collect()
    }

    #[test]
    fn the_paddle_moves_and_holds_with_commands() {
        let mut engine = big_engine();
        engine.execute_line("game breakout start").unwrap();
        engine.tick(T0 + 11);
        let at_start = paddle_pixels(&engine);
        assert!(!at_start.is_empty());
        engine.execute_line("game breakout left").unwrap();
        engine.tick(T0 + 12);
        let after_left = paddle_pixels(&engine);
        assert_ne!(after_left, at_start);
        engine.tick(T0 + 11 + 119);
        assert_eq!(paddle_pixels(&engine), after_left);
        engine.tick(T0 + 11 + 120);
        let held = paddle_pixels(&engine);
        assert_ne!(held, after_left);
        engine.execute_line("game breakout release").unwrap();
        engine.tick(T0 + 11 + 240);
        assert_eq!(paddle_pixels(&engine), held);
    }

    #[test]
    fn the_ball_breaks_a_block_and_the_score_rises() {
        let mut engine = big_engine();
        engine.execute_line("game breakout start").unwrap();
        for step in 1..=40 {
            engine.tick(T0 + 10 + step * 400);
            if engine.status().score > 0 {
                break;
            }
        }
        assert_eq!(engine.status().score, 1);
    }

    #[test]
    fn a_missed_ball_costs_a_life_and_the_last_life_ends_the_game() {
        let mut engine = big_engine();
        engine.execute_line("game breakout start").unwrap();
        for step in 1..=400 {
            engine.tick(T0 + 10 + step * 400);
            if engine.status().lives < 3 {
                break;
            }
        }
        assert!(engine.status().lives < 3);
        assert_eq!(game_status(&engine), GamePhase::Playing);
        engine.game.keep_one_block(0, 9, 1);
        for step in 401..=800 {
            engine.tick(T0 + 10 + step * 400);
        }
        assert_eq!(game_status(&engine), GamePhase::Over);
        assert_eq!(engine.status().lives, 0);
        assert!(std::format!("{}", engine.status()).contains("game=over"));
    }

    #[test]
    fn the_last_block_wins_the_game() {
        let mut engine = big_engine();
        engine.execute_line("game breakout start").unwrap();
        engine.game.keep_one_block(15, 6, 3);
        for step in 1..=5 {
            engine.tick(T0 + 10 + step * 400);
        }
        assert_eq!(game_status(&engine), GamePhase::Won);
        assert!(last_frame(&engine).iter().any(|p| p.g > 0 && p.r == 0));
    }

    #[test]
    fn a_new_game_replaces_the_other_game() {
        let mut engine = big_engine();
        engine.execute_line("game snake start").unwrap();
        assert_eq!(play(&engine), Some(GameKind::Snake));
        engine.execute_line("game breakout start").unwrap();
        assert_eq!(
            (play(&engine), engine.status().lives),
            (Some(GameKind::Breakout), 3)
        );
        engine.execute_line("game snake start").unwrap();
        assert_eq!(
            (play(&engine), engine.status().lives),
            (Some(GameKind::Snake), 0)
        );
        engine.execute_line("game breakout start").unwrap();
        engine.execute_line("game breakout stop").unwrap();
        assert_eq!(
            (play(&engine), game_status(&engine)),
            (None, GamePhase::Off)
        );
    }

    #[test]
    fn breakout_commands_do_not_work_in_a_snake_game() {
        let mut engine = big_engine();
        engine.execute_line("game snake start").unwrap();
        engine.execute_line("game breakout left").unwrap();
        engine.execute_line("game breakout release").unwrap();
        assert_eq!(
            (play(&engine), game_status(&engine)),
            (Some(GameKind::Snake), GamePhase::Playing)
        );
    }

    #[test]
    fn an_effect_command_ends_breakout_and_brightness_keeps_it() {
        let mut engine = big_engine();
        engine.execute_line("game breakout start").unwrap();
        for line in ["brightness 40", "off", "on"] {
            engine.execute_line(line).unwrap();
            assert_eq!(play(&engine), Some(GameKind::Breakout), "{line}");
        }
        engine.execute_line("effect solid").unwrap();
        assert_eq!(
            (play(&engine), game_status(&engine)),
            (None, GamePhase::Off)
        );
        assert_eq!(engine.status().lives, 0);
    }

    proptest! {
        #[test]
        fn random_lines_do_not_panic(line in "\\PC{0,40}", now in any::<u64>()) {
            let mut engine = engine();
            let _ = engine.execute_line(&line);
            engine.tick(now);
        }
    }
    #[test]
    fn a_note_lights_a_band_over_the_effect_and_writes_no_flash() {
        let mut engine = engine();
        engine.execute_line("effect solid").unwrap();
        engine.execute_line("color a 000000").unwrap();
        engine.tick(1000);
        let saved = engine.store.entries.clone();
        engine.execute_line("note 1 ff0000").unwrap();
        engine.tick(1000);
        let frame = engine.sink().frames.last().unwrap().clone();
        assert_eq!(frame.pixels()[2], Rgb::new(255, 0, 0));
        assert_eq!(frame.pixels()[0], Rgb::BLACK);
        assert_eq!(engine.store.entries, saved);
        // After the fade time the note is gone.
        engine.tick(1600);
        let frame = engine.sink().frames.last().unwrap().clone();
        assert_eq!(frame.pixels()[2], Rgb::BLACK);
    }

    #[test]
    fn a_note_does_not_change_the_effect_and_does_not_stop_a_game() {
        let mut engine = engine();
        engine.execute_line("effect snow").unwrap();
        engine.execute_line("game snake start").unwrap();
        engine.execute_line("note 0.5 00ff00 600 0.5").unwrap();
        let status = engine.status();
        assert_eq!(status.effect, "snow");
        assert_ne!(status.game, GamePhase::Off);
    }

    #[test]
    fn notes_are_not_drawn_when_the_tree_is_off() {
        let mut engine = engine();
        engine.execute_line("off").unwrap();
        engine.execute_line("note 1 ff0000").unwrap();
        engine.tick(10);
        let frame = engine.sink().frames.last().unwrap().clone();
        assert!(frame.pixels().iter().all(|p| *p == Rgb::BLACK));
    }
    use crate::engine::BootInfo;
    use crate::show::{SHOW_KEY, load_show};
    type ShowEngine = Engine<FakeSink, FakeStore>;

    fn boot(store: FakeStore) -> ShowEngine {
        Engine::new(FakeSink::default(), store, &[])
    }

    fn kept(engine: &mut ShowEngine) -> FakeStore {
        FakeStore {
            entries: engine.store_mut().entries.clone(),
            ..FakeStore::default()
        }
    }

    #[test]
    fn a_tree_without_a_saved_show_starts_off() {
        let mut engine = boot(FakeStore::default());
        assert!(!engine.status().on);
        engine.tick(10_000);
        assert!(load_show_of(&mut engine).is_none());
    }

    fn load_show_of(engine: &mut ShowEngine) -> Option<crate::show::Show> {
        load_show(&kept(engine))
    }

    #[test]
    fn the_last_show_comes_back_after_a_restart() {
        let mut engine = boot(FakeStore::default());
        for line in [
            "on",
            "effect fireworks",
            "speed 38",
            "brightness 80",
            "color a 5c0701",
            "color b 010203",
        ] {
            engine.execute_line(line).unwrap();
        }
        engine.tick(1_000);
        engine.tick(5_999);
        assert!(load_show_of(&mut engine).is_none());
        engine.tick(6_000);
        let saved = load_show_of(&mut engine).expect("saved after 5 s");
        assert_eq!((saved.speed, saved.brightness, saved.on), (38, 80, true));
        let mut restarted = boot(kept(&mut engine));
        let status = restarted.status();
        assert_eq!(status.effect, "fireworks");
        assert_eq!((status.speed, status.brightness, status.on), (38, 80, true));
        assert_eq!(
            restarted.status().color_a,
            crate::color::Rgb::new(0x5c, 7, 1)
        );
        assert_eq!(restarted.status().color_b, crate::color::Rgb::new(1, 2, 3));
        // The restored show is the saved show, so the boot writes nothing.
        restarted.tick(60_000);
        assert_eq!(load_show_of(&mut restarted), Some(saved));
    }

    #[test]
    fn a_tree_that_was_off_starts_off_with_its_effect() {
        let mut engine = boot(FakeStore::default());
        engine.execute_line("effect tree_show").unwrap();
        engine.execute_line("off").unwrap();
        engine.tick(0);
        engine.tick(5_000);
        let restarted = boot(kept(&mut engine));
        assert!(!restarted.status().on);
        assert_eq!(restarted.status().effect, "tree_show");
    }

    #[test]
    fn a_saved_palette_gives_its_colours_after_the_restart() {
        let mut engine = boot(FakeStore::default());
        engine.execute_line("palette gold").unwrap();
        engine.tick(0);
        engine.tick(5_000);
        let restarted = boot(kept(&mut engine));
        assert_eq!(restarted.status().palette, "gold");
        assert_eq!(
            restarted.status().color_a,
            crate::look::find_palette("gold").unwrap().color_a
        );
    }

    #[test]
    fn a_failed_save_tries_again_and_a_damaged_record_starts_off() {
        let mut engine = boot(FakeStore::default());
        engine.execute_line("effect fire").unwrap();
        engine.store_mut().fail = true;
        engine.tick(0);
        engine.tick(5_000);
        assert!(load_show_of(&mut engine).is_none());
        engine.store_mut().fail = false;
        engine.tick(9_999);
        assert!(load_show_of(&mut engine).is_none());
        engine.tick(10_000);
        assert!(load_show_of(&mut engine).is_some());
        let mut store = kept(&mut engine);
        store.entries.get_mut(SHOW_KEY).unwrap()[3] ^= 0x55;
        let restarted = boot(store);
        assert!(!restarted.status().on);
        assert_eq!(restarted.status().effect, "solid");
    }

    #[test]
    fn the_boot_info_is_in_the_engine() {
        let mut engine = boot(FakeStore::default());
        assert_eq!(engine.boot_info(), BootInfo::default());
        let info = BootInfo {
            reset: "brownout",
            boots: 4,
        };
        engine.set_boot_info(info);
        assert_eq!(engine.boot_info(), info);
    }

    #[test]
    fn a_chosen_effect_stays_after_a_restart_even_with_a_saved_program() {
        let mut engine = boot(FakeStore::default());
        engine.execute_line("on").unwrap();
        engine
            .execute_line("prog set function render3D(i, x, y, z) { rgb(1, 0, z) }")
            .unwrap();
        for t in (0..=12_000).step_by(1_000) {
            engine.tick(t);
        }
        assert_eq!(
            engine.program_status().state,
            crate::prog_run::ProgState::Good
        );
        // The program runs: a restart starts it again.
        engine.tick(18_000);
        let restarted = boot(kept(&mut engine));
        assert_eq!(
            restarted.program_status().state,
            crate::prog_run::ProgState::Good
        );
        // An effect stops the program: a restart keeps the effect.
        engine.execute_line("effect fire").unwrap();
        engine.tick(19_000);
        engine.tick(24_000);
        let restarted = boot(kept(&mut engine));
        assert_ne!(
            restarted.program_status().state,
            crate::prog_run::ProgState::Good
        );
        assert_eq!(restarted.status().effect, "fire");
    }

    #[test]
    fn save_show_now_saves_a_changed_show_before_a_planned_restart() {
        let mut engine = boot(FakeStore::default());
        engine.save_show_now();
        assert!(load_show_of(&mut engine).is_none());
        engine.execute_line("on").unwrap();
        engine.execute_line("effect snow").unwrap();
        engine.save_show_now();
        let restarted = boot(kept(&mut engine));
        assert!(restarted.status().on);
        assert_eq!(restarted.status().effect, "snow");
        engine.store_mut().fail = true;
        engine.execute_line("effect fire").unwrap();
        engine.save_show_now();
        assert_eq!(boot(kept(&mut engine)).status().effect, "snow");
    }
}

/// The size checks need the buffers on the heap (feature `alloc`).
#[cfg(all(test, feature = "alloc"))]
mod size_tests {
    use super::*;
    use crate::testing::{FakeSink, FakeStore};

    /// The main task of the firmware moves the `Engine` by value. A big `Engine`
    /// overflows the stack of that task (issue #70).
    #[test]
    fn engine_is_small_enough_to_move_on_the_stack() {
        let size = core::mem::size_of::<Engine<FakeSink, FakeStore>>();
        assert!(
            size <= 2048,
            "Engine is {size} bytes: it can overflow the stack of the main task"
        );
    }

    #[test]
    fn frame_is_small_enough_to_move_on_the_stack() {
        let size = core::mem::size_of::<Frame>();
        assert!(
            size <= 2048,
            "Frame is {size} bytes: it can overflow the stack of the main task"
        );
    }
}
