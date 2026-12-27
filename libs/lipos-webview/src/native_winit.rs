// SPDX-License-Identifier: MIT OR Apache-2.0
//! A webview in a winit window (Windows, macOS): the webview fills it and
//! follows its size by itself.

use std::rc::Rc;

use lipos_winit::{HostWindow, WindowOpener};
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::ActiveEventLoop;
use winit::window::{Window, WindowId};

use super::{configure, guarded, Shared, WebviewBuilder, WebviewTheme};

/// The window as the host drives it.
struct Live {
    shared: Rc<Shared>,
    window: Rc<Window>,
}

impl Drop for Live {
    fn drop(&mut self) {
        // The webview goes before the window it lives in.
        self.shared.webview.borrow_mut().take();
        self.shared.queued.borrow_mut().clear();
        self.shared.notify_closed();
        let _ = &self.window;
    }
}

impl HostWindow for Live {
    fn event(&mut self, event: &WindowEvent) -> bool {
        matches!(event, WindowEvent::CloseRequested) || self.shared.closed.get()
    }

    fn focus(&mut self) {
        self.window.set_minimized(false);
        self.window.focus_window();
    }
}

pub(super) fn open(
    event_loop: &ActiveEventLoop,
    spec: WebviewBuilder,
    shared: &Rc<Shared>,
    _opener: WindowOpener,
) -> Result<(WindowId, Box<dyn HostWindow>), String> {
    let winit_theme = match spec.theme {
        WebviewTheme::System => None,
        WebviewTheme::Dark => Some(winit::window::Theme::Dark),
        WebviewTheme::Light => Some(winit::window::Theme::Light),
    };
    let mut attributes = Window::default_attributes()
        .with_title(spec.title.clone())
        .with_inner_size(LogicalSize::new(spec.size.0, spec.size.1))
        .with_theme(winit_theme);
    if let Some((min_w, min_h)) = spec.min_size {
        attributes = attributes.with_min_inner_size(LogicalSize::new(min_w, min_h));
    }
    let window = Rc::new(
        event_loop
            .create_window(attributes)
            .map_err(|e| e.to_string())?,
    );
    let builder = configure(spec, shared)?;
    let webview = guarded(|| builder.build(&*window))?;
    *shared.webview.borrow_mut() = Some(Rc::new(webview));
    let id = window.id();
    shared.id.set(Some(id));
    Ok((
        id,
        Box::new(Live {
            shared: Rc::clone(shared),
            window,
        }),
    ))
}
