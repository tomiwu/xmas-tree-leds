//! The saved program of the engine: the pending and the good program, the
//! revert rules and the frame watchdog.
//!
//! A new program is "pending". After `GOOD_AFTER_MS` of good frames it becomes
//! "good". A restart while a program is pending, a run-time error and slow
//! frames revert to the good program (or to the built-in effect). This is the
//! same idea as the OTA rollback.

use crate::buf::{ByteBuf, ByteOps};
use crate::command::ParseError;
use crate::frame::{Frame, PixelPos};
use crate::ports::{KvStore, StoreError};
use crate::prog::{Bounds, ErrorKind, ProgError, Program, SOURCE_MAX, Vm, VmError, compile_into};
use crate::storage::crc32;

/// The keys of the two source texts. The good and the pending program use different keys.
pub const SOURCE_KEYS: [&str; 2] = ["prog0", "prog1"];
/// The key of the state record: version, key of the good program, key of the pending program.
pub const STATE_KEY: &str = "prog_st";
/// A pending program becomes good after this time of good frames.
pub const GOOD_AFTER_MS: u64 = 10_000;
/// A frame that takes longer than this is slow.
pub const SLOW_FRAME_US: u32 = 100_000;
/// This number of slow frames in a row stops the program.
pub const SLOW_FRAMES_MAX: u8 = 30;

const STATE_VERSION: u8 = 1;
/// The value of "no key" in the state record.
const NO_KEY: u8 = 0xFF;

/// The state of the saved program.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ProgState {
    /// No program. The effect runs.
    #[default]
    None,
    /// The new program runs. It is not good yet.
    Pending,
    /// The good program runs.
    Good,
    /// A program is saved, but the effect runs (after `effect`).
    Stopped,
}

/// The state that `status` shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ProgStatus {
    pub state: ProgState,
    /// The id of the pending or the good program (CRC-32 of the source).
    pub id: Option<u32>,
    /// The id of the good program.
    pub good: Option<u32>,
    /// The id of the last program that was reverted.
    pub failed: Option<u32>,
}

impl ProgState {
    /// The name in the status text and in `/api/state`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Pending => "pending",
            Self::Good => "good",
            Self::Stopped => "stopped",
        }
    }
}

/// A program id as 8 hexadecimal digits. `None` gives an empty text.
pub struct IdHex(pub Option<u32>);

impl core::fmt::Display for IdHex {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self.0 {
            Some(id) => write!(f, "{id:08x}"),
            None => Ok(()),
        }
    }
}

/// The status text: the state, then the id after `:` when a program is saved.
impl core::fmt::Display for ProgStatus {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.state.name())?;
        match self.id {
            Some(id) => write!(f, ":{id:08x}"),
            None => Ok(()),
        }
    }
}

/// A compiled program and its VM.
#[derive(Clone, Debug)]
struct Loaded {
    prog: Program,
    vm: Vm,
}

impl Default for Loaded {
    fn default() -> Self {
        Self {
            prog: Program::default(),
            vm: Vm::new(0),
        }
    }
}

#[cfg(feature = "alloc")]
type Slots = alloc::boxed::Box<[Loaded; 3]>;
#[cfg(not(feature = "alloc"))]
type Slots = [Loaded; 3];

/// A program in a slot: the slot, the source key and the id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Entry {
    slot: usize,
    key: u8,
    id: u32,
}

/// The programs of the engine. Three slots: good, pending and one free slot for
/// the compiler. The slots stay in their place, thus the compiler writes no
/// big value on the stack of the caller.
pub struct Programs {
    slots: Slots,
    good: Option<Entry>,
    trial: Option<Entry>,
    active: bool,
    started_ms: u64,
    slow: u8,
    failed: Option<u32>,
}

fn key_byte(entry: Option<Entry>) -> u8 {
    entry.map_or(NO_KEY, |e| e.key)
}

fn other_key(entry: Option<Entry>) -> u8 {
    u8::from(key_byte(entry) == 0)
}

fn source_key(key: u8) -> &'static str {
    SOURCE_KEYS[usize::from(key & 1)]
}

/// Read one source text into `buf`. Return the text, or `None`.
fn read_source<'b, K: KvStore>(store: &K, key: u8, buf: &'b mut ByteBuf) -> Option<&'b str> {
    let len = store.get(source_key(key), buf)?;
    core::str::from_utf8(&buf[..len]).ok()
}

impl Programs {
    /// Load the saved programs. A pending program at the boot means a restart
    /// before it was good: it is reverted.
    pub fn load<K: KvStore>(store: &mut K, now_ms: u64) -> Self {
        let mut programs = Self {
            slots: Default::default(),
            good: None,
            trial: None,
            active: false,
            started_ms: now_ms,
            slow: 0,
            failed: None,
        };
        let mut state = [0u8; 3];
        let valid = store.get(STATE_KEY, &mut state) == Some(3) && state[0] == STATE_VERSION;
        if valid {
            programs.boot(store, state[1], state[2], now_ms);
        }
        programs
    }

    fn boot<K: KvStore>(&mut self, store: &mut K, good: u8, trial: u8, now_ms: u64) {
        let mut buf = ByteBuf::zeroed(SOURCE_MAX);
        if let Some(text) = (trial != NO_KEY)
            .then(|| read_source(store, trial, &mut buf))
            .flatten()
        {
            self.failed = Some(crc32(text.as_bytes()));
        }
        let source = (good != NO_KEY)
            .then(|| read_source(store, good, &mut buf))
            .flatten();
        self.good = source.and_then(|text| self.compile(text, good, now_ms).ok());
        self.active = self.good.is_some();
        let _ = self.save_state(store);
    }

    /// Compile `text` into the free slot and run its start code.
    fn compile(&mut self, text: &str, key: u8, now_ms: u64) -> Result<Entry, ProgError> {
        let slot = self.free_slot();
        let loaded = &mut self.slots[slot];
        compile_into(text, &mut loaded.prog)?;
        loaded.vm = Vm::new(0);
        loaded
            .vm
            .start(&loaded.prog, now_ms)
            .map_err(|_| ProgError::new(ErrorKind::Fault, 0, 0))?;
        let id = crc32(text.as_bytes());
        Ok(Entry { slot, key, id })
    }

    fn free_slot(&self) -> usize {
        let used = |slot| {
            [self.good, self.trial]
                .iter()
                .flatten()
                .any(|e| e.slot == slot)
        };
        (0..3).find(|slot| !used(*slot)).unwrap_or(2)
    }

    fn save_state<K: KvStore>(&self, store: &mut K) -> Result<(), StoreError> {
        store.set(
            STATE_KEY,
            &[STATE_VERSION, key_byte(self.good), key_byte(self.trial)],
        )
    }

    /// Compile, save and start a new program. It is pending. Return its id.
    pub fn set<K: KvStore>(
        &mut self,
        store: &mut K,
        text: &str,
        now_ms: u64,
    ) -> Result<u32, ParseError> {
        let entry = self.compile(text, other_key(self.good), now_ms)?;
        store.set(source_key(entry.key), text.as_bytes())?;
        let old = self.trial.replace(entry);
        if let Err(error) = self.save_state(store) {
            self.trial = old;
            return Err(error.into());
        }
        self.failed = None;
        self.run(now_ms);
        Ok(entry.id)
    }

    /// Start the saved program again. Return `false` when no program is saved.
    pub fn run(&mut self, now_ms: u64) -> bool {
        self.active = self.running().is_some();
        self.started_ms = now_ms;
        self.slow = 0;
        self.active
    }

    /// Return true when a program draws the frame.
    pub fn is_active(&self) -> bool {
        self.active && self.running().is_some()
    }

    /// Stop the program. The effect runs. The program stays saved.
    pub fn stop(&mut self) {
        self.active = false;
    }

    /// Delete both programs.
    pub fn clear<K: KvStore>(&mut self, store: &mut K) -> Result<(), StoreError> {
        self.good = None;
        self.trial = None;
        self.active = false;
        self.failed = None;
        SOURCE_KEYS.iter().try_for_each(|key| store.remove(key))?;
        store.remove(STATE_KEY)
    }

    fn running(&self) -> Option<Entry> {
        self.trial.or(self.good)
    }

    /// The key of the source of the program that runs or is stopped.
    pub fn source_key(&self) -> Option<&'static str> {
        self.running().map(|e| source_key(e.key))
    }

    /// Render one frame with the program. Return `false` when no program runs
    /// or when the program failed. A failed program is reverted.
    pub fn render<K: KvStore>(
        &mut self,
        store: &mut K,
        frame: &mut Frame,
        positions: &[PixelPos],
        now_ms: u64,
    ) -> bool {
        let Some(entry) = self.running().filter(|_| self.active) else {
            return false;
        };
        let result = draw(&mut self.slots[entry.slot], frame, positions, now_ms);
        if result.is_err() {
            self.revert(store);
            return false;
        }
        self.promote(store, now_ms);
        true
    }

    /// Make the pending program good after `GOOD_AFTER_MS` without slow frames.
    fn promote<K: KvStore>(&mut self, store: &mut K, now_ms: u64) {
        let due = now_ms.saturating_sub(self.started_ms) >= GOOD_AFTER_MS && self.slow == 0;
        if self.trial.is_some() && due {
            self.good = self.trial.take();
            let _ = self.save_state(store);
        }
    }

    /// Drop the program that runs. The good program runs, if one is left.
    fn revert<K: KvStore>(&mut self, store: &mut K) {
        let failed = self.trial.take().or_else(|| self.good.take());
        self.failed = failed.map(|e| e.id);
        self.active = self.good.is_some();
        let _ = self.save_state(store);
    }

    /// The frame watchdog. The firmware reports the time of each frame.
    pub fn report_frame_us<K: KvStore>(&mut self, store: &mut K, us: u32) {
        let slow = self.active && us > SLOW_FRAME_US;
        self.slow = if slow { self.slow.saturating_add(1) } else { 0 };
        if self.slow >= SLOW_FRAMES_MAX {
            self.slow = 0;
            self.revert(store);
        }
    }

    /// The state for `status`.
    pub fn status(&self) -> ProgStatus {
        let running = self.running();
        let state = match (running, self.active) {
            (None, _) => ProgState::None,
            (Some(_), false) => ProgState::Stopped,
            (Some(e), true) if Some(e) == self.trial => ProgState::Pending,
            (Some(_), true) => ProgState::Good,
        };
        ProgStatus {
            state,
            id: running.map(|e| e.id),
            good: self.good.map(|e| e.id),
            failed: self.failed,
        }
    }
}

/// Run `beforeRender` and `render3D` for each pixel.
fn draw(
    loaded: &mut Loaded,
    frame: &mut Frame,
    positions: &[PixelPos],
    now_ms: u64,
) -> Result<(), VmError> {
    let Loaded { prog, vm } = loaded;
    let bounds = Bounds::of(positions);
    vm.set_pixel_count(positions.len());
    vm.before(prog, now_ms)?;
    for (index, (pixel, pos)) in frame.pixels_mut().iter_mut().zip(positions).enumerate() {
        *pixel = vm.render(prog, index, bounds.unit(pos.to_vec3()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
