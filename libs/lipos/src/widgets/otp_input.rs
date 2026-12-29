// SPDX-License-Identifier: MIT OR Apache-2.0
//! OtpInput — segmented one-time password / PIN entry boxes.

extern crate alloc;
use alloc::{boxed::Box, string::String, vec::Vec};
use core::cell::Cell;

use crate::canvas::Paint;
use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx, KeyCode, MouseButton};
use crate::layout::{Constraints, Point, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;
use crate::text::{FontFamily, FontWeight, TextStyle};
use crate::value::Value;

const CELL_W: f32 = 36.0;
const CELL_H: f32 = 42.0;
const CELL_GAP: f32 = 8.0;

type TextCallback = Option<Box<dyn Fn(&str)>>;

/// Segmented one-time password / PIN input with auto-advance, paste support,
/// and optional password masking.
pub struct OtpInput {
    focus: Option<crate::FocusHandle>,
    text: Value<String>,
    length: usize,
    password: bool,
    on_edit: TextCallback,
    on_complete: TextCallback,
    active: usize,
    focused: bool,
    bounds: Cell<Rect>,
}

impl OtpInput {
    /// An OTP input bound to `text` (default: 6 cells).
    pub fn new(text: impl Into<Value<String>>) -> Self {
        Self {
            focus: None,
            text: text.into(),
            length: 6,
            password: false,
            on_edit: None,
            on_complete: None,
            active: 0,
            focused: false,
            bounds: Cell::new(Rect::ZERO),
        }
    }

    /// Number of character cells (`1..=12`, default `6`).
    pub fn length(mut self, length: usize) -> Self {
        self.length = length.clamp(1, 12);
        self
    }

    /// Mask entered characters with `•` and suppress IME preedit/copy.
    pub fn password(mut self, password: bool) -> Self {
        self.password = password;
        self
    }

    /// Callback fired after every edit with the current string.
    pub fn on_edited(mut self, f: impl Fn(&str) + 'static) -> Self {
        self.on_edit = Some(Box::new(f));
        self
    }

    /// Callback fired when all `length` cells are filled.
    pub fn on_completed(mut self, f: impl Fn(&str) + 'static) -> Self {
        self.on_complete = Some(Box::new(f));
        self
    }

    /// Let `handle.focus()` give this widget the keyboard focus.
    pub fn focus_handle(mut self, handle: &crate::FocusHandle) -> Self {
        self.focus = Some(handle.clone());
        self
    }

    fn cell_rect(&self, index: usize) -> Rect {
        let b = self.bounds.get();
        Rect::new(
            b.x + index as f32 * (CELL_W + CELL_GAP),
            b.y,
            CELL_W,
            CELL_H,
        )
    }

    fn cell_style() -> TextStyle {
        TextStyle {
            size: Some(18.0),
            weight: FontWeight::SemiBold,
            family: FontFamily::Mono,
            ..TextStyle::default()
        }
    }

    fn apply_chars(&mut self, chars: Vec<char>) {
        let s: String = chars.into_iter().take(self.length).collect();
        self.text.set(s.clone());
        if let Some(cb) = &self.on_edit {
            cb(&s);
        }
        if s.chars().count() == self.length {
            if let Some(cb) = &self.on_complete {
                cb(&s);
            }
        }
    }

    fn insert_text(&mut self, incoming: &str) {
        let mut chars: Vec<char> = self.text.get().chars().take(self.length).collect();
        let mut changed = false;
        for ch in incoming.chars() {
            if ch.is_control() || ch.is_whitespace() {
                continue;
            }
            let idx = self.active.min(chars.len()).min(self.length - 1);
            if idx < chars.len() {
                chars[idx] = ch;
            } else {
                chars.push(ch);
            }
            self.active = (idx + 1).min(self.length - 1);
            changed = true;
        }
        if changed {
            self.apply_chars(chars);
        }
    }
}

impl Node for OtpInput {
    fn layout(&mut self, constraints: Constraints, _cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let w = self.length as f32 * CELL_W + (self.length.saturating_sub(1)) as f32 * CELL_GAP;
        let size = constraints.constrain(Size::new(w, CELL_H));
        self.bounds
            .set(Rect::from_origin_size(constraints.origin, size));
        size
    }

    fn bounds(&self) -> Rect {
        self.bounds.get()
    }

    fn translate(&mut self, d: Point) -> bool {
        self.bounds.set(self.bounds.get().offset(d.x, d.y));
        true
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let theme = cx.theme;
        let radii = theme.shape().control();
        let chars: Vec<char> = self.text.get().chars().take(self.length).collect();
        let ts = Self::cell_style();
        let o = cx.font.options(&ts);

        let eff_active = self.active.min(chars.len()).min(self.length - 1);
        for i in 0..self.length {
            let cell = self.cell_rect(i);
            let is_active = self.focused && eff_active == i;
            let bg = if is_active {
                theme.input_focused_bg()
            } else {
                theme.input_bg()
            };
            let border = if is_active {
                theme.input_focused_border()
            } else {
                theme.border()
            };
            let bw = if is_active { 2.0 } else { 1.0 };
            cx.canvas.fill_round_rect(cell, radii, &Paint::from(bg));
            cx.canvas
                .stroke_round_rect(cell, radii, bw, &Paint::from(border));

            if let Some(&ch) = chars.get(i) {
                let mut buf = [0u8; 4];
                let shown = if self.password {
                    "•"
                } else {
                    ch.encode_utf8(&mut buf)
                };
                let run = cx.font.fonts().shape(shown, o.font, o.px);
                let tx = cell.x + (cell.w - run.width) * 0.5;
                let ty = cell.y + (cell.h - run.line_height) * 0.5;
                cx.draw_run(Point::new(tx, ty), &run, theme.text_primary());
            }
        }
    }

    fn control_kind(&self) -> crate::theme::ControlKind {
        crate::theme::ControlKind::Field
    }

    fn is_focusable(&self) -> bool {
        true
    }

    fn take_focus_request(&mut self) -> bool {
        self.focus.as_ref().is_some_and(crate::FocusHandle::take)
    }

    fn text_input_area(&self) -> Option<Rect> {
        let len = self.text.get().chars().count();
        self.focused
            .then(|| self.cell_rect(self.active.min(len).min(self.length - 1)))
    }

    fn text_input_config(&self) -> Option<crate::platform::TextInputConfig> {
        let area = self.text_input_area()?;
        let mut cfg = crate::platform::TextInputConfig::from_area(area);
        cfg.kind = if self.password {
            crate::platform::TextInputKind::Password
        } else {
            crate::platform::TextInputKind::Text
        };
        cfg.autocapitalize = crate::platform::AutoCapitalize::None;
        cfg.autocorrect = false;
        Some(cfg)
    }

    fn accessibility(&self, node: &mut crate::access::AccessNode) {
        node.role = Some(crate::access::AccessRole::TextInput);
        node.protected = self.password;
        node.editable = true;
        if !self.password {
            node.value = Some(self.text.get().clone());
        }
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        let b = self.bounds.get();
        if let Event::Access(crate::access::AccessRequest {
            action: crate::access::AccessAction::SetValue(v),
            ..
        }) = event
        {
            let chars: Vec<char> = v
                .chars()
                .filter(|c| !c.is_control())
                .take(self.length)
                .collect();
            self.active = chars.len().min(self.length - 1);
            self.apply_chars(chars);
            cx.repaint(b);
            return true;
        }
        match event {
            Event::Focus => {
                self.focused = true;
                let len = self.text.get().chars().count();
                self.active = len.min(self.length - 1);
                cx.repaint(b);
                false
            }
            Event::Blur => {
                self.focused = false;
                cx.repaint(b);
                false
            }
            Event::MousePress {
                pos,
                button: MouseButton::Left,
            }
            | Event::TouchBegin { pos, .. }
                if b.contains(*pos) =>
            {
                if let Some(i) = (0..self.length).find(|&i| self.cell_rect(i).contains(*pos)) {
                    let max_idx = self.text.get().chars().count().min(self.length - 1);
                    self.active = i.min(max_idx);
                    cx.repaint(b);
                }
                true
            }
            // Security standard: ignore preedit on password OTP inputs.
            Event::ImePreedit { .. } if self.password => true,
            Event::ImeCommit(text) => {
                self.insert_text(text);
                cx.repaint(b);
                true
            }
            Event::ImeDeleteSurrounding {
                before_bytes: n, ..
            }
            | Event::ImeDeleteSurroundingUtf16 {
                before_utf16: n, ..
            } if *n > 0 => {
                let mut chars: Vec<char> = self.text.get().chars().take(self.length).collect();
                if self.active < chars.len() {
                    chars.remove(self.active);
                } else if !chars.is_empty() {
                    chars.pop();
                    self.active = chars.len().min(self.length - 1);
                }
                self.apply_chars(chars);
                cx.repaint(b);
                true
            }
            Event::Char(ch) => {
                let mut buf = [0u8; 4];
                self.insert_text(ch.encode_utf8(&mut buf));
                cx.repaint(b);
                true
            }
            Event::KeyPress { key, modifiers } => {
                let cmd = modifiers.ctrl || modifiers.logo;
                if cmd && matches!(key, KeyCode::Char('v' | 'V')) {
                    if let Some(clip) = cx.platform().clipboard_text() {
                        self.insert_text(&clip);
                        cx.repaint(b);
                    }
                    return true;
                }
                if cmd && matches!(key, KeyCode::Char('c' | 'C')) {
                    if !self.password {
                        cx.platform().set_clipboard_text(&self.text.get());
                    }
                    return true;
                }
                match key {
                    KeyCode::Backspace => {
                        let mut chars: Vec<char> =
                            self.text.get().chars().take(self.length).collect();
                        if self.active < chars.len() {
                            chars.remove(self.active);
                        } else if !chars.is_empty() {
                            chars.pop();
                            self.active = chars.len().min(self.length - 1);
                        }
                        self.apply_chars(chars);
                        cx.repaint(b);
                        true
                    }
                    KeyCode::Delete => {
                        let mut chars: Vec<char> =
                            self.text.get().chars().take(self.length).collect();
                        if self.active < chars.len() {
                            chars.remove(self.active);
                            self.apply_chars(chars);
                            cx.repaint(b);
                        }
                        true
                    }
                    KeyCode::Left => {
                        self.active = self.active.saturating_sub(1);
                        cx.repaint(b);
                        true
                    }
                    KeyCode::Right => {
                        let max_idx = self.text.get().chars().count().min(self.length - 1);
                        self.active = (self.active + 1).min(max_idx);
                        cx.repaint(b);
                        true
                    }
                    KeyCode::Home => {
                        self.active = 0;
                        cx.repaint(b);
                        true
                    }
                    KeyCode::End => {
                        self.active = self.text.get().chars().count().min(self.length - 1);
                        cx.repaint(b);
                        true
                    }
                    _ => false,
                }
            }
            _ => false,
        }
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let mut handles = self
            .focus
            .as_ref()
            .map_or_else(Vec::new, |f| f.watch(&region));
        let b = self.bounds.get();
        handles.push(self.text.subscribe(move || region.borrow_mut().mark(b)));
        handles
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signal::Signal;
    use crate::testing::Harness;
    use alloc::rc::Rc;

    #[test]
    fn otp_input_advances_cells_and_fires_completed() {
        let code = Signal::new(String::new());
        let done = Rc::new(core::cell::RefCell::new(String::new()));
        let d = done.clone();
        let mut h = Harness::new(
            OtpInput::new(&code).length(4).on_completed(move |s| {
                *d.borrow_mut() = String::from(s);
            }),
            (220, 60),
        );
        h.frame();
        h.click(12.0, 12.0);
        h.type_text("1234");
        assert_eq!(*code.get(), "1234");
        assert_eq!(*done.borrow(), "1234");
        h.press(KeyCode::Backspace);
        assert_eq!(*code.get(), "123");
    }
}
