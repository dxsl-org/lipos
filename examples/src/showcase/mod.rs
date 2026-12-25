// SPDX-License-Identifier: MIT OR Apache-2.0
//! The design showcase: every Lipos widget and the ways to use it, drawn in
//! one design, for picking a design and seeing what Lipos can do. Any design
//! runs on any OS:
//!
//! ```sh
//! cargo run -p lipos-examples --bin fluent     # Windows 11
//! cargo run -p lipos-examples --bin material   # Material 3
//! cargo run -p lipos-examples --bin win32      # classic desktop
//! cargo run -p lipos-examples --bin cellos     # Lipos's own (Cellos)
//! cargo run -p lipos-examples --bin cupertino  # macOS
//! cargo run -p lipos-examples --bin paper      # Cellos's reading design (book-page look, light/dark)
//! ```
//!
//! `--smoke` shows every page in turn, then closes (for CI).

mod kit;
mod pages;
mod shell;

pub use kit::{caption, note, sample, section};
pub use shell::{run, showcase};

use lipos::node::Node;

/// What a page may use besides its widgets.
#[derive(Clone, Default)]
pub struct Env {
    /// Opens more windows on the desktop; `None` headless.
    pub opener: Option<lipos_winit::WindowOpener>,
    /// The showcase's design, for the windows a page opens; `None` headless.
    pub design: Option<&'static dyn lipos::theme::Design>,
    /// The showcase's Dark switch, for the windows a page opens.
    pub dark: Option<lipos::signal::Signal<bool>>,
}

/// A page: its title in the sidebar and what builds it.
pub struct Page {
    /// The sidebar entry.
    pub title: &'static str,
    /// Builds the page's content (it scrolls in the shell).
    pub build: fn(&Env) -> Box<dyn Node>,
}

/// Every page, in sidebar order.
pub const PAGES: &[Page] = &[
    Page {
        title: "Buttons & toggles",
        build: pages::controls::page,
    },
    Page {
        title: "Text input",
        build: pages::inputs::page,
    },
    Page {
        title: "Text",
        build: pages::text::page,
    },
    Page {
        title: "Markdown",
        build: pages::markdown::page,
    },
    Page {
        title: "Layout",
        build: pages::layout::page,
    },
    Page {
        title: "Lists & tables",
        build: pages::collections::page,
    },
    Page {
        title: "Charts & graphics",
        build: pages::graphics::page,
    },
    Page {
        title: "Motion",
        build: pages::motion::page,
    },
    Page {
        title: "Menus & overlays",
        build: pages::overlays::page,
    },
    Page {
        title: "Input & system",
        build: pages::interaction::page,
    },
    Page {
        title: "Windows",
        build: pages::windows::page,
    },
    Page {
        title: "Theme",
        build: pages::theme::page,
    },
    Page {
        title: "Rich inputs & pickers",
        build: pages::pickers_ext::page,
    },
    Page {
        title: "Data display & status",
        build: pages::display::page,
    },
    Page {
        title: "Navigation & panels",
        build: pages::navigation_ext::page,
    },
];
