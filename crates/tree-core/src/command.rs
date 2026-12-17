//! The text command language. The page, the bot and the tests use this parser.

use core::num::{IntErrorKind, ParseIntError};
use core::str::SplitWhitespace;

use crate::color::Rgb;
use crate::config::{CURRENT_MAX_MA, CURRENT_MIN_MA, DataSpeed};
use crate::effect::find_effect;
use crate::frame::MAX_PIXELS;
use crate::game::GameKind;
use crate::layout::{
    LayoutChange, Surface, TextMode, X_MAX_MM, X_MIN_MM, Z_MAX_MM, Z_MIN_MM, by_name,
};
use crate::look::{CUSTOM, Palette, SCALE_MAX_MM, SCALE_MIN_MM, find_palette};
use crate::net::{Credentials, NetError};
use crate::notes::{DEFAULT_MS, MAX_MS, MIN_MS, Note};
use crate::order::ColorOrder;
use crate::playlist::MAX_AUTO_SECONDS;
use crate::ports::StoreError;
use crate::prog::ProgError;
use crate::scan::{MAX_SLOT_MS, MIN_SLOT_MS};
use crate::schedule::{Schedule, parse_time};
use crate::snake::Dir;
use crate::text::Text;

/// The two colour slots of an effect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    A,
    B,
}

/// A command for the engine. The `Debug` text of `Wifi` does not show the password.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    On,
    Off,
    /// Select an effect. The name is the name in `EFFECTS`.
    Effect(&'static str),
    /// Set the brightness in percent (0 to 100).
    Brightness(u8),
    /// Set the speed in percent (0 to 100).
    Speed(u8),
    Color(Slot, Rgb),
    Status,
    /// Start a scan. The number is the slot time in milliseconds.
    ScanStart(Option<u16>),
    ScanStop,
    /// Change the effect every N seconds. `None` stops the playlist.
    Auto(Option<u16>),
    /// Set the number of pixels (1 to `MAX_PIXELS`). A new number deletes the saved map.
    Pixels(u16),
    /// Set the colour order of the pixel chips.
    Order(ColorOrder),
    /// Set the data speed of the pixel chips.
    Data(DataSpeed),
    /// Set the current limit in milliamperes.
    Current(u16),
    /// Turn the captive portal of the hotspot on or off.
    Captive(bool),
    /// Set the daily schedule, or delete it with `None`.
    Schedule(Option<Schedule>),
    /// Delete the saved map. The tree uses the computed spiral.
    ForgetMap,
    /// Delete the saved Wi-Fi data. The tree restarts and makes the hotspot.
    ForgetWifi,
    /// Save the home Wi-Fi data. The tree restarts and tries to join the network.
    Wifi(Credentials),
    /// Start a game. A game that runs ends. The new game replaces it.
    GameStart(GameKind),
    /// Turn the snake.
    GameTurn(Dir),
    /// Move the Breakout paddle one cell and hold it to the left or to the right.
    PaddleHold(Dir),
    /// Stop the held Breakout paddle.
    PaddleRelease,
    /// End the game. The tree shows the effect again.
    GameStop,
    /// Turn the Snake walls on or off. The setting applies at the next move.
    SnakeWalls(bool),
    /// Set the length of the spatial pattern in millimetres.
    Scale(u16),
    /// Set the seed of the random effects.
    Seed(u32),
    /// Use a palette. `None` means `custom`: the colours stay as they are.
    Palette(Option<&'static Palette>),
    /// Set the text of the effects `text` and `text_rainbow`.
    Text(Text),
    /// Change the place or the motion of the text.
    TextLayout(LayoutChange),
    /// Start a short fading band of colour at a height of the tree.
    Note(Note),
}

/// An error from the parser.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParseError {
    /// The line has no word.
    Empty,
    /// The first word is not a command.
    UnknownCommand,
    /// The command needs one more word.
    MissingArgument,
    /// The line has a word after the end of the command.
    ExtraArgument,
    /// A word is not a whole number.
    BadNumber,
    /// A whole number is above its limit (100, the slot range of a scan or the range of `auto`).
    OutOfRange,
    /// The effect name is not in `EFFECTS`.
    UnknownEffect,
    /// The colour slot is not `a` or `b`.
    UnknownSlot,
    /// The colour is not six hexadecimal digits.
    BadColor,
    /// The word after `scan` is not `start` or `stop`.
    UnknownScanAction,
    /// The colour order is not one of the six names, for example `grb`.
    UnknownOrder,
    /// The word after `forget` is not `map` or `wifi`.
    UnknownForgetTarget,
    /// The switch word is not `on` or `off`.
    UnknownSwitch,
    /// The word after `game` is not `snake` or `breakout`.
    UnknownGame,
    /// The word after `game snake` is not `start`, `stop`, `walls`, `left`, `right`, `up` or `down`.
    /// The word after `game breakout` is not `start`, `stop`, `left`, `right` or `release`.
    UnknownGameAction,
    /// The word after `schedule` is not `on` or `clear`, or the word after the first time is not `off`.
    UnknownScheduleAction,
    /// A time is not `hh:mm` (00:00 to 23:59), or the two times are the same.
    BadTime,
    /// The palette name is not `custom` or the name of a built-in palette.
    UnknownPalette,
    /// The engine could not save the change in the store.
    StoreFailed,
    /// The Wi-Fi name is empty or longer than 32 bytes.
    BadSsid,
    /// The Wi-Fi password is not empty and not between 8 and 63 bytes.
    BadPassword,
    /// The program text does not compile. The error has the place.
    Program(ProgError),
    /// The word after `prog` is not `set`, `run`, `clear` or `list`.
    UnknownProgAction,
    /// `prog run` found no saved program.
    NoProgram,
    /// The text is empty, has more than 64 bytes or has a control character.
    BadText,
    /// A text option (a mode or a surface) has a name that the tree does not know.
    UnknownTextOption,
}

/// A command of the program language. The source is the rest of the line,
/// thus it is not a `Command` (it borrows the line).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProgCommand<'a> {
    /// `prog set <source>`: compile, save and start a program.
    Set(&'a str),
    /// `prog run`: start the saved program again.
    Run,
    /// `prog clear`: delete the saved programs.
    Clear,
    /// `prog list`: the answer is the state.
    List,
}

/// Parse a `prog` line. Return `None` when the first word is not `prog`.
pub fn parse_prog(line: &str) -> Option<Result<ProgCommand<'_>, ParseError>> {
    let rest = after_word(line, "prog")?.trim_start();
    Some(match after_word(rest, "set") {
        Some(source) => prog_source(source),
        None => prog_action(rest),
    })
}

/// Parse `run`, `clear` or `list` with no word after it.
fn prog_action(rest: &str) -> Result<ProgCommand<'_>, ParseError> {
    let mut words = rest.split_whitespace();
    let action = prog_word(words.next())?;
    words
        .next()
        .map_or(Ok(action), |_| Err(ParseError::ExtraArgument))
}

fn prog_word(word: Option<&str>) -> Result<ProgCommand<'static>, ParseError> {
    match word {
        Some("run") => Ok(ProgCommand::Run),
        Some("clear") => Ok(ProgCommand::Clear),
        Some("list") => Ok(ProgCommand::List),
        Some(_) => Err(ParseError::UnknownProgAction),
        None => Err(ParseError::MissingArgument),
    }
}

fn prog_source(source: &str) -> Result<ProgCommand<'_>, ParseError> {
    let source = source.strip_prefix(char::is_whitespace).unwrap_or(source);
    match source.trim().is_empty() {
        true => Err(ParseError::MissingArgument),
        false => Ok(ProgCommand::Set(source)),
    }
}

impl From<ProgError> for ParseError {
    fn from(error: ProgError) -> Self {
        Self::Program(error)
    }
}

impl From<StoreError> for ParseError {
    fn from(_: StoreError) -> Self {
        Self::StoreFailed
    }
}

impl From<NetError> for ParseError {
    fn from(error: NetError) -> Self {
        match error {
            NetError::SsidLength => Self::BadSsid,
            NetError::PasswordLength => Self::BadPassword,
            NetError::Store(_) => Self::StoreFailed,
        }
    }
}

type Words<'a> = SplitWhitespace<'a>;

/// Parse one line of text into a command.
pub fn parse(line: &str) -> Result<Command, ParseError> {
    if let Some(result) = parse_rest_of_line(line) {
        return result;
    }
    let mut words = line.split_whitespace();
    let name = words.next().ok_or(ParseError::Empty)?;
    let command = parse_word(name, &mut words)?;
    match words.next() {
        Some(_) => Err(ParseError::ExtraArgument),
        None => Ok(command),
    }
}

/// Parse `wifi` and `text`. They take the rest of the line, so their text can hold spaces.
/// Return `None` when the first word is another word.
fn parse_rest_of_line(line: &str) -> Option<Result<Command, ParseError>> {
    if let Some(rest) = after_word(line, "wifi") {
        return Some(parse_wifi(rest));
    }
    after_word(line, "text").map(parse_text)
}

/// Return the text after the first word of `line` when that word is `word`.
fn after_word<'a>(line: &'a str, word: &str) -> Option<&'a str> {
    let rest = line.trim_start().strip_prefix(word)?;
    (rest.is_empty() || rest.starts_with(char::is_whitespace)).then_some(rest)
}

/// Parse `<ssid> <password>`. The SSID is one word. The password is the rest of
/// the line, so it can hold spaces. A missing password means an open network.
/// Only the line end (CR, LF) is cut from the password.
fn parse_wifi(rest: &str) -> Result<Command, ParseError> {
    let rest = rest.trim_start();
    let (ssid, password) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
    if ssid.is_empty() {
        return Err(ParseError::MissingArgument);
    }
    let password = password.trim_end_matches(['\r', '\n']);
    Ok(Command::Wifi(Credentials::new(ssid, password)?))
}

/// Parse the text of `text <words>`. The text is the rest of the line, so it
/// can hold spaces. The spaces at the start and at the end are cut.
fn parse_text(rest: &str) -> Result<Command, ParseError> {
    let rest = rest.trim();
    if rest.is_empty() {
        return Err(ParseError::MissingArgument);
    }
    Text::new(rest)
        .map(Command::Text)
        .map_err(|_| ParseError::BadText)
}

fn parse_word(name: &str, words: &mut Words) -> Result<Command, ParseError> {
    match name {
        "on" => Ok(Command::On),
        "off" => Ok(Command::Off),
        "status" => Ok(Command::Status),
        _ => parse_args(name, words),
    }
}

fn parse_args(name: &str, words: &mut Words) -> Result<Command, ParseError> {
    match name {
        "color" => parse_color(words),
        "scan" => parse_scan(words),
        "forget" => parse_forget(words),
        "game" => parse_game(words),
        _ => parse_more(name, words),
    }
}

fn parse_more(name: &str, words: &mut Words) -> Result<Command, ParseError> {
    match name {
        "schedule" => parse_schedule(words),
        "note" => parse_note(words),
        "textpos" => parse_text_pos(words),
        _ => parse_with_arg(name, words),
    }
}

type ArgParser = fn(&str) -> Result<Command, ParseError>;

/// Return the parser for a command that has exactly one argument.
fn arg_parser(name: &str) -> Option<ArgParser> {
    match name {
        "effect" => Some(parse_effect),
        "brightness" => Some(|w| parse_percent(w).map(Command::Brightness)),
        "speed" => Some(|w| parse_percent(w).map(Command::Speed)),
        "auto" => Some(parse_auto),
        _ => setting_parser(name),
    }
}

/// Return the parser for a setting command that has exactly one argument.
fn setting_parser(name: &str) -> Option<ArgParser> {
    match name {
        "pixels" => Some(|w| parse_in(w, 1, MAX_PIXELS as u16).map(Command::Pixels)),
        "current" => Some(|w| parse_in(w, CURRENT_MIN_MA, CURRENT_MAX_MA).map(Command::Current)),
        _ => wire_parser(name),
    }
}

/// Return the parser for a setting of the pixel wire or of the network that has one argument.
fn wire_parser(name: &str) -> Option<ArgParser> {
    match name {
        "order" => Some(parse_order),
        "data" => Some(parse_data),
        "captive" => Some(parse_switch),
        _ => look_parser(name),
    }
}

/// Return the parser for a look command that has exactly one argument.
fn look_parser(name: &str) -> Option<ArgParser> {
    match name {
        "scale" => Some(|w| parse_in(w, SCALE_MIN_MM, SCALE_MAX_MM).map(Command::Scale)),
        "seed" => Some(|w| parse_seed(w).map(Command::Seed)),
        "palette" => Some(parse_palette),
        _ => layout_parser(name),
    }
}

/// Return the parser for a text layout command that has exactly one argument.
fn layout_parser(name: &str) -> Option<ArgParser> {
    match name {
        "textmode" => Some(|w| {
            by_name(&TextMode::ALL, w)
                .map(|mode| Command::TextLayout(LayoutChange::Mode(mode)))
                .ok_or(ParseError::UnknownTextOption)
        }),
        "textsurface" => Some(|w| {
            by_name(&Surface::ALL, w)
                .map(|surface| Command::TextLayout(LayoutChange::Surface(surface)))
                .ok_or(ParseError::UnknownTextOption)
        }),
        "textspin" => Some(|w| parse_flag(w).map(|on| Command::TextLayout(LayoutChange::Spin(on)))),
        _ => angle_parser(name),
    }
}

/// Return the parser for a text angle command.
fn angle_parser(name: &str) -> Option<ArgParser> {
    match name {
        "textdir" => Some(|w| parse_angle(w).map(|a| Command::TextLayout(LayoutChange::Dir(a)))),
        "textfront" => {
            Some(|w| parse_angle(w).map(|a| Command::TextLayout(LayoutChange::Front(a))))
        }
        _ => None,
    }
}

/// Parse an angle in whole degrees, from -3600 to 3600. Return it from 0 to 359.
fn parse_angle(word: &str) -> Result<u16, ParseError> {
    let degrees = parse_signed(word, -3600, 3600)?;
    Ok(degrees.rem_euclid(360) as u16)
}

/// Parse a whole number from `min` to `max`. A number that is too large is out of range.
fn parse_signed(word: &str, min: i32, max: i32) -> Result<i32, ParseError> {
    let value: i32 = word.parse().map_err(number_error)?;
    if (min..=max).contains(&value) {
        Ok(value)
    } else {
        Err(ParseError::OutOfRange)
    }
}

/// Parse `textpos <x_mm> <z_mm>`: the offset from the default place of the text.
fn parse_text_pos(words: &mut Words) -> Result<Command, ParseError> {
    let x = parse_signed(next_word(words)?, X_MIN_MM.into(), X_MAX_MM.into())?;
    let z = parse_signed(next_word(words)?, Z_MIN_MM.into(), Z_MAX_MM.into())?;
    Ok(Command::TextLayout(LayoutChange::Pos(x as i16, z as i16)))
}

fn parse_seed(word: &str) -> Result<u32, ParseError> {
    word.parse().map_err(number_error)
}

fn parse_palette(word: &str) -> Result<Command, ParseError> {
    if word == CUSTOM {
        return Ok(Command::Palette(None));
    }
    let palette = find_palette(word).ok_or(ParseError::UnknownPalette)?;
    Ok(Command::Palette(Some(palette)))
}

fn parse_with_arg(name: &str, words: &mut Words) -> Result<Command, ParseError> {
    let parser = arg_parser(name).ok_or(ParseError::UnknownCommand)?;
    parser(next_word(words)?)
}

fn next_word<'a>(words: &mut Words<'a>) -> Result<&'a str, ParseError> {
    words.next().ok_or(ParseError::MissingArgument)
}

fn parse_effect(name: &str) -> Result<Command, ParseError> {
    let effect = find_effect(name).ok_or(ParseError::UnknownEffect)?;
    Ok(Command::Effect(effect.name))
}

fn parse_percent(word: &str) -> Result<u8, ParseError> {
    let value: u32 = word.parse().map_err(number_error)?;
    u8::try_from(value)
        .ok()
        .filter(|v| *v <= 100)
        .ok_or(ParseError::OutOfRange)
}

/// A number that is too large for its type is out of range. Other errors are bad numbers.
fn number_error(error: ParseIntError) -> ParseError {
    match error.kind() {
        IntErrorKind::PosOverflow | IntErrorKind::NegOverflow => ParseError::OutOfRange,
        _ => ParseError::BadNumber,
    }
}

/// Parse the word after `auto`: `off` or a number of seconds from 1 to the maximum.
fn parse_auto(word: &str) -> Result<Command, ParseError> {
    if word == "off" {
        return Ok(Command::Auto(None));
    }
    let value: u32 = word.parse().map_err(number_error)?;
    u16::try_from(value)
        .ok()
        .filter(|v| (1..=MAX_AUTO_SECONDS).contains(v))
        .map(|seconds| Command::Auto(Some(seconds)))
        .ok_or(ParseError::OutOfRange)
}

/// Parse a whole number from `min` to `max`.
fn parse_in(word: &str, min: u16, max: u16) -> Result<u16, ParseError> {
    let value: u32 = word.parse().map_err(number_error)?;
    u16::try_from(value)
        .ok()
        .filter(|v| (min..=max).contains(v))
        .ok_or(ParseError::OutOfRange)
}

fn parse_order(word: &str) -> Result<Command, ParseError> {
    let order = ColorOrder::from_name(word).ok_or(ParseError::UnknownOrder)?;
    Ok(Command::Order(order))
}

/// Parse the data speed in kilohertz: 800 or 400.
fn parse_data(word: &str) -> Result<Command, ParseError> {
    let khz = parse_in(word, 0, u16::MAX)?;
    let speed = DataSpeed::from_khz(khz).ok_or(ParseError::OutOfRange)?;
    Ok(Command::Data(speed))
}

fn parse_switch(word: &str) -> Result<Command, ParseError> {
    parse_flag(word).map(Command::Captive)
}

/// Parse the word `on` or `off`.
fn parse_flag(word: &str) -> Result<bool, ParseError> {
    match word {
        "on" => Ok(true),
        "off" => Ok(false),
        _ => Err(ParseError::UnknownSwitch),
    }
}

fn parse_forget(words: &mut Words) -> Result<Command, ParseError> {
    match next_word(words)? {
        "map" => Ok(Command::ForgetMap),
        "wifi" => Ok(Command::ForgetWifi),
        _ => Err(ParseError::UnknownForgetTarget),
    }
}

/// Parse the words after `schedule`: `clear`, or `on <hh:mm> off <hh:mm>`.
fn parse_schedule(words: &mut Words) -> Result<Command, ParseError> {
    match next_word(words)? {
        "clear" => Ok(Command::Schedule(None)),
        "on" => parse_window(words),
        _ => Err(ParseError::UnknownScheduleAction),
    }
}

fn next_time(words: &mut Words) -> Result<u16, ParseError> {
    parse_time(next_word(words)?).ok_or(ParseError::BadTime)
}

/// Parse `<hh:mm> off <hh:mm>`.
fn parse_window(words: &mut Words) -> Result<Command, ParseError> {
    let on = next_time(words)?;
    if next_word(words)? != "off" {
        return Err(ParseError::UnknownScheduleAction);
    }
    let off = next_time(words)?;
    let schedule = Schedule::new(on, off).ok_or(ParseError::BadTime)?;
    Ok(Command::Schedule(Some(schedule)))
}

type GameParser = fn(&str, &mut Words) -> Result<Command, ParseError>;

/// Return the parser for the action words of a game.
fn game_parser(name: &str) -> Option<GameParser> {
    match name {
        "snake" => Some(parse_snake),
        "breakout" => Some(parse_breakout),
        _ => None,
    }
}

/// Parse the words after `game`: a game name and an action.
fn parse_game(words: &mut Words) -> Result<Command, ParseError> {
    let parser = game_parser(next_word(words)?).ok_or(ParseError::UnknownGame)?;
    parser(next_word(words)?, words)
}

fn parse_snake(word: &str, words: &mut Words) -> Result<Command, ParseError> {
    match word {
        "walls" => parse_flag(next_word(words)?).map(Command::SnakeWalls),
        "start" => Ok(Command::GameStart(GameKind::Snake)),
        "stop" => Ok(Command::GameStop),
        _ => Dir::from_name(word)
            .map(Command::GameTurn)
            .ok_or(ParseError::UnknownGameAction),
    }
}

/// Parse the action of Breakout. The action has no more words.
fn parse_breakout(word: &str, _words: &mut Words) -> Result<Command, ParseError> {
    match word {
        "start" => Ok(Command::GameStart(GameKind::Breakout)),
        "stop" => Ok(Command::GameStop),
        "release" => Ok(Command::PaddleRelease),
        _ => Dir::from_name(word)
            .filter(|dir| matches!(dir, Dir::Left | Dir::Right))
            .map(Command::PaddleHold)
            .ok_or(ParseError::UnknownGameAction),
    }
}

/// Parse a decimal number from `min` to `max`. `nan` and `inf` are out of range.
fn parse_unit(word: &str, min: f32, max: f32) -> Result<f32, ParseError> {
    let value: f32 = word.parse().map_err(|_| ParseError::BadNumber)?;
    if value >= min && value <= max {
        Ok(value)
    } else {
        Err(ParseError::OutOfRange)
    }
}

/// Parse the fade time of a note in whole milliseconds.
fn parse_ms(word: Option<&str>) -> Result<u16, ParseError> {
    match word {
        Some(word) => parse_in(word, MIN_MS, MAX_MS),
        None => Ok(DEFAULT_MS),
    }
}

/// Parse the strength of a note, 0.0 to 1.0. A missing strength is 1.0.
fn parse_strength(word: Option<&str>) -> Result<f32, ParseError> {
    match word {
        Some(word) => parse_unit(word, 0.0, 1.0),
        None => Ok(1.0),
    }
}

/// Parse `note <height> <rrggbb> [ms] [strength]`.
fn parse_note(words: &mut Words) -> Result<Command, ParseError> {
    let height = parse_unit(next_word(words)?, 0.0, 1.0)?;
    let color = parse_hex(next_word(words)?)?;
    note_options(height, color, words)
}

/// Parse the optional fade time and strength of a note.
fn note_options(height: f32, color: Rgb, words: &mut Words) -> Result<Command, ParseError> {
    let ms = parse_ms(words.next())?;
    let strength = parse_strength(words.next())?;
    Ok(Command::Note(Note {
        height,
        color,
        ms,
        strength,
    }))
}

fn parse_color(words: &mut Words) -> Result<Command, ParseError> {
    let slot = parse_slot(next_word(words)?)?;
    Ok(Command::Color(slot, parse_hex(next_word(words)?)?))
}

fn parse_slot(word: &str) -> Result<Slot, ParseError> {
    match word {
        "a" => Ok(Slot::A),
        "b" => Ok(Slot::B),
        _ => Err(ParseError::UnknownSlot),
    }
}

fn parse_hex(hex: &str) -> Result<Rgb, ParseError> {
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(ParseError::BadColor);
    }
    let value = u32::from_str_radix(hex, 16).map_err(|_| ParseError::BadColor)?;
    Ok(Rgb::new(
        (value >> 16) as u8,
        (value >> 8) as u8,
        value as u8,
    ))
}

fn parse_scan(words: &mut Words) -> Result<Command, ParseError> {
    match next_word(words)? {
        "start" => parse_slot_ms(words.next()).map(Command::ScanStart),
        "stop" => Ok(Command::ScanStop),
        _ => Err(ParseError::UnknownScanAction),
    }
}

/// Parse the optional slot time of `scan start`.
fn parse_slot_ms(word: Option<&str>) -> Result<Option<u16>, ParseError> {
    let Some(word) = word else {
        return Ok(None);
    };
    let value: u32 = word.parse().map_err(number_error)?;
    u16::try_from(value)
        .ok()
        .filter(|v| (MIN_SLOT_MS..=MAX_SLOT_MS).contains(v))
        .map(Some)
        .ok_or(ParseError::OutOfRange)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::PALETTES;
    use proptest::prelude::*;

    #[test]
    fn simple_commands() {
        assert_eq!(parse("on"), Ok(Command::On));
        assert_eq!(parse("off"), Ok(Command::Off));
        assert_eq!(parse("status"), Ok(Command::Status));
        assert_eq!(parse("scan start"), Ok(Command::ScanStart(None)));
        assert_eq!(parse("scan start 80"), Ok(Command::ScanStart(Some(80))));
        assert_eq!(parse("scan stop"), Ok(Command::ScanStop));
        assert_eq!(parse("auto off"), Ok(Command::Auto(None)));
        assert_eq!(parse("auto 30"), Ok(Command::Auto(Some(30))));
        assert_eq!(parse("auto 1"), Ok(Command::Auto(Some(1))));
        assert_eq!(parse("auto 3600"), Ok(Command::Auto(Some(3600))));
    }

    #[test]
    fn look_commands() {
        assert_eq!(parse("scale 500"), Ok(Command::Scale(500)));
        assert_eq!(parse("scale 50"), Ok(Command::Scale(50)));
        assert_eq!(parse("scale 10000"), Ok(Command::Scale(10_000)));
        assert_eq!(parse("seed 0"), Ok(Command::Seed(0)));
        assert_eq!(parse("seed 7"), Ok(Command::Seed(7)));
        assert_eq!(parse("seed 4294967295"), Ok(Command::Seed(u32::MAX)));
        assert_eq!(parse("palette custom"), Ok(Command::Palette(None)));
        for palette in &PALETTES {
            let line = std::format!("palette {}", palette.name);
            assert_eq!(parse(&line), Ok(Command::Palette(Some(palette))));
        }
    }

    #[test]
    fn look_errors() {
        let cases = [
            ("scale 49", ParseError::OutOfRange),
            ("scale 10001", ParseError::OutOfRange),
            ("scale 99999999999", ParseError::OutOfRange),
            ("scale big", ParseError::BadNumber),
            ("scale -5", ParseError::BadNumber),
            ("scale 1.5", ParseError::BadNumber),
            ("scale", ParseError::MissingArgument),
            ("scale 500 1", ParseError::ExtraArgument),
            ("seed 4294967296", ParseError::OutOfRange),
            ("seed -1", ParseError::BadNumber),
            ("seed x", ParseError::BadNumber),
            ("seed", ParseError::MissingArgument),
            ("palette rainbow", ParseError::UnknownPalette),
            ("palette Ice", ParseError::UnknownPalette),
            ("palette", ParseError::MissingArgument),
            ("palette ice warm", ParseError::ExtraArgument),
        ];
        for (line, error) in cases {
            assert_eq!(parse(line), Err(error), "line {line:?}");
        }
    }

    #[test]
    fn schedule_commands() {
        let window = |on, off| Ok(Command::Schedule(Schedule::new(on, off)));
        assert_eq!(parse("schedule clear"), Ok(Command::Schedule(None)));
        assert_eq!(parse("schedule on 18:00 off 23:30"), window(1080, 1410));
        assert_eq!(parse("schedule on 22:00 off 6:05"), window(1320, 365));
        assert_eq!(parse("schedule on 0:00 off 23:59"), window(0, 1439));
    }

    #[test]
    fn schedule_errors() {
        let cases = [
            ("schedule", ParseError::MissingArgument),
            ("schedule now", ParseError::UnknownScheduleAction),
            ("schedule off 18:00", ParseError::UnknownScheduleAction),
            ("schedule on", ParseError::MissingArgument),
            ("schedule on 18:00", ParseError::MissingArgument),
            ("schedule on 18:00 off", ParseError::MissingArgument),
            (
                "schedule on 18:00 on 20:00",
                ParseError::UnknownScheduleAction,
            ),
            ("schedule on 1800 off 20:00", ParseError::BadTime),
            ("schedule on 18:00 off 24:00", ParseError::BadTime),
            ("schedule on 18:00 off 18:00", ParseError::BadTime),
            ("schedule clear now", ParseError::ExtraArgument),
            ("schedule on 18:00 off 20:00 x", ParseError::ExtraArgument),
        ];
        for (line, error) in cases {
            assert_eq!(parse(line), Err(error), "line {line:?}");
        }
    }

    #[test]
    fn snake_walls_commands() {
        assert_eq!(parse("game snake walls on"), Ok(Command::SnakeWalls(true)));
        assert_eq!(
            parse("game snake walls off"),
            Ok(Command::SnakeWalls(false))
        );
    }

    #[test]
    fn breakout_commands() {
        let cases = [
            ("start", Command::GameStart(GameKind::Breakout)),
            ("stop", Command::GameStop),
            ("left", Command::PaddleHold(Dir::Left)),
            ("right", Command::PaddleHold(Dir::Right)),
            ("release", Command::PaddleRelease),
        ];
        for (word, command) in cases {
            let line = std::format!("game breakout {word}");
            assert_eq!(parse(&line), Ok(command), "{line}");
        }
    }

    #[test]
    fn game_commands() {
        assert_eq!(
            parse("game snake start"),
            Ok(Command::GameStart(GameKind::Snake))
        );
        assert_eq!(parse("game snake stop"), Ok(Command::GameStop));
        for (word, dir) in [
            ("left", Dir::Left),
            ("right", Dir::Right),
            ("up", Dir::Up),
            ("down", Dir::Down),
        ] {
            let line = std::format!("game snake {word}");
            assert_eq!(parse(&line), Ok(Command::GameTurn(dir)));
        }
    }

    #[test]
    fn setting_commands() {
        assert_eq!(parse("pixels 1"), Ok(Command::Pixels(1)));
        assert_eq!(parse("pixels 1024"), Ok(Command::Pixels(1024)));
        assert_eq!(parse("order grb"), Ok(Command::Order(ColorOrder::Grb)));
        assert_eq!(parse("captive on"), Ok(Command::Captive(true)));
        assert_eq!(parse("captive off"), Ok(Command::Captive(false)));
        assert_eq!(parse("data 800"), Ok(Command::Data(DataSpeed::Khz800)));
        assert_eq!(parse("data 400"), Ok(Command::Data(DataSpeed::Khz400)));
        assert_eq!(parse("current 100"), Ok(Command::Current(100)));
        assert_eq!(parse("current 60000"), Ok(Command::Current(60_000)));
        assert_eq!(parse("forget map"), Ok(Command::ForgetMap));
        assert_eq!(parse("forget wifi"), Ok(Command::ForgetWifi));
    }

    #[test]
    fn setting_errors() {
        let cases = [
            ("pixels", ParseError::MissingArgument),
            ("pixels 0", ParseError::OutOfRange),
            ("pixels 1025", ParseError::OutOfRange),
            ("pixels many", ParseError::BadNumber),
            ("order", ParseError::MissingArgument),
            ("order xyz", ParseError::UnknownOrder),
            ("data 500", ParseError::OutOfRange),
            ("data fast", ParseError::BadNumber),
            ("current 99", ParseError::OutOfRange),
            ("current 60001", ParseError::OutOfRange),
            ("current 99999999999", ParseError::OutOfRange),
            ("forget", ParseError::MissingArgument),
            ("forget all", ParseError::UnknownForgetTarget),
            ("captive maybe", ParseError::UnknownSwitch),
            ("captive", ParseError::MissingArgument),
            ("forget map now", ParseError::ExtraArgument),
        ];
        for (line, error) in cases {
            assert_eq!(parse(line), Err(error), "line {line:?}");
        }
    }

    #[test]
    fn commands_with_values() {
        assert_eq!(parse("effect sparkle"), Ok(Command::Effect("sparkle")));
        assert_eq!(parse("brightness 60"), Ok(Command::Brightness(60)));
        assert_eq!(parse("speed 100"), Ok(Command::Speed(100)));
        assert_eq!(
            parse("color a FF8000"),
            Ok(Command::Color(Slot::A, Rgb::new(255, 128, 0)))
        );
        assert_eq!(
            parse("  color   b 0000ff "),
            Ok(Command::Color(Slot::B, Rgb::new(0, 0, 255)))
        );
    }

    #[test]
    fn each_error() {
        let cases = [
            ("", ParseError::Empty),
            ("   ", ParseError::Empty),
            ("dance", ParseError::UnknownCommand),
            ("effect", ParseError::MissingArgument),
            ("color a", ParseError::MissingArgument),
            ("on now", ParseError::ExtraArgument),
            ("speed 5 6", ParseError::ExtraArgument),
            ("game", ParseError::MissingArgument),
            ("game snake", ParseError::MissingArgument),
            ("game chess start", ParseError::UnknownGame),
            ("game breakout", ParseError::MissingArgument),
            ("game breakout jump", ParseError::UnknownGameAction),
            ("game breakout up", ParseError::UnknownGameAction),
            ("game breakout walls on", ParseError::UnknownGameAction),
            ("game breakout left now", ParseError::ExtraArgument),
            ("game breakout release now", ParseError::ExtraArgument),
            ("game snake jump", ParseError::UnknownGameAction),
            ("game snake left now", ParseError::ExtraArgument),
            ("game snake walls", ParseError::MissingArgument),
            ("game snake walls maybe", ParseError::UnknownSwitch),
            ("game snake walls on now", ParseError::ExtraArgument),
            ("brightness x", ParseError::BadNumber),
            ("brightness -1", ParseError::BadNumber),
            ("speed 99999999999", ParseError::OutOfRange),
            ("brightness", ParseError::MissingArgument),
            ("speed", ParseError::MissingArgument),
            ("scan", ParseError::MissingArgument),
            ("color", ParseError::MissingArgument),
            ("status now", ParseError::ExtraArgument),
            ("brightness 101", ParseError::OutOfRange),
            ("speed 300", ParseError::OutOfRange),
            ("effect nothing", ParseError::UnknownEffect),
            ("auto", ParseError::MissingArgument),
            ("auto x", ParseError::BadNumber),
            ("auto -1", ParseError::BadNumber),
            ("auto 0", ParseError::OutOfRange),
            ("auto 3601", ParseError::OutOfRange),
            ("auto 70000", ParseError::OutOfRange),
            ("auto 99999999999", ParseError::OutOfRange),
            ("auto 5 6", ParseError::ExtraArgument),
            ("auto off 5", ParseError::ExtraArgument),
            ("color c ffffff", ParseError::UnknownSlot),
            ("color a fff", ParseError::BadColor),
            ("color a gggggg", ParseError::BadColor),
            ("color a +fffff", ParseError::BadColor),
            ("scan now", ParseError::UnknownScanAction),
            ("scan start x", ParseError::BadNumber),
            ("scan start 29", ParseError::OutOfRange),
            ("scan start 2001", ParseError::OutOfRange),
            ("scan start 70000", ParseError::OutOfRange),
            ("scan start 99999999999", ParseError::OutOfRange),
            ("scan start 60 60", ParseError::ExtraArgument),
            ("scan stop 60", ParseError::ExtraArgument),
        ];
        for (line, error) in cases {
            assert_eq!(parse(line), Err(error), "line {line:?}");
        }
    }

    proptest! {
        #[test]
        fn random_text_does_not_panic(line in "\\PC{0,40}") {
            let _ = parse(&line);
        }

        #[test]
        fn random_words_do_not_panic(line in "(on|off|effect|color|scan|auto|scale|seed|palette|ice|custom|a|b|[0-9a-f]{0,7}| |-){0,8}") {
            let _ = parse(&line);
        }

        #[test]
        fn any_seed_round_trips(seed in any::<u32>()) {
            let line = std::format!("seed {seed}");
            prop_assert_eq!(parse(&line), Ok(Command::Seed(seed)));
        }

        #[test]
        fn the_scale_range_decides(mm in 0u32..=20_000) {
            let result = parse(&std::format!("scale {mm}"));
            if (50..=10_000).contains(&mm) {
                prop_assert_eq!(result, Ok(Command::Scale(mm as u16)));
            } else {
                prop_assert_eq!(result, Err(ParseError::OutOfRange));
            }
        }

        #[test]
        fn valid_auto_round_trips(seconds in 1u16..=3600) {
            let line = std::format!("auto {seconds}");
            prop_assert_eq!(parse(&line), Ok(Command::Auto(Some(seconds))));
        }

        #[test]
        fn valid_percent_round_trips(value in 0u8..=100) {
            let line = std::format!("brightness {value}");
            prop_assert_eq!(parse(&line), Ok(Command::Brightness(value)));
        }
    }

    fn wifi(ssid: &str, password: &str) -> Command {
        Command::Wifi(Credentials::new(ssid, password).unwrap())
    }

    #[test]
    fn the_wifi_command_takes_one_word_and_the_rest_of_the_line() {
        assert_eq!(
            parse("wifi IoT secret-pass"),
            Ok(wifi("IoT", "secret-pass"))
        );
        assert_eq!(parse("  wifi   IoT   a b  c"), Ok(wifi("IoT", "  a b  c")));
        assert_eq!(
            parse("wifi IoT pass word 1\r\n"),
            Ok(wifi("IoT", "pass word 1"))
        );
    }

    #[test]
    fn the_wifi_command_allows_an_open_network() {
        assert_eq!(parse("wifi guest"), Ok(wifi("guest", "")));
        assert_eq!(parse("wifi guest "), Ok(wifi("guest", "")));
        assert_eq!(parse("wifi guest\n"), Ok(wifi("guest", "")));
    }

    #[test]
    fn the_wifi_command_checks_its_arguments() {
        for (line, error) in [
            ("wifi", ParseError::MissingArgument),
            ("wifi   ", ParseError::MissingArgument),
            ("wifi IoT short", ParseError::BadPassword),
            (
                "wifi IoT 123456789012345678901234567890123456789012345678901234567890abcd",
                ParseError::BadPassword,
            ),
            (
                "wifi 123456789012345678901234567890123 password1",
                ParseError::BadSsid,
            ),
        ] {
            assert_eq!(parse(line), Err(error), "{line}");
        }
        assert_eq!(parse("wifinet"), Err(ParseError::UnknownCommand));
    }

    #[test]
    fn the_debug_text_of_the_wifi_command_has_no_password() {
        let text = std::format!("{:?}", parse("wifi IoT very-secret-1").unwrap());
        assert!(text.contains("IoT"));
        assert!(!text.contains("very-secret-1"));
    }
}

#[cfg(test)]
mod prog_tests {
    use super::*;

    #[test]
    fn prog_lines_give_prog_commands() {
        let src = "function render3D(i) {\n  rgb(1, 0, 0)\n}";
        let line = std::format!("  prog  set {src}");
        assert_eq!(parse_prog(&line), Some(Ok(ProgCommand::Set(src))));
        assert_eq!(parse_prog("prog run"), Some(Ok(ProgCommand::Run)));
        assert_eq!(parse_prog("prog clear\n"), Some(Ok(ProgCommand::Clear)));
        assert_eq!(parse_prog("prog list"), Some(Ok(ProgCommand::List)));
        assert_eq!(parse_prog("program run"), None);
        assert_eq!(parse_prog("effect fire"), None);
    }

    #[test]
    fn wrong_prog_lines_give_errors() {
        let cases = [
            ("prog", ParseError::MissingArgument),
            ("prog set", ParseError::MissingArgument),
            ("prog set  \n ", ParseError::MissingArgument),
            ("prog stop", ParseError::UnknownProgAction),
            ("prog run now", ParseError::ExtraArgument),
        ];
        for (line, error) in cases {
            assert_eq!(parse_prog(line), Some(Err(error)), "{line}");
        }
    }

    fn text_of(line: &str) -> std::string::String {
        match parse(line) {
            Ok(Command::Text(text)) => text.as_str().into(),
            other => panic!("{line}: {other:?}"),
        }
    }

    #[test]
    fn the_text_command_takes_the_rest_of_the_line() {
        assert_eq!(text_of("text Wesołych Świąt"), "Wesołych Świąt");
        assert_eq!(text_of("  text   Hello   world  "), "Hello   world");
        assert_eq!(text_of("text Hi\r\n"), "Hi");
        assert_eq!(text_of("text text"), "text");
        assert_eq!(text_of("text 123 off"), "123 off");
    }

    #[test]
    fn the_text_command_errors() {
        let long = std::format!("text {}", "x".repeat(65));
        let longest = std::format!("text {}", "x".repeat(64));
        assert_eq!(parse("text"), Err(ParseError::MissingArgument));
        assert_eq!(parse("text   "), Err(ParseError::MissingArgument));
        assert_eq!(parse(&long), Err(ParseError::BadText));
        assert!(parse(&longest).is_ok());
        assert_eq!(parse("text a\tb"), Err(ParseError::BadText));
        assert_eq!(parse("texts"), Err(ParseError::UnknownCommand));
    }

    fn layout_change(line: &str) -> LayoutChange {
        match parse(line) {
            Ok(Command::TextLayout(change)) => change,
            other => panic!("{line}: {other:?}"),
        }
    }

    #[test]
    fn the_layout_commands() {
        let cases = [
            ("textmode scroll", LayoutChange::Mode(TextMode::Scroll)),
            ("textmode letters", LayoutChange::Mode(TextMode::Letters)),
            ("textsurface around", LayoutChange::Surface(Surface::Around)),
            ("textsurface front", LayoutChange::Surface(Surface::Front)),
            ("textspin on", LayoutChange::Spin(true)),
            ("textspin off", LayoutChange::Spin(false)),
            ("textpos 0 0", LayoutChange::Pos(0, 0)),
            ("textpos -300 250", LayoutChange::Pos(-300, 250)),
            ("textpos 1000 2400", LayoutChange::Pos(1000, 2400)),
            ("textpos -1000 -600", LayoutChange::Pos(-1000, -600)),
            ("textdir 90", LayoutChange::Dir(90)),
            ("textdir 360", LayoutChange::Dir(0)),
            ("textdir -90", LayoutChange::Dir(270)),
            ("textfront 725", LayoutChange::Front(5)),
        ];
        for (line, change) in cases {
            assert_eq!(layout_change(line), change, "{line}");
        }
    }

    #[test]
    fn the_layout_command_errors() {
        let cases = [
            ("textmode", ParseError::MissingArgument),
            ("textmode ticker", ParseError::UnknownTextOption),
            ("textsurface side", ParseError::UnknownTextOption),
            ("textspin maybe", ParseError::UnknownSwitch),
            ("textpos", ParseError::MissingArgument),
            ("textpos 5", ParseError::MissingArgument),
            ("textpos 5 x", ParseError::BadNumber),
            ("textpos 1001 0", ParseError::OutOfRange),
            ("textpos 0 2401", ParseError::OutOfRange),
            ("textpos -1001 0", ParseError::OutOfRange),
            ("textpos 0 -601", ParseError::OutOfRange),
            ("textpos 0 99999999999", ParseError::OutOfRange),
            ("textpos 0 -99999999999", ParseError::OutOfRange),
            ("textpos 1 2 3", ParseError::ExtraArgument),
            ("textdir x", ParseError::BadNumber),
            ("textdir 3601", ParseError::OutOfRange),
            ("textfront -3601", ParseError::OutOfRange),
            ("textfront 1 2", ParseError::ExtraArgument),
        ];
        for (line, error) in cases {
            assert_eq!(parse(line), Err(error), "{line}");
        }
    }

    fn note_of(line: &str) -> Note {
        match parse(line) {
            Ok(Command::Note(note)) => note,
            other => panic!("{line}: {other:?}"),
        }
    }

    #[test]
    fn note_takes_height_and_colour_and_uses_the_defaults() {
        let note = note_of("note 0.5 ff0000");
        assert_eq!(note.height, 0.5);
        assert_eq!(note.color, Rgb::new(255, 0, 0));
        assert_eq!(note.ms, DEFAULT_MS);
        assert_eq!(note.strength, 1.0);
        assert_eq!(note_of("note 0 00FF00").height, 0.0);
        assert_eq!(note_of("note 1 00ff00").height, 1.0);
    }

    #[test]
    fn note_takes_the_fade_time_and_the_strength() {
        let note = note_of("note 0.25 37474f 1200 0.5");
        assert_eq!((note.ms, note.strength), (1200, 0.5));
        assert_eq!(note_of("note 0.25 37474f 50").ms, MIN_MS);
        assert_eq!(note_of("note 0.25 37474f 10000").ms, MAX_MS);
        assert_eq!(note_of("  note   0.25 37474f  ").ms, DEFAULT_MS);
    }

    #[test]
    fn note_refuses_bad_values() {
        use ParseError::*;
        let cases = [
            ("note", MissingArgument),
            ("note 0.5", MissingArgument),
            ("note 1.5 ff0000", OutOfRange),
            ("note -0.1 ff0000", OutOfRange),
            ("note nan ff0000", OutOfRange),
            ("note inf ff0000", OutOfRange),
            ("note abc ff0000", BadNumber),
            ("note 0.5 ff00", BadColor),
            ("note 0.5 ff0000 10", OutOfRange),
            ("note 0.5 ff0000 20000", OutOfRange),
            ("note 0.5 ff0000 1.5", BadNumber),
            ("note 0.5 ff0000 600 1.5", OutOfRange),
            ("note 0.5 ff0000 600 -1", OutOfRange),
            ("note 0.5 ff0000 600 x", BadNumber),
            ("note 0.5 ff0000 600 1 1", ExtraArgument),
        ];
        for (line, error) in cases {
            assert_eq!(parse(line), Err(error), "{line}");
        }
    }
}
