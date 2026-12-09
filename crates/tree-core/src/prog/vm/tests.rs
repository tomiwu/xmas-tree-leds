use super::*;
use crate::prog::{Op, OpCode, compile};
use proptest::prelude::*;
use std::format;
use std::string::String;
use std::vec::Vec;

const EMPTY_RENDER: &str = "function render3D(index, x, y, z) {}";

/// Run the start code of `var r = <expr>` and return `r`.
fn eval(expr: &str) -> f32 {
    let prog = compile(&format!("var r = {expr}; {EMPTY_RENDER}")).unwrap();
    let mut vm = Vm::new(800);
    vm.start(&prog, 1000).unwrap();
    vm.globals[0]
}

fn pixel(body: &str, index: usize, unit: Vec3) -> Rgb {
    let prog = compile(&format!("function render3D(index, x, y, z) {{ {body} }}")).unwrap();
    Vm::new(10).render(&prog, index, unit).unwrap()
}

#[test]
fn operators_follow_the_language_rules() {
    let cases: [(&str, f32); 16] = [
        ("1 + 2 * 3", 7.0),
        ("7 / 2", 3.5),
        ("1 / 0", 0.0),
        ("7 % 3", 1.0),
        ("-7 % 3", -1.0),
        ("5 % 0", 0.0),
        ("-(2 - 5)", 3.0),
        ("!0 + !3", 1.0),
        ("(1 < 2) + (2 <= 2) + (3 > 4) + (4 >= 5)", 2.0),
        ("(1 == 1) + (1 != 1)", 1.0),
        ("(1 && 0) + (1 && 2) + (0 || 0) + (0 || 3)", 2.0),
        ("0 ? 1 : 2", 2.0),
        ("5 ? 1 : 2", 1.0),
        ("pixelCount", 800.0),
        ("PI2 / PI", 2.0),
        ("1 ? 0 ? 3 : 4 : 5", 4.0),
    ];
    for (expr, expected) in cases {
        assert_eq!(eval(expr), expected, "{expr}");
    }
}

#[test]
fn built_in_functions_give_the_expected_values() {
    let cases: [(&str, f32); 21] = [
        ("sin(PI / 2)", 1.0),
        ("cos(0)", 1.0),
        ("tan(0)", 0.0),
        ("atan2(1, 1) * 4 / PI", 1.0),
        ("hypot(3, 4)", 5.0),
        ("abs(-2)", 2.0),
        ("floor(-1.5)", -2.0),
        ("ceil(1.2)", 2.0),
        ("frac(1.25)", 0.25),
        ("sqrt(9) + sqrt(-1)", 3.0),
        ("pow(2, 10)", 1024.0),
        ("min(1, 2) + max(1, 2)", 3.0),
        ("clamp(5, 0, 1) + clamp(-5, 0, 1)", 1.0),
        ("mix(10, 20, 0.25)", 12.5),
        ("mod(-1, 4)", 3.0),
        ("wave(0.25)", 1.0),
        ("triangle(0.5)", 1.0),
        ("square(0.25, 0.5)", 1.0),
        ("time(1000 / 65536)", 0.0),
        ("noise(0, 0, 0) >= 0", 1.0),
        ("hsv(0, 1, 1) + rgb(1, 1, 1)", 0.0),
    ];
    for (expr, expected) in cases {
        assert!(
            (eval(expr) - expected).abs() < 1e-5,
            "{expr} = {}",
            eval(expr)
        );
    }
}

#[test]
fn time_is_a_sawtooth_without_a_jump_at_the_wrap() {
    let mut vm = Vm::new(1);
    let mut at = |now_ms| {
        vm.now_ms = now_ms;
        vm.time(1.0)
    };
    assert_eq!(at(32_768), 0.5);
    let before = at(65_536 * 1_000_000 - 1);
    let after = at(65_536 * 1_000_000 + 1);
    assert!(before > 0.9999 && after < 0.0001);
    assert_eq!(at(5), 5.0 / 65_536.0);
    assert_eq!(Vm::new(1).time(0.0), 0.0);
}

#[test]
fn globals_keep_their_values_between_frames() {
    let src = format!("var t = 1; function beforeRender(delta) {{ t += delta }} {EMPTY_RENDER}");
    let prog = compile(&src).unwrap();
    let mut vm = Vm::new(1);
    vm.start(&prog, 1000).unwrap();
    vm.before(&prog, 1020).unwrap();
    vm.before(&prog, 1050).unwrap();
    assert_eq!(vm.globals[0], 51.0);
    vm.start(&prog, 0).unwrap();
    assert_eq!(vm.globals[0], 1.0);
}

#[test]
fn render_gives_the_colour_of_the_last_call() {
    let unit = Vec3::new(0.5, 0.25, 1.0);
    assert_eq!(pixel("", 0, unit), Rgb::BLACK);
    assert_eq!(pixel("rgb(x, y, z)", 0, unit), Rgb::new(128, 64, 255));
    assert_eq!(
        pixel("rgb(1, 0, 0); hsv(1 / 3, 1, 1)", 0, unit),
        Rgb::new(0, 255, 0)
    );
    assert_eq!(pixel("if (index > 2) rgb(1, 1, 1)", 3, unit), Rgb::WHITE);
    assert_eq!(
        pixel("rgb(sqrt(-1) * 0 / 0, 2, -1)", 0, unit),
        Rgb::new(0, 255, 0)
    );
    assert_eq!(
        pixel("hsv(1 / 0 * 0 + pow(-1, 0.5), 0, 1)", 0, unit),
        Rgb::WHITE
    );
}

#[test]
fn the_vm_stops_when_the_fuel_ends() {
    let prog = compile("var a = 1 + 2; function render3D() {}").unwrap();
    let mut vm = Vm::new(1);
    assert_eq!(vm.run(&prog, Part::Start, &[], 2), Err(VmError::NoFuel));
    assert_eq!(vm.run(&prog, Part::Start, &[], 4), Ok(()));
    assert_eq!(vm.steps(), 6);
}

fn bad(ops: &[Op]) -> Result<(), VmError> {
    let mut prog = Program::default();
    prog.code[0].extend(ops.iter().copied());
    Vm::new(1).run(&prog, Part::Start, &[], FUEL_SETUP)
}

#[test]
fn bad_code_gives_a_stack_error_and_no_panic() {
    use OpCode::*;
    let one = Op::new(PixelCount, 0);
    assert_eq!(bad(&[Op::new(Pop, 0)]), Err(VmError::Stack));
    assert_eq!(bad(&[Op::new(Const, 0)]), Err(VmError::Stack));
    assert_eq!(bad(&[one, Op::new(SetGlobal, 99)]), Err(VmError::Stack));
    assert_eq!(bad(&[one, Op::new(Call, 99)]), Err(VmError::Stack));
    assert_eq!(bad(&[one, Op::new(Add, 0)]), Err(VmError::Stack));
    assert_eq!(bad(&[one, Op::new(Neg, 0), Op::new(SetLocal, 0)]), Ok(()));
    assert_eq!(bad(&[one; STACK_MAX + 1]), Err(VmError::Stack));
    assert_eq!(bad(&[Op::new(Neg, 0)]), Err(VmError::Stack));
    assert_eq!(bad(&[one, Op::new(Ge, 0)]), Err(VmError::Stack));
}

#[test]
fn bounds_normalise_each_axis() {
    let positions = [PixelPos::new(-100, 0, 0), PixelPos::new(100, 0, 2000)];
    let bounds = Bounds::of(&positions);
    let unit = bounds.unit(Vec3::new(0.0, 0.0, 500.0));
    assert_eq!(unit, Vec3::new(0.5, 0.5, 0.25));
    assert_eq!(
        Bounds::of(&[]).unit(Vec3::new(1.0, 2.0, 3.0)),
        Vec3::new(0.5, 0.5, 0.5)
    );
}

/// The words of random programs.
const WORDS: [&str; 30] = [
    "var a = ",
    "b",
    "a",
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
    "/",
    "%",
    "?",
    ":",
    "if (",
    "else ",
    "function render3D(i, x, y, z)",
    "function beforeRender(d)",
    "hsv(",
    "x",
    "time(",
    "noise(",
    "mix(",
    "-",
    "!",
    "<",
];

proptest! {
    #[test]
    fn accepted_programs_always_end_without_an_error(
        words in proptest::collection::vec(0..WORDS.len(), 0..150),
        index in 0usize..1000,
        x in -2.0f32..2.0,
        now_ms in any::<u32>(),
    ) {
        let src: String = words.iter().map(|&i| WORDS[i]).collect::<Vec<_>>().join(" ");
        if let Ok(prog) = compile(&src) {
            let mut vm = Vm::new(800);
            prop_assert_eq!(vm.start(&prog, 0), Ok(()));
            prop_assert_eq!(vm.before(&prog, u64::from(now_ms)), Ok(()));
            prop_assert!(vm.render(&prog, index, Vec3::new(x, x, x)).is_ok());
        }
    }
}

#[test]
fn examples_run_in_a_few_steps_for_each_pixel() {
    use crate::prog::examples::EXAMPLES;
    let positions = crate::map::default_positions(800);
    let bounds = Bounds::of(&positions);
    for (name, src) in EXAMPLES {
        let prog = compile(src).unwrap();
        let mut vm = Vm::new(800);
        vm.start(&prog, 0).unwrap();
        vm.before(&prog, 33).unwrap();
        let setup = vm.steps();
        let colors: Vec<Rgb> = positions
            .iter()
            .enumerate()
            .map(|(i, p)| vm.render(&prog, i, bounds.unit(p.to_vec3())).unwrap())
            .collect();
        let per_pixel = (vm.steps() - setup) / 800;
        assert!(per_pixel <= 40, "{name}: {per_pixel} steps for each pixel");
        assert!(colors.iter().any(|c| *c != Rgb::BLACK), "{name} is dark");
    }
}
