// SPDX-License-Identifier: MIT OR Apache-2.0
//! Input services of `App`: the platform (clipboard, input method), double
//! clicks, and reporting where text is typed.

extern crate alloc;
use alloc::{boxed::Box, rc::Rc};

use super::App;
use crate::event::{Event, MouseButton};
use crate::layout::{Point, Rect};
use crate::platform::Platform;

/// Two left presses this close in time make a double click.
const DOUBLE_CLICK_MS: u32 = 500;
/// … and this close in place (pixels, each axis).
const DOUBLE_CLICK_SLOP: f32 = 4.0;

/// The last left press, for double clicks.
#[derive(Default)]
pub(super) struct Clicks {
    last: Option<Point>,
    /// Milliseconds since `last`.
    since: u32,
}

impl Clicks {
    pub(super) fn advance(&mut self, dt_ms: u32) {
        self.since = self.since.saturating_add(dt_ms);
    }

    /// Record a left press at `pos`; `true` when it completes a double click
    /// (a third press starts over).
    fn press(&mut self, pos: Point) -> bool {
        let double = self.last.is_some_and(|p| {
            self.since <= DOUBLE_CLICK_MS
                && (p.x - pos.x).abs() <= DOUBLE_CLICK_SLOP
                && (p.y - pos.y).abs() <= DOUBLE_CLICK_SLOP
        });
        self.last = (!double).then_some(pos);
        self.since = 0;
        double
    }
}

impl App {
    /// Use `platform` for the clipboard and the input method (an adapter
    /// installs its own; the default keeps an in-app clipboard).
    pub fn set_platform(&mut self, platform: Box<dyn Platform>) {
        self.platform = Rc::from(platform);
        self.text_input = None;
    }

    /// After a left press is routed: send `DoubleClick` if it was the second.
    pub(super) fn after_press(&mut self, ev: &Event) {
        if let Event::MousePress {
            pos,
            button: MouseButton::Left,
        } = ev
        {
            if self.clicks.press(*pos) {
                self.dispatch(&Event::DoubleClick { pos: *pos });
            }
        }
    }

    /// Tell the platform where text is typed when that changed.
    pub(super) fn report_text_input(&mut self) {
        let area = self.focused_text_area();
        if area != self.text_input {
            self.text_input = area;
            self.platform.set_text_input(area);
        }
    }

    fn focused_text_area(&self) -> Option<Rect> {
        let (layer, path) = self.focused_path()?;
        crate::tree::node_at(layer, path)?.text_input_area()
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
