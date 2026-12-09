//! Host speed test of the program VM. It renders the example programs on 800
//! pixels and prints the steps for each pixel and the host time of one step.
//! Run: `cargo run --release -p tree-core --example prog_bench`.

use std::time::Instant;

use tree_core::map::default_positions;
use tree_core::prog::examples::EXAMPLES;
use tree_core::prog::{Bounds, Vm, compile};

const PIXELS: u16 = 800;
const FRAMES: u64 = 300;

fn main() {
    let positions = default_positions(PIXELS);
    let bounds = Bounds::of(&positions);
    let units: Vec<_> = positions.iter().map(|p| bounds.unit(p.to_vec3())).collect();
    for (name, src) in EXAMPLES {
        let prog = compile(src).expect("the example compiles");
        let mut vm = Vm::new(PIXELS);
        vm.start(&prog, 0).expect("the start code runs");
        let started = Instant::now();
        for frame in 0..FRAMES {
            vm.before(&prog, frame * 33).expect("beforeRender runs");
            for (i, unit) in units.iter().enumerate() {
                std::hint::black_box(vm.render(&prog, i, *unit).expect("render3D runs"));
            }
        }
        let ns = started.elapsed().as_nanos() as f64;
        let steps = vm.steps() as f64;
        let pixels = (FRAMES * u64::from(PIXELS)) as f64;
        println!(
            "{name}: {:.1} steps/pixel, {:.1} ns/step, {:.0} ns/pixel (host)",
            steps / pixels,
            ns / steps,
            ns / pixels
        );
    }
}
