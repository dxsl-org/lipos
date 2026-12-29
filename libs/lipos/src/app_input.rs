// SPDX-License-Identifier: MIT OR Apache-2.0
//! Input services of `App`: the platform (clipboard, input method), double
//! and triple clicks, and reporting where text is typed.

extern crate alloc;
use alloc::{boxed::Box, rc::Rc};

use super::App;
use crate::event::{Event, MouseButton};
use crate::layout::{Point, Rect};
use crate::platform::{HapticKind, Platform, TextInputConfig};

/// Two left presses this close in time make a double click.
const DOUBLE_CLICK_MS: u32 = 500;
/// … and this close in place (pixels, each axis).
const DOUBLE_CLICK_SLOP: f32 = 4.0;

/// The last left press, for double and triple clicks.
#[derive(Default)]
pub(super) struct Clicks {
    last: Option<Point>,
    /// Milliseconds since `last`.
    since: u32,
    /// Presses in the current run (1 to 3).
    count: u8,
}

impl Clicks {
    pub(super) fn advance(&mut self, dt_ms: u32) {
        self.since = self.since.saturating_add(dt_ms);
    }

    /// Record a left press at `pos`; returns its place in a run of presses
    /// close in time and place: 1, 2 (double click) or 3 (triple click; a
    /// fourth press starts a new run).
    fn press(&mut self, pos: Point) -> u8 {
        let near = self.last.is_some_and(|p| {
            self.since <= DOUBLE_CLICK_MS
                && (p.x - pos.x).abs() <= DOUBLE_CLICK_SLOP
                && (p.y - pos.y).abs() <= DOUBLE_CLICK_SLOP
        });
        self.count = if near && self.count < 3 {
            self.count + 1
        } else {
            1
        };
        self.last = Some(pos);
        self.since = 0;
        self.count
    }
}

impl App {
    /// Use `platform` for the clipboard and the input method (an adapter
    /// installs its own; the default keeps an in-app clipboard).
    pub fn set_platform(&mut self, platform: Box<dyn Platform>) {
        self.platform = Rc::from(platform);
        *self.platform_slot.borrow_mut() = Rc::clone(&self.platform);
        self.text_input = None;
        self.text_input_config = None;
        // The new platform hears where the chrome is at the next layout.
        self.chrome = crate::platform::ChromeRegions::default();
        self.layout_dirty = true;
    }

    /// The platform services (clipboard, URLs, window control), for app code
    /// outside a widget's event (a paste button's callback). The handle
    /// follows [`set_platform`](Self::set_platform): one taken before an
    /// adapter installs its platform reaches that platform.
    pub fn platform(&self) -> Rc<dyn Platform> {
        Rc::new(PlatformHandle(Rc::clone(&self.platform_slot)))
    }

    /// After a left press is routed: send `DoubleClick` if it was the second,
    /// `TripleClick` if the third.
    pub(super) fn after_press(&mut self, ev: &Event) {
        if let Event::MousePress {
            pos,
            button: MouseButton::Left,
        } = ev
        {
            match self.clicks.press(*pos) {
                2 => self.dispatch(&Event::DoubleClick { pos: *pos }),
                3 => self.dispatch(&Event::TripleClick { pos: *pos }),
                _ => {}
            }
        }
    }

    /// After a pointer move is routed: show the cursor the widget under the
    /// pointer asked for (`EventCx::set_cursor`), the arrow if none did.
    pub(super) fn after_move(&mut self, ev: &Event) {
        if !matches!(ev, Event::MouseMove { .. }) {
            return;
        }
        let cursor = self
            .dirty_region
            .borrow_mut()
            .take_cursor()
            .unwrap_or_default();
        if cursor != self.cursor {
            self.cursor = cursor;
            self.platform.set_cursor(cursor);
        }
    }

    /// Tell the platform where text is typed and its IME metadata when changed.
    pub(super) fn report_text_input(&mut self) {
        let config = self.focused_text_config();
        let area = config.as_ref().map(|c| c.area);
        if config != self.text_input_config {
            self.text_input = area;
            self.text_input_config = config.clone();
            let scale = self.scale;
            let physical = config.map(|mut c| {
                c.area = super::app_scale::physical_rect(c.area, scale);
                c
            });
            self.platform.set_text_input_config(physical.as_ref());
        }
    }

    pub(super) fn focused_text_config(&self) -> Option<TextInputConfig> {
        let (layer, path) = self.focused_path()?;
        let mut config = crate::tree::node_at(layer, path)?.text_input_config()?;
        config.area = crate::tree::to_root(layer, path).map_rect(config.area);
        let layer_tag: u64 = match self.focus.layer {
            super::app_focus::Layer::Root => 1,
            super::app_focus::Layer::Overlay(i) => (i as u64).wrapping_add(2),
        };
        let mut h = 0x9e37_79b9_7f4a_7c15_u64 ^ layer_tag;
        for &idx in path {
            h = h.wrapping_mul(0xbf58_476d_1ce4_e5b9) ^ (idx as u64).wrapping_add(1);
            h ^= h >> 30;
        }
        h = h.wrapping_mul(0x94d0_49bb_1331_11eb);
        h ^= h >> 31;
        config.field_id = if h == 0 { 1 } else { h };
        Some(config)
    }

    pub(super) fn focused_text_area(&self) -> Option<Rect> {
        let (layer, path) = self.focused_path()?;
        let area = crate::tree::node_at(layer, path)?.text_input_area()?;
        Some(crate::tree::to_root(layer, path).map_rect(area))
    }

    /// Scroll enclosing scroll areas so a focused text field stays above the
    /// virtual keyboard when `keyboard_insets.bottom > 0`.
    pub(super) fn reveal_focused_above_keyboard(&mut self) {
        let kbd = self.keyboard_insets.get().bottom;
        if kbd <= 0.0 {
            self.reveal_keyboard_pending = false;
            return;
        }
        let Some((layer, path)) = self
            .focused_path()
            .map(|(_, p)| (self.focus.layer, p.to_vec()))
        else {
            self.reveal_keyboard_pending = false;
            return;
        };
        let Some(area) = self
            .focused_text_area()
            .or_else(|| self.focused_text_config().map(|c| c.area))
        else {
            self.reveal_keyboard_pending = false;
            return;
        };
        let (_, vh) = self.logical_size();
        let visible_bottom = (vh - kbd).max(0.0);
        if area.y + area.h + 12.0 > visible_bottom {
            self.reveal_above(layer, &path, area, visible_bottom);
        }
        self.reveal_keyboard_pending = false;
    }
}

impl App {
    /// Move the focus to a widget whose `FocusHandle` asked for it.
    pub(super) fn serve_focus_requests(&mut self) {
        if !self.dirty_region.borrow_mut().take_focus_request() {
            return;
        }
        let paths: alloc::vec::Vec<_> = self.focus_list().cloned().collect();
        let mut chosen = None;
        for path in paths {
            let asked = self.with_layer_node(&path, |node| node.take_focus_request());
            if asked == Some(true) && chosen.is_none() {
                chosen = Some(path);
            }
        }
        if chosen.is_some() {
            self.move_focus(chosen);
        }
    }
}

#[cfg(test)]
impl App {
    /// The clipboard's text, for tests.
    pub(crate) fn platform_clipboard(&self) -> Option<alloc::string::String> {
        self.platform.clipboard_text()
    }

    /// Where text was last reported typed, for tests.
    pub(crate) fn text_area(&self) -> Option<Rect> {
        self.text_input
    }
}

/// [`App::platform`]: whatever platform the app has now.
struct PlatformHandle(Rc<core::cell::RefCell<Rc<dyn Platform>>>);

impl PlatformHandle {
    fn now(&self) -> Rc<dyn Platform> {
        Rc::clone(&self.0.borrow())
    }
}

impl Platform for PlatformHandle {
    fn clipboard_text(&self) -> Option<alloc::string::String> {
        self.now().clipboard_text()
    }
    fn set_clipboard_text(&self, text: &str) {
        self.now().set_clipboard_text(text)
    }
    fn set_text_input(&self, area: Option<Rect>) {
        self.now().set_text_input(area)
    }
    fn set_text_input_config(&self, config: Option<&TextInputConfig>) {
        self.now().set_text_input_config(config)
    }
    fn haptic(&self, kind: HapticKind) {
        self.now().haptic(kind)
    }
    fn set_cursor(&self, cursor: crate::platform::CursorIcon) {
        self.now().set_cursor(cursor)
    }
    fn begin_window_drag(&self) {
        self.now().begin_window_drag()
    }
    fn begin_window_resize(&self, edge: crate::platform::ResizeEdge) {
        self.now().begin_window_resize(edge)
    }
    fn set_window_state(&self, state: crate::platform::WindowState) {
        self.now().set_window_state(state)
    }
    fn window_state(&self) -> crate::platform::WindowState {
        self.now().window_state()
    }
    fn open_url(&self, url: &str) -> bool {
        self.now().open_url(url)
    }
    fn clipboard_image(&self) -> Option<crate::canvas::Bitmap> {
        self.now().clipboard_image()
    }
    fn set_clipboard_image(&self, image: &crate::canvas::Bitmap) {
        self.now().set_clipboard_image(image)
    }
    fn set_chrome_regions(&self, regions: &crate::platform::ChromeRegions) {
        self.now().set_chrome_regions(regions)
    }
    fn set_window_title(&self, title: &str) {
        self.now().set_window_title(title)
    }
    fn focus_window(&self) {
        self.now().focus_window()
    }
    fn request_user_attention(&self, level: Option<crate::platform::AttentionLevel>) {
        self.now().request_user_attention(level)
    }
    fn monitor_work_area(&self) -> Option<crate::layout::Size> {
        self.now().monitor_work_area()
    }
}
