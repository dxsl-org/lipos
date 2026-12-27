// SPDX-License-Identifier: MIT OR Apache-2.0
//! Pagination — 1-based page bar with previous/next controls and ellipsis windowing.

extern crate alloc;
use alloc::{boxed::Box, format, string::String, vec::Vec};
use core::cell::Cell;

use crate::canvas::Paint;
use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx, KeyCode, MouseButton};
use crate::layout::{Constraints, Point, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;
use crate::value::Value;
use crate::widgets::style;

const BTN_SIZE: f32 = 30.0;
const GAP: f32 = 4.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum SlotKind {
    Prev,
    Page(i32),
    Ellipsis,
    Next,
}

fn build_slots(page: i32, total: i32) -> Vec<SlotKind> {
    let total = total.max(1);
    let page = page.clamp(1, total);
    let mut out = Vec::with_capacity(11);
    out.push(SlotKind::Prev);
    if total <= 7 {
        for p in 1..=total {
            out.push(SlotKind::Page(p));
        }
    } else {
        out.push(SlotKind::Page(1));
        if page > 3 {
            out.push(SlotKind::Ellipsis);
        }
        let lo = (page - 1).max(2);
        let hi = (page + 1).min(total - 1);
        for p in lo..=hi {
            out.push(SlotKind::Page(p));
        }
        if page < total - 2 {
            out.push(SlotKind::Ellipsis);
        }
        out.push(SlotKind::Page(total));
    }
    out.push(SlotKind::Next);
    out
}

/// Page navigation bar (`page` in `1..=total_pages`).
pub struct Pagination {
    focus: Option<crate::FocusHandle>,
    page: Value<i32>,
    total_pages: Value<i32>,
    on_change: Option<Box<dyn Fn(i32)>>,
    hovered: Option<usize>,
    bounds: Cell<Rect>,
    slots: Vec<(SlotKind, Rect)>,
}

impl Pagination {
    /// A pagination control showing `page` of `total_pages` (1-based).
    pub fn new(page: impl Into<Value<i32>>, total_pages: impl Into<Value<i32>>) -> Self {
        Self {
            focus: None,
            page: page.into(),
            total_pages: total_pages.into(),
            on_change: None,
            hovered: None,
            bounds: Cell::new(Rect::ZERO),
            slots: Vec::new(),
        }
    }

    /// Callback fired with the newly chosen 1-based page number.
    pub fn on_changed(mut self, f: impl Fn(i32) + 'static) -> Self {
        self.on_change = Some(Box::new(f));
        self
    }

    /// Let `handle.focus()` give this pagination bar the keyboard focus.
    pub fn focus_handle(mut self, handle: &crate::FocusHandle) -> Self {
        self.focus = Some(handle.clone());
        self
    }

    fn go_to(&self, target: i32) {
        let total = (*self.total_pages.get()).max(1);
        let clamped = target.clamp(1, total);
        if clamped != *self.page.get() {
            self.page.set(clamped);
            if let Some(cb) = &self.on_change {
                cb(clamped);
            }
        }
    }
}

impl Node for Pagination {
    fn layout(&mut self, constraints: Constraints, _cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let total = (*self.total_pages.get()).max(1);
        let page = (*self.page.get()).clamp(1, total);
        let kinds = build_slots(page, total);
        self.slots.clear();
        let mut x = constraints.origin.x;
        for (i, kind) in kinds.into_iter().enumerate() {
            if i > 0 {
                x += GAP;
            }
            let r = Rect::new(x, constraints.origin.y, BTN_SIZE, BTN_SIZE);
            self.slots.push((kind, r));
            x += BTN_SIZE;
        }
        let w = (x - constraints.origin.x).max(BTN_SIZE);
        let size = constraints.constrain(Size::new(w, BTN_SIZE));
        self.bounds
            .set(Rect::from_origin_size(constraints.origin, size));
        size
    }

    fn bounds(&self) -> Rect {
        self.bounds.get()
    }

    fn translate(&mut self, d: Point) -> bool {
        self.bounds.set(self.bounds.get().offset(d.x, d.y));
        for (_, r) in &mut self.slots {
            *r = r.offset(d.x, d.y);
        }
        true
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let theme = cx.theme;
        let radii = theme.shape().control();
        let total = (*self.total_pages.get()).max(1);
        let page = (*self.page.get()).clamp(1, total);

        for (i, &(kind, r)) in self.slots.iter().enumerate() {
            let (label, active, disabled) = match kind {
                SlotKind::Prev => (String::from("‹"), false, page <= 1),
                SlotKind::Next => (String::from("›"), false, page >= total),
                SlotKind::Ellipsis => (String::from("…"), false, true),
                SlotKind::Page(p) => (format!("{p}"), p == page, false),
            };
            let fg = if kind == SlotKind::Ellipsis {
                theme.text_secondary()
            } else if active {
                let accent = theme.accent();
                cx.canvas.fill_round_rect(r, radii, &Paint::from(accent));
                style::text_on(theme, accent)
            } else {
                let bg = if disabled {
                    theme.surface()
                } else if self.hovered == Some(i) {
                    theme.button_hovered()
                } else {
                    theme.button_normal()
                };
                cx.canvas.fill_round_rect(r, radii, &Paint::from(bg));
                cx.canvas
                    .stroke_round_rect(r, radii, 1.0, &Paint::from(theme.border()));
                if disabled {
                    theme.text_secondary().with_alpha(120)
                } else {
                    theme.text_primary()
                }
            };
            let tx = r.x + (r.w - cx.measure(&label)) * 0.5;
            let ty = r.y + (r.h - cx.line_height()) * 0.5;
            cx.draw_text(Point::new(tx, ty), &label, fg);
        }
    }

    fn is_focusable(&self) -> bool {
        true
    }

    fn take_focus_request(&mut self) -> bool {
        self.focus.as_ref().is_some_and(crate::FocusHandle::take)
    }

    fn accessibility(&self, node: &mut crate::access::AccessNode) {
        node.role = Some(crate::access::AccessRole::Group);
        node.value = Some(format!(
            "Page {} of {}",
            *self.page.get(),
            (*self.total_pages.get()).max(1)
        ));
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        let b = self.bounds.get();
        let total = (*self.total_pages.get()).max(1);
        let page = (*self.page.get()).clamp(1, total);
        match event {
            Event::MouseMove { pos } => {
                let next = self.slots.iter().position(|(_, r)| r.contains(*pos));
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
                if let Some((kind, _)) = self.slots.iter().find(|(_, r)| r.contains(*pos)) {
                    match *kind {
                        SlotKind::Prev if page > 1 => {
                            self.go_to(page - 1);
                            cx.relayout();
                        }
                        SlotKind::Next if page < total => {
                            self.go_to(page + 1);
                            cx.relayout();
                        }
                        SlotKind::Page(p) => {
                            self.go_to(p);
                            cx.relayout();
                        }
                        _ => {}
                    }
                    return true;
                }
                false
            }
            Event::KeyPress { key, .. } => {
                let next = match key {
                    KeyCode::Left => Some(page - 1),
                    KeyCode::Right => Some(page + 1),
                    KeyCode::Home => Some(1),
                    KeyCode::End => Some(total),
                    _ => None,
                };
                if let Some(target) = next {
                    self.go_to(target);
                    cx.relayout();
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
        let r2 = region.clone();
        handles.push(
            self.page
                .subscribe(move || region.borrow_mut().request_layout()),
        );
        handles.push(
            self.total_pages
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
    fn pagination_steps_and_elides_large_page_counts() {
        let slots = build_slots(5, 12);
        assert!(slots.contains(&SlotKind::Ellipsis));

        let page = Signal::new(1);
        let mut pg = Pagination::new(&page, 10);
        paint_node(&mut pg, &LIGHT_THEME);
        assert!(send(
            &mut pg,
            &Event::KeyPress {
                key: KeyCode::Right,
                modifiers: crate::event::Modifiers::default(),
            }
        ));
        assert_eq!(*page.get(), 2);
        assert!(send(
            &mut pg,
            &Event::KeyPress {
                key: KeyCode::End,
                modifiers: crate::event::Modifiers::default(),
            }
        ));
        assert_eq!(*page.get(), 10);
    }
}
