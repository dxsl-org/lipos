// SPDX-License-Identifier: MIT OR Apache-2.0
//! 7GUIs: `cargo run -p lipos-examples --bin gui7_timer`.

use lipos_examples::Gui7Timer;

fn main() -> Result<(), lipos_winit::Error> {
    lipos_winit::run("7GUIs: Timer", (304, 200), Gui7Timer::new)
}
