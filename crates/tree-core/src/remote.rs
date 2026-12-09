//! The signed command envelope for remote commands (ADR 0003).
//!
//! A cloud relay sends one line of text:
//!
//! ```text
//! v1 <key_id> <counter> <mac> <command>
//! ```
//!
//! The MAC is HMAC-SHA256 over the text `v1\n<key_id>\n<counter>\n<command>`.
//! The key has 32 bytes. The counter must be larger than the last accepted
//! counter. The code saves the new counter in the store before the command
//! runs. After a power loss, an old command does not run again.
//! The code never writes a key to a log line, and `Debug` hides it.

use core::fmt::{self, Debug, Write};

use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

use crate::ports::KvStore;

/// The store key of the last accepted counter (8 bytes, little endian).
pub const COUNTER_KEY: &str = "remote_ctr";

/// The key id that the board uses now.
pub const KEY_ID: u8 = 1;

/// The longest command in bytes: `prog set ` and a program of `SOURCE_MAX` bytes.
pub const COMMAND_MAX: usize = crate::prog::SOURCE_MAX + 16;

/// The longest envelope in bytes: the command and at most 120 bytes of fields.
pub const ENVELOPE_MAX: usize = COMMAND_MAX + 120;

/// The highest key id.
const KEY_ID_MAX: u8 = 99;

/// The length of a key in bytes.
const KEY_LEN: usize = 32;

/// The length of a MAC as hex characters.
const MAC_HEX_LEN: usize = 64;

/// The length of a decimal `u64` in characters.
const DECIMAL_MAX: usize = 20;

type HmacSha256 = Hmac<Sha256>;

/// An error from the envelope code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoteError {
    /// The line does not follow the envelope format.
    BadFormat,
    /// The version is not `v1`.
    BadVersion,
    /// The key ring has no key with this id.
    UnknownKey,
    /// The MAC is wrong.
    BadMac,
    /// The counter is not larger than the last accepted counter.
    Replay,
    /// The command is longer than `COMMAND_MAX` bytes.
    CommandTooLong,
    /// The store did not save the counter.
    StoreFailed,
}

/// A secret key of 32 bytes. `Debug` does not show the bytes.
#[derive(Clone)]
pub struct RemoteKey([u8; KEY_LEN]);

impl RemoteKey {
    pub const fn new(bytes: [u8; KEY_LEN]) -> Self {
        Self(bytes)
    }
}

impl Debug for RemoteKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RemoteKey(<hidden>)")
    }
}

/// The keys of the board. Now it has one key with one id.
#[derive(Clone, Debug)]
pub struct KeyRing {
    id: u8,
    key: RemoteKey,
}

impl KeyRing {
    pub const fn new(id: u8, key: RemoteKey) -> Self {
        Self { id, key }
    }

    fn lookup(&self, id: u8) -> Option<&RemoteKey> {
        (id == self.id).then_some(&self.key)
    }
}

/// The last accepted counter. It lives in the store under `COUNTER_KEY`.
#[derive(Debug)]
pub struct CounterStore<S> {
    store: S,
    last: u64,
}

impl<S: KvStore> CounterStore<S> {
    /// Read the last counter. A missing record gives 0. A damaged record gives
    /// the highest counter, so the code rejects each envelope.
    pub fn new(store: S) -> Self {
        let mut buf = [0u8; 16];
        let last = match store.get(COUNTER_KEY, &mut buf) {
            None => 0,
            Some(8) => buf
                .first_chunk()
                .map_or(u64::MAX, |c| u64::from_le_bytes(*c)),
            Some(_) => u64::MAX,
        };
        Self { store, last }
    }

    /// The last accepted counter.
    pub const fn last(&self) -> u64 {
        self.last
    }

    /// Give the store back.
    pub fn into_inner(self) -> S {
        self.store
    }

    /// Save `counter` when it is larger than the last one.
    fn accept(&mut self, counter: u64) -> Result<(), RemoteError> {
        if counter <= self.last {
            return Err(RemoteError::Replay);
        }
        self.store
            .set(COUNTER_KEY, &counter.to_le_bytes())
            .map_err(|_| RemoteError::StoreFailed)?;
        self.last = counter;
        Ok(())
    }
}

/// An envelope that passed all checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Envelope<'a> {
    pub key_id: u8,
    pub counter: u64,
    pub command: &'a str,
}

/// The fields of a line. The checks of the MAC and the counter are not done yet.
struct Fields<'a> {
    key_id: u8,
    counter: u64,
    mac: [u8; 32],
    command: &'a str,
}

/// Return `true` for digits only, with no leading zero (except for "0").
fn is_canonical_decimal(text: &str) -> bool {
    text.bytes().all(|b| b.is_ascii_digit()) && (text == "0" || !text.starts_with('0'))
}

fn parse_decimal(text: &str) -> Result<u64, RemoteError> {
    if !is_canonical_decimal(text) {
        return Err(RemoteError::BadFormat);
    }
    text.parse().map_err(|_| RemoteError::BadFormat)
}

fn parse_key_id(text: &str) -> Result<u8, RemoteError> {
    let id = u8::try_from(parse_decimal(text)?).map_err(|_| RemoteError::BadFormat)?;
    (id <= KEY_ID_MAX)
        .then_some(id)
        .ok_or(RemoteError::BadFormat)
}

fn parse_counter(text: &str) -> Result<u64, RemoteError> {
    match parse_decimal(text)? {
        0 => Err(RemoteError::BadFormat),
        counter => Ok(counter),
    }
}

/// Convert one lower-case hex character to its value.
const fn nibble(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        _ => None,
    }
}

fn hex_byte(pair: &[u8; 2]) -> Option<u8> {
    let [high, low] = *pair;
    Some(nibble(high)? << 4 | nibble(low)?)
}

/// Decode 64 lower-case hex characters to 32 bytes.
fn decode_mac(text: &str) -> Result<[u8; 32], RemoteError> {
    let mut out = [0u8; 32];
    let (pairs, _) = text.as_bytes().as_chunks::<2>();
    if text.len() != MAC_HEX_LEN {
        return Err(RemoteError::BadFormat);
    }
    for (byte, pair) in out.iter_mut().zip(pairs.iter()) {
        *byte = hex_byte(pair).ok_or(RemoteError::BadFormat)?;
    }
    Ok(out)
}

fn check_command(command: &str) -> Result<(), RemoteError> {
    if command.len() > COMMAND_MAX {
        return Err(RemoteError::CommandTooLong);
    }
    let plain = command.bytes().all(|b| b == b' ' || b.is_ascii_graphic());
    let trimmed = !command.is_empty() && command.trim_matches(' ') == command;
    (plain && trimmed)
        .then_some(())
        .ok_or(RemoteError::BadFormat)
}

/// Split a line into five parts. The command is the last part and can have spaces.
/// The first part must be `v1`.
fn split_line(line: &str) -> Result<[&str; 5], RemoteError> {
    if line.len() > ENVELOPE_MAX {
        return Err(RemoteError::BadFormat);
    }
    let parts: heapless::Vec<&str, 5> = line.splitn(5, ' ').collect();
    let parts = <[&str; 5]>::try_from(parts.as_slice()).map_err(|_| RemoteError::BadFormat)?;
    match parts {
        ["v1", ..] => Ok(parts),
        _ => Err(RemoteError::BadVersion),
    }
}

fn parse_fields(line: &str) -> Result<Fields<'_>, RemoteError> {
    let [_, key_id, counter, mac, command] = split_line(line)?;
    check_command(command)?;
    Ok(Fields {
        key_id: parse_key_id(key_id)?,
        counter: parse_counter(counter)?,
        mac: decode_mac(mac)?,
        command,
    })
}

/// Start the HMAC with the MAC input `v1\n<key_id>\n<counter>\n<command>`.
fn start_mac(key: &[u8], key_id: &str, counter: &str, command: &str) -> HmacSha256 {
    let mut mac = HmacSha256::new_from_slice(key).expect("HMAC accepts keys of any length");
    for part in ["v1\n", key_id, "\n", counter, "\n", command] {
        mac.update(part.as_bytes());
    }
    mac
}

fn verify(key: &RemoteKey, fields: &Fields<'_>) -> Result<(), RemoteError> {
    let id = decimal(fields.key_id.into());
    let counter = decimal(fields.counter);
    start_mac(&key.0, &id, &counter, fields.command)
        .verify_slice(&fields.mac)
        .map_err(|_| RemoteError::BadMac)
}

/// Parse and check one envelope. On success, save the new counter and return the command.
///
/// The checks run in this order: format, version, key id, MAC, counter, save.
/// The code saves the counter before the caller runs the command.
pub fn open_envelope<'a>(
    line: &'a str,
    keys: &KeyRing,
    counters: &mut CounterStore<impl KvStore>,
) -> Result<Envelope<'a>, RemoteError> {
    let fields = parse_fields(line)?;
    let key = keys.lookup(fields.key_id).ok_or(RemoteError::UnknownKey)?;
    verify(key, &fields)?;
    counters.accept(fields.counter)?;
    Ok(Envelope {
        key_id: fields.key_id,
        counter: fields.counter,
        command: fields.command,
    })
}

/// A writer that fills a byte slice.
struct SliceWriter<'a> {
    buf: &'a mut [u8],
    len: usize,
}

impl Write for SliceWriter<'_> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        let end = self.len + text.len();
        self.buf
            .get_mut(self.len..end)
            .ok_or(fmt::Error)?
            .copy_from_slice(text.as_bytes());
        self.len = end;
        Ok(())
    }
}

fn decimal(value: u64) -> heapless::String<DECIMAL_MAX> {
    let mut text = heapless::String::new();
    text.write_fmt(format_args!("{value}")).ok();
    text
}

fn hex(bytes: &[u8]) -> heapless::String<MAC_HEX_LEN> {
    let mut text = heapless::String::new();
    for byte in bytes {
        text.write_fmt(format_args!("{byte:02x}")).ok();
    }
    text
}

/// Make an envelope (for tests and for the host tools). Return its length in bytes.
pub fn seal_envelope(
    key_id: u8,
    counter: u64,
    command: &str,
    key: &[u8; 32],
    out: &mut [u8],
) -> Result<usize, RemoteError> {
    check_command(command)?;
    let id = decimal(key_id.into());
    let ctr = decimal(counter);
    parse_key_id(&id)?;
    parse_counter(&ctr)?;
    let mac = start_mac(key, &id, &ctr, command).finalize().into_bytes();
    let mut writer = SliceWriter { buf: out, len: 0 };
    write!(writer, "v1 {id} {ctr} {} {command}", hex(&mac)).map_err(|_| RemoteError::BadFormat)?;
    Ok(writer.len)
}

#[cfg(test)]
mod tests {
    use std::format;
    use std::string::String;

    use proptest::prelude::*;

    use super::*;
    use crate::testing::FakeStore;
    use RemoteError::*;

    const KEY_B: [u8; 32] = [0x0b; 32];
    const KEY_A: [u8; 32] = [0xaa; 32];
    const MAC_1: &str = "bc663e18e821a90b2aef6e9e4199b6951a3f88c80e6765bb08f32a99b8cc37e6";
    const MAC_2: &str = "46f6e4f70d4e204ff4028d53edc618a7867a395543da7e83af7cf3a682463647";
    const MAC_3: &str = "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843";

    fn counters() -> CounterStore<FakeStore> {
        CounterStore::new(FakeStore::default())
    }

    fn seal(key_id: u8, counter: u64, command: &str) -> String {
        let mut out = [0u8; ENVELOPE_MAX];
        let len = seal_envelope(key_id, counter, command, &KEY_B, &mut out).unwrap();
        String::from(core::str::from_utf8(&out[..len]).unwrap())
    }

    fn open_with(
        line: &str,
        key: [u8; 32],
        store: &mut CounterStore<FakeStore>,
    ) -> Result<u64, RemoteError> {
        let keys = KeyRing::new(KEY_ID, RemoteKey::new(key));
        open_envelope(line, &keys, store).map(|envelope| envelope.counter)
    }

    fn open(line: &str, store: &mut CounterStore<FakeStore>) -> Result<u64, RemoteError> {
        open_with(line, KEY_B, store)
    }

    fn open_new(line: &str) -> Result<u64, RemoteError> {
        open(line, &mut counters())
    }

    fn mac_of(line: &str) -> String {
        String::from(line.split(' ').nth(3).unwrap())
    }

    fn mac_hex(key: &[u8], input: &str) -> String {
        let mut mac = HmacSha256::new_from_slice(key).unwrap();
        mac.update(input.as_bytes());
        String::from(hex(&mac.finalize().into_bytes()).as_str())
    }

    #[test]
    fn test_vectors_match() {
        let vectors = [
            (&KEY_B[..], "v1\n1\n1\neffect solid", MAC_1),
            (&KEY_A[..], "v1\n1\n42\nbrightness 60", MAC_2),
            (b"Jefe", "what do ya want for nothing?", MAC_3),
        ];
        for (key, input, expected) in vectors {
            assert_eq!(mac_hex(key, input), expected);
        }
    }

    #[test]
    fn seal_makes_the_known_line() {
        assert_eq!(
            seal(1, 1, "effect solid"),
            format!("v1 1 1 {MAC_1} effect solid")
        );
    }

    #[test]
    fn seal_and_open_use_the_second_vector() {
        let mut out = [0u8; ENVELOPE_MAX];
        let len = seal_envelope(1, 42, "brightness 60", &KEY_A, &mut out).unwrap();
        let line = core::str::from_utf8(&out[..len]).unwrap();
        assert_eq!(line, format!("v1 1 42 {MAC_2} brightness 60"));
        assert_eq!(open_with(line, KEY_A, &mut counters()), Ok(42));
    }

    #[test]
    fn round_trip_gives_the_command() {
        let mut store = counters();
        let line = seal(1, 7, "effect rainbow speed 3");
        let envelope =
            open_envelope(&line, &KeyRing::new(1, RemoteKey::new(KEY_B)), &mut store).unwrap();
        assert_eq!(envelope.command, "effect rainbow speed 3");
        assert_eq!((envelope.key_id, envelope.counter, store.last()), (1, 7, 7));
    }

    #[test]
    fn a_changed_byte_gives_bad_mac() {
        let line = seal(1, 5, "effect solid");
        let mut store = counters();
        for (from, to) in [("solid", "solie"), (" 5 ", " 6 "), ("v1 1 ", "v1 11 ")] {
            let keys = KeyRing::new(if to == "v1 11 " { 11 } else { 1 }, RemoteKey::new(KEY_B));
            let changed = line.replace(from, to);
            let result = open_envelope(&changed, &keys, &mut store);
            assert_eq!(result.unwrap_err(), BadMac);
        }
        assert_eq!(open_with(&line, KEY_A, &mut store), Err(BadMac));
        assert_eq!(store.last(), 0);
    }

    #[test]
    fn an_unknown_key_id_is_rejected() {
        assert_eq!(open_new(&seal(2, 1, "off")), Err(UnknownKey));
    }

    #[test]
    fn the_same_or_a_smaller_counter_is_a_replay() {
        let mut store = counters();
        assert_eq!(open(&seal(1, 10, "off"), &mut store), Ok(10));
        for counter in [10, 9, 1] {
            assert_eq!(open(&seal(1, counter, "off"), &mut store), Err(Replay));
        }
        assert_eq!(open(&seal(1, u64::MAX, "off"), &mut store), Ok(u64::MAX));
    }

    #[test]
    fn a_restart_keeps_the_counter() {
        let mut first = counters();
        open(&seal(1, 3, "off"), &mut first).unwrap();
        let mut second = CounterStore::new(first.into_inner());
        assert_eq!(second.last(), 3);
        assert_eq!(open(&seal(1, 3, "off"), &mut second), Err(Replay));
    }

    #[test]
    fn a_damaged_record_rejects_each_envelope() {
        let mut store = FakeStore::default();
        store.entries.insert(COUNTER_KEY.into(), std::vec![1, 2, 3]);
        let mut store = CounterStore::new(store);
        assert_eq!(open(&seal(1, u64::MAX, "off"), &mut store), Err(Replay));
    }

    #[test]
    fn a_failing_store_rejects_the_envelope() {
        let mut store = counters();
        let line = seal(1, 1, "off");
        store.store.fail = true;
        assert_eq!(open(&line, &mut store), Err(StoreFailed));
        assert_eq!(store.last(), 0);
        store.store.fail = false;
        assert_eq!(open(&line, &mut store), Ok(1));
    }

    #[test]
    fn bad_lines_give_bad_format() {
        let good = seal(1, 1, "off");
        let mac = mac_of(&good);
        let bad_mac = |new: String| good.replace(&mac, &new);
        let head = |new: &str| good.replace("v1 1 1", new);
        let lines = [
            String::new(),
            "v1".into(),
            "v1 1 1 off".into(),
            head("v1 1 01"),
            head("v1 1 0"),
            head("v1 01 1"),
            head("v1 100 1"),
            head("v1 1 18446744073709551616"),
            head("v1 1 +1"),
            head("v1 1 1 1"),
            format!("{good} "),
            format!("{good}\n"),
            good.replace("off", " off"),
            good.replace("v1 1 1 ", "v1 1 1  "),
            good.replace(" off", " "),
            bad_mac(mac.to_uppercase()),
            bad_mac(mac[1..].into()),
            bad_mac(format!("{mac}0")),
            bad_mac(format!("g{}", &mac[1..])),
        ];
        for line in lines {
            assert_eq!(open_new(&line), Err(BadFormat), "{line:?}");
        }
    }

    #[test]
    fn other_versions_are_rejected() {
        assert_eq!(
            open_new(&seal(1, 1, "off").replacen("v1", "v2", 1)),
            Err(BadVersion)
        );
    }

    #[test]
    fn the_limits_of_the_lengths_hold() {
        let long = "a".repeat(COMMAND_MAX + 1);
        let mut out = [0u8; ENVELOPE_MAX + 100];
        assert_eq!(
            seal_envelope(1, 1, &long, &KEY_B, &mut out),
            Err(CommandTooLong)
        );
        let line = format!("v1 1 1 {} {long}", "0".repeat(64));
        assert_eq!(open_new(&line), Err(CommandTooLong));
        assert_eq!(
            open_new(&format!("{line}{}", "a".repeat(ENVELOPE_MAX))),
            Err(BadFormat)
        );
        assert_eq!(open_new(&seal(1, 1, &long[1..])), Ok(1));
    }

    #[test]
    fn seal_rejects_bad_input() {
        let mut out = [0u8; ENVELOPE_MAX];
        for (id, counter, command, len) in [
            (100, 1, "off", 300),
            (1, 0, "off", 300),
            (1, 1, "", 300),
            (1, 1, "off", 20),
        ] {
            let sealed = seal_envelope(id, counter, command, &KEY_B, &mut out[..len]);
            assert_eq!(sealed, Err(BadFormat));
        }
    }

    #[test]
    fn debug_hides_the_key() {
        let key = RemoteKey::new([0x5a; 32]);
        let text = format!("{key:?} {:?}", KeyRing::new(1, key.clone()));
        for hidden in ["5a", "90", "0x5a"] {
            assert!(!text.contains(hidden), "{text}");
        }
    }

    proptest! {
        #[test]
        fn random_text_does_not_panic(line in "\\PC{0,400}") {
            let _ = open_new(&line);
        }

        #[test]
        fn random_fields_do_not_panic(
            id in "[0-9a-z]{0,3}", counter in "[0-9]{0,21}", mac in "[0-9a-f]{0,66}",
            command in "[ -~]{0,210}",
        ) {
            let _ = open_new(&format!("v1 {id} {counter} {mac} {command}"));
        }

        #[test]
        fn sealed_text_always_opens(counter in 1..=u64::MAX, command in "[!-~]([ -~]{0,198}[!-~])?") {
            prop_assert_eq!(open_new(&seal(1, counter, &command)), Ok(counter));
        }
    }

    #[test]
    fn a_program_of_the_largest_size_fits_in_one_envelope() {
        let program = "function render3D(i, x, y, z) { rgb(1, 0, 0) }";
        let filler = " ;".repeat((crate::prog::SOURCE_MAX - program.len()) / 2);
        let command = format!("prog set {program}{filler}");
        assert!(command.len() <= COMMAND_MAX);
        assert_eq!(open_new(&seal(1, 1, &command)), Ok(1));
    }
}
