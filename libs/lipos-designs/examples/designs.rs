// SPDX-License-Identifier: MIT OR Apache-2.0
//! Every design on the desktop: pick one and flip dark mode while the window
//! is open. `cargo run -p lipos-designs --example designs`

#[path = "../tests/common/gallery.rs"]
#[allow(dead_code)] // the frames are for the tests
mod gallery;

use lipos::prelude::*;
use lipos::theme::{Design, SystemPalette};
use lipos::widgets::{Dropdown, Switch};

fn main() {
    let window = lipos_winit::Window::new("Lipos designs", (520, 660));
    let result = window.run_app(|renderer| {
        let designs = gallery::designs();
        let names: Vec<String> = designs.iter().map(|(n, _)| String::from(*n)).collect();
        let picked = Signal::new(names[0].clone());
        let dark = Signal::new(false);
        let root = lipos::column![
            lipos::row![
                Dropdown::new(picked.clone(), names),
                Switch::new(dark.clone()).label("Dark")
            ]
            .gap(16.0),
            gallery::gallery(),
        ]
        .gap(12.0)
        .padding(16.0);
        let mut app = App::with_fonts(root.into_node(), renderer, lipos_winit::system_fonts());
        app.set_font_size(14.0);
        app.follow_design(picked.map(move |name| -> &'static dyn Design {
            designs
                .iter()
                .find(|(n, _)| *n == name.as_str())
                .map_or(designs[0].1, |d| d.1)
        }));
        app.follow_palette(dark.map(|d| {
            if *d {
                SystemPalette::Dark
            } else {
                SystemPalette::Light
            }
        }));
        app
    });
    if let Err(error) = result {
        eprintln!("{error}");
    }
}
