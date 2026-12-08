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
    fn the_default_is_off() {
        assert_eq!(RemoteState::default(), RemoteState::Off);
    }
}
