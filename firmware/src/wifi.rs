//! The Wi-Fi radio. It implements the `WifiControl` port of `tree-core`.
//! The state machine is in `tree_core::net`. This file only drives the radio.

use esp_idf_svc::sys::{ESP_ERR_INVALID_ARG, EspError, esp_wifi_ap_get_sta_list, wifi_sta_list_t};
use esp_idf_svc::wifi::{
    AccessPointConfiguration, AuthMethod, BlockingWifi, ClientConfiguration, Configuration, EspWifi,
};
use tree_core::{Credentials, HOTSPOT_SSID, HotspotPassword, WifiControl};

/// The hotspot password from `.env` at build time (see `build.rs`).
/// The flash value has priority over it.
pub const DEFAULT_HOTSPOT_PASSWORD: &str = env!("CHOINKA_DEFAULT_HOTSPOT_PASSWORD");

/// The hotspot channel.
const HOTSPOT_CHANNEL: u8 = 1;
/// The most clients that the hotspot accepts.
const HOTSPOT_MAX_CLIENTS: u16 = 4;

pub struct EspWifiControl {
    wifi: BlockingWifi<EspWifi<'static>>,
    hotspot_password: HotspotPassword,
}

fn invalid_argument() -> EspError {
    EspError::from_infallible::<ESP_ERR_INVALID_ARG>()
}

fn station_config(credentials: &Credentials) -> Result<Configuration, EspError> {
    let auth_method = if credentials.password().is_empty() {
        AuthMethod::None
    } else {
        AuthMethod::WPA2Personal
    };
    Ok(Configuration::Client(ClientConfiguration {
        ssid: credentials
            .ssid()
            .try_into()
            .map_err(|_| invalid_argument())?,
        password: credentials
            .password()
            .try_into()
            .map_err(|_| invalid_argument())?,
        auth_method,
        ..Default::default()
    }))
}

fn hotspot_config(password: &HotspotPassword) -> Result<Configuration, EspError> {
    Ok(Configuration::AccessPoint(AccessPointConfiguration {
        ssid: HOTSPOT_SSID.try_into().map_err(|_| invalid_argument())?,
        password: password
            .as_str()
            .try_into()
            .map_err(|_| invalid_argument())?,
        auth_method: AuthMethod::WPA2Personal,
        channel: HOTSPOT_CHANNEL,
        max_connections: HOTSPOT_MAX_CLIENTS,
        ..Default::default()
    }))
}

impl EspWifiControl {
    pub fn new(wifi: BlockingWifi<EspWifi<'static>>, hotspot_password: HotspotPassword) -> Self {
        Self {
            wifi,
            hotspot_password,
        }
    }

    /// Set the configuration and start the radio when it is stopped.
    fn apply(&mut self, config: &Configuration) -> Result<(), EspError> {
        self.wifi.set_configuration(config)?;
        if !self.wifi.is_started()? {
            self.wifi.start()?;
        }
        Ok(())
    }

    /// Return the IPv4 address of the station, or `None` when it has none yet.
    pub fn station_ip(&self) -> Option<[u8; 4]> {
        let info = self.wifi.wifi().sta_netif().get_ip_info().ok()?;
        let octets = info.ip.octets();
        (octets != [0; 4]).then_some(octets)
    }

    fn try_start_station(&mut self, credentials: &Credentials) -> Result<(), EspError> {
        self.apply(&station_config(credentials)?)?;
        self.wifi.wifi_mut().connect()
    }

    fn try_start_hotspot(&mut self) -> Result<(), EspError> {
        self.apply(&hotspot_config(&self.hotspot_password)?)
    }
}

impl WifiControl for EspWifiControl {
    fn start_station(&mut self, credentials: &Credentials) {
        if let Err(error) = self.try_start_station(credentials) {
            log::warn!("station start failed: {error}");
        }
    }

    fn start_hotspot(&mut self) {
        if let Err(error) = self.try_start_hotspot() {
            log::warn!("hotspot start failed: {error}");
        }
    }

    fn is_station_connected(&self) -> bool {
        // `is_up` checks the link and the IP address. `is_connected` checks only the link.
        self.wifi.is_up().unwrap_or(false)
    }

    fn hotspot_client_count(&self) -> usize {
        let mut list = wifi_sta_list_t::default();
        // SAFETY: `list` is a valid, writable `wifi_sta_list_t` for the call.
        let result = unsafe { esp_wifi_ap_get_sta_list(&mut list) };
        if result == 0 { list.num as usize } else { 0 }
    }
}
