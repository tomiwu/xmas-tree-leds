//! OTA update logic. The firmware writes the image to the other app slot.
//!
//! Two state machines hold the logic. Both are free of hardware and clocks:
//!
//! - `Update` takes the image in chunks. It checks the header, writes each
//!   chunk to an `OtaWriter` and finishes the update.
//! - `Validation` runs in the new firmware after the restart. The firmware must
//!   mark itself valid within `VALID_WINDOW_MS`. If not, the firmware rolls back.

use crate::api::read_body;
use crate::net::WifiState;

/// The size of one app slot in bytes (see `firmware/partitions.csv`).
pub const SLOT_MAX: usize = 0x1B_0000;

/// The new firmware has this time to mark itself valid.
pub const VALID_WINDOW_MS: u64 = 60_000;

/// The first byte of an ESP32 app image.
pub const IMAGE_MAGIC: u8 = 0xE9;

/// The number of header bytes that the first chunk must have.
/// The chip ID is at bytes 12 and 13 (little endian).
pub const HEADER_LEN: usize = 14;

/// The chip ID of the ESP32 in an image header.
pub const CHIP_ID_ESP32: u16 = 0;

/// The chip ID of the ESP32-S3 in an image header.
pub const CHIP_ID_ESP32S3: u16 = 9;

/// The size of the read buffer for an upload in bytes.
pub const CHUNK_LEN: usize = 4096;

/// Why an update failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OtaError {
    /// The image is larger than the slot.
    TooLarge = 0,
    /// The image is empty, has a bad header or fails the check at the end.
    BadImage = 1,
    /// The image is for another chip.
    WrongChip = 2,
    /// The flash failed to start or to write.
    Flash = 3,
    /// The connection failed while the image was read.
    Read = 4,
    /// The call does not fit the state of the update.
    Sequence = 5,
}

/// The HTTP status and the JSON body of each `OtaError`. The index is the error value.
const ERROR_ANSWERS: [(u16, &[u8]); 6] = [
    (413, br#"{"error":"TooLarge"}"#),
    (400, br#"{"error":"BadImage"}"#),
    (400, br#"{"error":"WrongChip"}"#),
    (500, br#"{"error":"Flash"}"#),
    (400, br#"{"error":"Read"}"#),
    (409, br#"{"error":"Sequence"}"#),
];

impl OtaError {
    /// The HTTP status of the error.
    pub fn status(self) -> u16 {
        ERROR_ANSWERS[self as usize].0
    }

    /// The JSON body of the error.
    pub fn json(self) -> &'static [u8] {
        ERROR_ANSWERS[self as usize].1
    }
}

/// The flash side of an update. The firmware writes the other app slot.
pub trait OtaWriter {
    /// Select the other slot and prepare it. This can erase the slot.
    fn begin(&mut self) -> Result<(), OtaError>;

    /// Write the next bytes of the image.
    fn write(&mut self, chunk: &[u8]) -> Result<(), OtaError>;

    /// Check the whole image and select the slot for the next boot.
    fn finish(&mut self) -> Result<(), OtaError>;

    /// Stop the update. The old firmware stays selected.
    fn abort(&mut self);
}

/// The state of an `Update`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateState {
    /// No byte came yet.
    Idle,
    /// The slot is open and gets bytes.
    Receiving,
    /// The image is complete. The next boot uses it. The firmware must restart.
    Ready,
    /// The update stopped. The old firmware stays selected.
    Failed,
}

/// One update of the firmware.
pub struct Update<W> {
    writer: W,
    chip_id: u16,
    state: UpdateState,
    received: usize,
}

/// Check the first bytes of an image: the magic byte and the chip ID.
fn check_header(chunk: &[u8], chip_id: u16) -> Result<(), OtaError> {
    let header = chunk.get(..HEADER_LEN).ok_or(OtaError::BadImage)?;
    if header[0] != IMAGE_MAGIC {
        return Err(OtaError::BadImage);
    }
    if u16::from_le_bytes([header[12], header[13]]) != chip_id {
        return Err(OtaError::WrongChip);
    }
    Ok(())
}

impl<W: OtaWriter> Update<W> {
    /// Make an update for the chip with this image header ID.
    pub fn new(writer: W, chip_id: u16) -> Self {
        Self {
            writer,
            chip_id,
            state: UpdateState::Idle,
            received: 0,
        }
    }

    pub fn state(&self) -> UpdateState {
        self.state
    }

    /// The number of image bytes that the slot got.
    pub fn received(&self) -> usize {
        self.received
    }

    /// Give the next bytes of the image. The first chunk must have the whole header.
    /// An error stops the update.
    pub fn push(&mut self, chunk: &[u8]) -> Result<(), OtaError> {
        if !matches!(self.state, UpdateState::Idle | UpdateState::Receiving) {
            return Err(OtaError::Sequence);
        }
        let result = self.accept(chunk);
        if result.is_err() {
            self.abort();
        }
        result
    }

    fn accept(&mut self, chunk: &[u8]) -> Result<(), OtaError> {
        if self.received + chunk.len() > SLOT_MAX {
            return Err(OtaError::TooLarge);
        }
        if self.state == UpdateState::Idle {
            check_header(chunk, self.chip_id)?;
            self.writer.begin()?;
            self.state = UpdateState::Receiving;
        }
        self.writer.write(chunk)?;
        self.received += chunk.len();
        Ok(())
    }

    /// End the image. The writer checks it. After `Ok`, the state is `Ready`.
    pub fn finish(&mut self) -> Result<(), OtaError> {
        let result = match self.state {
            UpdateState::Receiving => self.writer.finish(),
            UpdateState::Idle => Err(OtaError::BadImage),
            UpdateState::Ready | UpdateState::Failed => return Err(OtaError::Sequence),
        };
        match result {
            Ok(()) => self.state = UpdateState::Ready,
            Err(_) => self.abort(),
        }
        result
    }

    /// Stop the update. A finished update stays finished.
    pub fn abort(&mut self) {
        match self.state {
            UpdateState::Receiving => self.writer.abort(),
            UpdateState::Ready => return,
            UpdateState::Idle | UpdateState::Failed => {}
        }
        self.state = UpdateState::Failed;
    }
}

/// Read the image with `read` and give it to `update`. `buf` is the chunk buffer.
/// The update ends in `Ready` or in `Failed`.
pub fn receive<W: OtaWriter, E>(
    update: &mut Update<W>,
    mut read: impl FnMut(&mut [u8]) -> Result<usize, E>,
    buf: &mut [u8],
) -> Result<(), OtaError> {
    let result = pump(update, &mut read, buf);
    if result.is_err() {
        update.abort();
    }
    result
}

fn pump<W: OtaWriter, E>(
    update: &mut Update<W>,
    read: &mut impl FnMut(&mut [u8]) -> Result<usize, E>,
    buf: &mut [u8],
) -> Result<(), OtaError> {
    loop {
        let count = read_body(&mut *read, buf).map_err(|_| OtaError::Read)?;
        if count == 0 {
            return update.finish();
        }
        update.push(&buf[..count])?;
    }
}

/// What the new firmware must do now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BootAction {
    /// Do nothing.
    Wait,
    /// Mark the running firmware as valid.
    MarkValid,
    /// Go back to the old firmware and restart.
    Rollback,
}

/// The check of a new firmware after an update.
#[derive(Clone, Copy, Debug)]
pub struct Validation {
    pending: bool,
    deadline_ms: u64,
}

impl Validation {
    /// Start the check at `now_ms`. `pending` is true when the bootloader
    /// waits for the firmware to mark itself valid.
    pub const fn new(pending: bool, now_ms: u64) -> Self {
        Self {
            pending,
            deadline_ms: now_ms.saturating_add(VALID_WINDOW_MS),
        }
    }

    /// Call this often. `healthy` is true when the firmware does its work.
    /// `MarkValid` and `Rollback` come one time only. A failed rollback does not repeat.
    pub fn tick(&mut self, now_ms: u64, healthy: bool) -> BootAction {
        if !self.pending {
            return BootAction::Wait;
        }
        if !healthy && now_ms < self.deadline_ms {
            return BootAction::Wait;
        }
        self.pending = false;
        if healthy {
            BootAction::MarkValid
        } else {
            BootAction::Rollback
        }
    }
}

/// The firmware is healthy when the network is up: the station is connected,
/// or the hotspot runs. A station that still tries to join is not healthy yet.
pub fn is_healthy(state: WifiState) -> bool {
    !matches!(state, WifiState::Connecting { .. })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;

    #[derive(Default)]
    struct FakeWriter {
        calls: Vec<&'static str>,
        written: Vec<u8>,
        fail_begin: bool,
        fail_write: bool,
        fail_finish: bool,
    }

    impl OtaWriter for FakeWriter {
        fn begin(&mut self) -> Result<(), OtaError> {
            self.calls.push("begin");
            if self.fail_begin {
                return Err(OtaError::Flash);
            }
            Ok(())
        }

        fn write(&mut self, chunk: &[u8]) -> Result<(), OtaError> {
            if self.fail_write {
                return Err(OtaError::Flash);
            }
            self.written.extend_from_slice(chunk);
            Ok(())
        }

        fn finish(&mut self) -> Result<(), OtaError> {
            self.calls.push("finish");
            if self.fail_finish {
                return Err(OtaError::BadImage);
            }
            Ok(())
        }

        fn abort(&mut self) {
            self.calls.push("abort");
        }
    }

    fn image(chip_id: u16, len: usize) -> Vec<u8> {
        let mut bytes = std::vec![0u8; len];
        bytes[0] = IMAGE_MAGIC;
        bytes[12..14].copy_from_slice(&chip_id.to_le_bytes());
        bytes
    }

    fn update(writer: FakeWriter) -> Update<FakeWriter> {
        Update::new(writer, CHIP_ID_ESP32S3)
    }

    #[test]
    fn a_good_image_goes_to_the_writer_and_ends_ready() {
        let mut update = update(FakeWriter::default());
        let bytes = image(CHIP_ID_ESP32S3, 100);
        assert_eq!(update.state(), UpdateState::Idle);
        update.push(&bytes[..50]).unwrap();
        assert_eq!(update.state(), UpdateState::Receiving);
        update.push(&bytes[50..]).unwrap();
        update.finish().unwrap();
        assert_eq!(update.state(), UpdateState::Ready);
        assert_eq!(update.received(), 100);
        assert_eq!(update.writer.written, bytes);
        assert_eq!(update.writer.calls, ["begin", "finish"]);
    }

    #[test]
    fn a_bad_header_stops_before_the_writer_begins() {
        let mut short = update(FakeWriter::default());
        assert_eq!(short.push(&[IMAGE_MAGIC; 13]), Err(OtaError::BadImage));
        let mut magic = update(FakeWriter::default());
        let mut bytes = image(CHIP_ID_ESP32S3, 64);
        bytes[0] = 0;
        assert_eq!(magic.push(&bytes), Err(OtaError::BadImage));
        let mut chip = update(FakeWriter::default());
        let bytes = image(CHIP_ID_ESP32, 64);
        assert_eq!(chip.push(&bytes), Err(OtaError::WrongChip));
        for update in [short, magic, chip] {
            assert_eq!(update.state(), UpdateState::Failed);
            assert!(update.writer.calls.is_empty());
        }
    }

    #[test]
    fn the_chip_id_is_little_endian() {
        let mut update = Update::new(FakeWriter::default(), 0x0102);
        let mut bytes = image(0, 64);
        bytes[12..14].copy_from_slice(&[0x02, 0x01]);
        assert_eq!(update.push(&bytes), Ok(()));
    }

    #[test]
    fn a_flash_error_stops_the_update() {
        let begin = FakeWriter {
            fail_begin: true,
            ..FakeWriter::default()
        };
        let mut update = update(begin);
        let bytes = image(CHIP_ID_ESP32S3, 64);
        assert_eq!(update.push(&bytes), Err(OtaError::Flash));
        assert_eq!(update.state(), UpdateState::Failed);
        assert_eq!(update.writer.calls, ["begin"]);
    }

    #[test]
    fn a_write_error_aborts_the_slot() {
        let mut update = update(FakeWriter::default());
        let bytes = image(CHIP_ID_ESP32S3, 64);
        update.push(&bytes).unwrap();
        update.writer.fail_write = true;
        assert_eq!(update.push(&bytes), Err(OtaError::Flash));
        assert_eq!(update.state(), UpdateState::Failed);
        assert_eq!(update.writer.calls, ["begin", "abort"]);
        assert_eq!(update.received(), 64);
    }

    #[test]
    fn an_image_larger_than_the_slot_is_refused() {
        let mut update = update(FakeWriter::default());
        let bytes = image(CHIP_ID_ESP32S3, SLOT_MAX);
        assert_eq!(update.push(&bytes), Ok(()));
        assert_eq!(update.push(&[0]), Err(OtaError::TooLarge));
        assert_eq!(update.state(), UpdateState::Failed);
        assert_eq!(update.writer.calls, ["begin", "abort"]);
    }

    #[test]
    fn a_failed_check_at_the_end_fails_the_update() {
        let writer = FakeWriter {
            fail_finish: true,
            ..FakeWriter::default()
        };
        let mut update = update(writer);
        update.push(&image(CHIP_ID_ESP32S3, 64)).unwrap();
        assert_eq!(update.finish(), Err(OtaError::BadImage));
        assert_eq!(update.state(), UpdateState::Failed);
        assert_eq!(update.writer.calls, ["begin", "finish", "abort"]);
    }

    #[test]
    fn an_empty_upload_is_a_bad_image() {
        let mut update = update(FakeWriter::default());
        assert_eq!(update.finish(), Err(OtaError::BadImage));
        assert_eq!(update.state(), UpdateState::Failed);
    }

    #[test]
    fn calls_in_the_wrong_state_give_sequence() {
        let mut update = update(FakeWriter::default());
        update.push(&image(CHIP_ID_ESP32S3, 64)).unwrap();
        update.finish().unwrap();
        assert_eq!(update.push(&[1]), Err(OtaError::Sequence));
        assert_eq!(update.finish(), Err(OtaError::Sequence));
        update.abort();
        assert_eq!(update.state(), UpdateState::Ready);
        let mut failed = self::update(FakeWriter::default());
        failed.abort();
        assert_eq!(failed.state(), UpdateState::Failed);
        assert_eq!(failed.finish(), Err(OtaError::Sequence));
    }

    #[test]
    fn abort_while_receiving_calls_the_writer() {
        let mut update = update(FakeWriter::default());
        update.push(&image(CHIP_ID_ESP32S3, 64)).unwrap();
        update.abort();
        assert_eq!(update.state(), UpdateState::Failed);
        assert_eq!(update.writer.calls, ["begin", "abort"]);
    }

    /// A reader that gives the chunks, then ends. `fail` makes it fail at the end.
    fn reader<'a>(
        chunks: &'a [Vec<u8>],
        fail: bool,
    ) -> impl FnMut(&mut [u8]) -> Result<usize, ()> + 'a {
        let mut next = chunks.iter();
        move |out: &mut [u8]| match next.next() {
            Some(chunk) => {
                out[..chunk.len()].copy_from_slice(chunk);
                Ok(chunk.len())
            }
            None if fail => Err(()),
            None => Ok(0),
        }
    }

    #[test]
    fn receive_reads_the_whole_image() {
        let bytes = image(CHIP_ID_ESP32S3, 40);
        let chunks = [bytes[..20].to_vec(), bytes[20..].to_vec()];
        let mut update = update(FakeWriter::default());
        let mut buf = [0u8; 64];
        receive(&mut update, reader(&chunks, false), &mut buf).unwrap();
        assert_eq!(update.state(), UpdateState::Ready);
        assert_eq!(update.writer.written, bytes);
    }

    #[test]
    fn receive_aborts_on_a_read_error() {
        let chunks = [image(CHIP_ID_ESP32S3, 16)];
        let mut update = update(FakeWriter::default());
        let mut buf = [0u8; 16];
        let result = receive(&mut update, reader(&chunks, true), &mut buf);
        assert_eq!(result, Err(OtaError::Read));
        assert_eq!(update.state(), UpdateState::Failed);
        assert_eq!(update.writer.calls, ["begin", "abort"]);
    }

    #[test]
    fn receive_returns_the_error_of_a_bad_image() {
        let chunks = [image(CHIP_ID_ESP32, 16)];
        let mut update = update(FakeWriter::default());
        let mut buf = [0u8; 16];
        let result = receive(&mut update, reader(&chunks, false), &mut buf);
        assert_eq!(result, Err(OtaError::WrongChip));
    }

    #[test]
    fn each_error_has_a_status_and_a_json_body() {
        let all = [
            (OtaError::TooLarge, 413, "TooLarge"),
            (OtaError::BadImage, 400, "BadImage"),
            (OtaError::WrongChip, 400, "WrongChip"),
            (OtaError::Flash, 500, "Flash"),
            (OtaError::Read, 400, "Read"),
            (OtaError::Sequence, 409, "Sequence"),
        ];
        for (error, status, name) in all {
            let json = std::format!(r#"{{"error":"{name}"}}"#);
            assert_eq!(error.status(), status);
            assert_eq!(error.json(), json.as_bytes());
        }
    }

    #[test]
    fn a_healthy_firmware_marks_itself_valid_once() {
        let mut check = Validation::new(true, 1_000);
        assert_eq!(check.tick(2_000, false), BootAction::Wait);
        assert_eq!(check.tick(3_000, true), BootAction::MarkValid);
        assert_eq!(check.tick(3_500, true), BootAction::Wait);
        assert_eq!(check.tick(900_000, false), BootAction::Wait);
    }

    #[test]
    fn a_firmware_that_is_not_healthy_in_60_s_rolls_back() {
        let mut check = Validation::new(true, 1_000);
        assert_eq!(check.tick(60_999, false), BootAction::Wait);
        assert_eq!(check.tick(61_000, false), BootAction::Rollback);
        assert_eq!(check.tick(62_000, false), BootAction::Wait);
        assert_eq!(check.tick(63_000, true), BootAction::Wait);
    }

    #[test]
    fn a_start_time_near_the_end_of_u64_does_not_overflow() {
        let mut check = Validation::new(true, u64::MAX - 1);
        assert_eq!(check.tick(u64::MAX - 1, false), BootAction::Wait);
        assert_eq!(check.tick(u64::MAX, false), BootAction::Rollback);
    }

    #[test]
    fn a_late_healthy_signal_still_counts() {
        let mut check = Validation::new(true, 0);
        assert_eq!(check.tick(59_999, true), BootAction::MarkValid);
    }

    #[test]
    fn a_firmware_that_is_not_pending_does_nothing() {
        let mut check = Validation::new(false, 0);
        assert_eq!(check.tick(100_000, false), BootAction::Wait);
        assert_eq!(check.tick(100_000, true), BootAction::Wait);
    }

    #[test]
    fn only_a_connecting_station_is_not_healthy() {
        assert!(!is_healthy(WifiState::Connecting { since_ms: 0 }));
        assert!(is_healthy(WifiState::Connected));
        assert!(is_healthy(WifiState::NoCredentials));
        assert!(is_healthy(WifiState::Hotspot { retry_at_ms: 0 }));
    }
}
