//! The program language. The bot sends an effect as source text. The tree
//! compiles it to stack code and runs it for each pixel.
//!
//! The names follow Pixelblaze: `render3D(index, x, y, z)` and the optional
//! `beforeRender(delta)`. The language has no loops, no user functions and no
//! recursion. All jumps go forward. Thus each program ends. The compiler
//! checks the stack depth and the code length before the program runs.

mod builtins;
pub mod examples;
mod lexer;
mod parser;
mod vm;

use builtins as f;
pub use parser::{compile, compile_into};
pub use vm::{Bounds, FUEL_RENDER, FUEL_SETUP, Vm, VmError};

/// The longest source text in bytes.
pub const SOURCE_MAX: usize = 2048;
/// The deepest value stack.
pub const STACK_MAX: usize = 16;
/// The most global variables.
pub const GLOBALS_MAX: usize = 32;
/// The most local variables (parameters included) in one function.
pub const LOCALS_MAX: usize = 16;
/// The most different constants.
pub const CONSTS_MAX: usize = 64;
/// The longest code of `render3D`. This is also the fuel for each pixel.
pub const RENDER_OPS_MAX: usize = 256;
/// The longest code of `beforeRender` and of the start code.
pub const SETUP_OPS_MAX: usize = 256;
/// The deepest nesting of expressions and statements in the source.
pub const NEST_MAX: usize = 32;

/// The kind of a compile error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorKind {
    /// The source is longer than `SOURCE_MAX` bytes.
    TooLong,
    /// A character that the language does not use.
    BadChar,
    /// A number that is not correct, for example `1.2.3`.
    BadNumber,
    /// A `/*` comment without `*/`.
    UnclosedComment,
    /// A token that is not correct at this place.
    Unexpected,
    /// A name that is not a variable and not a built-in value.
    UnknownName,
    /// A call of a function that is not built in.
    UnknownFunction,
    /// A call with the wrong number of arguments.
    WrongArgCount,
    /// A function that is not `beforeRender` or `render3D`.
    BadFunction,
    /// A function that the source defines two times.
    Duplicate,
    /// Too many parameters: `beforeRender` has 1, `render3D` has 4.
    TooManyParams,
    /// The source has no `render3D` function.
    NoRender,
    /// More than `GLOBALS_MAX` global variables.
    TooManyGlobals,
    /// More than `LOCALS_MAX` local variables in one function.
    TooManyLocals,
    /// More than `CONSTS_MAX` different constants.
    TooManyConsts,
    /// A function has more code than its limit.
    CodeTooLong,
    /// The value stack gets deeper than `STACK_MAX`.
    StackTooDeep,
    /// The source nests deeper than `NEST_MAX`.
    NestTooDeep,
    /// An assignment to a built-in value, for example `PI = 3`.
    ReadOnly,
    /// The start code failed in the VM. Line and column are 0.
    Fault,
}

/// A compile error with its place in the source. Line and column start at 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProgError {
    pub kind: ErrorKind,
    pub line: u16,
    pub col: u16,
}

impl ProgError {
    /// Make an error.
    pub const fn new(kind: ErrorKind, line: u16, col: u16) -> Self {
        Self { kind, line, col }
    }
}

/// The operation of one stack code step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum OpCode {
    /// Push constant `arg`.
    Const,
    /// Push global `arg`.
    Global,
    /// Pop into global `arg`.
    SetGlobal,
    /// Push local `arg`.
    Local,
    /// Pop into local `arg`.
    SetLocal,
    /// Push the number of pixels.
    PixelCount,
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
    And,
    Or,
    Neg,
    Not,
    /// Call built-in function `arg`. It pops its arguments and pushes the result.
    Call,
    /// Pop one value.
    Pop,
    /// Go to step `arg`.
    Jump,
    /// Pop one value. Go to step `arg` when the value is zero.
    JumpIfZero,
}

impl OpCode {
    /// The change of the stack depth. `Call` is not here: it depends on the function.
    pub const fn stack_effect(self) -> i32 {
        match self {
            Self::Const | Self::Global | Self::Local | Self::PixelCount => 1,
            Self::Neg | Self::Not | Self::Jump | Self::Call => 0,
            _ => -1,
        }
    }
}

/// One step of stack code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Op {
    pub code: OpCode,
    pub arg: u16,
}

impl Op {
    /// Make a step.
    pub const fn new(code: OpCode, arg: u16) -> Self {
        Self { code, arg }
    }
}

/// The code of a built-in function. It gets the VM (for the time and the
/// colour) and the arguments. Unused arguments are 0.
pub type BuiltinFn = fn(&mut Vm, [f32; 3]) -> f32;

/// A built-in function.
#[derive(Clone, Copy)]
pub struct Builtin {
    pub name: &'static str,
    pub arity: u8,
    pub func: BuiltinFn,
}

const fn builtin(name: &'static str, arity: u8, func: BuiltinFn) -> Builtin {
    Builtin { name, arity, func }
}

/// The built-in functions. `Call` uses the index in this table.
pub static BUILTINS: [Builtin; 23] = [
    builtin("sin", 1, |_, a| libm::sinf(a[0])),
    builtin("cos", 1, |_, a| libm::cosf(a[0])),
    builtin("tan", 1, |_, a| libm::tanf(a[0])),
    builtin("atan2", 2, |_, a| libm::atan2f(a[0], a[1])),
    builtin("hypot", 2, |_, a| libm::hypotf(a[0], a[1])),
    builtin("abs", 1, |_, a| libm::fabsf(a[0])),
    builtin("floor", 1, |_, a| libm::floorf(a[0])),
    builtin("ceil", 1, |_, a| libm::ceilf(a[0])),
    builtin("frac", 1, |_, a| f::frac(a[0])),
    builtin("sqrt", 1, |_, a| libm::sqrtf(a[0].max(0.0))),
    builtin("pow", 2, |_, a| libm::powf(a[0], a[1])),
    builtin("min", 2, |_, a| a[0].min(a[1])),
    builtin("max", 2, |_, a| a[0].max(a[1])),
    builtin("clamp", 3, |_, a| a[0].max(a[1]).min(a[2])),
    builtin("mix", 3, |_, a| a[0] + (a[1] - a[0]) * a[2]),
    builtin("mod", 2, |_, a| f::modulo(a[0], a[1])),
    builtin("wave", 1, |_, a| f::wave(a[0])),
    builtin("triangle", 1, |_, a| f::triangle(a[0])),
    builtin("square", 2, |_, a| f::square(a[0], a[1])),
    builtin("time", 1, |vm, a| vm.time(a[0])),
    builtin("noise", 3, |_, a| f::noise(a)),
    builtin("hsv", 3, |vm, a| vm.set_hsv(a)),
    builtin("rgb", 3, |vm, a| vm.set_rgb(a)),
];

/// The part of a program. Each part has its own code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// The code at the top level. It runs one time, when the program starts.
    Start = 0,
    /// `beforeRender(delta)`. It runs one time before each frame.
    Before = 1,
    /// `render3D(index, x, y, z)`. It runs one time for each pixel.
    Render = 2,
}

impl Part {
    /// The longest code of this part.
    pub const fn limit(self) -> usize {
        [SETUP_OPS_MAX, SETUP_OPS_MAX, RENDER_OPS_MAX][self as usize]
    }

    /// The most parameters of this part.
    pub const fn params_max(self) -> usize {
        [0, 1, 4][self as usize]
    }
}

/// The code of one part.
pub type Code = heapless::Vec<Op, SETUP_OPS_MAX>;

/// A compiled program.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Program {
    consts: heapless::Vec<f32, CONSTS_MAX>,
    code: [Code; 3],
    locals: [u8; 3],
    globals: u8,
    has_before: bool,
}

impl Program {
    /// Make the program empty. The memory stays in its place (no copy on the stack).
    pub fn clear(&mut self) {
        self.consts.clear();
        self.code.iter_mut().for_each(Code::clear);
        self.locals = [0; 3];
        self.globals = 0;
        self.has_before = false;
    }

    /// The constants. `Const` uses the index in this list.
    pub fn consts(&self) -> &[f32] {
        &self.consts
    }

    /// The code of a part.
    pub fn code(&self, part: Part) -> &[Op] {
        &self.code[part as usize]
    }

    /// The number of local variables (parameters included) of a part.
    pub fn locals(&self, part: Part) -> usize {
        usize::from(self.locals[part as usize])
    }

    /// The number of global variables.
    pub fn globals(&self) -> usize {
        usize::from(self.globals)
    }

    /// True when the source has `beforeRender`.
    pub fn has_before(&self) -> bool {
        self.has_before
    }

    /// A program that fails in the VM at each pixel. Tests of the revert use it.
    #[cfg(test)]
    pub(crate) fn broken() -> Self {
        let mut prog = Self::default();
        let _ = prog.code[Part::Render as usize].push(Op::new(OpCode::Pop, 0));
        prog
    }
}
