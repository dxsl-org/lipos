// SPDX-License-Identifier: MIT OR Apache-2.0
//! Accordion — vertically stacked disclosure sections.

extern crate alloc;
use alloc::{boxed::Box, string::String, vec::Vec};
use core::cell::Cell;

use crate::canvas::Paint;
use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx, KeyCode, MouseButton};
use crate::layout::{Constraints, Length, Point, Rect, Size};
use crate::node::{translate_children, IntoNode, MeasureOrLayout, Node};
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;
use crate::text::{FontWeight, TextStyle};
use crate::value::Value;
use crate::widgets::icon_draw::paint_chevron;

const PAD_X: f32 = 12.0;
const BODY_PAD: f32 = 10.0;

struct Section {
    title: Value<String>,
    content: Box<dyn Node>,
    header_rect: Rect,
}

/// Stacked disclosure panels where clicking a header expands or collapses its
/// section.
pub struct Accordion {
    focus: Option<crate::FocusHandle>,
    current: Value<i32>,
    sections: Vec<Section>,
    multiple: bool,
    open_mask: u64,
    width: Length,
    on_change: Option<Box<dyn Fn(i32)>>,
    hovered: Option<usize>,
    cursor: usize,
    bounds: Cell<Rect>,
}

impl Accordion {
    /// An empty accordion with `current` section expanded (`-1` for all closed).
    pub fn new(current: impl Into<Value<i32>>) -> Self {
        let current: Value<i32> = current.into();
        let initial = *current.get();
        let open_mask = if initial >= 0 && (initial as u32) < 64 {
            1u64 << (initial as u32)
        } else {
            0
        };
        Self {
            focus: None,
            current,
            sections: Vec::new(),
            multiple: false,
            open_mask,
            width: Length::Fill,
            on_change: None,
            hovered: None,
            cursor: initial.max(0) as usize,
            bounds: Cell::new(Rect::ZERO),
        }
    }

    /// Add a titled disclosure section.
    pub fn section(mut self, title: impl Into<Value<String>>, content: impl IntoNode) -> Self {
        self.sections.push(Section {
            title: title.into(),
            content: content.into_node(),
            header_rect: Rect::ZERO,
        });
        self
    }

    /// Allow multiple sections to remain expanded at the same time.
    pub fn multiple(mut self) -> Self {
        self.multiple = true;
        self
    }

    /// Width of the accordion container (default: [`Length::Fill`]).
    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    /// Callback fired with the section index toggled open (or `-1` if all closed).
    pub fn on_changed(mut self, f: impl Fn(i32) + 'static) -> Self {
        self.on_change = Some(Box::new(f));
        self
    }

    /// Let `handle.focus()` give this accordion the keyboard focus.
    pub fn focus_handle(mut self, handle: &crate::FocusHandle) -> Self {
        self.focus = Some(handle.clone());
        self
    }

    fn is_open(&self, index: usize) -> bool {
        if self.multiple {
            index < 64 && (self.open_mask & (1u64 << index)) != 0
        } else {
            *self.current.get() == index as i32
        }
    }

    fn toggle(&mut self, index: usize, cx: &EventCx<'_>) {
        if index >= self.sections.len() {
            return;
        }
        self.cursor = index;
        let next = if self.multiple {
            if index < 64 {
                self.open_mask ^= 1u64 << index;
            }
            if self.is_open(index) {
                index as i32
            } else {
                (0..self.sections.len())
                    .find(|&i| self.is_open(i))
                    .map_or(-1, |i| i as i32)
            }
        } else if *self.current.get() == index as i32 {
            -1
        } else {
            index as i32
        };
        self.current.set(next);
        cx.relayout();
        if let Some(cb) = &self.on_change {
            cb(next);
        }
    }

    fn title_style() -> TextStyle {
        TextStyle {
            weight: FontWeight::SemiBold,
            ..TextStyle::default()
        }
    }

    fn arrange(
        &mut self,
        constraints: Constraints,
        cx: &mut crate::layout::LayoutCx<'_>,
        place: bool,
    ) -> Size {
        let m = cx.theme.metrics();
        let ts = Self::title_style();
        let o = cx.font.options(&ts);
        let header_h = (cx.font.fonts().line_height(o.font, o.px) + 14.0).max(m.row_height);
        let max_w = if constraints.max.w.is_finite() {
            constraints.max.w
        } else {
            320.0
        };
        let w = self.width.resolve(max_w, max_w.min(320.0));
        let mut y = constraints.origin.y;
        let n = self.sections.len();
        for i in 0..n {
            let open = self.is_open(i);
            if place {
                self.sections[i].header_rect = Rect::new(constraints.origin.x, y, w, header_h);
            }
            y += header_h;
            if open {
                let inner = Constraints::new(
                    Point::new(constraints.origin.x + BODY_PAD, y + BODY_PAD * 0.5),
                    Size::new((w - BODY_PAD * 2.0).max(0.0), f32::INFINITY),
                );
                let s = self.sections[i].content.measure_or_layout(place, inner, cx);
                y += s.h + BODY_PAD;
            }
        }
        let total_h = (y - constraints.origin.y).max(header_h);
        let size = constraints.constrain(Size::new(w, total_h));
        if place {
            self.bounds
                .set(Rect::from_origin_size(constraints.origin, size));
        }
        size
    }
}

impl Node for Accordion {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        self.arrange(constraints, cx, true)
    }

    fn measure(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        self.arrange(constraints, cx, false)
    }

    fn bounds(&self) -> Rect {
        self.bounds.get()
    }

    fn translate(&mut self, d: Point) -> bool {
        self.bounds.set(self.bounds.get().offset(d.x, d.y));
        for sec in &mut self.sections {
            sec.header_rect = sec.header_rect.offset(d.x, d.y);
        }
        translate_children(self, d)
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let b = self.bounds.get();
        let theme = cx.theme;
        let radii = theme.shape().panel();
        cx.canvas
            .fill_round_rect(b, radii, &Paint::from(theme.surface()));

        let ts = Self::title_style();
        let o = cx.font.options(&ts);

        for (i, sec) in self.sections.iter().enumerate() {
            let hdr = sec.header_rect;
            let open = self.is_open(i);
            if i > 0 {
                cx.canvas.draw_line(
                    Point::new(b.x + 1.0, hdr.y),
                    Point::new(b.x + b.w - 1.0, hdr.y),
                    theme.divider(),
                );
            }
            if self.hovered == Some(i) {
                cx.canvas.fill_rect(hdr, theme.button_hovered());
            }
            let title = sec.title.get();
            let run = cx.font.fonts().shape(&title, o.font, o.px);
            cx.draw_run(
                Point::new(hdr.x + PAD_X, hdr.y + (hdr.h - run.line_height) * 0.5),
                &run,
                theme.text_primary(),
            );
            let chev = Rect::new(
                hdr.x + hdr.w - PAD_X - 14.0,
                hdr.y + (hdr.h - 14.0) * 0.5,
                14.0,
                14.0,
            );
            paint_chevron(cx.canvas, chev, open, theme.text_secondary());
            if open {
                sec.content.paint(cx);
            }
        }

        cx.canvas
            .stroke_round_rect(b, radii, 1.0, &Paint::from(theme.border()));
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
        node.parts = self
            .sections
            .iter()
            .enumerate()
            .map(|(i, sec)| {
                let mut part = AccessNode::new(AccessRole::Button, sec.title.get().clone());
                part.bounds = sec.header_rect;
                part.expanded = Some(self.is_open(i));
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
            self.toggle(*i, cx);
            return true;
        }
        match event {
            Event::MouseMove { pos } => {
                let next = self
                    .sections
                    .iter()
                    .position(|s| s.header_rect.contains(*pos));
                if next != self.hovered {
                    self.hovered = next;
                    cx.repaint(b);
                }
                for i in 0..self.sections.len() {
                    if self.is_open(i) {
                        self.sections[i].content.event(event, cx);
                    }
                }
                false
            }
            Event::MousePress {
                pos,
                button: MouseButton::Left,
            }
            | Event::TouchBegin { pos, .. } => {
                if let Some(i) = self
                    .sections
                    .iter()
                    .position(|s| s.header_rect.contains(*pos))
                {
                    self.toggle(i, cx);
                    return true;
                }
                for i in 0..self.sections.len() {
                    if self.is_open(i) && self.sections[i].content.event(event, cx) {
                        return true;
                    }
                }
                false
            }
            Event::KeyPress { key, .. } => {
                let n = self.sections.len();
                if n == 0 {
                    return false;
                }
                match key {
                    KeyCode::Down => {
                        self.cursor = (self.cursor + 1) % n;
                        cx.repaint(b);
                        true
                    }
                    KeyCode::Up => {
                        self.cursor = (self.cursor + n - 1) % n;
                        cx.repaint(b);
                        true
                    }
                    KeyCode::Home => {
                        self.cursor = 0;
                        cx.repaint(b);
                        true
                    }
                    KeyCode::End => {
                        self.cursor = n - 1;
                        cx.repaint(b);
                        true
                    }
                    KeyCode::Enter | KeyCode::Space => {
                        let idx = self.cursor;
                        self.toggle(idx, cx);
                        true
                    }
                    _ => false,
                }
            }
            Event::Blur => {
                if self.hovered.take().is_some() {
                    cx.repaint(b);
                }
                false
            }
            _ => {
                for i in 0..self.sections.len() {
                    if self.is_open(i) && self.sections[i].content.event(event, cx) {
                        return true;
                    }
                }
                false
            }
        }
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let mut handles = self
            .focus
            .as_ref()
            .map_or_else(Vec::new, |f| f.watch(&region));
        let r_cur = region.clone();
        handles.push(
            self.current
                .subscribe(move || r_cur.borrow_mut().request_layout()),
        );
        for sec in &self.sections {
            let r = region.clone();
            handles.push(sec.title.subscribe(move || r.borrow_mut().request_layout()));
        }
        handles
    }

    fn child_count(&self) -> usize {
        self.sections.len()
    }

    fn child(&self, index: usize) -> Option<&dyn Node> {
        self.is_open(index)
            .then(|| self.sections.get(index).map(|s| &*s.content))
            .flatten()
    }

    fn child_mut(&mut self, index: usize) -> Option<&mut dyn Node> {
        if !self.is_open(index) {
            return None;
        }
        self.sections.get_mut(index).map(|s| &mut *s.content)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signal::Signal;
    use crate::testing::Harness;
    use crate::widgets::Text;

    #[test]
    fn accordion_expands_and_switches_sections() {
        let cur = Signal::new(0);
        let mut h = Harness::new(
            Accordion::new(&cur)
                .section("First", Text::new("Body 1"))
                .section("Second", Text::new("Body 2")),
            (260, 200),
        );
        let first = h.frame();
        assert_eq!(*cur.get(), 0);
        // Click header of First to collapse it
        h.click(20.0, 14.0);
        assert_eq!(*cur.get(), -1);
        let collapsed = h.frame();
        assert_ne!(first, collapsed);
    }
}
