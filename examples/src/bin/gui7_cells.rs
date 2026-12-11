// SPDX-License-Identifier: MIT OR Apache-2.0
//! 7GUIs: `cargo run -p lipos-examples --bin gui7_cells`.

use lipos_examples::Gui7Cells;

fn main() -> Result<(), lipos_winit::Error> {
    lipos_winit::run("7GUIs: Cells", (1270, 600), Gui7Cells::new)
}
