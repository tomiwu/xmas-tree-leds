//! The network facts that the state JSON shows: the Wi-Fi state and the station IP address.

use core::fmt;

use crate::net::WifiState;

/// An IPv4 address, or none. The text is empty when there is no address.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ip(pub Option<[u8; 4]>);

impl fmt::Display for Ip {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            Some([a, b, c, d]) => write!(f, "{a}.{b}.{c}.{d}"),
            None => Ok(()),
        }
    }
}

/// The Wi-Fi state and the station IP address. The firmware writes it when the state changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NetInfo {
    pub wifi: WifiState,
    pub ip: Ip,
}

impl Default for NetInfo {
    fn default() -> Self {
        Self {
            wifi: WifiState::NoCredentials,
            ip: Ip::default(),
        }
    }
}

impl NetInfo {
    /// Make the facts from the Wi-Fi state. The IP address counts only while the station is connected.
    pub fn new(wifi: WifiState, ip: Option<[u8; 4]>) -> Self {
        let ip = if wifi == WifiState::Connected {
            ip
        } else {
            None
        };
        Self { wifi, ip: Ip(ip) }
    }
}

#[cfg(test)]
mod tests {
    use std::string::ToString;

    use super::*;

    #[test]
    fn the_address_has_four_numbers_or_no_text() {
        assert_eq!(Ip(Some([192, 168, 5, 17])).to_string(), "192.168.5.17");
        assert_eq!(Ip(None).to_string(), "");
    }

    #[test]
    fn only_a_connected_station_has_an_address() {
        let ip = Some([10, 0, 0, 2]);
        assert_eq!(NetInfo::new(WifiState::Connected, ip).ip, Ip(ip));
        for state in [
            WifiState::NoCredentials,
            WifiState::Connecting { since_ms: 0 },
            WifiState::Hotspot { retry_at_ms: 0 },
        ] {
            assert_eq!(NetInfo::new(state, ip).ip, Ip(None));
        }
    }

    #[test]
    fn the_default_is_the_hotspot_without_credentials() {
        assert_eq!(NetInfo::default().wifi, WifiState::NoCredentials);
    }
}
