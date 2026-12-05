//! The captive portal of the hotspot. The DNS logic is in `tree_core::dns`.
//! This file only reads and writes UDP packets.

use std::net::UdpSocket;
use std::sync::PoisonError;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tree_core::{DNS_MAX, HOTSPOT_IP, dns_answer};

use crate::http::SharedEngine;

const DNS_PORT: u16 = 53;
/// The stack of the DNS task in bytes. The task holds two 512-byte buffers.
const DNS_STACK: usize = 6144;
/// The wait after a receive error. It stops a busy loop.
const ERROR_WAIT: Duration = Duration::from_millis(100);

/// True while the hotspot runs. The main loop sets it from the Wi-Fi state.
static HOTSPOT_ACTIVE: AtomicBool = AtomicBool::new(false);

pub fn set_hotspot_active(active: bool) {
    HOTSPOT_ACTIVE.store(active, Ordering::Relaxed);
}

/// Return true when the captive portal must answer: the hotspot runs and the
/// switch in the `Config` is on.
pub fn is_active(engine: &SharedEngine) -> bool {
    HOTSPOT_ACTIVE.load(Ordering::Relaxed)
        && engine
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .config()
            .captive_portal
}

/// Answer the DNS queries. The loop does not end.
fn serve_queries(engine: &SharedEngine, socket: &UdpSocket) {
    let mut query = [0u8; DNS_MAX];
    let mut reply = [0u8; DNS_MAX];
    loop {
        let Ok((length, peer)) = socket.recv_from(&mut query) else {
            std::thread::sleep(ERROR_WAIT);
            continue;
        };
        if !is_active(engine) {
            continue;
        }
        if let Ok(size) = dns_answer(&query[..length], HOTSPOT_IP, &mut reply) {
            // A lost answer is not an error: the phone asks again.
            socket.send_to(&reply[..size], peer).ok();
        }
    }
}

/// Start the DNS task on port 53. The task runs until the next restart.
pub fn start_dns(engine: &SharedEngine) -> std::io::Result<()> {
    let socket = UdpSocket::bind(("0.0.0.0", DNS_PORT))?;
    let engine = SharedEngine::clone(engine);
    std::thread::Builder::new()
        .stack_size(DNS_STACK)
        .spawn(move || serve_queries(&engine, &socket))?;
    Ok(())
}
