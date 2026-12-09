use super::*;
use crate::prog::RENDER_OPS_MAX;
use proptest::prelude::*;
use std::format;
use std::string::String;
use std::vec::Vec;

use OpCode::*;

const RENDER: &str = "function render3D(index, x, y, z) { hsv(x, 1, 1) }";

fn ops(prog: &Program, part: Part) -> Vec<(OpCode, u16)> {
    prog.code(part).iter().map(|op| (op.code, op.arg)).collect()
}

fn start_ops(src: &str) -> Vec<(OpCode, u16)> {
    let prog = compile(&format!("{src}\n{RENDER}")).unwrap();
    ops(&prog, Part::Start)
}

fn error(src: &str) -> (ErrorKind, u16, u16) {
    let error = compile(src).unwrap_err();
    (error.kind, error.line, error.col)
}

#[test]
fn compiles_render3d_with_its_parameters() {
    let prog = compile(RENDER).unwrap();
    let hsv = BUILTINS.iter().position(|b| b.name == "hsv").unwrap() as u16;
    assert_eq!(
        ops(&prog, Part::Render),
        [(Local, 1), (Const, 0), (Const, 0), (Call, hsv), (Pop, 0)]
    );
    assert_eq!(prog.consts(), [1.0]);
    assert_eq!(prog.locals(Part::Render), 4);
    assert_eq!((prog.globals(), prog.has_before()), (0, false));
}

#[test]
fn multiplication_binds_before_addition() {
    assert_eq!(
        start_ops("var a = 1 + 2 * 3"),
        [
            (Const, 0),
            (Const, 1),
            (Const, 2),
            (Mul, 0),
            (Add, 0),
            (SetGlobal, 0)
        ]
    );
    assert_eq!(
        start_ops("var a = (1 - 2) - -3 % 2"),
        [
            (Const, 0),
            (Const, 1),
            (Sub, 0),
            (Const, 2),
            (Neg, 0),
            (Const, 1),
            (Mod, 0),
            (Sub, 0),
            (SetGlobal, 0)
        ]
    );
}

#[test]
fn comparisons_and_logic_bind_after_arithmetic() {
    let code = start_ops("var a = !1 || 2 < 3 + 1 && 4 != 5");
    let names: Vec<OpCode> = code.iter().map(|op| op.0).collect();
    assert_eq!(
        names,
        [
            Const, Not, Const, Const, Const, Add, Lt, Const, Const, Ne, And, Or, SetGlobal
        ]
    );
}

#[test]
fn if_else_jumps_forward_over_each_branch() {
    let code = start_ops("var a; if (a) a = 1 else { a = 2 }");
    assert_eq!(
        code,
        [
            (Const, 0),
            (SetGlobal, 0),
            (Global, 0),
            (JumpIfZero, 7),
            (Const, 1),
            (SetGlobal, 0),
            (Jump, 9),
            (Const, 2),
            (SetGlobal, 0),
        ]
    );
    assert_eq!(start_ops("if (1) {}"), [(Const, 0), (JumpIfZero, 2)]);
}

#[test]
fn ternary_picks_one_value() {
    assert_eq!(
        start_ops("var a = 0 ? 1 : 2"),
        [
            (Const, 0),
            (JumpIfZero, 4),
            (Const, 1),
            (Jump, 5),
            (Const, 2),
            (SetGlobal, 0)
        ]
    );
}

#[test]
fn assignment_operators_read_the_old_value() {
    assert_eq!(
        start_ops("var a = 1; a *= 2; a = 3"),
        [
            (Const, 0),
            (SetGlobal, 0),
            (Global, 0),
            (Const, 1),
            (Mul, 0),
            (SetGlobal, 0),
            (Const, 2),
            (SetGlobal, 0)
        ]
    );
}

#[test]
fn before_render_has_locals_and_sees_globals() {
    let src =
        "export var t = PI; function beforeRender(delta) { var s = delta; t += s / pixelCount }";
    let prog = compile(&format!("{src} {RENDER}")).unwrap();
    assert_eq!(
        ops(&prog, Part::Before),
        [
            (Local, 0),
            (SetLocal, 1),
            (Global, 0),
            (Local, 1),
            (PixelCount, 0),
            (Div, 0),
            (Add, 0),
            (SetGlobal, 0)
        ]
    );
    assert_eq!(prog.consts()[0], core::f32::consts::PI);
    assert_eq!(
        (prog.globals(), prog.locals(Part::Before), prog.has_before()),
        (1, 2, true)
    );
}

#[test]
fn compile_errors_have_a_kind_and_a_place() {
    use ErrorKind::*;
    let cases: [(&str, (ErrorKind, u16, u16)); 15] = [
        ("var a = 1", (NoRender, 1, 10)),
        ("function draw() {}", (BadFunction, 1, 10)),
        (
            "function render3D() {}\nfunction render3D() {}",
            (Duplicate, 2, 10),
        ),
        (
            "function render3D(a, b, c, d, e) {}",
            (TooManyParams, 1, 32),
        ),
        ("var a = b", (UnknownName, 1, 9)),
        ("var a = blink(1)", (UnknownFunction, 1, 9)),
        ("var a = sin(1, 2)", (WrongArgCount, 1, 9)),
        ("PI = 3", (ReadOnly, 1, 1)),
        ("b = 3", (UnknownName, 1, 1)),
        ("var a = (1", (Unexpected, 1, 11)),
        ("var = 1", (Unexpected, 1, 5)),
        ("var a = 1 + ;", (Unexpected, 1, 13)),
        ("var a = 1 +", (Unexpected, 1, 12)),
        ("var a = 2 # 3", (BadChar, 1, 11)),
        ("var a = 1 ? 2 3", (Unexpected, 1, 15)),
    ];
    for (src, expected) in cases {
        assert_eq!(error(src), expected, "{src}");
    }
}

#[test]
fn limits_are_checked_by_the_compiler() {
    assert_eq!(
        compile(&" ".repeat(SOURCE_MAX + 1)).unwrap_err().kind,
        ErrorKind::TooLong
    );
    let deep = format!("var a = {}1{}", "(".repeat(40), ")".repeat(40));
    assert_eq!(error(&deep).0, ErrorKind::NestTooDeep);
    let wide = format!("var a = {}0{}", "clamp(1, 1, ".repeat(9), ")".repeat(9));
    assert_eq!(error(&wide).0, ErrorKind::StackTooDeep);
    let globals: String = (0..=GLOBALS_MAX).map(|i| format!("var g{i};")).collect();
    assert_eq!(error(&globals).0, ErrorKind::TooManyGlobals);
    let locals: String = (0..LOCALS_MAX).map(|i| format!("var l{i};")).collect();
    let src = format!("function render3D(i) {{ {locals} }}");
    assert_eq!(error(&src).0, ErrorKind::TooManyLocals);
    let consts: String = (0..=CONSTS_MAX).map(|i| format!("c = {i};")).collect();
    let consts = format!("var c; {consts}");
    assert_eq!(error(&consts).0, ErrorKind::TooManyConsts);
    let long = format!("function render3D() {{ {} }}", "1;".repeat(130));
    assert_eq!(error(&long).0, ErrorKind::CodeTooLong);
}

/// The words of random programs.
const WORDS: [&str; 24] = [
    "var ",
    "a",
    "b",
    "=",
    "+=",
    "(",
    ")",
    "{",
    "}",
    ";",
    ",",
    "1",
    ".5",
    "+",
    "*",
    "?",
    ":",
    "if ",
    "else ",
    "function ",
    "render3D",
    "beforeRender",
    "hsv",
    "x",
];

proptest! {
    #[test]
    fn random_text_never_panics(src in "\\PC{0,300}") {
        let _ = compile(&src);
    }

    #[test]
    fn random_token_soup_never_panics_and_keeps_the_limits(
        words in proptest::collection::vec(0..WORDS.len(), 0..120)
    ) {
        let src: String = words.iter().map(|&i| WORDS[i]).collect::<Vec<_>>().join(" ");
        if let Ok(prog) = compile(&src) {
            prop_assert!(prog.code(Part::Render).len() <= RENDER_OPS_MAX);
            for part in [Part::Start, Part::Before, Part::Render] {
                for op in prog.code(part) {
                    let jump = matches!(op.code, Jump | JumpIfZero);
                    prop_assert!(!jump || usize::from(op.arg) <= prog.code(part).len());
                }
            }
        }
    }
}

#[test]
fn compile_into_reuses_the_memory_and_forgets_the_old_program() {
    let mut prog = Program::default();
    let big = format!("var a = 1, b = 2; function beforeRender(d) {{}} {RENDER}");
    compile_into(&big, &mut prog).unwrap();
    compile_into(RENDER, &mut prog).unwrap();
    assert_eq!(prog, compile(RENDER).unwrap());
    assert!(compile_into("bad", &mut prog).is_err());
}
