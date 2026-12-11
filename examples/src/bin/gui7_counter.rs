// SPDX-License-Identifier: MIT OR Apache-2.0
//! 7GUIs: `cargo run -p lipos-examples --bin gui7_counter`.

use lipos_examples::Gui7Counter;

fn main() -> Result<(), lipos_winit::Error> {
    lipos_winit::run("7GUIs: Counter", (220, 60), Gui7Counter::new)
}
