//! The pixel output. It sends the WS2811 data with the RMT block and runs the
//! render task. The pulse times are in `tree_core::wire`.

// `rmt::TxRmtDriver` is the legacy RMT driver (feature `rmt-legacy`). PRD D3
// and issue #10 select it. ESP-IDF 6 removes it: then move to `TxChannelDriver`.
#![allow(deprecated)]

use std::io;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use esp_idf_svc::hal::gpio::AnyOutputPin;
use esp_idf_svc::hal::rmt::config::TransmitConfig;
use esp_idf_svc::hal::rmt::{PinState, Pulse, PulseTicks, RMT, Symbol, TxRmtDriver};
use esp_idf_svc::sys::EspError;
use tree_core::{
    ColorOrder, DataSpeed, Engine, Frame, KvStore, MAX_PIXELS, PixelSink, RMT_TICK_HZ, WireSink,
    encode_bit, render_step, reset_ticks,
};

/// The APB clock of the RMT block in hertz. It is the same on ESP32 and ESP32-S3.
const APB_HZ: u32 = 80_000_000;

/// The stack of the render task in bytes.
const RENDER_STACK: usize = 8192;

/// Make one RMT pulse. All tick counts of `tree_core::wire` fit 15 bits.
fn pulse(level: PinState, ticks: u16) -> Pulse {
    let ticks = PulseTicks::new(ticks).expect("the tick counts fit 15 bits");
    Pulse::new(level, ticks)
}

/// Make the RMT symbol of one data bit.
fn bit_symbol(speed: DataSpeed, bit: bool) -> Symbol {
    let (high, low) = encode_bit(speed, bit);
    Symbol::new(pulse(PinState::High, high), pulse(PinState::Low, low))
}

/// Make the RMT symbol of the reset gap. The line is low for the whole gap.
fn reset_symbol() -> Symbol {
    let gap = reset_ticks();
    Symbol::new(pulse(PinState::Low, gap), pulse(PinState::Low, gap))
}

/// Return the RMT symbols of the wire bytes, most significant bit first.
/// The last symbol is the reset gap. The RMT interrupt reads the symbols one
/// by one, thus a frame needs no signal buffer.
fn symbols(
    bytes: &[u8],
    zero: Symbol,
    one: Symbol,
    reset: Symbol,
) -> impl Iterator<Item = Symbol> + Send + '_ {
    bytes
        .iter()
        .flat_map(|byte| (0..8).rev().map(move |shift| (byte >> shift) & 1 == 1))
        .map(move |bit| if bit { one } else { zero })
        .chain(std::iter::once(reset))
}

/// The WS2811 output on one RMT channel.
pub struct RmtPixels {
    driver: TxRmtDriver<'static>,
    order: ColorOrder,
    zero: Symbol,
    one: Symbol,
    reset: Symbol,
    bytes: Vec<u8>,
}

impl RmtPixels {
    /// Make the output on RMT channel 0 and `pin`. The RMT tick is 50 ns.
    pub fn new(rmt: RMT, pin: AnyOutputPin<'static>) -> Result<Self, EspError> {
        let divider = (APB_HZ / RMT_TICK_HZ) as u8;
        let config = TransmitConfig::new().clock_divider(divider);
        let speed = DataSpeed::default();
        Ok(Self {
            driver: TxRmtDriver::new(rmt.channel0, pin, &config)?,
            order: ColorOrder::default(),
            zero: bit_symbol(speed, false),
            one: bit_symbol(speed, true),
            reset: reset_symbol(),
            bytes: vec![0; MAX_PIXELS * 3],
        })
    }
}

impl PixelSink for RmtPixels {
    fn write_frame(&mut self, frame: &Frame) {
        let len = self.order.write_frame(frame.pixels(), &mut self.bytes);
        let signal = symbols(&self.bytes[..len], self.zero, self.one, self.reset);
        if let Err(error) = self.driver.start_iter_blocking(signal) {
            log::warn!("pixels: send failed: {error}");
        }
    }
}

impl WireSink for RmtPixels {
    fn set_wire(&mut self, order: ColorOrder, speed: DataSpeed) {
        self.order = order;
        self.zero = bit_symbol(speed, false);
        self.one = bit_symbol(speed, true);
    }
}

/// Start the render task. It runs `Engine::tick` in a loop. The frame
/// limiter (30 fps) comes from `tree_core::render_step`.
pub fn spawn_render_task<K>(
    engine: Arc<Mutex<Engine<RmtPixels, K>>>,
    clock: Instant,
) -> io::Result<JoinHandle<()>>
where
    K: KvStore + Send + 'static,
{
    thread::Builder::new()
        .name("render".into())
        .stack_size(RENDER_STACK)
        .spawn(move || {
            loop {
                let started = Instant::now();
                let now_ms = clock.elapsed().as_millis() as u64;
                let period_ms = {
                    let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
                    render_step(&mut engine, now_ms)
                };
                let period = Duration::from_millis(u64::from(period_ms));
                thread::sleep(period.saturating_sub(started.elapsed()));
            }
        })
}
