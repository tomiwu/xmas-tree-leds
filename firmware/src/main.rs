//! Firmware. It joins the home Wi-Fi or makes the hotspot. Keep this crate small: put logic in `tree-core`.

mod http;
mod nvs;
mod pins;
mod pixels;
mod wifi;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use esp_idf_svc::eventloop::EspSystemEventLoop;
use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::log::EspLogger;
use esp_idf_svc::nvs::EspDefaultNvsPartition;
use esp_idf_svc::sys::EspError;
use esp_idf_svc::wifi::{BlockingWifi, EspWifi};
use tree_core::{
    Engine, SpiralParams, WifiManager, load_credentials, load_hotspot_password, spiral_positions,
};

use crate::nvs::NvsStore;
use crate::pixels::{RmtPixels, spawn_render_task};
use crate::wifi::{DEFAULT_HOTSPOT_PASSWORD, EspWifiControl};

const CHIP: &str = if cfg!(feature = "esp32s3") {
    "esp32s3"
} else {
    "esp32"
};

/// The tree shape for the computed positions until the mapping scan runs (PRD D6).
const DEFAULT_TREE: SpiralParams = SpiralParams {
    count: 500,
    height: 3000.0,
    base_diameter: 1000.0,
    top_diameter: 0.0,
    turn_spacing: 250.0,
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
    let pixels = RmtPixels::new(peripherals.rmt, pins::data_pin(peripherals.pins))?;
    log::info!("pixels: data on GPIO {}", pins::DATA_GPIO);
    let positions = spiral_positions(&DEFAULT_TREE).expect("the default tree is valid");
    let render_store = NvsStore::new(partition.clone())?;
    let engine = Arc::new(Mutex::new(Engine::new(pixels, render_store, &positions)));
    let clock = Instant::now();
    spawn_render_task(Arc::clone(&engine), clock).expect("the render task starts");

    let driver = EspWifi::new(peripherals.modem, sysloop.clone(), Some(partition))?;
    let mut radio = EspWifiControl::new(BlockingWifi::wrap(driver, sysloop)?, hotspot_password);

    let now_ms = || clock.elapsed().as_millis() as u64;
    let mut manager = WifiManager::start(load_credentials(&store), now_ms(), &mut radio);
    // Start the server after the network interfaces exist. Keep both values alive.
    let _server = http::start_server(&engine)?;
    let _mdns = http::start_mdns()?;
    log::info!("http: server on port 80, mDNS name choinka.local");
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
