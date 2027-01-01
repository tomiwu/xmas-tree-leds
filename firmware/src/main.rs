//! Firmware. It joins the home Wi-Fi or makes the hotspot. Keep this crate small: put logic in `tree-core`.

mod boot;
mod captive;
mod http;
mod nvs;
mod ota;
mod pins;
mod pixels;
mod remote;
mod time;
mod wifi;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use esp_idf_svc::eventloop::EspSystemEventLoop;
use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::log::EspLogger;
use esp_idf_svc::nvs::EspDefaultNvsPartition;
use esp_idf_svc::ota::EspOta;
use esp_idf_svc::sntp::EspSntp;
use esp_idf_svc::sys::{EspError, uxTaskGetStackHighWaterMark};
use esp_idf_svc::wifi::{BlockingWifi, EspWifi};
use tree_core::{
    Engine, NetInfo, STACK_WARN_BYTES, Validation, WifiManager, WifiState, is_healthy,
    is_stack_low, load_credentials, load_hotspot_password,
};

use crate::nvs::NvsStore;
use crate::pixels::{RmtPixels, spawn_render_task};
use crate::time::{SystemClock, set_time_zone, start_sntp};
use crate::wifi::{DEFAULT_HOTSPOT_PASSWORD, EspWifiControl};

const CHIP: &str = if cfg!(feature = "esp32s3") {
    "esp32s3"
} else {
    "esp32"
};

/// The time between two checks of the Wi-Fi state.
const WIFI_TICK: Duration = Duration::from_millis(500);

/// The time between the end of an update and the restart. The page gets its answer first.
const RESTART_DELAY: Duration = Duration::from_millis(1000);

/// Log the free stack of the main task. A low value gives a warning.
fn log_free_stack() {
    // SAFETY: a null handle means the calling task. ESP-IDF gives the value in bytes.
    let free = unsafe { uxTaskGetStackHighWaterMark(std::ptr::null_mut()) };
    log::info!("stack: {free} bytes free");
    if is_stack_low(free) {
        log::warn!("stack: less than {STACK_WARN_BYTES} bytes free: the main task can overflow");
    }
}

fn main() -> Result<(), EspError> {
    esp_idf_svc::sys::link_patches();
    EspLogger::initialize_default();
    log::info!("hello from {CHIP}");
    set_time_zone();

    let peripherals = Peripherals::take().expect("the peripherals are taken once");
    let sysloop = EspSystemEventLoop::take()?;
    let partition = EspDefaultNvsPartition::take()?;
    let store = NvsStore::new(partition.clone())?;
    let hotspot_password = load_hotspot_password(&store, DEFAULT_HOTSPOT_PASSWORD)
        .expect("build.rs checks the default hotspot password");
    let pixels = RmtPixels::new(peripherals.rmt, pins::data_pin(peripherals.pins))?;
    log::info!("pixels: data on GPIO {}", pins::DATA_GPIO);
    let engine_store = NvsStore::new(partition.clone())?;
    // The engine loads the config and the positions. Bad or missing data gives the defaults.
    let mut engine = Engine::from_store(pixels, engine_store);
    engine
        .set_default_token(http::DEFAULT_API_TOKEN)
        .expect("build.rs checks the API token");
    engine.set_boot_info(boot::boot_info(&mut NvsStore::new(partition.clone())?));
    let engine = Arc::new(Mutex::new(engine));
    let clock = Instant::now();
    spawn_render_task(Arc::clone(&engine), clock).expect("the render task starts");
    // The remote task connects only while the station has a Wi-Fi.
    let online = Arc::new(AtomicBool::new(false));
    let remote_started = remote::spawn(
        Arc::clone(&engine),
        NvsStore::new(partition.clone())?,
        NvsStore::new(partition.clone())?,
        Arc::clone(&online),
        clock,
    );
    if let Err(error) = remote_started {
        log::warn!("remote: the task did not start: {error}");
    }

    let driver = EspWifi::new(peripherals.modem, sysloop.clone(), Some(partition))?;
    let mut radio = EspWifiControl::new(BlockingWifi::wrap(driver, sysloop)?, hotspot_password);

    let now_ms = || clock.elapsed().as_millis() as u64;
    let mut manager = WifiManager::start(load_credentials(&store), now_ms(), &mut radio);
    let ota = Arc::new(Mutex::new(EspOta::new()?));
    let mut validation = Validation::new(ota::is_pending(&ota), now_ms());
    // Start the server after the network interfaces exist. Keep both values alive.
    let _server = http::start_server(&engine, &ota)?;
    let _mdns = http::start_mdns()?;
    log::info!("http: server on port 80, mDNS name choinka.local");
    captive::set_hotspot_active(manager.state().is_hotspot());
    if let Err(error) = captive::start_dns(&engine) {
        log::warn!("dns: the captive portal is not available: {error}");
    }
    // The state JSON shows the Wi-Fi state and the station IP address.
    let publish = |state: WifiState, radio: &EspWifiControl| {
        let network = NetInfo::new(state, radio.station_ip());
        let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
        engine.set_network(network);
    };
    let mut state = manager.state();
    publish(state, &radio);
    online.store(state == WifiState::Connected, Ordering::Relaxed);
    log::info!("wifi: {state:?}");
    log_free_stack();
    let mut sntp: Option<Result<EspSntp<'static>, EspError>> = None;
    loop {
        std::thread::sleep(WIFI_TICK);
        manager.tick(now_ms(), &mut radio);
        let healthy = is_healthy(manager.state());
        ota::apply(&ota, validation.tick(now_ms(), healthy));
        // SNTP starts once, with the first station connection. It stops when the handle drops.
        if sntp.is_none() && manager.state() == WifiState::Connected {
            let started = start_sntp();
            if let Err(error) = &started {
                log::warn!("sntp: not started: {error}");
            }
            sntp = Some(started);
        }
        // "forget wifi" and "wifi" change the credentials. The restart then starts the station or the hotspot.
        let forgot_wifi = {
            let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
            engine.apply_wall_clock(&SystemClock);
            engine.take_restart_request()
        };
        if ota::restart_requested() || forgot_wifi {
            log::info!("restart: new firmware or changed Wi-Fi data");
            // Save the last show before the restart. The delayed save can still wait.
            engine
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .save_show_now();
            std::thread::sleep(RESTART_DELAY);
            esp_idf_svc::hal::reset::restart();
        }
        if manager.state() != state {
            state = manager.state();
            publish(state, &radio);
            online.store(state == WifiState::Connected, Ordering::Relaxed);
            captive::set_hotspot_active(state.is_hotspot());
            log::info!("wifi: {state:?}");
        }
    }
}
