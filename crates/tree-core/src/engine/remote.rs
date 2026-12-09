//! The settings of the remote link: the relay URL and the shared key.
//! The remote task reads the same records with its own store handle.

use super::{Engine, Status};
use crate::net_info::NetInfo;
use crate::ports::{KvStore, PixelSink};
use crate::remote_cfg::{RemoteCfgError, load_key, load_url, set_key, set_url};
use crate::remote_state::RemoteState;

impl<S: PixelSink, K: KvStore> Engine<S, K> {
    /// Save the relay URL. An empty text deletes it.
    pub fn set_remote_url(&mut self, text: &str) -> Result<(), RemoteCfgError> {
        set_url(&mut self.store, text)
    }

    /// Save the shared key from 64 hex characters. An empty text deletes it.
    pub fn set_remote_key(&mut self, text: &str) -> Result<(), RemoteCfgError> {
        set_key(&mut self.store, text)
    }

    /// Write the state of the remote link. The remote task calls this when the state changes.
    pub fn set_remote_state(&mut self, state: RemoteState) {
        self.remote = state;
    }

    /// Write the Wi-Fi state and the station IP address. The main loop calls this when the state changes.
    pub fn set_network(&mut self, network: NetInfo) {
        self.network = network;
    }

    /// Return the Wi-Fi state and the station IP address.
    pub fn network(&self) -> NetInfo {
        self.network
    }

    /// Return the status for the page and the `status` command. The remote state
    /// agrees with the saved settings. The remote task does not use this: it reads no flash.
    pub fn shown_status(&self) -> Status {
        let (url_set, key_set) = self.remote_flags();
        let mut status = self.status();
        status.remote = self.remote.with_flags(url_set, key_set);
        status
    }

    /// Tell if a relay URL and a key are saved. The state shows only these flags.
    pub fn remote_flags(&self) -> (bool, bool) {
        (
            load_url(&self.store).is_some(),
            load_key(&self.store).is_some(),
        )
    }
}
