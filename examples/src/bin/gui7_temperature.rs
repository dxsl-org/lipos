// SPDX-License-Identifier: MIT OR Apache-2.0
//! 7GUIs: `cargo run -p lipos-examples --bin gui7_temperature`.

use lipos_examples::Gui7Temperature;

fn main() -> Result<(), lipos_winit::Error> {
    lipos_winit::run(
        "7GUIs: Temperature Converter",
        (420, 60),
        Gui7Temperature::new,
    )
}
