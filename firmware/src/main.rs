//! Minimal firmware. It logs one line at start. Keep this crate small: put logic in `tree-core`.

use esp_idf_svc::log::EspLogger;

const CHIP: &str = if cfg!(feature = "esp32s3") {
    "esp32s3"
} else {
    "esp32"
};

fn main() {
    esp_idf_svc::sys::link_patches();
    EspLogger::initialize_default();
    log::info!("hello from {CHIP}");
}
