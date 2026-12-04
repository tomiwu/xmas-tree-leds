//! The GPIO pins. Change the constant to move the pixel data wire.

use esp_idf_svc::hal::gpio::{AnyOutputPin, Pins};

/// The GPIO number of the pixel data wire on ESP32-S3.
#[cfg(feature = "esp32s3")]
pub const DATA_GPIO: u8 = 5;

/// The GPIO number of the pixel data wire on ESP32.
#[cfg(not(feature = "esp32s3"))]
pub const DATA_GPIO: u8 = 16;

/// Take the data pin out of the pin set. It must be the pin of `DATA_GPIO`.
#[cfg(feature = "esp32s3")]
pub fn data_pin(pins: Pins) -> AnyOutputPin<'static> {
    pins.gpio5.degrade_output()
}

/// Take the data pin out of the pin set. It must be the pin of `DATA_GPIO`.
#[cfg(not(feature = "esp32s3"))]
pub fn data_pin(pins: Pins) -> AnyOutputPin<'static> {
    pins.gpio16.degrade_output()
}
