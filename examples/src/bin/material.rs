// SPDX-License-Identifier: MIT OR Apache-2.0
//! The Lipos showcase in the MATERIAL design: `cargo run -p lipos-examples --bin material`.

fn main() -> Result<(), lipos_winit::Error> {
    lipos_examples::showcase::run(&lipos_designs::MATERIAL, "Material")
}
