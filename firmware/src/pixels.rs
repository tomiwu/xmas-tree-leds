//! The pixel output. It sends the WS2811 data with the RMT block and runs the
//! render task. The pulse times and the RMT words are in `tree_core::wire`.
//!
//! Issue #114: the full frame is encoded into memory before the send. The RMT
//! interrupt then only copies words. The interrupt is IRAM-safe, thus flash
//! writes (NVS, OTA) do not stop it. The channel has 4 memory blocks, thus the
//! refill window is 4 times longer. The render task runs on core 1 and
//! installs the driver there, thus the RMT interrupt runs on core 1. Wi-Fi
//! runs on core 0.

// `rmt::TxRmtDriver` is the legacy RMT driver (feature `rmt-legacy`). PRD D3
// and issue #10 select it. ESP-IDF 6 removes it: then move to `TxChannelDriver`.
#![allow(deprecated)]

use std::io;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use esp_idf_svc::hal::cpu::Core;
use esp_idf_svc::hal::gpio::AnyOutputPin;
use esp_idf_svc::hal::interrupt::InterruptType;
use esp_idf_svc::hal::rmt::config::TransmitConfig;
use esp_idf_svc::hal::rmt::{CHANNEL0, RMT, TxRmtDriver};
use esp_idf_svc::hal::task::thread::ThreadSpawnConfiguration;
use esp_idf_svc::sys::{EspError, rmt_item32_t};
use tree_core::{
    ColorOrder, DataSpeed, Engine, Frame, KvStore, MAX_PIXELS, PixelSink, RMT_TICK_HZ, WireSink,
    encode_frame, frame_words_len, render_step,
};

/// The APB clock of the RMT block in hertz. It is the same on ESP32 and ESP32-S3.
const APB_HZ: u32 = 80_000_000;

/// The stack of the render task in bytes.
const RENDER_STACK: usize = 8192;

/// The RMT memory blocks of channel 0. Channels 1 to 3 give their blocks.
/// ESP32: 4 x 64 words. ESP32-S3: 4 x 48 words.
const MEM_BLOCKS: u8 = 4;

/// The core of the render task and of the RMT interrupt. Wi-Fi uses core 0.
const RENDER_CORE: Core = Core::Core1;

// The RMT words of `tree_core::wire` are `u32` values with the layout of `rmt_item32_t`.
const _: () = assert!(size_of::<rmt_item32_t>() == size_of::<u32>());
const _: () = assert!(align_of::<rmt_item32_t>() == align_of::<u32>());

/// Return the words as RMT items for the driver.
fn as_items(words: &[u32]) -> &[rmt_item32_t] {
    // SAFETY: `rmt_item32_t` is a C union of one `u32` and a 32-bit bit field.
    // The asserts above check the same size and alignment. Each bit pattern is valid.
    unsafe { std::slice::from_raw_parts(words.as_ptr().cast::<rmt_item32_t>(), words.len()) }
}

/// Install the RMT driver on the calling core, with an IRAM-safe interrupt.
fn install(channel: CHANNEL0<'static>, pin: AnyOutputPin<'static>) -> Option<TxRmtDriver<'static>> {
    let divider = (APB_HZ / RMT_TICK_HZ) as u8;
    let config = TransmitConfig::new()
        .clock_divider(divider)
        .mem_block_num(MEM_BLOCKS)
        .intr_flags(InterruptType::Iram.into());
    TxRmtDriver::new(channel, pin, &config)
        .inspect_err(|error| log::error!("pixels: RMT driver failed: {error}"))
        .ok()
}

/// The state of the RMT channel. The render task installs the driver.
enum Output {
    Waiting(CHANNEL0<'static>, AnyOutputPin<'static>),
    Ready(TxRmtDriver<'static>),
    Failed,
}

/// The WS2811 output on one RMT channel.
pub struct RmtPixels {
    output: Output,
    order: ColorOrder,
    speed: DataSpeed,
    bytes: Vec<u8>,
    words: Vec<u32>,
}

impl RmtPixels {
    /// Keep RMT channel 0 and `pin` for the output. The RMT tick is 50 ns.
    /// The first frame installs the driver on the core of the render task.
    pub fn new(rmt: RMT, pin: AnyOutputPin<'static>) -> Result<Self, EspError> {
        Ok(Self {
            output: Output::Waiting(rmt.channel0, pin),
            order: ColorOrder::default(),
            speed: DataSpeed::default(),
            bytes: vec![0; MAX_PIXELS * 3],
            words: Vec::new(),
        })
    }
}

impl Output {
    /// Return the driver. The first call installs it on the calling core.
    fn driver(&mut self) -> Option<&mut TxRmtDriver<'static>> {
        let state = std::mem::replace(self, Output::Failed);
        *self = match state {
            Output::Waiting(channel, pin) => {
                install(channel, pin).map_or(Output::Failed, Output::Ready)
            }
            other => other,
        };
        match self {
            Output::Ready(driver) => Some(driver),
            _ => None,
        }
    }
}

impl PixelSink for RmtPixels {
    fn write_frame(&mut self, frame: &Frame) {
        let len = self.order.write_frame(frame.pixels(), &mut self.bytes);
        let needed = frame_words_len(len);
        // About 77 KB for 800 pixels. A missing heap skips the frame and does not stop the board.
        if self
            .words
            .try_reserve(needed.saturating_sub(self.words.len()))
            .is_err()
        {
            log::error!("pixels: no heap for {needed} RMT words");
            return;
        }
        self.words.resize(needed, 0);
        let count = encode_frame(self.speed, &self.bytes[..len], &mut self.words);
        let Some(driver) = self.output.driver() else {
            return;
        };
        if let Err(error) = driver.start_blocking(as_items(&self.words[..count])) {
            log::warn!("pixels: send failed: {error}");
        }
    }
}

impl WireSink for RmtPixels {
    fn set_wire(&mut self, order: ColorOrder, speed: DataSpeed) {
        self.order = order;
        self.speed = speed;
    }
}

/// Start the render task on `RENDER_CORE`. It runs `Engine::tick` in a loop.
/// The frame limiter (30 fps) comes from `tree_core::render_step`.
pub fn spawn_render_task<K>(
    engine: Arc<Mutex<Engine<RmtPixels, K>>>,
    clock: Instant,
) -> io::Result<JoinHandle<()>>
where
    K: KvStore + Send + 'static,
{
    pin_next_thread(Some(RENDER_CORE));
    let task = thread::Builder::new()
        .name("render".into())
        .stack_size(RENDER_STACK)
        .spawn(move || {
            loop {
                let started = Instant::now();
                let now_ms = clock.elapsed().as_millis() as u64;
                let period_ms = {
                    let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
                    let period_ms = render_step(&mut engine, now_ms);
                    // The frame watchdog of the program language (`tree_core::prog_run`).
                    let frame_us = u32::try_from(started.elapsed().as_micros()).unwrap_or(u32::MAX);
                    engine.report_frame_us(frame_us);
                    period_ms
                };
                let period = Duration::from_millis(u64::from(period_ms));
                thread::sleep(period.saturating_sub(started.elapsed()));
            }
        });
    // The next threads have no core affinity again.
    pin_next_thread(None);
    task
}

/// Set the core of the next new thread. `None` gives no affinity.
fn pin_next_thread(core: Option<Core>) {
    let config = ThreadSpawnConfiguration {
        pin_to_core: core,
        ..Default::default()
    };
    if let Err(error) = config.set() {
        log::warn!("pixels: thread core not set: {error}");
    }
}
