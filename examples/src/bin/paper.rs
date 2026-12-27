// SPDX-License-Identifier: MIT OR Apache-2.0
//! The Lipos showcase in Cellos's `PAPER` book-page reading design (usable on
//! any OS): `cargo run -p lipos-examples --bin paper`.

fn main() -> Result<(), lipos_winit::Error> {
    lipos_examples::showcase::run(&lipos_designs::PAPER, "Paper")
}
