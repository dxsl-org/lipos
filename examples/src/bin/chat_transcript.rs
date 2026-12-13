// SPDX-License-Identifier: MIT OR Apache-2.0
//! A chat reply with every GFM block: `cargo run -p lipos-examples --bin chat_transcript`.

fn main() -> Result<(), lipos_winit::Error> {
    lipos_winit::run(
        "Lipos: chat transcript",
        (640, 720),
        lipos_examples::chat_transcript,
    )
}
