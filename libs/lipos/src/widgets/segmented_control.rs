// SPDX-License-Identifier: MIT OR Apache-2.0
//! SegmentedControl — mutually exclusive pill toggle group (GPUI ToggleGroup /
//! Cupertino SegmentedControl / Material SegmentedButton).

extern crate alloc;
use alloc::{boxed::Box, string::String, vec::Vec};
use core::cell::Cell;

use crate::canvas::Paint;
use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx, KeyCode, MouseButton};
use crate::layout::{Constraints, Length, Point, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;
use crate::value::Value;
use crate::widgets::style;

const TRACK_PAD: f32 = 2.0;

/// Horizontal segmented control selecting one option index (`0..options.len()`).
pub struct SegmentedControl {
    focus: Option<crate::FocusHandle>,
    selected: Value<i32>,
    options: Value<Vec<String>>,
    width: Length,
    on_change: Option<Box<dyn Fn(i32)>>,
    hovered: Option<usize>,
    bounds: Cell<Rect>,
    segments: Vec<Rect>,
}

impl SegmentedControl {
    /// A segmented control with `selected` active among `options`.
    pub fn new(selected: impl Into<Value<i32>>, options: impl Into<Value<Vec<String>>>) -> Self {
        Self {
            focus: None,
            selected: selected.into(),
            options: options.into(),
            width: Length::Shrink,
            on_change: None,
            hovered: None,
            bounds: Cell::new(Rect::ZERO),
            segments: Vec::new(),
        }
    }

    /// Width of the control (default: [`Length::Shrink`]).
    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    /// Callback fired with the newly chosen segment index.
    pub fn on_changed(mut self, f: impl Fn(i32) + 'static) -> Self {
        self.on_change = Some(Box::new(f));
        self
    }

    /// Let `handle.focus()` give this control the keyboard focus.
    pub fn focus_handle(mut self, handle: &crate::FocusHandle) -> Self {
        self.focus = Some(handle.clone());
        self
    }

    fn pick(&self, idx: i32) {
        let len = self.options.get().len() as i32;
        if len == 0 {
            return;
        }
        let clamped = idx.clamp(0, len - 1);
        if clamped != *self.selected.get() {
            self.selected.set(clamped);
            if let Some(cb) = &self.on_change {
                cb(clamped);
            }
        }
    }
}

impl Node for SegmentedControl {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let m = cx.theme.metrics();
        let opts = self.options.get();
        let n = opts.len();
        let seg_h = (cx.font.line_height() + m.control_pad_y * 2.0).max(m.control_min_height);
        let max_seg_w = opts
            .iter()
            .map(|o| cx.font.measure(o) + m.control_pad_x * 2.0)
            .fold(44.0f32, f32::max);
        let natural_w = if n == 0 {
            60.0
        } else {
            max_seg_w * n as f32 + TRACK_PAD * 2.0
        };
        let w = self.width.resolve(constraints.max.w, natural_w);
        let size = constraints.constrain(Size::new(w, seg_h + TRACK_PAD * 2.0));
        let b = Rect::from_origin_size(constraints.origin, size);
        self.bounds.set(b);
        self.segments.clear();
        if n > 0 {
            let inner_w = (b.w - TRACK_PAD * 2.0).max(0.0);
            let sw = inner_w / n as f32;
            let sh = (b.h - TRACK_PAD * 2.0).max(0.0);
            for i in 0..n {
                self.segments.push(Rect::new(
                    b.x + TRACK_PAD + i as f32 * sw,
                    b.y + TRACK_PAD,
                    sw,
                    sh,
                ));
            }
        }
        size
    }

    fn bounds(&self) -> Rect {
        self.bounds.get()
    }

    fn translate(&mut self, d: Point) -> bool {
        self.bounds.set(self.bounds.get().offset(d.x, d.y));
        for seg in &mut self.segments {
            *seg = seg.offset(d.x, d.y);
        }
        true
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let b = self.bounds.get();
        let theme = cx.theme;
        let shape = theme.shape();
        let outer_r = shape.control();
        cx.canvas
            .fill_round_rect(b, outer_r, &Paint::from(theme.input_bg()));
        cx.canvas
            .stroke_round_rect(b, outer_r, 1.0, &Paint::from(theme.border()));

        let opts = self.options.get();
        let selected = *self.selected.get();
        let inner_r = crate::canvas::Radii::all((shape.control_radius - 1.0).max(2.0));
        for (i, (label, &seg)) in opts.iter().zip(self.segments.iter()).enumerate() {
            let is_sel = selected == i as i32;
            let fg = if is_sel {
                let accent = theme.accent();
                cx.canvas
                    .fill_round_rect(seg, inner_r, &Paint::from(accent));
                style::text_on(theme, accent)
            } else {
                if self.hovered == Some(i) {
                    cx.canvas
                        .fill_round_rect(seg, inner_r, &Paint::from(theme.button_hovered()));
                }
                theme.text_primary()
            };
            let tx = seg.x + (seg.w - cx.measure(label)) * 0.5;
            let ty = seg.y + (seg.h - cx.line_height()) * 0.5;
            cx.draw_text(Point::new(tx, ty), label, fg);
        }
    }

    fn is_focusable(&self) -> bool {
        true
    }

    fn take_focus_request(&mut self) -> bool {
        self.focus.as_ref().is_some_and(crate::FocusHandle::take)
    }

    fn accessibility(&self, node: &mut crate::access::AccessNode) {
        use crate::access::{AccessNode, AccessRole};
        node.role = Some(AccessRole::Group);
        let opts = self.options.get();
        let sel = *self.selected.get();
        node.parts = opts
            .iter()
            .zip(self.segments.iter())
            .enumerate()
            .map(|(i, (label, &r))| {
                let mut part = AccessNode::new(AccessRole::Button, label.clone());
                part.bounds = r;
                part.selected = Some(sel == i as i32);
                part.clickable = true;
                part
            })
            .collect();
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        let b = self.bounds.get();
        if let Event::Access(crate::access::AccessRequest {
            action: crate::access::AccessAction::Click,
            part: Some(i),
        }) = event
        {
            self.pick(*i as i32);
            cx.repaint(b);
            return true;
        }
        match event {
            Event::MouseMove { pos } => {
                let next = self.segments.iter().position(|r| r.contains(*pos));
                if next != self.hovered {
                    self.hovered = next;
                    cx.repaint(b);
                }
                false
            }
            Event::MousePress {
                pos,
                button: MouseButton::Left,
            }
            | Event::TouchBegin { pos, .. } => {
                if let Some(i) = self.segments.iter().position(|r| r.contains(*pos)) {
                    self.pick(i as i32);
                    cx.repaint(b);
                    return true;
                }
                false
            }
            Event::KeyPress { key, .. } => {
                let len = self.options.get().len() as i32;
                if len == 0 {
                    return false;
                }
                let cur = *self.selected.get();
                let next = match key {
                    KeyCode::Left => Some((cur - 1).rem_euclid(len)),
                    KeyCode::Right => Some((cur + 1).rem_euclid(len)),
                    KeyCode::Home => Some(0),
                    KeyCode::End => Some(len - 1),
                    _ => None,
                };
                if let Some(n) = next {
                    self.pick(n);
                    cx.repaint(b);
                    true
                } else {
                    false
                }
            }
            Event::Blur => {
                if self.hovered.take().is_some() {
                    cx.repaint(b);
                }
                false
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
        let r2 = region.clone();
        handles.push(self.selected.subscribe(move || region.borrow_mut().mark(b)));
        handles.push(
            self.options
                .subscribe(move || r2.borrow_mut().request_layout()),
        );
        handles
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::node::send;
    use crate::signal::Signal;
    use crate::theme::LIGHT_THEME;
    use crate::widgets::style::test_support::paint_node;

    #[test]
    fn segmented_control_switches_via_click_and_arrows() {
        let sel = Signal::new(0);
        let opts = alloc::vec![
            String::from("Day"),
            String::from("Week"),
            String::from("Month")
        ];
        let mut seg = SegmentedControl::new(&sel, opts);
        paint_node(&mut seg, &LIGHT_THEME);
        let third = seg.segments[2];
        assert!(send(
            &mut seg,
            &Event::MousePress {
                pos: Point::new(third.x + 4.0, third.y + 4.0),
                button: MouseButton::Left,
            }
        ));
        assert_eq!(*sel.get(), 2);
        assert!(send(
            &mut seg,
            &Event::KeyPress {
                key: KeyCode::Left,
                modifiers: crate::event::Modifiers::default(),
            }
        ));
        assert_eq!(*sel.get(), 1);
    }
}
