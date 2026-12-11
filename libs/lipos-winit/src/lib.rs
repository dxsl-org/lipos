// SPDX-License-Identifier: MIT OR Apache-2.0
//! Desktop platform adapter for Lipos: one `App` in one winit window,
//! presented with softbuffer (CPU frames, no GPU).
//!
//! ```no_run
//! use lipos::prelude::*;
//!
//! lipos_winit::run("Hello", (480, 320), || Text::new("Hello from Lipos")).unwrap();
//! ```
//!
//! Layout is in physical pixels. Both [`run`] and [`run_app`] scale the app's
//! default text size with the window's DPI scale when it changes (for example
//! when the window moves to another monitor).

#![deny(missing_docs)]

mod app;
mod error;
mod input;
mod platform;
mod present;

pub use error::Error;

use lipos::render::Renderer;
use lipos::App;
use lipos::IntoNode;
use winit::dpi::LogicalSize;
use winit::event_loop::{ControlFlow, EventLoop};
use winit::window::Window;

/// Default text size in logical pixels.
const TEXT_PX: f32 = 16.0;

/// Open a `title` window of `size` logical pixels showing the tree `root`
/// builds, and run until the window is closed.
///
/// `root` runs once the window exists (winit's `resumed`). Errors: the event
/// loop could not start, or the window/softbuffer surface could not be made or
/// presented to.
pub fn run<F, N>(title: &str, size: (u32, u32), root: F) -> Result<(), Error>
where
    F: FnOnce() -> N + 'static,
    N: IntoNode,
{
    let make = move |renderer, scale| {
        App::new(root().into_node(), renderer)
            .with_font(lipos_fonts::INTER_REGULAR, TEXT_PX * scale)
    };
    start(title, size, Box::new(make))
}

/// Like [`run`], but `make` builds the `App` itself from the window's
/// renderer and DPI scale, for apps that need it: animations, toasts, a
/// theme or font of their own. Size the default font for the scale `make`
/// gets; when the scale changes later, the default text size is multiplied
/// by new scale / old scale, keeping the app's font. The Cellos adapter takes
/// the same maker (`lipos_cellos::managed_surface::ManagedSurfaceApp::from_app`).
pub fn run_app<F>(title: &str, size: (u32, u32), make: F) -> Result<(), Error>
where
    F: FnOnce(Box<dyn Renderer>, f32) -> App + 'static,
{
    start(title, size, Box::new(make))
}

fn start(title: &str, size: (u32, u32), make: Box<app::MakeApp>) -> Result<(), Error> {
    let event_loop = EventLoop::new().map_err(|e| Error::EventLoop(e.to_string()))?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let proxy = event_loop.create_proxy();
    let attributes = Window::default_attributes()
        .with_title(title)
        .with_inner_size(LogicalSize::new(size.0, size.1));
    let mut app = app::Handler::new(attributes, make, proxy);
    event_loop
        .run_app(&mut app)
        .map_err(|e| Error::EventLoop(e.to_string()))?;
    app.error.map_or(Ok(()), Err)
}
