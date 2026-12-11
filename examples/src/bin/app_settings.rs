// SPDX-License-Identifier: MIT OR Apache-2.0
//! The settings app in a window: `cargo run -p lipos-examples --bin
//! app_settings`. Its palette follows the "Dark mode" checkbox; "Close"
//! closes the window.

use lipos::App;
use lipos_examples::{settings_palette, AppSettings};

fn main() -> Result<(), lipos_winit::Error> {
    lipos_winit::Window::new("Settings", (420, 400))
        .min_size((360, 320))
        .centered(true)
        .run_app(|renderer| {
            let ui = AppSettings::new();
            let mut app = App::new(ui.clone(), renderer);
            app.follow_palette(settings_palette(&ui));
            let close = app.close_handle();
            ui.on_close(move || close.close());
            app
        })
}
