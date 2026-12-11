// SPDX-License-Identifier: MIT OR Apache-2.0
//! The notes app in a window: `cargo run -p lipos-examples --bin app_notes`.
//! CJK notes need a system font (see `CJK_FONTS`); Lipos bundles none.

use lipos::App;
use lipos_examples::{add_cjk_fallback, AppNotes};

fn main() -> Result<(), lipos_winit::Error> {
    lipos_winit::run_app("Notes", (560, 400), |renderer, _scale| {
        let mut app = App::new(AppNotes::new(), renderer);
        if add_cjk_fallback(&mut app).is_none() {
            eprintln!("no CJK font found; CJK text shows as boxes");
        }
        app
    })
}
