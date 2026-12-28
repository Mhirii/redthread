//! Simulations for the board. It computes positions and knows nothing about cards or colours.
//!
//! The browser runs it as WASM. Only numbers cross over, so the functions below are exported as they
//! are, without a tool that writes bindings. `web/src/board/physics.ts` has the other side.

pub mod rope;
pub mod world;

use std::cell::RefCell;
use std::time::Duration;

use world::World;

thread_local! {
    static WORLD: RefCell<World> = RefCell::default();
}

fn world<T>(work: impl FnOnce(&mut World) -> T) -> T {
    WORLD.with_borrow_mut(work)
}

#[unsafe(no_mangle)]
pub extern "C" fn points() -> usize {
    rope::POINTS
}

#[unsafe(no_mangle)]
pub extern "C" fn add(x1: f32, y1: f32, x2: f32, y2: f32, length: f32) -> usize {
    world(|world| world.add([x1, y1], [x2, y2], length))
}

#[unsafe(no_mangle)]
pub extern "C" fn remove(rope: usize) {
    world(|world| world.remove(rope));
}

#[unsafe(no_mangle)]
pub extern "C" fn hang(rope: usize, x1: f32, y1: f32, x2: f32, y2: f32, length: f32) {
    world(|world| world.hang(rope, [x1, y1], [x2, y2], length));
}

#[unsafe(no_mangle)]
pub extern "C" fn settle(rope: usize) {
    world(|world| world.settle(rope));
}

#[unsafe(no_mangle)]
pub extern "C" fn see(rope: usize, seen: bool) {
    world(|world| world.see(rope, seen));
}

#[unsafe(no_mangle)]
pub extern "C" fn moves(rope: usize) -> bool {
    world(|world| world.moves(rope))
}

/// Lets time pass, and says whether anything still moves.
#[unsafe(no_mangle)]
pub extern "C" fn pass(milliseconds: f64) -> bool {
    let time = Duration::try_from_secs_f64(milliseconds / 1_000.0).unwrap_or_default();
    world(|world| world.pass(time))
}

/// Where the positions are in memory. Adding a rope can move them.
#[unsafe(no_mangle)]
pub extern "C" fn positions() -> *const f32 {
    world(|world| world.positions().as_ptr())
}
