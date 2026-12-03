//! Firmware. It joins the home Wi-Fi or makes the hotspot. Keep this crate small: put logic in `tree-core`.

mod nvs;
mod wifi;

use std::time::{Duration, Instant};

use esp_idf_svc::eventloop::EspSystemEventLoop;
use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::log::EspLogger;
use esp_idf_svc::nvs::EspDefaultNvsPartition;
use esp_idf_svc::sys::EspError;
use esp_idf_svc::wifi::{BlockingWifi, EspWifi};
use tree_core::{WifiManager, load_credentials, load_hotspot_password};

use crate::nvs::NvsStore;
use crate::wifi::{DEFAULT_HOTSPOT_PASSWORD, EspWifiControl};

const CHIP: &str = if cfg!(feature = "esp32s3") {
    "esp32s3"
} else {
    "esp32"
};

/// The time between two checks of the Wi-Fi state.
const WIFI_TICK: Duration = Duration::from_millis(500);

fn main() -> Result<(), EspError> {
    esp_idf_svc::sys::link_patches();
    EspLogger::initialize_default();
    log::info!("hello from {CHIP}");

    let peripherals = Peripherals::take().expect("the peripherals are taken once");
    let sysloop = EspSystemEventLoop::take()?;
    let partition = EspDefaultNvsPartition::take()?;
    let store = NvsStore::new(partition.clone())?;
    let hotspot_password = load_hotspot_password(&store, DEFAULT_HOTSPOT_PASSWORD)
        .expect("build.rs checks the default hotspot password");
    let driver = EspWifi::new(peripherals.modem, sysloop.clone(), Some(partition))?;
    let mut radio = EspWifiControl::new(BlockingWifi::wrap(driver, sysloop)?, hotspot_password);

    let clock = Instant::now();
    let now_ms = || clock.elapsed().as_millis() as u64;
    let mut manager = WifiManager::start(load_credentials(&store), now_ms(), &mut radio);
    let mut state = manager.state();
    log::info!("wifi: {state:?}");
    loop {
        std::thread::sleep(WIFI_TICK);
        manager.tick(now_ms(), &mut radio);
        if manager.state() != state {
            state = manager.state();
            log::info!("wifi: {state:?}");
        }
    }
}
