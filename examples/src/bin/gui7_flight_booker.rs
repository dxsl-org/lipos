// SPDX-License-Identifier: MIT OR Apache-2.0
//! 7GUIs: `cargo run -p lipos-examples --bin gui7_flight_booker`.

use lipos_examples::Gui7FlightBooker;

fn main() -> Result<(), lipos_winit::Error> {
    lipos_winit::run("7GUIs: Flight Booker", (264, 240), Gui7FlightBooker::new)
}
