//! The text command language. The page, the bot and the tests use this parser.

use core::num::{IntErrorKind, ParseIntError};
use core::str::SplitWhitespace;

use crate::color::Rgb;
use crate::effect::find_effect;

/// The two colour slots of an effect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    A,
    B,
}

/// A command for the engine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
    ScanStart,
    ScanStop,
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
    /// A whole number is above 100.
    OutOfRange,
    /// The effect name is not in `EFFECTS`.
    UnknownEffect,
    /// The colour slot is not `a` or `b`.
    UnknownSlot,
    /// The colour is not six hexadecimal digits.
    BadColor,
    /// The word after `scan` is not `start` or `stop`.
    UnknownScanAction,
}

type Words<'a> = SplitWhitespace<'a>;

/// Parse one line of text into a command.
pub fn parse(line: &str) -> Result<Command, ParseError> {
    let mut words = line.split_whitespace();
    let name = words.next().ok_or(ParseError::Empty)?;
    let command = parse_word(name, &mut words)?;
    match words.next() {
        Some(_) => Err(ParseError::ExtraArgument),
        None => Ok(command),
    }
}

fn parse_word(name: &str, words: &mut Words) -> Result<Command, ParseError> {
    match name {
        "on" => Ok(Command::On),
        "off" => Ok(Command::Off),
        "status" => Ok(Command::Status),
        "color" => parse_color(words),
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
        "scan" => Some(parse_scan),
        _ => None,
    }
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

/// A number that is too large for `u32` is out of range. Other errors are bad numbers.
fn number_error(error: ParseIntError) -> ParseError {
    match error.kind() {
        IntErrorKind::PosOverflow => ParseError::OutOfRange,
        _ => ParseError::BadNumber,
    }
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

fn parse_scan(action: &str) -> Result<Command, ParseError> {
    match action {
        "start" => Ok(Command::ScanStart),
        "stop" => Ok(Command::ScanStop),
        _ => Err(ParseError::UnknownScanAction),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn simple_commands() {
        assert_eq!(parse("on"), Ok(Command::On));
        assert_eq!(parse("off"), Ok(Command::Off));
        assert_eq!(parse("status"), Ok(Command::Status));
        assert_eq!(parse("scan start"), Ok(Command::ScanStart));
        assert_eq!(parse("scan stop"), Ok(Command::ScanStop));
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
            ("effect fire", ParseError::UnknownEffect),
            ("color c ffffff", ParseError::UnknownSlot),
            ("color a fff", ParseError::BadColor),
            ("color a gggggg", ParseError::BadColor),
            ("color a +fffff", ParseError::BadColor),
            ("scan now", ParseError::UnknownScanAction),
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
        fn random_words_do_not_panic(line in "(on|off|effect|color|scan|a|b|[0-9a-f]{0,7}| |-){0,8}") {
            let _ = parse(&line);
        }

        #[test]
        fn valid_percent_round_trips(value in 0u8..=100) {
            let line = std::format!("brightness {value}");
            prop_assert_eq!(parse(&line), Ok(Command::Brightness(value)));
        }
    }
}
