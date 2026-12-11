// SPDX-License-Identifier: MIT OR Apache-2.0
//! The robot-dashboard port in a window:
//! `cargo run -p lipos-examples --bin robot_dashboard`.

use lipos_examples::RobotDashboard;

fn main() -> Result<(), lipos_winit::Error> {
    lipos_winit::run("Robot dashboard", (800, 480), RobotDashboard::new)
}
