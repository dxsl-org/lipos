// SPDX-License-Identifier: MIT OR Apache-2.0
//! The system clipboard, input method, mouse cursor and window control for a
//! Lipos app in a winit window.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use std::any::Any;

use lipos::layout::{Rect, Size};
use lipos::platform::{AttentionLevel, CursorIcon};
use lipos::{Platform, ResizeEdge, WindowState};
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::window::{CursorIcon as Shape, ResizeDirection, UserAttentionType, Window};

use crate::WindowOpener;

/// Clipboard through `arboard` (an in-app one when the system has none),
/// the input method and window control through the window.
pub(crate) struct WinitPlatform {
    window: Rc<Window>,
    /// The host's opener, for windows a [`Host`](crate::Host) runs.
    opener: Option<WindowOpener>,
    system: RefCell<Option<arboard::Clipboard>>,
    local: RefCell<Option<String>>,
    /// Whether the left mouse button is physically held down as of the latest
    /// `WindowEvent::MouseInput`. Guards `begin_window_drag` /
    /// `begin_window_resize` against stale clicks/touchpad taps whose release
    /// already arrived before the frame flushed (which would otherwise trap
    /// Linux X11 window managers in a stuck `_NET_WM_MOVERESIZE` grab).
    left_down: Rc<Cell<bool>>,
    /// Set when an OS window move/resize takes over the pointer grab so
    /// `Embedded` resets `App::mouse_buttons` (the WM consumes `ButtonRelease`).
    system_grab: Rc<Cell<bool>>,
    /// The regions the window's hit-test subclass reads, once installed.
    #[cfg(all(windows, feature = "win-chrome"))]
    chrome: RefCell<Option<crate::windows_chrome::Regions>>,
}

impl WinitPlatform {
    pub(crate) fn new(
        window: Rc<Window>,
        opener: Option<WindowOpener>,
        left_down: Rc<Cell<bool>>,
        system_grab: Rc<Cell<bool>>,
    ) -> Self {
        Self {
            window,
            opener,
            system: RefCell::new(arboard::Clipboard::new().ok()),
            local: RefCell::new(None),
            left_down,
            system_grab,
            #[cfg(all(windows, feature = "win-chrome"))]
            chrome: RefCell::new(None),
        }
    }

    pub(crate) fn opener(&self) -> Option<&WindowOpener> {
        self.opener.as_ref()
    }
}

impl Platform for WinitPlatform {
    fn clipboard_text(&self) -> Option<String> {
        match self.system.borrow_mut().as_mut() {
            Some(clipboard) => clipboard.get_text().ok(),
            None => self.local.borrow().clone(),
        }
    }

    fn set_clipboard_text(&self, text: &str) {
        let stored = self
            .system
            .borrow_mut()
            .as_mut()
            .is_some_and(|c| c.set_text(text).is_ok());
        if !stored {
            *self.local.borrow_mut() = Some(text.to_owned());
        }
    }

    fn set_text_input(&self, area: Option<Rect>) {
        match area {
            Some(r) => {
                self.window.set_ime_allowed(true);
                self.window.set_ime_cursor_area(
                    PhysicalPosition::new(r.x as i32, r.y as i32),
                    PhysicalSize::new(r.w.max(1.0) as u32, r.h.max(1.0) as u32),
                );
            }
            None => self.window.set_ime_allowed(false),
        }
    }

    fn open_url(&self, url: &str) -> bool {
        if !crate::services::allowed_url(url) {
            return false;
        }
        // Launching a handler can take a while (it is watched for early
        // failure): off the UI thread.
        let url = url.to_owned();
        std::thread::spawn(move || open::that_detached(url));
        true
    }

    fn clipboard_image(&self) -> Option<lipos::render::Bitmap> {
        let image = self.system.borrow_mut().as_mut()?.get_image().ok()?;
        crate::services::bitmap_from_rgba(image.width, image.height, image.bytes.into_owned())
    }

    fn set_clipboard_image(&self, image: &lipos::render::Bitmap) {
        if let Some(clipboard) = self.system.borrow_mut().as_mut() {
            let (width, height, bytes) = crate::services::rgba_from_bitmap(image);
            let _ = clipboard.set_image(arboard::ImageData {
                width,
                height,
                bytes: bytes.into(),
            });
        }
    }

    fn set_cursor(&self, cursor: CursorIcon) {
        self.window.set_cursor(shape(cursor));
    }

    // Window control is best effort: a system that refuses it (Wayland
    // without the protocol, a tiling manager) leaves the window as it is.
    fn begin_window_drag(&self) {
        if !self.left_down.replace(false) {
            return;
        }
        self.system_grab.set(true);
        let _ = self.window.drag_window();
    }

    fn begin_window_resize(&self, edge: ResizeEdge) {
        if let Some(direction) = direction(edge) {
            if !self.left_down.replace(false) {
                return;
            }
            self.system_grab.set(true);
            let _ = self.window.drag_resize_window(direction);
        }
    }

    fn set_window_state(&self, state: WindowState) {
        match state {
            WindowState::Minimized => self.window.set_minimized(true),
            WindowState::Maximized => self.window.set_maximized(true),
            _ => {
                self.window.set_minimized(false);
                self.window.set_maximized(false);
            }
        }
    }

    fn window_state(&self) -> WindowState {
        crate::geometry::state(&self.window)
    }

    fn set_window_title(&self, title: &str) {
        self.window.set_title(title);
    }

    fn focus_window(&self) {
        self.window.set_minimized(false);
        self.window.focus_window();
    }

    fn request_user_attention(&self, level: Option<AttentionLevel>) {
        let kind = level.map(|l| match l {
            AttentionLevel::Critical => UserAttentionType::Critical,
            _ => UserAttentionType::Informational,
        });
        self.window.request_user_attention(kind);
    }

    fn monitor_work_area(&self) -> Option<Size> {
        let monitor = self
            .window
            .current_monitor()
            .or_else(|| self.window.primary_monitor())?;
        let scale = monitor.scale_factor().max(0.5);
        let size = monitor.size();
        Some(Size::new(
            (size.width as f64 / scale) as f32,
            (size.height as f64 / scale) as f32,
        ))
    }

    #[cfg(all(windows, feature = "win-chrome"))]
    fn set_chrome_regions(&self, regions: &lipos::ChromeRegions) {
        let mut chrome = self.chrome.borrow_mut();
        match &*chrome {
            Some(shared) => *shared.borrow_mut() = regions.clone(),
            None => {
                let shared = Rc::new(RefCell::new(regions.clone()));
                if crate::windows_chrome::install(&self.window, shared.clone()) {
                    *chrome = Some(shared);
                }
            }
        }
    }

    fn as_any(&self) -> Option<&dyn Any> {
        Some(self)
    }
}

fn direction(edge: ResizeEdge) -> Option<ResizeDirection> {
    Some(match edge {
        ResizeEdge::North => ResizeDirection::North,
        ResizeEdge::South => ResizeDirection::South,
        ResizeEdge::East => ResizeDirection::East,
        ResizeEdge::West => ResizeDirection::West,
        ResizeEdge::NorthEast => ResizeDirection::NorthEast,
        ResizeEdge::NorthWest => ResizeDirection::NorthWest,
        ResizeEdge::SouthEast => ResizeDirection::SouthEast,
        ResizeEdge::SouthWest => ResizeDirection::SouthWest,
        _ => return None,
    })
}

fn shape(cursor: CursorIcon) -> Shape {
    match cursor {
        CursorIcon::Pointer => Shape::Pointer,
        CursorIcon::Text => Shape::Text,
        CursorIcon::ResizeHorizontal => Shape::EwResize,
        CursorIcon::ResizeVertical => Shape::NsResize,
        CursorIcon::Move => Shape::Move,
        CursorIcon::NotAllowed => Shape::NotAllowed,
        CursorIcon::ResizeNwse => Shape::NwseResize,
        CursorIcon::ResizeNesw => Shape::NeswResize,
        _ => Shape::Default,
    }
}
