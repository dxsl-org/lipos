// SPDX-License-Identifier: MIT OR Apache-2.0
//! What a `TextEdit` does with input: keys, characters, the input method,
//! presses, drags and double clicks.

extern crate alloc;
use alloc::rc::Rc;
use alloc::string::String;

use super::editor::{floor, Motion};
use super::key_area::KeyEvent;
use super::text_edit::{TextEdit, PADDING};
use super::text_handles::{
    hit_handles, push_toolbar, HandleEnd, TextToolbarAction, ToolbarFlags, HANDLE_OVERFLOW,
};
use crate::event::{Event, EventCx, KeyCode, Modifiers, MouseButton};
use crate::layout::{Point, Rect};
use crate::platform::HapticKind;

/// What an input did to the field.
enum Outcome {
    /// Not for the field.
    Ignored,
    /// Caret, selection, focus or composition changed.
    Moved,
    /// The text changed.
    Edited,
}

impl TextEdit {
    pub(super) fn handle_event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        let had_handles = self.touch_handles.get();
        let outcome = match event {
            Event::Focus => {
                self.focused.set(true);
                self.reveal_caret.set(true);
                if let Some(f) = &self.on_focus {
                    f();
                }
                Outcome::Moved
            }
            Event::Blur => {
                self.focused.set(false);
                self.dragging = false;
                self.press_pos = None;
                self.dragging_handle = None;
                self.long_press_finger = None;
                self.tap_finger = None;
                self.touch_handles.set(false);
                self.preedit = None;
                self.composing.set(false);
                self.suppress_char.set(None);
                if let Some(f) = &self.on_blur {
                    f();
                }
                Outcome::Moved
            }
            Event::Char(c) if self.focused.get() && !c.is_control() => {
                if let Some(suppressed) = self.suppress_char.take() {
                    let lower = |ch: char| ch.to_lowercase().next().unwrap_or(ch);
                    if lower(suppressed) == lower(*c) {
                        return true;
                    }
                }
                self.touch_handles.set(false);
                self.reveal_caret.set(true);
                let mut buf = [0u8; 4];
                self.edit(|e, t| e.insert(t, c.encode_utf8(&mut buf), true))
            }
            Event::ImeCommit(s) if self.focused.get() => {
                self.touch_handles.set(false);
                self.preedit = None;
                self.composing.set(false);
                self.reveal_caret.set(true);
                if !self.look.multiline {
                    if matches!(s.as_str(), "\n" | "\r\n" | "\r") {
                        if let Some(f) = &self.on_submit {
                            let text = self.text.get().clone();
                            f(&text);
                        }
                        Outcome::Moved
                    } else if s.contains(['\n', '\r']) {
                        let cleaned = s.replace(['\n', '\r'], " ");
                        self.edit(|e, t| e.insert(t, &cleaned, false))
                    } else {
                        self.edit(|e, t| e.insert(t, s, false))
                    }
                } else {
                    self.edit(|e, t| e.insert(t, s, false))
                }
            }
            Event::ImeDeleteSurrounding {
                before_bytes,
                after_bytes,
            } if self.focused.get() => {
                self.touch_handles.set(false);
                self.preedit = None;
                self.composing.set(false);
                self.reveal_caret.set(true);
                self.edit(|e, t| e.delete_surrounding(t, *before_bytes, *after_bytes))
            }
            Event::ImeDeleteSurroundingUtf16 {
                before_utf16,
                after_utf16,
            } if self.focused.get() => {
                self.touch_handles.set(false);
                self.preedit = None;
                self.composing.set(false);
                self.reveal_caret.set(true);
                self.edit(|e, t| e.delete_surrounding_utf16(t, *before_utf16, *after_utf16))
            }
            Event::Access(crate::access::AccessRequest {
                action: crate::access::AccessAction::SetValue(value),
                part: None,
            }) => {
                // As a paste would: a one-line field keeps one line.
                self.reveal_caret.set(true);
                let value = if self.look.multiline {
                    value.clone()
                } else {
                    value.replace(['\n', '\r'], " ")
                };
                self.edit(|e, t| {
                    e.select_all(t);
                    e.insert(t, &value, false)
                })
            }
            Event::ImePreedit { text, cursor } if self.focused.get() => {
                if self.read_only || self.is_password() {
                    self.preedit = None;
                } else {
                    self.preedit = (!text.is_empty()).then(|| (text.clone(), *cursor));
                }
                self.composing.set(self.preedit.is_some());
                self.reveal_caret.set(true);
                Outcome::Moved
            }
            Event::KeyPress { key, modifiers } if self.focused.get() => {
                self.suppress_char.set(None);
                if self.preedit.is_none() {
                    if let Some(f) = &self.on_key_down {
                        if f(&KeyEvent::new(*key, *modifiers)) {
                            if let KeyCode::Char(c) = *key {
                                self.suppress_char.set(Some(c));
                            }
                            return true;
                        }
                    }
                }
                let res = self.key(*key, *modifiers, cx);
                if !matches!(res, Outcome::Ignored) {
                    self.reveal_caret.set(true);
                }
                res
            }
            Event::Scroll {
                pos, delta_y, unit, ..
            } if self.look.multiline && self.bounds.get().contains(*pos) => {
                let b = self.bounds.get();
                let mut view = self.view.borrow_mut();
                let inner_h = (b.h - PADDING * 2.0).max(0.0);
                let max_y = (view.layout.height - inner_h).max(0.0);
                if max_y <= 0.0 {
                    Outcome::Ignored
                } else {
                    let dy = unit.to_pixels(*delta_y, view.line_height() * 2.0);
                    let next = (view.scroll.y - dy).clamp(0.0, max_y);
                    if (next - view.scroll.y).abs() > 0.01 {
                        view.scroll.y = next;
                        self.reveal_caret.set(false);
                        Outcome::Moved
                    } else {
                        Outcome::Ignored
                    }
                }
            }
            Event::MousePress {
                pos,
                button: MouseButton::Left,
            } if self.bounds.get().contains(*pos) => {
                self.touch_handles.set(false);
                self.reveal_caret.set(true);
                self.dragging_handle = None;
                let at = self.hit(*pos);
                self.editor
                    .borrow_mut()
                    .move_to(&self.text.get(), at, false);
                self.dragging = true;
                self.press_pos = Some(*pos);
                Outcome::Moved
            }
            Event::MouseMove { pos } if self.dragging => {
                let at = self.hit(*pos);
                self.editor.borrow_mut().move_to(&self.text.get(), at, true);
                Outcome::Moved
            }
            Event::MouseRelease { pos, .. } if self.dragging => {
                self.dragging = false;
                let press = self.press_pos.take();
                if let (Some(p0), Some(cb)) = (press, self.on_annotation_click.clone()) {
                    let is_click = (pos.x - p0.x).abs() <= 4.0 && (pos.y - p0.y).abs() <= 4.0;
                    if is_click && !self.editor.borrow().has_selection() && !self.is_password() {
                        if let Some(id) = self.hit_clickable_annotation(*pos) {
                            cb(id);
                        }
                    }
                }
                Outcome::Moved
            }
            Event::DoubleClick { pos } if self.bounds.get().contains(*pos) => {
                self.touch_handles.set(false);
                let at = self.hit(*pos);
                self.editor
                    .borrow_mut()
                    .select_word_at(&self.text.get(), at);
                Outcome::Moved
            }
            Event::TouchBegin { pos, finger_id } => {
                if self.touch_handles.get() && self.focused.get() {
                    if let Some((start_tip, end_tip)) = self.handle_tips.get() {
                        if let Some(end) = hit_handles(*pos, start_tip, end_tip) {
                            self.dragging_handle = Some((*finger_id, end));
                            self.tap_finger = None;
                            cx.capture_touch();
                            Outcome::Moved
                        } else if self.bounds.get().contains(*pos) {
                            self.tap_finger = Some(*finger_id);
                            Outcome::Ignored
                        } else {
                            Outcome::Ignored
                        }
                    } else if self.bounds.get().contains(*pos) {
                        self.tap_finger = Some(*finger_id);
                        Outcome::Ignored
                    } else {
                        Outcome::Ignored
                    }
                } else if self.bounds.get().contains(*pos) {
                    self.tap_finger = Some(*finger_id);
                    Outcome::Ignored
                } else {
                    Outcome::Ignored
                }
            }
            Event::TouchMove { pos, finger_id } => {
                if let Some((fid, mut end)) = self.dragging_handle {
                    if fid == *finger_id {
                        let at = self.hit(*pos);
                        let text = self.text.get();
                        let mut editor = self.editor.borrow_mut();
                        editor.clamp(&text);
                        let sel = editor.selection();
                        match end {
                            HandleEnd::Start => {
                                if at <= sel.end {
                                    editor.anchor = at;
                                    editor.cursor = sel.end;
                                } else {
                                    editor.anchor = sel.end;
                                    editor.cursor = at;
                                    end = HandleEnd::End;
                                }
                            }
                            HandleEnd::End => {
                                if at >= sel.start {
                                    editor.anchor = sel.start;
                                    editor.cursor = at;
                                } else {
                                    editor.anchor = at;
                                    editor.cursor = sel.start;
                                    end = HandleEnd::Start;
                                }
                            }
                        }
                        self.dragging_handle = Some((fid, end));
                        Outcome::Moved
                    } else {
                        Outcome::Ignored
                    }
                } else {
                    Outcome::Ignored
                }
            }
            Event::TouchEnd { pos, finger_id } => {
                if self
                    .dragging_handle
                    .is_some_and(|(fid, _)| fid == *finger_id)
                {
                    self.dragging_handle = None;
                    if self.editor.borrow().has_selection() {
                        self.open_touch_toolbar(cx);
                    } else {
                        self.touch_handles.set(false);
                    }
                    Outcome::Moved
                } else if self.long_press_finger == Some(*finger_id) {
                    self.long_press_finger = None;
                    Outcome::Moved
                } else if self.tap_finger == Some(*finger_id) {
                    self.tap_finger = None;
                    if self.bounds.get().contains(*pos) && self.focused.get() {
                        let at = self.hit(*pos);
                        self.editor
                            .borrow_mut()
                            .move_to(&self.text.get(), at, false);
                        self.touch_handles.set(false);
                        Outcome::Moved
                    } else {
                        Outcome::Ignored
                    }
                } else {
                    Outcome::Ignored
                }
            }
            Event::TouchCancel { finger_id } => {
                if self.long_press_finger == Some(*finger_id) {
                    self.long_press_finger = None;
                }
                if self.tap_finger == Some(*finger_id) {
                    self.tap_finger = None;
                }
                if self
                    .dragging_handle
                    .is_some_and(|(fid, _)| fid == *finger_id)
                {
                    self.dragging_handle = None;
                    Outcome::Moved
                } else {
                    Outcome::Ignored
                }
            }
            Event::TouchLongPress { pos, finger_id } if self.bounds.get().contains(*pos) => {
                self.long_press_finger = Some(*finger_id);
                self.tap_finger = None;
                let at = self.hit(*pos);
                let text = self.text.get().clone();
                if !self.is_password() && !text.is_empty() {
                    self.editor.borrow_mut().select_word_at(&text, at);
                    let has_sel = self.editor.borrow().has_selection();
                    self.touch_handles.set(has_sel);
                    if has_sel {
                        cx.grow_overflow(HANDLE_OVERFLOW);
                    }
                } else {
                    self.editor.borrow_mut().move_to(&text, at, false);
                    self.touch_handles.set(false);
                }
                self.refresh_handle_tips();
                cx.platform().haptic(HapticKind::Selection);
                self.open_touch_toolbar(cx);
                Outcome::Moved
            }
            _ => Outcome::Ignored,
        };
        match outcome {
            Outcome::Ignored => return false,
            Outcome::Edited => {
                if let Some(f) = &self.on_edit {
                    let text = self.text.get().clone();
                    f(&text);
                }
            }
            Outcome::Moved => {}
        }
        self.notify_selection();
        // Include handle overflow so selection teardrops repaint cleanly (including on dismissal).
        let b = self.bounds.get();
        let dirty = if had_handles || self.touch_handles.get() {
            Rect::new(
                b.x - HANDLE_OVERFLOW,
                b.y - HANDLE_OVERFLOW,
                b.w + HANDLE_OVERFLOW * 2.0,
                b.h + HANDLE_OVERFLOW * 2.0,
            )
        } else {
            b
        };
        cx.repaint(dirty);
        true
    }

    fn refresh_handle_tips(&self) -> Option<Rect> {
        let origin = self.origin();
        let editor = self.editor.borrow();
        let view = self.view.borrow();
        if editor.has_selection() {
            let sel = editor.selection();
            let s_caret = view.caret(sel.start).offset(origin.x, origin.y);
            let e_caret = view.caret(sel.end).offset(origin.x, origin.y);
            self.handle_tips.set(Some((
                Point::new(s_caret.x, s_caret.y + s_caret.h),
                Point::new(e_caret.x, e_caret.y + e_caret.h),
            )));
            let left = s_caret.x.min(e_caret.x);
            let top = s_caret.y.min(e_caret.y);
            let right = (s_caret.x + s_caret.w).max(e_caret.x + e_caret.w);
            let bottom = (s_caret.y + s_caret.h).max(e_caret.y + e_caret.h);
            Some(Rect::new(
                left,
                top,
                (right - left).max(24.0),
                (bottom - top).max(16.0),
            ))
        } else {
            self.handle_tips.set(None);
            Some(view.caret(editor.cursor).offset(origin.x, origin.y))
        }
    }

    fn open_touch_toolbar(&self, cx: &EventCx<'_>) {
        let fresh_anchor = self.refresh_handle_tips();
        let has_sel = self.editor.borrow().has_selection();
        let has_text = !self.text.get().is_empty();
        let password = self.is_password();
        // Do NOT read `cx.platform().clipboard_text()` eagerly here: on iOS 16+
        // that triggers a system "Allow Paste" prompt on every long-press even
        // when the user only wants Copy or Select All. Read clipboard lazily
        // only when "Paste" is actually tapped.
        let flags = ToolbarFlags {
            cut: has_sel && !self.read_only && !password,
            copy: has_sel && !password,
            paste: !self.read_only,
            select_all: has_text && !password,
        };
        let anchor = fresh_anchor
            .or_else(|| self.caret_area.get())
            .unwrap_or_else(|| self.bounds.get());
        let text_val = self.text.clone();
        let editor = Rc::clone(&self.editor);
        let look = Rc::clone(&self.look);
        let touch_handles = Rc::clone(&self.touch_handles);
        let handle_tips = Rc::clone(&self.handle_tips);
        let view = Rc::clone(&self.view);
        let origin = self.origin();
        let on_edit = self.on_edit.clone();
        let shared = Rc::clone(&self.shared);
        let bounds = self.bounds.get();
        let dirty = Rect::new(
            bounds.x - HANDLE_OVERFLOW,
            bounds.y - HANDLE_OVERFLOW,
            bounds.w + HANDLE_OVERFLOW * 2.0,
            bounds.h + HANDLE_OVERFLOW * 2.0,
        );
        let read_only = self.read_only;
        push_toolbar(cx, anchor, flags, move |action, cx| {
            let mut ed = editor.borrow_mut();
            let mut text = text_val.get().clone();
            ed.clamp(&text);
            let mut edited = false;
            match action {
                TextToolbarAction::Copy if !password => {
                    let sel = ed.selected(&text);
                    if !sel.is_empty() {
                        cx.platform().set_clipboard_text(sel);
                    }
                }
                TextToolbarAction::Cut if !read_only && !password => {
                    let sel = ed.selected(&text);
                    if !sel.is_empty() {
                        cx.platform().set_clipboard_text(sel);
                        if ed.delete_selection(&mut text) {
                            touch_handles.set(false);
                            handle_tips.set(None);
                            edited = true;
                        }
                    }
                }
                TextToolbarAction::Paste if !read_only => {
                    if let Some(clip) = cx.platform().clipboard_text() {
                        let clip = if look.multiline {
                            clip
                        } else {
                            clip.replace(['\n', '\r'], " ")
                        };
                        if ed.insert(&mut text, &clip, false) {
                            touch_handles.set(false);
                            handle_tips.set(None);
                            edited = true;
                        }
                    }
                }
                TextToolbarAction::SelectAll if !password => {
                    ed.select_all(&text);
                    let has_sel = ed.has_selection();
                    touch_handles.set(has_sel);
                    if has_sel {
                        cx.grow_overflow(HANDLE_OVERFLOW);
                        let sel = ed.selection();
                        let v = view.borrow();
                        let s_caret = v.caret(sel.start).offset(origin.x, origin.y);
                        let e_caret = v.caret(sel.end).offset(origin.x, origin.y);
                        handle_tips.set(Some((
                            Point::new(s_caret.x, s_caret.y + s_caret.h),
                            Point::new(e_caret.x, e_caret.y + e_caret.h),
                        )));
                    } else {
                        handle_tips.set(None);
                    }
                }
                _ => {}
            }
            let sel = ed.selection();
            drop(ed);
            if edited {
                text_val.set(text.clone());
                if let Some(f) = &on_edit {
                    f(&text);
                }
            }
            let (on_sel, changed_sel) = {
                let mut s = shared.borrow_mut();
                if sel != s.last_selection {
                    s.last_selection = sel.clone();
                    (s.on_selection.clone(), Some(sel))
                } else {
                    (None, None)
                }
            };
            if let (Some(f), Some(sel)) = (on_sel, changed_sel) {
                f(sel);
            }
            cx.repaint(dirty);
        });
    }

    /// The source byte under a screen point.
    fn hit(&self, pos: Point) -> usize {
        let o = self.origin();
        self.view.borrow().hit(Point::new(pos.x - o.x, pos.y - o.y))
    }

    /// Returns the `id` of the first clickable annotation whose laid-out span
    /// contains screen point `pos`.
    fn hit_clickable_annotation(&self, pos: Point) -> Option<u32> {
        let anns = self.annotations.get();
        if anns.is_empty() {
            return None;
        }
        let text = self.text.get();
        let len = text.len();
        let origin = self.origin();
        let view = self.view.borrow();
        let lh = view.line_height();
        let rel_x = pos.x - origin.x;
        let rel_y = pos.y - origin.y;
        for ann in anns.iter().filter(|a| a.clickable) {
            let a = floor(&text, ann.range.start.min(len));
            let b = floor(&text, ann.range.end.min(len));
            if a >= b {
                continue;
            }
            for (row, x0, x1) in view.spans(a..b) {
                let y0 = row as f32 * lh;
                if rel_y >= y0 && rel_y < y0 + lh && rel_x >= x0 && rel_x <= x1 {
                    return Some(ann.id);
                }
            }
        }
        None
    }

    /// Run an edit on the text (nothing when read only).
    fn edit(&self, f: impl FnOnce(&mut super::editor::Editor, &mut String) -> bool) -> Outcome {
        if self.read_only {
            return Outcome::Moved;
        }
        let mut changed = false;
        let mut editor = self.editor.borrow_mut();
        // Write only when something changes: an unchanged signal stays quiet.
        let mut text = self.text.get().clone();
        editor.clamp(&text);
        if f(&mut editor, &mut text) {
            changed = true;
            drop(editor);
            self.text.set(text);
        }
        if changed {
            Outcome::Edited
        } else {
            Outcome::Moved
        }
    }

    fn key(&mut self, key: KeyCode, m: Modifiers, cx: &EventCx<'_>) -> Outcome {
        let cmd = m.ctrl || m.logo;
        let shift = m.shift;
        let text = self.text.get().clone();
        let multiline = self.look.multiline;
        let motion = |e: &mut super::editor::Editor, motion| {
            e.clamp(&text);
            e.motion(&text, motion, shift);
            Outcome::Moved
        };
        let mut editor = self.editor.borrow_mut();
        match key {
            KeyCode::Left | KeyCode::Right
                if !cmd && (shift || !editor.has_selection()) && self.view.borrow().is_bidi() =>
            {
                editor.clamp(&text);
                let view = self.view.borrow();
                let right = key == KeyCode::Right;
                let at = editor.cursor;
                let target = view.visual_step(at, right).or_else(|| {
                    let (row, _) = view.locate(at);
                    view.step_off_line(row, right)
                });
                editor.move_to(&text, target.unwrap_or(at), shift);
                Outcome::Moved
            }
            KeyCode::Left => motion(
                &mut editor,
                if cmd { Motion::WordLeft } else { Motion::Left },
            ),
            KeyCode::Right => motion(
                &mut editor,
                if cmd {
                    Motion::WordRight
                } else {
                    Motion::Right
                },
            ),
            KeyCode::Home => motion(
                &mut editor,
                if cmd || !multiline {
                    Motion::Start
                } else {
                    Motion::LineStart
                },
            ),
            KeyCode::End => motion(
                &mut editor,
                if cmd || !multiline {
                    Motion::End
                } else {
                    Motion::LineEnd
                },
            ),
            KeyCode::Up | KeyCode::Down if multiline => {
                editor.clamp(&text);
                let view = self.view.borrow();
                let (row, x) = view.locate(editor.cursor);
                let target = match key {
                    KeyCode::Up if row == 0 => 0,
                    KeyCode::Up => view.hit_in_line(row - 1, x),
                    _ if row + 1 >= view.stops.len() => text.len(),
                    _ => view.hit_in_line(row + 1, x),
                };
                editor.move_to(&text, target, shift);
                Outcome::Moved
            }
            KeyCode::Char('a') if cmd => {
                editor.select_all(&text);
                Outcome::Moved
            }
            KeyCode::Char('c' | 'x') if cmd => {
                if self.is_password() || !editor.has_selection() {
                    return Outcome::Moved;
                }
                cx.platform().set_clipboard_text(editor.selected(&text));
                drop(editor);
                if key == KeyCode::Char('x') {
                    return self.edit(|e, t| e.delete_selection(t));
                }
                Outcome::Moved
            }
            KeyCode::Char('v') if cmd => {
                drop(editor);
                if self.on_paste.as_ref().is_some_and(|f| f(cx.platform())) {
                    return Outcome::Moved;
                }
                let Some(mut paste) = cx.platform().clipboard_text() else {
                    return Outcome::Moved;
                };
                if !multiline {
                    paste = paste.replace(['\n', '\r'], " ");
                }
                self.edit(|e, t| e.insert(t, &paste, false))
            }
            KeyCode::Insert if shift && !cmd && !m.alt => {
                drop(editor);
                if self.on_paste.as_ref().is_some_and(|f| f(cx.platform())) {
                    return Outcome::Moved;
                }
                let Some(mut paste) = cx.platform().clipboard_text() else {
                    return Outcome::Moved;
                };
                if !multiline {
                    paste = paste.replace(['\n', '\r'], " ");
                }
                self.edit(|e, t| e.insert(t, &paste, false))
            }
            KeyCode::Char('z') if cmd && shift => {
                drop(editor);
                self.edit(|e, t| e.redo(t))
            }
            KeyCode::Char('z') if cmd => {
                drop(editor);
                self.edit(|e, t| e.undo(t))
            }
            KeyCode::Char('y') if cmd => {
                drop(editor);
                self.edit(|e, t| e.redo(t))
            }
            KeyCode::Backspace => {
                drop(editor);
                self.edit(|e, t| e.delete_back(t, cmd))
            }
            KeyCode::Delete => {
                drop(editor);
                self.edit(|e, t| e.delete_forward(t, cmd))
            }
            KeyCode::Enter if multiline && *self.submit_on_enter.get() => {
                drop(editor);
                if !shift && !m.alt && !cmd && self.preedit.is_none() {
                    if let Some(f) = &self.on_submit {
                        f(&text);
                    }
                    Outcome::Moved
                } else if shift || cmd {
                    self.edit(|e, t| e.insert(t, "\n", false))
                } else {
                    Outcome::Moved
                }
            }
            KeyCode::Enter if multiline && !cmd => {
                drop(editor);
                self.edit(|e, t| e.insert(t, "\n", false))
            }
            KeyCode::Enter => {
                drop(editor);
                if self.preedit.is_none() {
                    if let Some(f) = &self.on_submit {
                        f(&text);
                    }
                }
                Outcome::Moved
            }
            _ => Outcome::Ignored,
        }
    }
}
