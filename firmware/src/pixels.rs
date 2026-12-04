//! The pixel output. It sends the WS2811 data with the RMT block and runs the
//! render task. The pulse times are in `tree_core::wire`.

use std::io;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use esp_idf_svc::hal::gpio::AnyOutputPin;
use esp_idf_svc::hal::rmt::config::TransmitConfig;
use esp_idf_svc::hal::rmt::{
    CHANNEL0, PinState, Pulse, PulseTicks, TxRmtDriver, VariableLengthSignal,
};
use esp_idf_svc::sys::EspError;
use tree_core::{
    ColorOrder, DataSpeed, Engine, Frame, KvStore, MAX_PIXELS, PixelSink, RMT_TICK_HZ, WireSink,
    encode_bit, render_step, reset_ticks,
};

/// The APB clock of the RMT block in hertz. It is the same on ESP32 and ESP32-S3.
const APB_HZ: u32 = 80_000_000;

/// The stack of the render task in bytes.
const RENDER_STACK: usize = 8192;

/// The two pulses of one RMT item.
type Pair = [Pulse; 2];

/// Make one RMT pulse. All tick counts of `tree_core::wire` fit 15 bits.
fn pulse(level: PinState, ticks: u16) -> Pulse {
    let ticks = PulseTicks::new(ticks).expect("the tick counts fit 15 bits");
    Pulse::new(level, ticks)
}

/// Make the RMT item of one data bit.
fn bit_pair(speed: DataSpeed, bit: bool) -> Pair {
    let (high, low) = encode_bit(speed, bit);
    [pulse(PinState::High, high), pulse(PinState::Low, low)]
}

/// Make the RMT item of the reset gap. The line is low for the whole gap.
fn reset_pair() -> Pair {
    let gap = reset_ticks();
    [pulse(PinState::Low, gap), pulse(PinState::Low, gap)]
}

/// The WS2811 output on one RMT channel.
pub struct RmtPixels {
    driver: TxRmtDriver<'static>,
    order: ColorOrder,
    zero: Pair,
    one: Pair,
    reset: Pair,
    bytes: Vec<u8>,
}

impl RmtPixels {
    /// Make the output on `pin`. The RMT tick is 50 ns.
    pub fn new(channel: CHANNEL0, pin: AnyOutputPin) -> Result<Self, EspError> {
        let divider = (APB_HZ / RMT_TICK_HZ) as u8;
        let config = TransmitConfig::new().clock_divider(divider);
        let speed = DataSpeed::default();
        Ok(Self {
            driver: TxRmtDriver::new(channel, pin, &config)?,
            order: ColorOrder::default(),
            zero: bit_pair(speed, false),
            one: bit_pair(speed, true),
            reset: reset_pair(),
            bytes: vec![0; MAX_PIXELS * 3],
        })
    }

    /// Make the RMT signal of the wire bytes. The last item is the reset gap.
    fn signal(&self, len: usize) -> VariableLengthSignal {
        let mut signal = VariableLengthSignal::with_capacity(len * 8 + 1);
        for byte in &self.bytes[..len] {
            for shift in (0..8).rev() {
                let pair = if (byte >> shift) & 1 == 1 {
                    &self.one
                } else {
                    &self.zero
                };
                signal.push(pair).expect("the signal has room");
            }
        }
        signal.push(&self.reset).expect("the signal has room");
        signal
    }
}

impl PixelSink for RmtPixels {
    fn write_frame(&mut self, frame: &Frame) {
        let len = self.order.write_frame(frame.pixels(), &mut self.bytes);
        let signal = self.signal(len);
        if let Err(error) = self.driver.start_blocking(&signal) {
            log::warn!("pixels: send failed: {error}");
        }
    }
}

impl WireSink for RmtPixels {
    fn set_wire(&mut self, order: ColorOrder, speed: DataSpeed) {
        self.order = order;
        self.zero = bit_pair(speed, false);
        self.one = bit_pair(speed, true);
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
