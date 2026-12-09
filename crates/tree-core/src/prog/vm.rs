//! The stack VM of the program language.
//!
//! The VM reads no clock: the caller gives the time. Globals keep their
//! values between frames. Each step costs one unit of fuel.

use super::{BUILTINS, GLOBALS_MAX, LOCALS_MAX, Part, Program, STACK_MAX};
use crate::color::{Hsv, Rgb, hsv_to_rgb};
use crate::frame::PixelPos;
use crate::vec3::Vec3;

/// The fuel for one pixel. It is equal to the code limit of `render3D`.
pub const FUEL_RENDER: u32 = super::RENDER_OPS_MAX as u32;
/// The fuel for the start code and for `beforeRender`. It is equal to their code limit.
pub const FUEL_SETUP: u32 = super::SETUP_OPS_MAX as u32;

/// The length of one `time(1)` cycle in milliseconds (Pixelblaze: 65.536 s).
const TIME_UNIT_MS: f32 = 65_536.0;

/// A run-time error. The compiler makes these errors impossible for its own
/// code. The VM checks again, so that a bug cannot stop the tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VmError {
    /// The code used all its fuel.
    NoFuel,
    /// The stack overflowed or underflowed, or an index is out of range.
    Stack,
}

type Handler = fn(&mut Vm, &Program, u16, usize) -> Result<usize, VmError>;

fn bool_f(flag: bool) -> f32 {
    f32::from(u8::from(flag))
}

fn div(a: f32, b: f32) -> f32 {
    if b == 0.0 { 0.0 } else { a / b }
}

fn rem(a: f32, b: f32) -> f32 {
    if b == 0.0 { 0.0 } else { libm::fmodf(a, b) }
}

/// A colour channel from 0 to 1. A value that is not a number gives 0.
fn unit(v: f32) -> f32 {
    if v.is_nan() { 0.0 } else { v.clamp(0.0, 1.0) }
}

fn byte(v: f32) -> u8 {
    (unit(v) * 255.0 + 0.5) as u8
}

/// The handlers in the order of `OpCode`.
const HANDLERS: [Handler; 25] = [
    |vm, p, a, pc| vm.push_next(pc, p.consts().get(usize::from(a)).copied()),
    |vm, _, a, pc| vm.push_next(pc, vm.globals.get(usize::from(a)).copied()),
    |vm, _, a, pc| vm.pop_into(pc, Slot::Global, a),
    |vm, _, a, pc| vm.push_next(pc, vm.locals.get(usize::from(a)).copied()),
    |vm, _, a, pc| vm.pop_into(pc, Slot::Local, a),
    |vm, _, _, pc| vm.push_next(pc, Some(vm.pixel_count)),
    |vm, _, _, pc| vm.binary(pc, |a, b| a + b),
    |vm, _, _, pc| vm.binary(pc, |a, b| a - b),
    |vm, _, _, pc| vm.binary(pc, |a, b| a * b),
    |vm, _, _, pc| vm.binary(pc, div),
    |vm, _, _, pc| vm.binary(pc, rem),
    |vm, _, _, pc| vm.binary(pc, |a, b| bool_f(a < b)),
    |vm, _, _, pc| vm.binary(pc, |a, b| bool_f(a <= b)),
    |vm, _, _, pc| vm.binary(pc, |a, b| bool_f(a > b)),
    |vm, _, _, pc| vm.binary(pc, |a, b| bool_f(a >= b)),
    |vm, _, _, pc| vm.binary(pc, |a, b| bool_f(a == b)),
    |vm, _, _, pc| vm.binary(pc, |a, b| bool_f(a != b)),
    |vm, _, _, pc| vm.binary(pc, |a, b| bool_f(a != 0.0 && b != 0.0)),
    |vm, _, _, pc| vm.binary(pc, |a, b| bool_f(a != 0.0 || b != 0.0)),
    |vm, _, _, pc| vm.unary(pc, |a| -a),
    |vm, _, _, pc| vm.unary(pc, |a| bool_f(a == 0.0)),
    |vm, _, a, pc| vm.call(pc, a),
    |vm, _, _, pc| vm.pop().map(|_| pc + 1),
    |_, _, a, _| Ok(usize::from(a)),
    |vm, _, a, pc| {
        vm.pop()
            .map(|v| if v == 0.0 { usize::from(a) } else { pc + 1 })
    },
];

#[derive(Clone, Copy)]
enum Slot {
    Global,
    Local,
}

/// The bounds of the map. They normalise a position to 0..1 on each axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    min: Vec3,
    span: Vec3,
}

fn axis(min: f32, max: f32) -> f32 {
    if max > min { max - min } else { 0.0 }
}

fn ratio(v: f32, min: f32, span: f32) -> f32 {
    if span > 0.0 { (v - min) / span } else { 0.5 }
}

impl Bounds {
    /// The bounds of the positions. No positions give empty bounds.
    pub fn of(positions: &[PixelPos]) -> Self {
        let (min, max) = positions.iter().map(|p| p.to_vec3()).fold(
            (
                Vec3::new(f32::MAX, f32::MAX, f32::MAX),
                Vec3::new(f32::MIN, f32::MIN, f32::MIN),
            ),
            |(lo, hi), v| {
                let lo = Vec3::new(lo.x.min(v.x), lo.y.min(v.y), lo.z.min(v.z));
                (lo, Vec3::new(hi.x.max(v.x), hi.y.max(v.y), hi.z.max(v.z)))
            },
        );
        let span = Vec3::new(axis(min.x, max.x), axis(min.y, max.y), axis(min.z, max.z));
        Self { min, span }
    }

    /// The position on each axis from 0 to 1. A flat axis gives 0.5.
    pub fn unit(&self, p: Vec3) -> Vec3 {
        let (m, s) = (self.min, self.span);
        Vec3::new(
            ratio(p.x, m.x, s.x),
            ratio(p.y, m.y, s.y),
            ratio(p.z, m.z, s.z),
        )
    }
}

/// The state of a running program.
#[derive(Clone, Debug)]
pub struct Vm {
    globals: [f32; GLOBALS_MAX],
    locals: [f32; LOCALS_MAX],
    stack: [f32; STACK_MAX],
    sp: usize,
    fuel: u32,
    steps: u64,
    now_ms: u64,
    pixel_count: f32,
    color: Rgb,
}

impl Vm {
    /// Make a VM for a tree with `pixel_count` pixels.
    pub fn new(pixel_count: u16) -> Self {
        Self {
            globals: [0.0; GLOBALS_MAX],
            locals: [0.0; LOCALS_MAX],
            stack: [0.0; STACK_MAX],
            sp: 0,
            fuel: 0,
            steps: 0,
            now_ms: 0,
            pixel_count: f32::from(pixel_count),
            color: Rgb::BLACK,
        }
    }

    /// Set the number of pixels (the value `pixelCount`).
    pub fn set_pixel_count(&mut self, count: usize) {
        self.pixel_count = count as f32;
    }

    /// The steps since the VM was made. The speed test uses it.
    pub fn steps(&self) -> u64 {
        self.steps
    }

    /// Set the globals to 0 and run the start code.
    pub fn start(&mut self, prog: &Program, now_ms: u64) -> Result<(), VmError> {
        self.globals = [0.0; GLOBALS_MAX];
        self.now_ms = now_ms;
        self.run(prog, Part::Start, &[], FUEL_SETUP)
    }

    /// Run `beforeRender(delta)` for a new frame at `now_ms`.
    pub fn before(&mut self, prog: &Program, now_ms: u64) -> Result<(), VmError> {
        let delta = now_ms.saturating_sub(self.now_ms) as f32;
        self.now_ms = now_ms;
        self.run(prog, Part::Before, &[delta], FUEL_SETUP)
    }

    /// Run `render3D(index, x, y, z)` for one pixel. `unit` is the position
    /// from 0 to 1 (`Bounds::unit`). Return the colour of the pixel.
    pub fn render(&mut self, prog: &Program, index: usize, unit: Vec3) -> Result<Rgb, VmError> {
        self.color = Rgb::BLACK;
        let args = [index as f32, unit.x, unit.y, unit.z];
        self.run(prog, Part::Render, &args, FUEL_RENDER)?;
        Ok(self.color)
    }

    /// Run the code of one part with `fuel` units.
    pub(super) fn run(
        &mut self,
        prog: &Program,
        part: Part,
        args: &[f32],
        fuel: u32,
    ) -> Result<(), VmError> {
        self.sp = 0;
        self.fuel = fuel;
        self.locals = [0.0; LOCALS_MAX];
        self.locals[..args.len()].copy_from_slice(args);
        let code = prog.code(part);
        let mut pc = 0;
        while let Some(op) = code.get(pc) {
            self.burn()?;
            pc = HANDLERS[op.code as usize](self, prog, op.arg, pc)?;
        }
        Ok(())
    }

    fn burn(&mut self) -> Result<(), VmError> {
        self.fuel = self.fuel.checked_sub(1).ok_or(VmError::NoFuel)?;
        self.steps += 1;
        Ok(())
    }

    fn push(&mut self, value: f32) -> Result<(), VmError> {
        *self.stack.get_mut(self.sp).ok_or(VmError::Stack)? = value;
        self.sp += 1;
        Ok(())
    }

    fn pop(&mut self) -> Result<f32, VmError> {
        self.sp = self.sp.checked_sub(1).ok_or(VmError::Stack)?;
        Ok(self.stack[self.sp])
    }

    fn push_next(&mut self, pc: usize, value: Option<f32>) -> Result<usize, VmError> {
        self.push(value.ok_or(VmError::Stack)?)?;
        Ok(pc + 1)
    }

    fn pop_into(&mut self, pc: usize, slot: Slot, index: u16) -> Result<usize, VmError> {
        let value = self.pop()?;
        let slots: &mut [f32] = match slot {
            Slot::Global => &mut self.globals,
            Slot::Local => &mut self.locals,
        };
        *slots.get_mut(usize::from(index)).ok_or(VmError::Stack)? = value;
        Ok(pc + 1)
    }

    fn binary(&mut self, pc: usize, f: fn(f32, f32) -> f32) -> Result<usize, VmError> {
        let b = self.pop()?;
        let a = self.pop()?;
        self.push_next(pc, Some(f(a, b)))
    }

    fn unary(&mut self, pc: usize, f: fn(f32) -> f32) -> Result<usize, VmError> {
        let a = self.pop()?;
        self.push_next(pc, Some(f(a)))
    }

    fn call(&mut self, pc: usize, index: u16) -> Result<usize, VmError> {
        let builtin = BUILTINS.get(usize::from(index)).ok_or(VmError::Stack)?;
        let mut args = [0.0; 3];
        for slot in args[..usize::from(builtin.arity)].iter_mut().rev() {
            *slot = self.pop()?;
        }
        let result = (builtin.func)(self, args);
        self.push_next(pc, Some(result))
    }

    /// The Pixelblaze sawtooth: 0 to 1 in `interval * 65.536` seconds.
    pub(super) fn time(&self, interval: f32) -> f32 {
        let period = (interval * TIME_UNIT_MS) as u64;
        if period == 0 {
            return 0.0;
        }
        (self.now_ms % period) as f32 / period as f32
    }

    pub(super) fn set_hsv(&mut self, [h, s, v]: [f32; 3]) -> f32 {
        let h = if h.is_finite() { h } else { 0.0 };
        self.color = hsv_to_rgb(Hsv::new(h, unit(s), unit(v)));
        0.0
    }

    pub(super) fn set_rgb(&mut self, [r, g, b]: [f32; 3]) -> f32 {
        self.color = Rgb::new(byte(r), byte(g), byte(b));
        0.0
    }
}

#[cfg(test)]
mod tests;
