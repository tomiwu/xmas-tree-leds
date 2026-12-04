//! OTA update. The logic is in `tree_core::ota`. This file connects it to
//! the ESP-IDF OTA functions.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use esp_idf_svc::io::Write;
use esp_idf_svc::ota::{EspOta, EspOtaUpdate, SlotState};
use tree_core::{
    BootAction, CHIP_ID_ESP32, CHIP_ID_ESP32S3, CHUNK_LEN, OtaError, OtaWriter, Update, receive,
};

/// The chip ID in the image header. The update refuses an image for another chip.
const CHIP_ID: u16 = if cfg!(feature = "esp32s3") {
    CHIP_ID_ESP32S3
} else {
    CHIP_ID_ESP32
};

/// `EspOta` can exist once. The HTTP handler and the boot check share it.
pub type SharedOta = Arc<Mutex<EspOta>>;

/// The upload is complete. The main loop restarts the chip.
static RESTART: AtomicBool = AtomicBool::new(false);

pub fn restart_requested() -> bool {
    RESTART.load(Ordering::SeqCst)
}

/// True when the bootloader waits for this firmware to mark itself valid.
pub fn is_pending(ota: &SharedOta) -> bool {
    let ota = ota.lock().unwrap_or_else(PoisonError::into_inner);
    matches!(ota.get_running_slot(), Ok(slot) if matches!(slot.state, SlotState::Unverified))
}

/// Do the action of the boot check. `Wait` does not lock `ota`: an upload holds
/// the lock for a long time, and the main loop must not stop.
pub fn apply(ota: &SharedOta, action: BootAction) {
    if action == BootAction::Wait {
        return;
    }
    let mut ota = ota.lock().unwrap_or_else(PoisonError::into_inner);
    if action == BootAction::MarkValid {
        match ota.mark_running_slot_valid() {
            Ok(()) => log::info!("ota: the new firmware is valid"),
            Err(error) => log::warn!("ota: cannot mark the firmware valid: {error}"),
        }
        return;
    }
    log::error!("ota: the new firmware is not valid after 60 s, roll back");
    let error = ota.mark_running_slot_invalid_and_reboot();
    log::error!("ota: rollback failed: {error}");
}

/// The other app slot. `begin` opens it and `finish` selects it for the next boot.
struct SlotWriter<'a> {
    ota: Option<&'a mut EspOta>,
    update: Option<EspOtaUpdate<'a>>,
}

impl OtaWriter for SlotWriter<'_> {
    fn begin(&mut self) -> Result<(), OtaError> {
        let ota = self.ota.take().ok_or(OtaError::Sequence)?;
        let update = ota.initiate_update().map_err(|_| OtaError::Flash)?;
        self.update = Some(update);
        Ok(())
    }

    fn write(&mut self, chunk: &[u8]) -> Result<(), OtaError> {
        let update = self.update.as_mut().ok_or(OtaError::Sequence)?;
        update.write_all(chunk).map_err(|_| OtaError::Flash)
    }

    fn finish(&mut self) -> Result<(), OtaError> {
        let update = self.update.take().ok_or(OtaError::Sequence)?;
        update.complete().map_err(|_| OtaError::BadImage)
    }

    fn abort(&mut self) {
        if let Some(update) = self.update.take()
            && let Err(error) = update.abort()
        {
            log::warn!("ota: abort failed: {error}");
        }
    }
}

/// Write the image from `read` to the other slot. After `Ok`, the next boot uses it.
pub fn upload<E>(
    ota: &SharedOta,
    read: impl FnMut(&mut [u8]) -> Result<usize, E>,
) -> Result<(), OtaError> {
    let mut ota = ota.lock().unwrap_or_else(PoisonError::into_inner);
    let writer = SlotWriter {
        ota: Some(&mut *ota),
        update: None,
    };
    let mut update = Update::new(writer, CHIP_ID);
    let mut chunk = [0u8; CHUNK_LEN];
    let result = receive(&mut update, read, &mut chunk);
    match result {
        Ok(()) => RESTART.store(true, Ordering::SeqCst),
        Err(error) => log::warn!("ota: update failed: {error:?}"),
    }
    result
}
