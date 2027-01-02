//! The reset reason and the boot count of the board. `/api/state` shows both.

use esp_idf_svc::sys::{esp_reset_reason, esp_reset_reason_t};
use tree_core::show::count_boot;

use crate::nvs::NvsStore;

/// Return the name of a reset reason. The numbers are the values of `esp_reset_reason_t`.
fn reason_name(reason: esp_reset_reason_t) -> &'static str {
    match reason {
        1 => "poweron",
        2 => "external",
        3 => "software",
        4 => "panic",
        5 => "interrupt_watchdog",
        6 => "task_watchdog",
        7 => "watchdog",
        8 => "deepsleep",
        9 => "brownout",
        10 => "sdio",
        11 => "usb",
        12 => "jtag",
        13 => "efuse",
        14 => "power_glitch",
        15 => "cpu_lockup",
        _ => "unknown",
    }
}

/// Read the reset reason and count this boot in flash.
pub fn boot_info(store: &mut NvsStore) -> tree_core::engine::BootInfo {
    // SAFETY: `esp_reset_reason` reads a value that the bootloader set. It has no preconditions.
    let reason = unsafe { esp_reset_reason() };
    let boots = count_boot(store);
    let reset = reason_name(reason);
    log::info!("boot: reset reason {reset}, boot count {boots}");
    tree_core::engine::BootInfo { reset, boots }
}
