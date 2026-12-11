// SPDX-License-Identifier: MIT OR Apache-2.0
//! 7GUIs: `cargo run -p lipos-examples --bin gui7_crud`.

use lipos_examples::Gui7Crud;

fn main() -> Result<(), lipos_winit::Error> {
    lipos_winit::run("7GUIs: CRUD", (440, 210), Gui7Crud::new)
}
