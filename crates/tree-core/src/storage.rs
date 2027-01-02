//! The binary storage format of the configuration and of the position table.
//!
//! Each record has the same layout. All numbers are little endian.
//!
//! | Bytes | Content |
//! |-------|---------|
//! | 1 | magic byte (one value for each record kind) |
//! | 1 | format version |
//! | n | payload |
//! | 4 | CRC-32 (IEEE) of all bytes before it |
//!
//! The functions work on byte slices. They do not allocate and they do not panic.

use crate::color::Rgb;
use crate::config::{Config, DataSpeed, NAME_MAX, WifiMode};
use crate::frame::{MAX_PIXELS, PixelPos};
use crate::layout::{Layout, Surface, TextMode};
use crate::look::{Look, PALETTES, Palette, SCALE_MAX_MM, SCALE_MIN_MM};
use crate::order::ColorOrder;
use crate::show::Show;
use crate::text::{TEXT_MAX, Text};

const CONFIG_MAGIC: u8 = 0xC0;
const POSITIONS_MAGIC: u8 = 0xD0;
const LOOK_MAGIC: u8 = 0xE0;
const TEXT_MAGIC: u8 = 0xF0;
const LAYOUT_MAGIC: u8 = 0xF1;
const SHOW_MAGIC: u8 = 0xE1;
/// The boot record payload: the boot count (4 bytes).
const BOOT_PAYLOAD_LEN: usize = 4;
const BOOT_MAGIC: u8 = 0xE2;
/// The layout payload: mode, surface, spin (1 byte each), x and z offsets and the
/// two angles (2 bytes each).
const LAYOUT_PAYLOAD_LEN: usize = 11;
/// The text payload: the length (1 byte) and the bytes of the text.
const TEXT_PAYLOAD_LEN: usize = 1 + TEXT_MAX;
/// The look payload: scale (2 bytes), seed (4 bytes) and palette (1 byte).
const LOOK_PAYLOAD_LEN: usize = 7;
/// The show payload: the length of the effect name (1 byte), the effect name
/// (16 bytes), the speed, the brightness, the flags, colour A and colour B.
const SHOW_PAYLOAD_LEN: usize = 26;
/// The longest effect name in the show record.
const SHOW_NAME_LEN: usize = crate::show::EFFECT_NAME_LEN;
const VERSION: u8 = 1;
/// Magic byte, version byte and CRC-32.
const OVERHEAD: usize = 6;
const CRC_LEN: usize = 4;
const CONFIG_PAYLOAD_LEN: usize = 11 + NAME_MAX;
/// The config payload size before the Snake walls flag. The flag is the last byte.
const CAPTIVE_CONFIG_PAYLOAD_LEN: usize = 10 + NAME_MAX;
/// The config payload size before the captive portal flag. The name starts at byte 9.
/// The decoder reads the old layouts, so an update keeps the saved settings.
const OLD_CONFIG_PAYLOAD_LEN: usize = 9 + NAME_MAX;
/// The offset of the Snake walls flag in the config payload.
const WALLS_AT: usize = 10 + NAME_MAX;
const POSITION_LEN: usize = 6;
const COUNT_LEN: usize = 2;

/// The size of an encoded `Config` in bytes.
pub const CONFIG_LEN: usize = CONFIG_PAYLOAD_LEN + OVERHEAD;

/// An error from the storage format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StorageError {
    /// The input has fewer bytes than the smallest record.
    TooShort,
    /// The first byte is not the magic byte of this record kind.
    BadMagic,
    /// The format version is not supported.
    BadVersion,
    /// The CRC-32 does not match the data.
    BadCrc,
    /// The payload size does not match the record kind or the stored count.
    BadLength,
    /// A field has a value that is not allowed.
    InvalidField,
    /// The output buffer is too small.
    BufferTooSmall,
}

/// Return the CRC-32 (IEEE 802.3, reflected, polynomial 0xEDB88320) of `data`.
pub(crate) fn crc32(data: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for byte in data {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xEDB8_8320 & (crc & 1).wrapping_neg());
        }
    }
    !crc
}

/// Write a record to `out`. The payload starts as zeros. `fill` writes the payload.
/// Return the record size.
fn write_record(
    out: &mut [u8],
    magic: u8,
    payload_len: usize,
    fill: impl FnOnce(&mut [u8]),
) -> Result<usize, StorageError> {
    let total = payload_len + OVERHEAD;
    let record = out.get_mut(..total).ok_or(StorageError::BufferTooSmall)?;
    let (body, crc) = record.split_at_mut(total - CRC_LEN);
    body[0] = magic;
    body[1] = VERSION;
    body[2..].fill(0);
    fill(&mut body[2..]);
    crc.copy_from_slice(&crc32(body).to_le_bytes());
    Ok(total)
}

/// Check the magic byte and the version.
fn check_header(header: [u8; 2], magic: u8) -> Result<(), StorageError> {
    if header[0] != magic {
        return Err(StorageError::BadMagic);
    }
    if header[1] != VERSION {
        return Err(StorageError::BadVersion);
    }
    Ok(())
}

/// Check a record and return its payload.
fn read_record(bytes: &[u8], magic: u8) -> Result<&[u8], StorageError> {
    if bytes.len() < OVERHEAD {
        return Err(StorageError::TooShort);
    }
    check_header([bytes[0], bytes[1]], magic)?;
    let (body, crc) = bytes.split_at(bytes.len() - CRC_LEN);
    if crc != crc32(body).to_le_bytes() {
        return Err(StorageError::BadCrc);
    }
    Ok(&body[2..])
}

fn read_u16(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([bytes[at], bytes[at + 1]])
}

fn read_i16(bytes: &[u8], at: usize) -> i16 {
    i16::from_le_bytes([bytes[at], bytes[at + 1]])
}

/// Write a `Config` to `out`. Return the number of bytes written.
pub fn encode_config(config: &Config, out: &mut [u8]) -> Result<usize, StorageError> {
    if !config.pixel_count_is_valid() {
        return Err(StorageError::InvalidField);
    }
    write_record(out, CONFIG_MAGIC, CONFIG_PAYLOAD_LEN, |p| {
        p[0..2].copy_from_slice(&config.pixel_count.to_le_bytes());
        p[2] = config.color_order as u8;
        p[3] = config.data_speed as u8;
        p[4..6].copy_from_slice(&config.current_limit_ma.to_le_bytes());
        p[6] = config.wifi_mode as u8;
        p[7] = config.name.len() as u8;
        p[8] = config.brightness_cap;
        p[9] = u8::from(config.captive_portal);
        p[10..10 + config.name.len()].copy_from_slice(config.name.as_bytes());
        p[WALLS_AT] = u8::from(config.snake_walls);
    })
}

/// Return the payload of a config record as a fixed-size array.
/// An old payload gets the captive portal flag on and the Snake walls flag off.
fn config_payload(bytes: &[u8]) -> Result<[u8; CONFIG_PAYLOAD_LEN], StorageError> {
    let payload = read_record(bytes, CONFIG_MAGIC)?;
    match payload.len() {
        OLD_CONFIG_PAYLOAD_LEN => Ok(upgrade_payload(payload)),
        CAPTIVE_CONFIG_PAYLOAD_LEN => Ok(widen_payload(payload)),
        _ => payload.try_into().map_err(|_| StorageError::BadLength),
    }
}

/// Move the name of an old payload one byte up and set the captive portal flag.
/// The Snake walls flag is off.
fn upgrade_payload(old: &[u8]) -> [u8; CONFIG_PAYLOAD_LEN] {
    let mut p = [0u8; CONFIG_PAYLOAD_LEN];
    p[..9].copy_from_slice(&old[..9]);
    p[9] = 1;
    p[10..10 + NAME_MAX].copy_from_slice(&old[9..]);
    p
}

/// Add the Snake walls flag (off) to a payload that has the captive portal flag.
fn widen_payload(old: &[u8]) -> [u8; CONFIG_PAYLOAD_LEN] {
    let mut p = [0u8; CONFIG_PAYLOAD_LEN];
    p[..old.len()].copy_from_slice(old);
    p
}

fn parse_modes(
    p: &[u8; CONFIG_PAYLOAD_LEN],
) -> Result<(ColorOrder, DataSpeed, WifiMode), StorageError> {
    let order = ColorOrder::from_index(p[2]).ok_or(StorageError::InvalidField)?;
    let speed = DataSpeed::from_u8(p[3]).ok_or(StorageError::InvalidField)?;
    let wifi = WifiMode::from_u8(p[6]).ok_or(StorageError::InvalidField)?;
    Ok((order, speed, wifi))
}

fn parse_count(p: &[u8; CONFIG_PAYLOAD_LEN]) -> Result<u16, StorageError> {
    let count = read_u16(p, 0);
    if usize::from(count) > MAX_PIXELS {
        return Err(StorageError::InvalidField);
    }
    Ok(count)
}

fn parse_name(p: &[u8; CONFIG_PAYLOAD_LEN]) -> Result<heapless::String<NAME_MAX>, StorageError> {
    let raw = p[10..WALLS_AT].get(..usize::from(p[7]));
    raw.and_then(|b| core::str::from_utf8(b).ok())
        .and_then(|s| heapless::String::try_from(s).ok())
        .ok_or(StorageError::InvalidField)
}

/// Read a `Config` from `bytes`. The input must hold exactly one record.
pub fn decode_config(bytes: &[u8]) -> Result<Config, StorageError> {
    let p = &config_payload(bytes)?;
    let (color_order, data_speed, wifi_mode) = parse_modes(p)?;
    Ok(Config {
        pixel_count: parse_count(p)?,
        color_order,
        data_speed,
        current_limit_ma: read_u16(p, 4),
        brightness_cap: p[8],
        wifi_mode,
        captive_portal: p[9] != 0,
        snake_walls: p[WALLS_AT] != 0,
        name: parse_name(p)?,
    })
}

/// The size of an encoded `Look` in bytes.
pub const LOOK_LEN: usize = LOOK_PAYLOAD_LEN + OVERHEAD;

/// Write a `Look` to `out`. Return the number of bytes written.
/// The palette byte is 0 for `custom`, or the table index plus one.
pub fn encode_look(look: &Look, out: &mut [u8]) -> Result<usize, StorageError> {
    write_record(out, LOOK_MAGIC, LOOK_PAYLOAD_LEN, |p| {
        p[0..2].copy_from_slice(&look.scale_mm.to_le_bytes());
        p[2..6].copy_from_slice(&look.seed.to_le_bytes());
        p[6] = palette_byte(look.palette);
    })
}

fn palette_byte(palette: Option<&'static Palette>) -> u8 {
    palette
        .and_then(|p| PALETTES.iter().position(|q| q == p))
        .map_or(0, |index| index as u8 + 1)
}

fn palette_from_byte(byte: u8) -> Result<Option<&'static Palette>, StorageError> {
    match usize::from(byte).checked_sub(1) {
        None => Ok(None),
        Some(index) => PALETTES
            .get(index)
            .map(Some)
            .ok_or(StorageError::InvalidField),
    }
}

/// Read a `Look` from `bytes`. The input must hold exactly one record.
pub fn decode_look(bytes: &[u8]) -> Result<Look, StorageError> {
    let p: [u8; LOOK_PAYLOAD_LEN] = read_record(bytes, LOOK_MAGIC)?
        .try_into()
        .map_err(|_| StorageError::BadLength)?;
    let scale_mm = read_u16(&p, 0);
    if !(SCALE_MIN_MM..=SCALE_MAX_MM).contains(&scale_mm) {
        return Err(StorageError::InvalidField);
    }
    Ok(Look {
        scale_mm,
        seed: u32::from_le_bytes([p[2], p[3], p[4], p[5]]),
        palette: palette_from_byte(p[6])?,
    })
}

/// The size of an encoded `Text` in bytes.
pub const TEXT_LEN: usize = TEXT_PAYLOAD_LEN + OVERHEAD;

/// Write a `Text` to `out`. Return the number of bytes written.
pub fn encode_text(text: &Text, out: &mut [u8]) -> Result<usize, StorageError> {
    let bytes = text.as_str().as_bytes();
    write_record(out, TEXT_MAGIC, TEXT_PAYLOAD_LEN, |p| {
        p[0] = bytes.len() as u8;
        p[1..=bytes.len()].copy_from_slice(bytes);
    })
}

/// Read a `Text` from `bytes`. The input must hold exactly one record.
pub fn decode_text(bytes: &[u8]) -> Result<Text, StorageError> {
    let p: [u8; TEXT_PAYLOAD_LEN] = read_record(bytes, TEXT_MAGIC)?
        .try_into()
        .map_err(|_| StorageError::BadLength)?;
    let text = p
        .get(1..=usize::from(p[0]))
        .and_then(|b| core::str::from_utf8(b).ok())
        .ok_or(StorageError::InvalidField)?;
    Text::new(text).map_err(|_| StorageError::InvalidField)
}

/// The size of an encoded `Layout` in bytes.
pub const LAYOUT_LEN: usize = LAYOUT_PAYLOAD_LEN + OVERHEAD;

/// Write a `Layout` to `out`. Return the number of bytes written.
pub fn encode_layout(layout: &Layout, out: &mut [u8]) -> Result<usize, StorageError> {
    write_record(out, LAYOUT_MAGIC, LAYOUT_PAYLOAD_LEN, |p| {
        p[0] = layout.mode as u8;
        p[1] = layout.surface as u8;
        p[2] = u8::from(layout.spin);
        p[3..5].copy_from_slice(&layout.x_mm.to_le_bytes());
        p[5..7].copy_from_slice(&layout.z_mm.to_le_bytes());
        p[7..9].copy_from_slice(&layout.dir_deg.to_le_bytes());
        p[9..11].copy_from_slice(&layout.front_deg.to_le_bytes());
    })
}

/// Read a `Layout` from `bytes`. The input must hold exactly one record.
pub fn decode_layout(bytes: &[u8]) -> Result<Layout, StorageError> {
    let p: [u8; LAYOUT_PAYLOAD_LEN] = read_record(bytes, LAYOUT_MAGIC)?
        .try_into()
        .map_err(|_| StorageError::BadLength)?;
    let layout = Layout {
        mode: pick(&[TextMode::Letters, TextMode::Scroll], p[0])?,
        surface: pick(&[Surface::Front, Surface::Around], p[1])?,
        spin: pick(&[false, true], p[2])?,
        x_mm: read_i16(&p, 3),
        z_mm: read_i16(&p, 5),
        dir_deg: read_u16(&p, 7),
        front_deg: read_u16(&p, 9),
    };
    layout
        .is_valid()
        .then_some(layout)
        .ok_or(StorageError::InvalidField)
}

/// Return the value of a table at the stored index.
fn pick<T: Copy>(table: &[T], index: u8) -> Result<T, StorageError> {
    table
        .get(usize::from(index))
        .copied()
        .ok_or(StorageError::InvalidField)
}

/// Return the size of an encoded position table with `count` positions.
pub const fn positions_len(count: usize) -> usize {
    COUNT_LEN + count * POSITION_LEN + OVERHEAD
}

/// Write a position table to `out`. Return the number of bytes written.
pub fn encode_positions(positions: &[PixelPos], out: &mut [u8]) -> Result<usize, StorageError> {
    if positions.len() > MAX_PIXELS {
        return Err(StorageError::InvalidField);
    }
    let payload_len = positions_len(positions.len()) - OVERHEAD;
    write_record(out, POSITIONS_MAGIC, payload_len, |p| {
        p[..COUNT_LEN].copy_from_slice(&(positions.len() as u16).to_le_bytes());
        for (chunk, pos) in p[COUNT_LEN..]
            .as_chunks_mut::<POSITION_LEN>()
            .0
            .iter_mut()
            .zip(positions)
        {
            chunk[0..2].copy_from_slice(&pos.x.to_le_bytes());
            chunk[2..4].copy_from_slice(&pos.y.to_le_bytes());
            chunk[4..6].copy_from_slice(&pos.z.to_le_bytes());
        }
    })
}

/// Return the stored count when the payload size matches it.
fn positions_count(payload: &[u8]) -> Result<usize, StorageError> {
    if payload.len() < COUNT_LEN {
        return Err(StorageError::BadLength);
    }
    let count = usize::from(read_u16(payload, 0));
    if count > MAX_PIXELS {
        return Err(StorageError::InvalidField);
    }
    if payload.len() != COUNT_LEN + count * POSITION_LEN {
        return Err(StorageError::BadLength);
    }
    Ok(count)
}

/// Read a position table from `bytes` into `out`. Return the number of positions.
pub fn decode_positions(bytes: &[u8], out: &mut [PixelPos]) -> Result<usize, StorageError> {
    let payload = read_record(bytes, POSITIONS_MAGIC)?;
    let count = positions_count(payload)?;
    let slots = out.get_mut(..count).ok_or(StorageError::BufferTooSmall)?;
    for (slot, chunk) in slots
        .iter_mut()
        .zip(payload[COUNT_LEN..].as_chunks::<POSITION_LEN>().0)
    {
        *slot = PixelPos::new(read_i16(chunk, 0), read_i16(chunk, 2), read_i16(chunk, 4));
    }
    Ok(count)
}

/// The size of an encoded `Show` in bytes.
pub const SHOW_LEN: usize = SHOW_PAYLOAD_LEN + OVERHEAD;

/// The flag bit of a tree that is on.
const SHOW_ON: u8 = 1;

/// The flag bit of a running program.
const SHOW_PROGRAM: u8 = 2;

/// Write a `Show` to `out`. Return the number of bytes written.
pub fn encode_show(show: &Show, out: &mut [u8]) -> Result<usize, StorageError> {
    let name = show.effect_name().as_bytes();
    if name.len() > SHOW_NAME_LEN {
        return Err(StorageError::InvalidField);
    }
    write_record(out, SHOW_MAGIC, SHOW_PAYLOAD_LEN, |p| {
        p[0] = name.len() as u8;
        p[1..1 + name.len()].copy_from_slice(name);
        p[17] = show.speed;
        p[18] = show.brightness;
        p[19] = u8::from(show.on) * SHOW_ON + u8::from(show.program) * SHOW_PROGRAM;
        p[20..23].copy_from_slice(&[show.color_a.r, show.color_a.g, show.color_a.b]);
        p[23..26].copy_from_slice(&[show.color_b.r, show.color_b.g, show.color_b.b]);
    })
}

/// Return true when the name, the speed, the brightness and the flags are valid.
fn show_fields_are_valid(p: &[u8; SHOW_PAYLOAD_LEN]) -> bool {
    let checks = [
        (1..=SHOW_NAME_LEN).contains(&usize::from(p[0])),
        p[17] <= 100,
        p[18] <= 100,
        p[19] & !(SHOW_ON | SHOW_PROGRAM) == 0,
    ];
    checks.iter().all(|ok| *ok)
}

/// Read a `Show` from `bytes`. A damaged record or a wrong value gives an error.
pub fn decode_show(bytes: &[u8]) -> Result<Show, StorageError> {
    let p: [u8; SHOW_PAYLOAD_LEN] = read_record(bytes, SHOW_MAGIC)?
        .try_into()
        .map_err(|_| StorageError::BadLength)?;
    if !show_fields_are_valid(&p) {
        return Err(StorageError::InvalidField);
    }
    let mut effect = [0u8; SHOW_NAME_LEN];
    effect[..usize::from(p[0])].copy_from_slice(&p[1..1 + usize::from(p[0])]);
    Ok(Show {
        effect,
        effect_len: p[0],
        speed: p[17],
        brightness: p[18],
        on: p[19] & SHOW_ON != 0,
        program: p[19] & SHOW_PROGRAM != 0,
        color_a: Rgb::new(p[20], p[21], p[22]),
        color_b: Rgb::new(p[23], p[24], p[25]),
    })
}

/// The size of an encoded boot count in bytes.
pub const BOOT_LEN: usize = BOOT_PAYLOAD_LEN + OVERHEAD;

/// Write a boot count to `out`. Return the number of bytes written.
pub fn encode_boots(boots: u32, out: &mut [u8]) -> Result<usize, StorageError> {
    write_record(out, BOOT_MAGIC, BOOT_PAYLOAD_LEN, |p| {
        p.copy_from_slice(&boots.to_le_bytes());
    })
}

/// Read a boot count from `bytes`.
pub fn decode_boots(bytes: &[u8]) -> Result<u32, StorageError> {
    let p: [u8; BOOT_PAYLOAD_LEN] = read_record(bytes, BOOT_MAGIC)?
        .try_into()
        .map_err(|_| StorageError::BadLength)?;
    Ok(u32::from_le_bytes(p))
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn sample_config() -> Config {
        Config {
            pixel_count: 300,
            color_order: ColorOrder::Grb,
            data_speed: DataSpeed::Khz400,
            current_limit_ma: 1500,
            brightness_cap: 80,
            wifi_mode: WifiMode::Station,
            captive_portal: false,
            snake_walls: true,
            name: heapless::String::try_from("tree").unwrap(),
        }
    }

    fn encoded_config() -> ([u8; CONFIG_LEN], usize) {
        let mut buf = [0u8; CONFIG_LEN];
        let n = encode_config(&sample_config(), &mut buf).unwrap();
        (buf, n)
    }

    fn sample_positions(n: usize) -> heapless::Vec<PixelPos, MAX_PIXELS> {
        (0..n as i16)
            .map(|i| PixelPos::new(i, -i, i.wrapping_mul(7)))
            .collect()
    }

    /// Fix the CRC of a record after a test changed a byte.
    fn reseal(buf: &mut [u8]) {
        let at = buf.len() - CRC_LEN;
        let crc = crc32(&buf[..at]).to_le_bytes();
        buf[at..].copy_from_slice(&crc);
    }

    #[test]
    fn crc32_matches_the_standard_check_value() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(&[]), 0);
    }

    #[test]
    fn config_round_trip() {
        let (buf, n) = encoded_config();
        assert_eq!(n, CONFIG_LEN);
        assert_eq!(decode_config(&buf[..n]), Ok(sample_config()));
    }

    #[test]
    fn config_encoding_does_not_depend_on_old_buffer_content() {
        let (clean, _) = encoded_config();
        let mut dirty = [0xFFu8; CONFIG_LEN];
        encode_config(&sample_config(), &mut dirty).unwrap();
        assert_eq!(dirty, clean);
    }

    #[test]
    fn config_with_longest_name_round_trips() {
        let config = Config {
            name: heapless::String::try_from("abcdefghijklmnopqrstuvwxyz012345").unwrap(),
            ..sample_config()
        };
        let mut buf = [0u8; CONFIG_LEN];
        encode_config(&config, &mut buf).unwrap();
        assert_eq!(decode_config(&buf), Ok(config));
    }

    #[test]
    fn config_encode_rejects_small_buffer_and_bad_count() {
        let mut small = [0u8; CONFIG_LEN - 1];
        assert_eq!(
            encode_config(&sample_config(), &mut small),
            Err(StorageError::BufferTooSmall)
        );
        let config = Config {
            pixel_count: MAX_PIXELS as u16 + 1,
            ..sample_config()
        };
        let mut buf = [0u8; CONFIG_LEN];
        assert_eq!(
            encode_config(&config, &mut buf),
            Err(StorageError::InvalidField)
        );
    }

    #[test]
    fn config_decode_error_cases() {
        let (good, _) = encoded_config();
        assert_eq!(decode_config(&[]), Err(StorageError::TooShort));
        assert_eq!(decode_config(&good[..5]), Err(StorageError::TooShort));
        let mut bad = good;
        bad[0] = 0;
        assert_eq!(decode_config(&bad), Err(StorageError::BadMagic));
        let mut bad = good;
        bad[1] = 2;
        assert_eq!(decode_config(&bad), Err(StorageError::BadVersion));
        let mut bad = good;
        bad[10] ^= 1;
        assert_eq!(decode_config(&bad), Err(StorageError::BadCrc));
        assert_eq!(
            decode_config(&good[..CONFIG_LEN - 1]),
            Err(StorageError::BadCrc)
        );
    }

    #[test]
    fn captive_flag_is_stored_in_one_byte() {
        let (mut buf, _) = encoded_config();
        assert_eq!(buf[2 + 9], 0);
        buf[2 + 9] = 1;
        reseal(&mut buf);
        assert!(decode_config(&buf).unwrap().captive_portal);
    }

    #[test]
    fn walls_flag_is_stored_in_the_last_byte() {
        let (mut buf, _) = encoded_config();
        assert_eq!(buf[2 + WALLS_AT], 1);
        buf[2 + WALLS_AT] = 0;
        reseal(&mut buf);
        assert!(!decode_config(&buf).unwrap().snake_walls);
    }

    fn sample_look() -> Look {
        Look {
            scale_mm: SCALE_MAX_MM,
            seed: u32::MAX,
            palette: PALETTES.last(),
        }
    }

    #[test]
    fn look_round_trip_with_each_palette_and_custom() {
        let mut buf = [0u8; LOOK_LEN];
        for palette in PALETTES.iter().map(Some).chain([None]) {
            let look = Look {
                palette,
                ..sample_look()
            };
            assert_eq!(encode_look(&look, &mut buf), Ok(LOOK_LEN));
            assert_eq!(decode_look(&buf), Ok(look));
        }
    }

    #[test]
    fn look_encode_rejects_a_small_buffer() {
        let mut buf = [0u8; LOOK_LEN - 1];
        assert_eq!(
            encode_look(&sample_look(), &mut buf),
            Err(StorageError::BufferTooSmall)
        );
    }

    #[test]
    fn look_decode_error_cases() {
        let mut buf = [0u8; LOOK_LEN];
        encode_look(&sample_look(), &mut buf).unwrap();
        let mut scale_low = buf;
        scale_low[2..4].copy_from_slice(&(SCALE_MIN_MM - 1).to_le_bytes());
        let mut scale_high = buf;
        scale_high[2..4].copy_from_slice(&(SCALE_MAX_MM + 1).to_le_bytes());
        let mut palette = buf;
        palette[8] = PALETTES.len() as u8 + 1;
        for bytes in [&mut scale_low, &mut scale_high, &mut palette] {
            reseal(bytes);
            assert_eq!(decode_look(bytes), Err(StorageError::InvalidField));
        }
        assert_eq!(decode_look(&buf[..4]), Err(StorageError::TooShort));
        assert_eq!(decode_look(&record_with(&[1])), Err(StorageError::BadMagic));
        let mut wrong_length = record_with(&[1, 2]);
        wrong_length[0] = LOOK_MAGIC;
        reseal(&mut wrong_length);
        assert_eq!(decode_look(&wrong_length), Err(StorageError::BadLength));
    }

    /// Return a record that has the payload `payload`.
    fn record_with(payload: &[u8]) -> std::vec::Vec<u8> {
        let mut record = std::vec![CONFIG_MAGIC, VERSION];
        record.extend_from_slice(payload);
        record.extend_from_slice(&crc32(&record).to_le_bytes());
        record
    }

    #[test]
    fn a_record_without_the_walls_flag_loads_as_walls_off() {
        let (buf, _) = encoded_config();
        let old = record_with(&buf[2..2 + CAPTIVE_CONFIG_PAYLOAD_LEN]);
        let expected = Config {
            snake_walls: false,
            ..sample_config()
        };
        assert_eq!(decode_config(&old), Ok(expected));
    }

    #[test]
    fn an_old_config_record_keeps_the_settings() {
        let (buf, _) = encoded_config();
        let mut payload = std::vec::Vec::from(&buf[2..2 + 9]);
        payload.extend_from_slice(&buf[2 + 10..2 + WALLS_AT]);
        let expected = Config {
            captive_portal: true,
            snake_walls: false,
            ..sample_config()
        };
        assert_eq!(decode_config(&record_with(&payload)), Ok(expected));
    }

    #[test]
    fn config_decode_rejects_wrong_length() {
        let mut buf = [0u8; CONFIG_LEN + 1];
        let n = write_record(&mut buf, CONFIG_MAGIC, CONFIG_PAYLOAD_LEN + 1, |_| {}).unwrap();
        assert_eq!(decode_config(&buf[..n]), Err(StorageError::BadLength));
    }

    #[test]
    fn config_decode_rejects_invalid_fields() {
        // Payload offsets: 0 count, 2 order, 3 speed, 6 wifi, 7 name length, 8 cap, 9 captive, 10 name, 42 walls.
        let cases: [(usize, u8); 5] = [(2, 9), (3, 9), (6, 9), (7, 33), (10, 0xFF)];
        for (offset, value) in cases {
            let (mut buf, _) = encoded_config();
            buf[2 + offset] = value;
            reseal(&mut buf);
            assert_eq!(
                decode_config(&buf),
                Err(StorageError::InvalidField),
                "offset {offset}"
            );
        }
        let (mut buf, _) = encoded_config();
        buf[2..4].copy_from_slice(&(MAX_PIXELS as u16 + 1).to_le_bytes());
        reseal(&mut buf);
        assert_eq!(decode_config(&buf), Err(StorageError::InvalidField));
    }

    #[test]
    fn positions_round_trip() {
        let positions = sample_positions(5);
        let mut buf = [0u8; 64];
        let n = encode_positions(&positions, &mut buf).unwrap();
        assert_eq!(n, positions_len(5));
        let mut out = [PixelPos::default(); 8];
        assert_eq!(decode_positions(&buf[..n], &mut out), Ok(5));
        assert_eq!(&out[..5], positions.as_slice());
    }

    #[test]
    fn empty_position_table_round_trips() {
        let mut buf = [0u8; 16];
        let n = encode_positions(&[], &mut buf).unwrap();
        assert_eq!(decode_positions(&buf[..n], &mut []), Ok(0));
    }

    #[test]
    fn positions_use_little_endian_i16() {
        let mut buf = [0u8; 16];
        encode_positions(&[PixelPos::new(-2, 0x0102, 3)], &mut buf).unwrap();
        assert_eq!(&buf[4..10], &[0xFE, 0xFF, 0x02, 0x01, 0x03, 0x00]);
    }

    #[test]
    fn five_hundred_positions_fit_in_3100_bytes() {
        assert!(positions_len(500) <= 3100);
        let positions = sample_positions(500);
        let mut buf = [0u8; 3100];
        let n = encode_positions(&positions, &mut buf).unwrap();
        assert_eq!(n, positions_len(500));
        let mut out = [PixelPos::default(); 500];
        assert_eq!(decode_positions(&buf[..n], &mut out), Ok(500));
        assert_eq!(&out[..], positions.as_slice());
    }

    #[test]
    fn positions_encode_errors() {
        let positions = sample_positions(3);
        let mut small = [0u8; 10];
        assert_eq!(
            encode_positions(&positions, &mut small),
            Err(StorageError::BufferTooSmall)
        );
        let too_many = [PixelPos::default(); MAX_PIXELS + 1];
        let mut buf = [0u8; 8];
        assert_eq!(
            encode_positions(&too_many, &mut buf),
            Err(StorageError::InvalidField)
        );
    }

    #[test]
    fn positions_decode_errors() {
        let positions = sample_positions(3);
        let mut buf = [0u8; 32];
        let n = encode_positions(&positions, &mut buf).unwrap();
        let mut out = [PixelPos::default(); 2];
        assert_eq!(
            decode_positions(&buf[..n], &mut out),
            Err(StorageError::BufferTooSmall)
        );
        let mut out = [PixelPos::default(); 3];
        assert_eq!(
            decode_positions(&buf[..4], &mut out),
            Err(StorageError::TooShort)
        );
        let mut bad = buf;
        bad[0] = CONFIG_MAGIC;
        assert_eq!(
            decode_positions(&bad[..n], &mut out),
            Err(StorageError::BadMagic)
        );
        let mut bad = buf;
        bad[5] ^= 1;
        assert_eq!(
            decode_positions(&bad[..n], &mut out),
            Err(StorageError::BadCrc)
        );
    }

    #[test]
    fn positions_decode_rejects_bad_count() {
        let mut out = [PixelPos::default(); 4];
        let mut buf = [0u8; 32];
        let n = encode_positions(&sample_positions(3), &mut buf).unwrap();
        buf[2] = 2;
        reseal(&mut buf[..n]);
        assert_eq!(
            decode_positions(&buf[..n], &mut out),
            Err(StorageError::BadLength)
        );
        buf[2..4].copy_from_slice(&(MAX_PIXELS as u16 + 1).to_le_bytes());
        reseal(&mut buf[..n]);
        assert_eq!(
            decode_positions(&buf[..n], &mut out),
            Err(StorageError::InvalidField)
        );
        let mut tiny = [0u8; OVERHEAD];
        write_record(&mut tiny, POSITIONS_MAGIC, 0, |_| {}).unwrap();
        assert_eq!(
            decode_positions(&tiny, &mut out),
            Err(StorageError::BadLength)
        );
    }

    #[test]
    fn every_single_byte_change_is_detected() {
        let (good, n) = encoded_config();
        for i in 0..n {
            let mut bad = good;
            bad[i] ^= 0x5A;
            assert!(decode_config(&bad).is_err(), "config byte {i}");
        }
        let mut buf = [0u8; 32];
        let n = encode_positions(&sample_positions(3), &mut buf).unwrap();
        let mut out = [PixelPos::default(); 3];
        for i in 0..n {
            let mut bad = buf;
            bad[i] ^= 0x5A;
            assert!(
                decode_positions(&bad[..n], &mut out).is_err(),
                "positions byte {i}"
            );
        }
    }

    proptest! {
        #[test]
        fn random_bytes_never_panic(bytes in proptest::collection::vec(any::<u8>(), 0..3200)) {
            let _ = decode_config(&bytes);
            let mut out = [PixelPos::default(); MAX_PIXELS];
            let _ = decode_positions(&bytes, &mut out);
        }

        #[test]
        fn random_records_with_valid_crc_never_panic(
            mut bytes in proptest::collection::vec(any::<u8>(), 6..200),
            magic in prop_oneof![Just(CONFIG_MAGIC), Just(POSITIONS_MAGIC)],
        ) {
            bytes[0] = magic;
            bytes[1] = VERSION;
            reseal(&mut bytes);
            let _ = decode_config(&bytes);
            let mut out = [PixelPos::default(); MAX_PIXELS];
            let _ = decode_positions(&bytes, &mut out);
        }

        #[test]
        fn random_positions_round_trip(
            raw in proptest::collection::vec(any::<(i16, i16, i16)>(), 0..=MAX_PIXELS),
        ) {
            let positions: heapless::Vec<PixelPos, MAX_PIXELS> =
                raw.iter().map(|&(x, y, z)| PixelPos::new(x, y, z)).collect();
            let mut buf = [0u8; positions_len(MAX_PIXELS)];
            let n = encode_positions(&positions, &mut buf).unwrap();
            let mut out = [PixelPos::default(); MAX_PIXELS];
            prop_assert_eq!(decode_positions(&buf[..n], &mut out), Ok(positions.len()));
            prop_assert_eq!(&out[..positions.len()], positions.as_slice());
        }

        #[test]
        fn random_configs_round_trip(
            count in 0..=MAX_PIXELS as u16,
            order in 0u8..6,
            speed in 0u8..2,
            wifi in 0u8..2,
            current in any::<u16>(),
            cap in any::<u8>(),
            captive in any::<bool>(),
            walls in any::<bool>(),
            name in "[a-zA-Z0-9 \u{105}\u{142}]{0,10}",
        ) {
            let config = Config {
                pixel_count: count,
                color_order: ColorOrder::from_index(order).unwrap(),
                data_speed: DataSpeed::from_u8(speed).unwrap(),
                current_limit_ma: current,
                brightness_cap: cap,
                wifi_mode: WifiMode::from_u8(wifi).unwrap(),
                captive_portal: captive,
                snake_walls: walls,
                name: heapless::String::try_from(name.as_str()).unwrap(),
            };
            let mut buf = [0u8; CONFIG_LEN];
            let n = encode_config(&config, &mut buf).unwrap();
            prop_assert_eq!(decode_config(&buf[..n]), Ok(config));
        }
    }

    fn sample_text() -> Text {
        Text::new("Wesołych Świąt").unwrap()
    }

    #[test]
    fn text_round_trip_with_the_shortest_and_the_longest_text() {
        let mut buf = [0u8; TEXT_LEN];
        for text in [
            sample_text(),
            Text::new("a").unwrap(),
            Text::new(&"ł".repeat(32)).unwrap(),
        ] {
            assert_eq!(encode_text(&text, &mut buf), Ok(TEXT_LEN));
            assert_eq!(decode_text(&buf), Ok(text));
        }
    }

    #[test]
    fn text_encode_rejects_a_small_buffer() {
        let mut buf = [0u8; TEXT_LEN - 1];
        assert_eq!(
            encode_text(&sample_text(), &mut buf),
            Err(StorageError::BufferTooSmall)
        );
    }

    #[test]
    fn text_decode_error_cases() {
        let mut buf = [0u8; TEXT_LEN];
        encode_text(&sample_text(), &mut buf).unwrap();
        assert_eq!(decode_text(&buf[..TEXT_LEN - 1]), Err(StorageError::BadCrc));
        assert_eq!(decode_text(&buf[..3]), Err(StorageError::TooShort));
        let mut magic = buf;
        magic[0] = LOOK_MAGIC;
        assert_eq!(decode_text(&magic), Err(StorageError::BadMagic));
        let mut longer = buf;
        longer[2] = 65;
        reseal(&mut longer);
        assert_eq!(decode_text(&longer), Err(StorageError::InvalidField));
        let mut empty = buf;
        empty[2] = 0;
        reseal(&mut empty);
        assert_eq!(decode_text(&empty), Err(StorageError::InvalidField));
        let mut split = buf;
        split[2] = 5; // The cut is inside the letter ł.
        reseal(&mut split);
        assert_eq!(decode_text(&split), Err(StorageError::InvalidField));
        assert_eq!(
            decode_text(&[0u8; TEXT_LEN + 1]),
            Err(StorageError::BadMagic)
        );
    }

    fn sample_layout() -> Layout {
        Layout {
            mode: TextMode::Scroll,
            surface: Surface::Around,
            spin: true,
            x_mm: -120,
            z_mm: 340,
            dir_deg: 270,
            front_deg: 45,
        }
    }

    #[test]
    fn layout_round_trip_and_size_errors() {
        let mut buf = [0u8; LAYOUT_LEN];
        for layout in [sample_layout(), Layout::default()] {
            assert_eq!(encode_layout(&layout, &mut buf), Ok(LAYOUT_LEN));
            assert_eq!(decode_layout(&buf), Ok(layout));
        }
        let mut small = [0u8; LAYOUT_LEN - 1];
        assert_eq!(
            encode_layout(&sample_layout(), &mut small),
            Err(StorageError::BufferTooSmall)
        );
        assert_eq!(decode_layout(&buf[..3]), Err(StorageError::TooShort));
        assert_eq!(
            decode_layout(&buf[..LAYOUT_LEN - 1]),
            Err(StorageError::BadCrc)
        );
        assert_eq!(
            decode_layout(&[0u8; LAYOUT_LEN + 1]),
            Err(StorageError::BadMagic)
        );
    }

    #[test]
    fn layout_decode_rejects_a_wrong_payload_size() {
        let mut buf = [0u8; LAYOUT_LEN];
        let len = write_record(&mut buf, LAYOUT_MAGIC, LAYOUT_PAYLOAD_LEN - 1, |_| {}).unwrap();
        assert_eq!(decode_layout(&buf[..len]), Err(StorageError::BadLength));
    }

    #[test]
    fn layout_decode_rejects_bad_fields() {
        let mut good = [0u8; LAYOUT_LEN];
        encode_layout(&sample_layout(), &mut good).unwrap();
        // Byte 2 is the mode, 3 the surface, 4 the spin. The high bytes of the numbers are 6, 8, 10 and 12.
        for (at, value) in [
            (2, 2),
            (3, 2),
            (4, 2),
            (6, 0x70),
            (8, 0x70),
            (10, 0x70),
            (12, 0x70),
        ] {
            let mut bad = good;
            bad[at] = value;
            reseal(&mut bad);
            assert_eq!(decode_layout(&bad), Err(StorageError::InvalidField), "{at}");
        }
    }
}
