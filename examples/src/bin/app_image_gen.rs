// SPDX-License-Identifier: MIT OR Apache-2.0
//! The block code generator in a window: `cargo run -p lipos-examples --bin
//! app_image_gen`. Codes are made on a worker thread and come back through
//! `App::channel`, which also wakes the event loop.

use lipos::App;
use lipos_examples::{start_image_gen, AppImageGen};

fn main() -> Result<(), lipos_winit::Error> {
    lipos_winit::run_app("Block code generator", (280, 380), |renderer, _scale| {
        let ui = AppImageGen::new();
        let mut app = App::new(ui.clone(), renderer);
        // The worker ends when the app (and its channel) is dropped.
        drop(start_image_gen(&mut app, &ui));
        app
    })
}
