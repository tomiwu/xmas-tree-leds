//! The state of the remote link, as the page and the `status` command show it.

use core::fmt;

/// The state of the remote link.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RemoteState {
    /// The URL or the key is not set.
    #[default]
    Off,
    /// The board opens the connection.
    Connecting,
    /// The relay link works.
    Connected,
    /// The URL and the key are set, but the link is down. This includes the hotspot.
    Offline,
}

impl RemoteState {
    /// The name in the state JSON and in the `status` text.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Connecting => "connecting",
            Self::Connected => "connected",
            Self::Offline => "offline",
        }
    }

    /// Correct the state of the remote task with the saved settings.
    /// Without a URL or a key, the state is `off`. With both, `off` becomes `offline`:
    /// the task reads no settings while the board is on the hotspot.
    pub const fn with_flags(self, url_set: bool, key_set: bool) -> Self {
        match (url_set && key_set, self) {
            (false, _) => Self::Off,
            (true, Self::Off) => Self::Offline,
            (true, state) => state,
        }
    }
}

impl fmt::Display for RemoteState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[cfg(test)]
mod tests {
    use std::string::ToString;

    use super::*;

    #[test]
    fn each_state_has_its_name() {
        let names = [
            (RemoteState::Off, "off"),
            (RemoteState::Connecting, "connecting"),
            (RemoteState::Connected, "connected"),
            (RemoteState::Offline, "offline"),
        ];
        for (state, name) in names {
            assert_eq!(state.name(), name);
            assert_eq!(state.to_string(), name);
        }
    }

    #[test]
    fn the_saved_settings_correct_the_state() {
        use RemoteState::{Connected, Connecting, Off, Offline};
        for state in [Off, Connecting, Connected, Offline] {
            assert_eq!(state.with_flags(false, true), Off);
            assert_eq!(state.with_flags(true, false), Off);
        }
        assert_eq!(Off.with_flags(true, true), Offline);
        for state in [Connecting, Connected, Offline] {
            assert_eq!(state.with_flags(true, true), state);
        }
    }

    #[test]
    fn the_default_is_off() {
        assert_eq!(RemoteState::default(), RemoteState::Off);
    }
}
