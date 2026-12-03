//! `render` for 500 pixels must not allocate. A counting allocator checks this.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use tree_core::{EFFECTS, Frame, Params, PixelPos, render};

thread_local! {
    static COUNTING: Cell<bool> = const { Cell::new(false) };
    static ALLOCATIONS: Cell<usize> = const { Cell::new(0) };
}

struct CountingAllocator;

unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if COUNTING.with(Cell::get) {
            ALLOCATIONS.with(|n| n.set(n.get() + 1));
        }
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

#[test]
fn render_500_pixels_does_not_allocate() {
    let positions: Vec<PixelPos> = (0..500)
        .map(|i| PixelPos::new(i as i16, -(i as i16), (i * 7) as i16))
        .collect();
    let mut frame = Frame::new(500).unwrap();
    let params = Params::default();
    // Make sure that the counter sees an allocation.
    COUNTING.with(|c| c.set(true));
    drop(std::hint::black_box(Box::new(1_u32)));
    COUNTING.with(|c| c.set(false));
    assert_eq!(ALLOCATIONS.with(Cell::get), 1, "the counter does not work");
    ALLOCATIONS.with(|n| n.set(0));
    for effect in &EFFECTS {
        COUNTING.with(|c| c.set(true));
        render(&mut frame, &positions, effect.func, 2.5, &params);
        COUNTING.with(|c| c.set(false));
        assert_eq!(ALLOCATIONS.with(Cell::get), 0, "effect {}", effect.name);
    }
}
