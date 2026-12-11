// SPDX-License-Identifier: MIT OR Apache-2.0
//! The dashboard in a window: `cargo run -p lipos-examples --bin
//! app_dashboard`.

fn main() -> Result<(), lipos_winit::Error> {
    lipos_winit::run("Dashboard", (640, 400), lipos_examples::dashboard)
}
