// SPDX-License-Identifier: MIT OR Apache-2.0
//! 7GUIs: `cargo run -p lipos-examples --bin gui7_circle_drawer`.

use lipos_examples::Gui7CircleDrawer;

fn main() -> Result<(), lipos_winit::Error> {
    lipos_winit::run("7GUIs: Circle Drawer", (420, 380), Gui7CircleDrawer::new)
}
