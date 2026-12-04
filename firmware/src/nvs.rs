//! A `KvStore` on the NVS flash.

use esp_idf_svc::nvs::{EspDefaultNvsPartition, EspNvs, NvsDefault};
use esp_idf_svc::sys::EspError;
use tree_core::{KvStore, StoreError};

/// The NVS namespace of the controller.
const NAMESPACE: &str = "choinka";

pub struct NvsStore {
    nvs: EspNvs<NvsDefault>,
}

impl NvsStore {
    pub fn new(partition: EspDefaultNvsPartition) -> Result<Self, EspError> {
        Ok(Self {
            nvs: EspNvs::new(partition, NAMESPACE, true)?,
        })
    }
}

impl KvStore for NvsStore {
    fn get(&self, key: &str, buf: &mut [u8]) -> Option<usize> {
        let value = self.nvs.get_blob(key, buf).ok()??;
        Some(value.len())
    }

    fn set(&mut self, key: &str, value: &[u8]) -> Result<(), StoreError> {
        self.nvs.set_blob(key, value).map_err(|_| StoreError::Io)
    }

    fn remove(&mut self, key: &str) -> Result<(), StoreError> {
        self.nvs.remove(key).map(drop).map_err(|_| StoreError::Io)
    }
}
