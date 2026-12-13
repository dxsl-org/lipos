// SPDX-License-Identifier: MIT OR Apache-2.0
//! A chat reply streamed in a few bytes at a time:
//! `cargo run -p lipos-examples --bin markdown_stream`.

fn main() -> Result<(), lipos_winit::Error> {
    lipos_winit::run(
        "Lipos: markdown stream",
        (640, 720),
        lipos_examples::markdown_stream,
    )
}
