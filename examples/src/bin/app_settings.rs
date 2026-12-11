// SPDX-License-Identifier: MIT OR Apache-2.0
//! The settings app in a window: `cargo run -p lipos-examples --bin
//! app_settings`. Its palette follows the "Dark mode" checkbox.

use lipos::App;
use lipos_examples::{settings_palette, AppSettings};

fn main() -> Result<(), lipos_winit::Error> {
    let window = lipos_winit::Window::new("Settings", (420, 360))
        .min_size((360, 300))
        .centered(true);
    window.run_app(|renderer| {
        let ui = AppSettings::new();
        let mut app = App::new(ui.clone(), renderer);
        app.follow_palette(settings_palette(&ui));
        app
    })
}
