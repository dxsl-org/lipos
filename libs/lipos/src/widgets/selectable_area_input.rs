// SPDX-License-Identifier: MIT OR Apache-2.0
//! `SelectableArea` input: pointer selection, click counts and keys.

extern crate alloc;
use alloc::rc::Rc;

use super::selectable_area::{SelPoint, SelectableArea};
use super::text_handles::{
    hit_handles, push_toolbar, HandleEnd, TextToolbarAction, ToolbarFlags, HANDLE_OVERFLOW,
};
use crate::event::{Event, EventCx, KeyCode, MouseButton};
use crate::layout::{Point, Rect};
use crate::platform::HapticKind;
use crate::widgets::text::SelectableText;

impl SelectableArea {
    fn set(&mut self, anchor: SelPoint, focus: SelPoint, cx: &EventCx<'_>) {
        self.anchor.set(Some(anchor));
        self.focus.set(Some(focus));
        self.repaint_with_handles(cx);
    }

    fn repaint_with_handles(&self, cx: &EventCx<'_>) {
        let b = self.bounds;
        // Always include HANDLE_OVERFLOW so dismissing handles clears teardrops outside `bounds`.
        cx.repaint(Rect::new(
            b.x - HANDLE_OVERFLOW,
            b.y - HANDLE_OVERFLOW,
            b.w + HANDLE_OVERFLOW * 2.0,
            b.h + HANDLE_OVERFLOW * 2.0,
        ));
    }

    /// Selects the range `pick` gives around the place under `p`.
    fn select_around(
        &mut self,
        p: Point,
        pick: fn(&dyn SelectableText, usize) -> core::ops::Range<usize>,
        cx: &EventCx<'_>,
    ) -> bool {
        let Some(at) = self.point_at(p) else {
            return false;
        };
        let range = pick(self.texts()[at.index], at.pos);
        let (a, f) = (at.index, at.index);
        self.set(
            SelPoint {
                index: a,
                pos: range.start,
            },
            SelPoint {
                index: f,
                pos: range.end,
            },
            cx,
        );
        true
    }

    /// Moves the focus one grapheme, or to its widget's start or end, crossing
    /// into the neighbouring widget at an edge.
    fn move_focus(&mut self, key: KeyCode, cx: &EventCx<'_>) -> bool {
        let Some(focus) = self.focus.get() else {
            return false;
        };
        let texts = self.texts();
        let Some(t) = texts.get(focus.index) else {
            return false;
        };
        let len = t.text_len();
        let pos = focus.pos.min(len);
        let to = match key {
            KeyCode::Left if pos == 0 && focus.index > 0 => {
                let index = focus.index - 1;
                SelPoint {
                    index,
                    pos: texts[index].text_len(),
                }
            }
            KeyCode::Right if pos >= len && focus.index + 1 < texts.len() => SelPoint {
                index: focus.index + 1,
                pos: 0,
            },
            KeyCode::Left => SelPoint {
                pos: t.step(pos, false),
                ..focus
            },
            KeyCode::Right => SelPoint {
                pos: t.step(pos, true),
                ..focus
            },
            KeyCode::Home => SelPoint { pos: 0, ..focus },
            KeyCode::End => SelPoint { pos: len, ..focus },
            _ => return false,
        };
        let anchor = self.anchor.get().unwrap_or(focus);
        self.set(anchor, to, cx);
        true
    }

    pub(super) fn key(&mut self, key: KeyCode, shift: bool, cmd: bool, cx: &EventCx<'_>) -> bool {
        match key {
            KeyCode::Char('c') if cmd => {
                if self.ordered().is_none() {
                    return false;
                }
                let copied = self.copied();
                let text = match &self.on_copy {
                    Some(f) => f(&copied),
                    None => Some(copied.text),
                };
                if let Some(text) = text {
                    cx.platform().set_clipboard_text(&text);
                }
                true
            }
            KeyCode::Char('a') if cmd => {
                let texts = self.texts();
                let Some(last) = texts.len().checked_sub(1) else {
                    return false;
                };
                let end = SelPoint {
                    index: last,
                    pos: texts[last].text_len(),
                };
                self.set(SelPoint { index: 0, pos: 0 }, end, cx);
                true
            }
            KeyCode::Escape if self.ordered().is_some() => {
                self.anchor.set(None);
                self.focus.set(None);
                self.touch_handles.set(false);
                self.repaint_with_handles(cx);
                true
            }
            KeyCode::Left | KeyCode::Right | KeyCode::Home | KeyCode::End if shift => {
                self.move_focus(key, cx)
            }
            _ => false,
        }
    }

    pub(super) fn pointer(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        match *event {
            Event::MousePress {
                pos,
                button: MouseButton::Left,
            } if self.bounds.contains(pos) => {
                let Some(at) = self.point_at(pos) else {
                    return false;
                };
                self.touch_handles.set(false);
                self.dragging_handle = None;
                self.dragging = true;
                self.set(at, at, cx);
                true
            }
            Event::MouseMove { pos } if self.dragging => {
                if let Some(at) = self.point_at(pos) {
                    if self.focus.get() != Some(at) {
                        self.focus.set(Some(at));
                        cx.repaint(self.bounds);
                    }
                }
                true
            }
            Event::MouseRelease {
                button: MouseButton::Left,
                ..
            } if self.dragging => {
                self.dragging = false;
                true
            }
            Event::DoubleClick { pos } if self.bounds.contains(pos) => {
                self.touch_handles.set(false);
                self.select_around(pos, |t, at| t.word_at(at), cx)
            }
            Event::TripleClick { pos } if self.bounds.contains(pos) => {
                self.touch_handles.set(false);
                self.select_around(pos, |t, at| t.block_at(at), cx)
            }
            Event::TouchBegin { pos, finger_id } => {
                if self.touch_handles.get() {
                    if let Some((start_tip, end_tip)) = self.handle_tips.get() {
                        if let Some(end) = hit_handles(pos, start_tip, end_tip) {
                            self.dragging_handle = Some((finger_id, end));
                            cx.capture_touch();
                            return true;
                        }
                    }
                }
                false
            }
            Event::TouchMove { pos, finger_id } => {
                if let Some((fid, mut end)) = self.dragging_handle {
                    if fid == finger_id {
                        if let (Some(at), Some((from, to))) = (self.point_at(pos), self.ordered()) {
                            match end {
                                HandleEnd::Start => {
                                    if at <= to {
                                        self.anchor.set(Some(at));
                                        self.focus.set(Some(to));
                                    } else {
                                        self.anchor.set(Some(to));
                                        self.focus.set(Some(at));
                                        end = HandleEnd::End;
                                    }
                                }
                                HandleEnd::End => {
                                    if at >= from {
                                        self.anchor.set(Some(from));
                                        self.focus.set(Some(at));
                                    } else {
                                        self.anchor.set(Some(at));
                                        self.focus.set(Some(from));
                                        end = HandleEnd::Start;
                                    }
                                }
                            }
                            self.dragging_handle = Some((fid, end));
                            self.repaint_with_handles(cx);
                        }
                        return true;
                    }
                }
                false
            }
            Event::TouchEnd { finger_id, .. } => {
                if self
                    .dragging_handle
                    .is_some_and(|(fid, _)| fid == finger_id)
                {
                    self.dragging_handle = None;
                    if self.ordered().is_some() {
                        self.open_touch_toolbar(cx);
                    } else {
                        self.touch_handles.set(false);
                    }
                    self.repaint_with_handles(cx);
                    return true;
                }
                false
            }
            Event::TouchCancel { finger_id } => {
                if self
                    .dragging_handle
                    .is_some_and(|(fid, _)| fid == finger_id)
                {
                    self.dragging_handle = None;
                    return true;
                }
                false
            }
            Event::TouchLongPress { pos, .. }
                if self.bounds.contains(pos)
                    && self.select_around(pos, |t, at| t.word_at(at), cx) =>
            {
                let has_sel = self.ordered().is_some();
                self.touch_handles.set(has_sel);
                if has_sel {
                    cx.grow_overflow(super::text_handles::HANDLE_OVERFLOW);
                }
                cx.platform().haptic(HapticKind::Selection);
                self.open_touch_toolbar(cx);
                self.repaint_with_handles(cx);
                true
            }
            _ => false,
        }
    }

    fn open_touch_toolbar(&self, cx: &EventCx<'_>) {
        let Some(_) = self.ordered() else {
            return;
        };
        let copied = self.copied();
        let copy_text = match &self.on_copy {
            Some(f) => f(&copied),
            None => Some(copied.text),
        };
        let texts = self.texts();
        let all_end = texts.len().checked_sub(1).map(|last| SelPoint {
            index: last,
            pos: texts[last].text_len(),
        });
        let flags = ToolbarFlags {
            cut: false,
            copy: copy_text.as_ref().is_some_and(|s| !s.is_empty()),
            paste: false,
            select_all: all_end.is_some(),
        };
        let anchor = self
            .handle_tips
            .get()
            .map(|(s, e)| {
                Rect::new(
                    s.x.min(e.x),
                    s.y.min(e.y) - 18.0,
                    (e.x - s.x).abs().max(24.0),
                    18.0,
                )
            })
            .unwrap_or(self.bounds);
        let anchor_cell = Rc::clone(&self.anchor);
        let focus_cell = Rc::clone(&self.focus);
        let dirty = Rect::new(
            self.bounds.x - super::text_handles::HANDLE_OVERFLOW,
            self.bounds.y - super::text_handles::HANDLE_OVERFLOW,
            self.bounds.w + super::text_handles::HANDLE_OVERFLOW * 2.0,
            self.bounds.h + super::text_handles::HANDLE_OVERFLOW * 2.0,
        );
        push_toolbar(cx, anchor, flags, move |action, cx| match action {
            TextToolbarAction::Copy => {
                if let Some(text) = &copy_text {
                    cx.platform().set_clipboard_text(text);
                }
            }
            TextToolbarAction::SelectAll => {
                if let Some(end) = all_end {
                    anchor_cell.set(Some(SelPoint { index: 0, pos: 0 }));
                    focus_cell.set(Some(end));
                    cx.repaint(dirty);
                }
            }
            _ => {}
        });
    }
}
