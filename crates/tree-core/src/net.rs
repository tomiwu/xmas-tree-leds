//! The Wi-Fi manager logic: a pure state machine, the credentials and their storage.
//!
//! The state machine does not call the radio. It calls the `WifiControl` port.
//! The caller gives the time to each call.
//!
//! Rules:
//! 1. With saved credentials, the manager tries the station for `STATION_TIMEOUT_MS`.
//!    Then it starts the hotspot.
//! 2. Without credentials, the manager starts the hotspot at once.
//! 3. While the hotspot runs after a failed station try, the manager tries the
//!    station again each `RETRY_INTERVAL_MS`. It does this only when no client is connected.
//! 4. When the station link drops, the manager tries the station again (rule 1).

use heapless::String;

use crate::ports::{KvStore, StoreError};

/// The SSID of the hotspot.
pub const HOTSPOT_SSID: &str = "Choinka";
/// The longest SSID in bytes.
pub const SSID_MAX: usize = 32;
/// The shortest WPA2 password in bytes.
pub const PASSWORD_MIN: usize = 8;
/// The longest WPA2 password in bytes.
pub const PASSWORD_MAX: usize = 63;
/// The time that the station has to connect.
pub const STATION_TIMEOUT_MS: u64 = 20_000;
/// The time between two station tries while the hotspot runs.
pub const RETRY_INTERVAL_MS: u64 = 300_000;
/// The key of the saved station credentials in the `KvStore`.
pub const CREDENTIALS_KEY: &str = "wifi_cred";
/// The key of the saved hotspot password in the `KvStore`.
pub const HOTSPOT_PASSWORD_KEY: &str = "wifi_hotspot";
/// The size of the encoded credentials in bytes.
pub const CREDENTIALS_LEN: usize = 2 + SSID_MAX + PASSWORD_MAX;

/// The password of the hotspot.
pub type HotspotPassword = String<PASSWORD_MAX>;

/// An error from the credentials functions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetError {
    /// The SSID is empty or longer than `SSID_MAX`.
    SsidLength,
    /// The password is not empty and not between `PASSWORD_MIN` and `PASSWORD_MAX`.
    PasswordLength,
    /// The `KvStore` failed.
    Store(StoreError),
}

impl From<StoreError> for NetError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

/// Return true when `password` has a valid WPA2 length.
fn is_wpa2_password(password: &str) -> bool {
    (PASSWORD_MIN..=PASSWORD_MAX).contains(&password.len())
}

/// Return the hotspot password, or `None` when `password` is not a valid WPA2 password.
fn parse_hotspot_password(password: &str) -> Option<HotspotPassword> {
    if !is_wpa2_password(password) {
        return None;
    }
    String::try_from(password).ok()
}

/// The SSID and the password of the home Wi-Fi.
/// The `Debug` output does not show the password, so a log cannot show it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Credentials {
    ssid: Text<SSID_MAX>,
    password: Text<PASSWORD_MAX>,
}

/// A short text in a fixed buffer. It is `Copy`, so a command can hold it.
/// The unused bytes are zero, so two equal texts are equal as values.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Text<const N: usize> {
    len: u8,
    bytes: [u8; N],
}

impl<const N: usize> Text<N> {
    /// Copy `text`. Return `None` when it is longer than `N` bytes.
    fn new(text: &str) -> Option<Self> {
        let mut bytes = [0u8; N];
        bytes
            .get_mut(..text.len())?
            .copy_from_slice(text.as_bytes());
        Some(Self {
            len: u8::try_from(text.len()).ok()?,
            bytes,
        })
    }

    fn as_str(&self) -> &str {
        let used = self.bytes.get(..usize::from(self.len)).unwrap_or_default();
        // `new` copied valid UTF-8 text.
        core::str::from_utf8(used).unwrap_or_default()
    }
}

impl core::fmt::Debug for Credentials {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Credentials")
            .field("ssid", &self.ssid())
            .finish_non_exhaustive()
    }
}

impl Credentials {
    /// Check the lengths and make the credentials. An empty password means an open network.
    pub fn new(ssid: &str, password: &str) -> Result<Self, NetError> {
        if ssid.is_empty() {
            return Err(NetError::SsidLength);
        }
        if !password.is_empty() && !is_wpa2_password(password) {
            return Err(NetError::PasswordLength);
        }
        Ok(Self {
            ssid: Text::new(ssid).ok_or(NetError::SsidLength)?,
            password: Text::new(password).ok_or(NetError::PasswordLength)?,
        })
    }

    pub fn ssid(&self) -> &str {
        self.ssid.as_str()
    }

    pub fn password(&self) -> &str {
        self.password.as_str()
    }

    /// Write the credentials to `out`: one length byte and the SSID, then one
    /// length byte and the password. Return the number of bytes.
    fn encode(&self, out: &mut [u8; CREDENTIALS_LEN]) -> usize {
        let ssid = self.ssid().as_bytes();
        let password = self.password().as_bytes();
        let password_at = 1 + ssid.len();
        let end = password_at + 1 + password.len();
        out[0] = ssid.len() as u8;
        out[1..password_at].copy_from_slice(ssid);
        out[password_at] = password.len() as u8;
        out[password_at + 1..end].copy_from_slice(password);
        end
    }

    /// Read the credentials from the bytes that `encode` wrote.
    fn decode(bytes: &[u8]) -> Option<Self> {
        let (ssid, rest) = take_field(bytes)?;
        let (password, rest) = take_field(rest)?;
        if !rest.is_empty() {
            return None;
        }
        Self::new(ssid, password).ok()
    }
}

/// Read one field: a length byte and the text. Return the text and the remaining bytes.
fn take_field(bytes: &[u8]) -> Option<(&str, &[u8])> {
    let (&len, rest) = bytes.split_first()?;
    let (field, rest) = rest.split_at_checked(usize::from(len))?;
    Some((core::str::from_utf8(field).ok()?, rest))
}

/// Save the station credentials.
pub fn save_credentials(
    store: &mut impl KvStore,
    credentials: &Credentials,
) -> Result<(), NetError> {
    let mut buf = [0u8; CREDENTIALS_LEN];
    let len = credentials.encode(&mut buf);
    Ok(store.set(CREDENTIALS_KEY, &buf[..len])?)
}

/// Load the station credentials. Return `None` when none are saved or the data is not valid.
pub fn load_credentials(store: &impl KvStore) -> Option<Credentials> {
    let mut buf = [0u8; CREDENTIALS_LEN];
    let len = store.get(CREDENTIALS_KEY, &mut buf)?;
    Credentials::decode(buf.get(..len)?)
}

/// Save a new hotspot password.
pub fn save_hotspot_password(store: &mut impl KvStore, password: &str) -> Result<(), NetError> {
    let password = parse_hotspot_password(password).ok_or(NetError::PasswordLength)?;
    Ok(store.set(HOTSPOT_PASSWORD_KEY, password.as_bytes())?)
}

/// Return the saved hotspot password. When it is missing or not valid, return
/// `default` (the build-time value). Return `None` when `default` is not valid.
pub fn load_hotspot_password(store: &impl KvStore, default: &str) -> Option<HotspotPassword> {
    let mut buf = [0u8; PASSWORD_MAX];
    let saved = store
        .get(HOTSPOT_PASSWORD_KEY, &mut buf)
        .and_then(|len| buf.get(..len))
        .and_then(|bytes| core::str::from_utf8(bytes).ok())
        .and_then(parse_hotspot_password);
    saved.or_else(|| parse_hotspot_password(default))
}

/// The Wi-Fi radio. The firmware has the real part. Tests have a fake.
pub trait WifiControl {
    /// Stop the hotspot, and start to join the home Wi-Fi. Do not wait for the result.
    fn start_station(&mut self, credentials: &Credentials);

    /// Stop the station, and start the hotspot `HOTSPOT_SSID`.
    fn start_hotspot(&mut self);

    /// Return true when the station has a link and an IP address.
    fn is_station_connected(&self) -> bool;

    /// Return the number of clients that are connected to the hotspot.
    fn hotspot_client_count(&self) -> usize;
}

/// The state of the Wi-Fi manager.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WifiState {
    /// No credentials are saved. The hotspot runs. The manager never tries the station.
    NoCredentials,
    /// The station tries to join. It started at `since_ms`.
    Connecting { since_ms: u64 },
    /// The station is connected.
    Connected,
    /// The station failed. The hotspot runs. The manager tries the station again
    /// at `retry_at_ms`, or later when a client is connected.
    Hotspot { retry_at_ms: u64 },
}

impl WifiState {
    /// Return true when the hotspot runs (or must run) in this state.
    pub fn is_hotspot(self) -> bool {
        matches!(self, Self::NoCredentials | Self::Hotspot { .. })
    }

    /// The name in the state JSON.
    pub const fn name(self) -> &'static str {
        match self {
            Self::NoCredentials => "none",
            Self::Connecting { .. } => "connecting",
            Self::Connected => "connected",
            Self::Hotspot { .. } => "hotspot",
        }
    }
}

/// The Wi-Fi manager. Call `tick` often (about two times each second).
#[derive(Debug)]
pub struct WifiManager {
    state: WifiState,
    credentials: Option<Credentials>,
}

impl WifiManager {
    /// Make the manager and start the station or the hotspot.
    pub fn start(
        credentials: Option<Credentials>,
        now_ms: u64,
        port: &mut impl WifiControl,
    ) -> Self {
        let mut manager = Self {
            state: WifiState::NoCredentials,
            credentials,
        };
        manager.begin_connect(now_ms, port);
        manager
    }

    pub fn state(&self) -> WifiState {
        self.state
    }

    /// Use new credentials and try the station at once.
    pub fn set_credentials(
        &mut self,
        credentials: Credentials,
        now_ms: u64,
        port: &mut impl WifiControl,
    ) {
        self.credentials = Some(credentials);
        self.begin_connect(now_ms, port);
    }

    /// Check the radio and move to the next state.
    pub fn tick(&mut self, now_ms: u64, port: &mut impl WifiControl) {
        match self.state {
            WifiState::NoCredentials => {}
            WifiState::Connecting { since_ms } => self.tick_connecting(since_ms, now_ms, port),
            WifiState::Connected => self.tick_connected(now_ms, port),
            WifiState::Hotspot { retry_at_ms } => self.tick_hotspot(retry_at_ms, now_ms, port),
        }
    }

    fn begin_connect(&mut self, now_ms: u64, port: &mut impl WifiControl) {
        match &self.credentials {
            Some(credentials) => {
                port.start_station(credentials);
                self.state = WifiState::Connecting { since_ms: now_ms };
            }
            None => {
                port.start_hotspot();
                self.state = WifiState::NoCredentials;
            }
        }
    }

    fn fall_back_to_hotspot(&mut self, now_ms: u64, port: &mut impl WifiControl) {
        port.start_hotspot();
        self.state = WifiState::Hotspot {
            retry_at_ms: now_ms.saturating_add(RETRY_INTERVAL_MS),
        };
    }

    fn tick_connecting(&mut self, since_ms: u64, now_ms: u64, port: &mut impl WifiControl) {
        if port.is_station_connected() {
            self.state = WifiState::Connected;
        } else if now_ms.saturating_sub(since_ms) >= STATION_TIMEOUT_MS {
            self.fall_back_to_hotspot(now_ms, port);
        }
    }

    fn tick_connected(&mut self, now_ms: u64, port: &mut impl WifiControl) {
        if !port.is_station_connected() {
            self.begin_connect(now_ms, port);
        }
    }

    fn tick_hotspot(&mut self, retry_at_ms: u64, now_ms: u64, port: &mut impl WifiControl) {
        if now_ms >= retry_at_ms && port.hotspot_client_count() == 0 {
            self.begin_connect(now_ms, port);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{FakeStore, FakeWifi, WifiCall};
    use std::string::ToString;

    #[test]
    fn only_the_hotspot_states_are_hotspot() {
        assert!(WifiState::NoCredentials.is_hotspot());
        assert!(WifiState::Hotspot { retry_at_ms: 5 }.is_hotspot());
        assert!(!WifiState::Connecting { since_ms: 0 }.is_hotspot());
        assert!(!WifiState::Connected.is_hotspot());
    }

    fn credentials() -> Credentials {
        Credentials::new("home", "secret-pass").unwrap()
    }

    fn started(wifi: &mut FakeWifi) -> WifiManager {
        WifiManager::start(Some(credentials()), 1_000, wifi)
    }

    fn in_hotspot(wifi: &mut FakeWifi) -> WifiManager {
        let mut manager = started(wifi);
        manager.tick(1_000 + STATION_TIMEOUT_MS, wifi);
        wifi.calls.clear();
        manager
    }

    #[test]
    fn start_without_credentials_starts_the_hotspot_at_once() {
        let mut wifi = FakeWifi::default();
        let manager = WifiManager::start(None, 0, &mut wifi);
        assert_eq!(manager.state(), WifiState::NoCredentials);
        assert_eq!(wifi.calls, [WifiCall::Hotspot]);
    }

    #[test]
    fn no_credentials_state_never_changes() {
        let mut wifi = FakeWifi::default();
        let mut manager = WifiManager::start(None, 0, &mut wifi);
        manager.tick(10 * RETRY_INTERVAL_MS, &mut wifi);
        assert_eq!(manager.state(), WifiState::NoCredentials);
        assert_eq!(wifi.calls.len(), 1);
    }

    #[test]
    fn start_with_credentials_starts_the_station() {
        let mut wifi = FakeWifi::default();
        let manager = started(&mut wifi);
        assert_eq!(manager.state(), WifiState::Connecting { since_ms: 1_000 });
        assert_eq!(wifi.calls, [WifiCall::Station(credentials())]);
    }

    #[test]
    fn connecting_becomes_connected() {
        let mut wifi = FakeWifi::default();
        let mut manager = started(&mut wifi);
        wifi.connected = true;
        manager.tick(2_000, &mut wifi);
        assert_eq!(manager.state(), WifiState::Connected);
        assert_eq!(wifi.calls.len(), 1);
    }

    #[test]
    fn connecting_waits_before_the_timeout() {
        let mut wifi = FakeWifi::default();
        let mut manager = started(&mut wifi);
        manager.tick(1_000 + STATION_TIMEOUT_MS - 1, &mut wifi);
        assert_eq!(manager.state(), WifiState::Connecting { since_ms: 1_000 });
    }

    #[test]
    fn connecting_starts_the_hotspot_after_the_timeout() {
        let mut wifi = FakeWifi::default();
        let mut manager = started(&mut wifi);
        manager.tick(1_000 + STATION_TIMEOUT_MS, &mut wifi);
        assert_eq!(
            manager.state(),
            WifiState::Hotspot {
                retry_at_ms: 1_000 + STATION_TIMEOUT_MS + RETRY_INTERVAL_MS
            }
        );
        assert_eq!(wifi.calls.last(), Some(&WifiCall::Hotspot));
    }

    #[test]
    fn connected_stays_connected_while_the_link_is_up() {
        let mut wifi = FakeWifi::default();
        let mut manager = started(&mut wifi);
        wifi.connected = true;
        manager.tick(2_000, &mut wifi);
        manager.tick(3_000, &mut wifi);
        assert_eq!(manager.state(), WifiState::Connected);
        assert_eq!(wifi.calls.len(), 1);
    }

    #[test]
    fn connected_tries_again_when_the_link_drops() {
        let mut wifi = FakeWifi::default();
        let mut manager = started(&mut wifi);
        wifi.connected = true;
        manager.tick(2_000, &mut wifi);
        wifi.connected = false;
        manager.tick(50_000, &mut wifi);
        assert_eq!(manager.state(), WifiState::Connecting { since_ms: 50_000 });
        assert_eq!(wifi.calls.len(), 2);
    }

    #[test]
    fn hotspot_waits_for_the_retry_time() {
        let mut wifi = FakeWifi::default();
        let mut manager = in_hotspot(&mut wifi);
        let before = manager.state();
        manager.tick(
            1_000 + STATION_TIMEOUT_MS + RETRY_INTERVAL_MS - 1,
            &mut wifi,
        );
        assert_eq!(manager.state(), before);
        assert!(wifi.calls.is_empty());
    }

    #[test]
    fn hotspot_retries_the_station_when_no_client_is_connected() {
        let mut wifi = FakeWifi::default();
        let mut manager = in_hotspot(&mut wifi);
        let retry_at = 1_000 + STATION_TIMEOUT_MS + RETRY_INTERVAL_MS;
        manager.tick(retry_at, &mut wifi);
        assert_eq!(
            manager.state(),
            WifiState::Connecting { since_ms: retry_at }
        );
        assert_eq!(wifi.calls, [WifiCall::Station(credentials())]);
    }

    #[test]
    fn hotspot_does_not_retry_while_a_client_is_connected() {
        let mut wifi = FakeWifi::default();
        let mut manager = in_hotspot(&mut wifi);
        wifi.clients = 1;
        let late = 1_000 + STATION_TIMEOUT_MS + 2 * RETRY_INTERVAL_MS;
        manager.tick(late, &mut wifi);
        assert!(matches!(manager.state(), WifiState::Hotspot { .. }));
        assert!(wifi.calls.is_empty());
        wifi.clients = 0;
        manager.tick(late + 500, &mut wifi);
        assert_eq!(
            manager.state(),
            WifiState::Connecting {
                since_ms: late + 500
            }
        );
    }

    #[test]
    fn failed_retry_returns_to_the_hotspot_and_waits_again() {
        let mut wifi = FakeWifi::default();
        let mut manager = in_hotspot(&mut wifi);
        let retry_at = 1_000 + STATION_TIMEOUT_MS + RETRY_INTERVAL_MS;
        manager.tick(retry_at, &mut wifi);
        manager.tick(retry_at + STATION_TIMEOUT_MS, &mut wifi);
        assert_eq!(
            manager.state(),
            WifiState::Hotspot {
                retry_at_ms: retry_at + STATION_TIMEOUT_MS + RETRY_INTERVAL_MS
            }
        );
    }

    #[test]
    fn new_credentials_start_the_station_from_every_state() {
        let other = Credentials::new("other", "other-pass").unwrap();
        let mut wifi = FakeWifi::default();
        let no_credentials = WifiManager::start(None, 0, &mut wifi);
        let connecting = started(&mut wifi);
        let mut connected = started(&mut wifi);
        wifi.connected = true;
        connected.tick(2_000, &mut wifi);
        wifi.connected = false;
        let hotspot = in_hotspot(&mut wifi);
        let managers = [no_credentials, connecting, connected, hotspot];
        let states = managers.each_ref().map(WifiManager::state);
        assert!(matches!(states[2], WifiState::Connected));
        assert!(matches!(states[3], WifiState::Hotspot { .. }));
        for mut manager in managers {
            wifi.calls.clear();
            manager.set_credentials(other, 500_000, &mut wifi);
            assert_eq!(manager.state(), WifiState::Connecting { since_ms: 500_000 });
            assert_eq!(wifi.calls, [WifiCall::Station(other)]);
        }
    }

    #[test]
    fn credentials_debug_hides_the_password() {
        let text = std::format!("{:?}", credentials());
        assert!(text.contains("home"), "{text}");
        assert!(!text.contains("secret-pass"), "{text}");
    }

    #[test]
    fn credentials_check_their_lengths() {
        assert_eq!(Credentials::new("", ""), Err(NetError::SsidLength));
        let long_ssid = "s".repeat(SSID_MAX + 1);
        assert_eq!(Credentials::new(&long_ssid, ""), Err(NetError::SsidLength));
        assert_eq!(
            Credentials::new("home", "short"),
            Err(NetError::PasswordLength)
        );
        let long_password = "p".repeat(PASSWORD_MAX + 1);
        assert_eq!(
            Credentials::new("home", &long_password),
            Err(NetError::PasswordLength)
        );
        assert!(Credentials::new(&"s".repeat(SSID_MAX), &"p".repeat(PASSWORD_MAX)).is_ok());
        assert!(Credentials::new("open", "").is_ok());
    }

    #[test]
    fn credentials_round_trip_through_the_store() {
        let mut store = FakeStore::default();
        assert_eq!(load_credentials(&store), None);
        let longest = Credentials::new(&"s".repeat(SSID_MAX), &"p".repeat(PASSWORD_MAX)).unwrap();
        for saved in [
            credentials(),
            longest,
            Credentials::new("open", "").unwrap(),
        ] {
            save_credentials(&mut store, &saved).unwrap();
            assert_eq!(load_credentials(&store), Some(saved));
        }
    }

    #[test]
    fn saving_credentials_reports_a_store_error() {
        let mut store = FakeStore {
            fail: true,
            ..FakeStore::default()
        };
        assert_eq!(
            save_credentials(&mut store, &credentials()),
            Err(NetError::Store(StoreError::Io))
        );
    }

    #[test]
    fn bad_saved_credentials_are_not_loaded() {
        let bad: [&[u8]; 7] = [
            &[],
            &[4, b'h', b'o'],
            &[0, 0],
            &[1, 0xFF, 0],
            &[1, b'a'],
            &[1, b'a', 0, 9],
            &[1, b'a', 3, b'x', b'y', b'z'],
        ];
        for bytes in bad {
            let mut store = FakeStore::default();
            store
                .entries
                .insert(CREDENTIALS_KEY.to_string(), bytes.into());
            assert_eq!(load_credentials(&store), None, "{bytes:?}");
        }
    }

    #[test]
    fn hotspot_password_uses_the_saved_value_first() {
        let mut store = FakeStore::default();
        assert_eq!(
            load_hotspot_password(&store, "default-pass")
                .unwrap()
                .as_str(),
            "default-pass"
        );
        save_hotspot_password(&mut store, "saved-pass").unwrap();
        assert_eq!(
            load_hotspot_password(&store, "default-pass")
                .unwrap()
                .as_str(),
            "saved-pass"
        );
    }

    #[test]
    fn hotspot_password_ignores_bad_data() {
        let mut store = FakeStore::default();
        store
            .entries
            .insert(HOTSPOT_PASSWORD_KEY.to_string(), [0xFF; 8].into());
        assert_eq!(
            load_hotspot_password(&store, "default-pass")
                .unwrap()
                .as_str(),
            "default-pass"
        );
        assert_eq!(load_hotspot_password(&store, "short"), None);
    }

    #[test]
    fn saving_a_hotspot_password_checks_it() {
        let mut store = FakeStore::default();
        assert_eq!(
            save_hotspot_password(&mut store, "short"),
            Err(NetError::PasswordLength)
        );
        assert_eq!(
            save_hotspot_password(&mut store, &"p".repeat(PASSWORD_MAX + 1)),
            Err(NetError::PasswordLength)
        );
        store.fail = true;
        assert_eq!(
            save_hotspot_password(&mut store, "long-enough"),
            Err(NetError::Store(StoreError::Io))
        );
    }

    #[test]
    fn credentials_expose_their_fields() {
        let credentials = credentials();
        assert_eq!(credentials.ssid(), "home");
        assert_eq!(credentials.password(), "secret-pass");
    }

    #[test]
    fn each_wifi_state_has_a_name() {
        assert_eq!(WifiState::NoCredentials.name(), "none");
        assert_eq!(WifiState::Connecting { since_ms: 1 }.name(), "connecting");
        assert_eq!(WifiState::Connected.name(), "connected");
        assert_eq!(WifiState::Hotspot { retry_at_ms: 1 }.name(), "hotspot");
    }

    #[test]
    fn equal_credentials_are_equal_and_the_debug_text_has_no_password() {
        let one = Credentials::new("home", "secret-pass").unwrap();
        assert_eq!(one, Credentials::new("home", "secret-pass").unwrap());
        assert_ne!(one, Credentials::new("home", "secret-pas2").unwrap());
        assert_ne!(one, Credentials::new("hom", "secret-pass").unwrap());
        let text = std::format!("{one:?}");
        assert!(text.contains("home") && !text.contains("secret"));
    }
}
