// SPDX-License-Identifier: MIT OR Apache-2.0
//! A webview in a GTK window (Linux): WebKitGTK is a GTK widget, so the
//! window is GTK's own (on X11 or Wayland, as GTK runs), not winit's. The
//! host knows it by an id of its own; its loop advances GTK's while the
//! window is open.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use gtk::prelude::*;
use lipos_winit::{HostWindow, WindowOpener};
use winit::event::WindowEvent;
use winit::event_loop::ActiveEventLoop;
use winit::window::WindowId;
use wry::WebViewBuilderExtUnix;

use super::{configure, guarded, Shared, WebviewBuilder};

/// Ids for GTK windows, from the top of the range (winit's X11 and
/// Wayland ids are far below it).
static NEXT_ID: AtomicU64 = AtomicU64::new(u64::MAX);

/// The window as the host drives it.
struct Live {
    shared: Rc<Shared>,
    window: gtk::Window,
    /// The user closed the window (GTK's delete event).
    deleted: Rc<Cell<bool>>,
    id: WindowId,
    opener: WindowOpener,
}

impl Drop for Live {
    fn drop(&mut self) {
        // The webview goes before the window it lives in, and GTK finishes
        // tearing both down now.
        self.shared.webview.borrow_mut().take();
        self.shared.queued.borrow_mut().clear();
        // SAFETY: the window is ours (made in `open`), nothing else holds
        // it, and it is not used after this.
        unsafe { self.window.destroy() };
        settle();
        self.shared.notify_closed();
    }
}

impl HostWindow for Live {
    /// No winit events come for a GTK window.
    fn event(&mut self, _event: &WindowEvent) -> bool {
        self.shared.closed.get()
    }

    fn focus(&mut self) {
        self.window.present();
    }

    /// Advance GTK; a window the user closed is closed by the host next.
    fn about_to_wait(&mut self) -> Option<Instant> {
        settle();
        if self.deleted.get() || self.shared.closed.get() {
            self.opener.close(self.id);
        }
        Some(Instant::now() + Duration::from_millis(16))
    }
}

/// Run what GTK has pending.
fn settle() {
    while gtk::events_pending() {
        gtk::main_iteration_do(false);
    }
}

pub(super) fn open(
    _event_loop: &ActiveEventLoop,
    spec: WebviewBuilder,
    shared: &Rc<Shared>,
    opener: WindowOpener,
) -> Result<(WindowId, Box<dyn HostWindow>), String> {
    if !gtk::is_initialized_main_thread() {
        // gtk::init panics when GTK started on another thread.
        std::panic::catch_unwind(gtk::init)
            .map_err(|_| String::from("GTK runs on another thread"))?
            .map_err(|e| format!("GTK: {e}"))?;
    }
    let (title, (w, h), min_size) = (spec.title.clone(), spec.size, spec.min_size);
    let builder = configure(spec, shared)?;
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_title(&title);
    window.set_default_size(w as i32, h as i32);
    if let Some((min_w, min_h)) = min_size {
        window.set_size_request(min_w as i32, min_h as i32);
    }
    let deleted = Rc::new(Cell::new(false));
    let flag = Rc::clone(&deleted);
    window.connect_delete_event(move |_, _| {
        flag.set(true);
        // The host closes it: keep it until then.
        gtk::glib::Propagation::Stop
    });
    let container = gtk::Box::new(gtk::Orientation::Vertical, 0);
    window.add(&container);
    let webview = match guarded(|| builder.build_gtk(&container)) {
        Ok(webview) => webview,
        Err(e) => {
            // SAFETY: just made here; nothing else holds it.
            unsafe { window.destroy() };
            return Err(e);
        }
    };
    window.show_all();
    *shared.webview.borrow_mut() = Some(Rc::new(webview));
    let id = WindowId::from(NEXT_ID.fetch_sub(1, Ordering::Relaxed));
    shared.id.set(Some(id));
    let live = Live {
        shared: Rc::clone(shared),
        window,
        deleted,
        id,
        opener,
    };
    Ok((id, Box::new(live)))
}
