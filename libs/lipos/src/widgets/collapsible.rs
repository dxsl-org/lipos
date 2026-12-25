// SPDX-License-Identifier: MIT OR Apache-2.0
//! Collapsible — a single expandable/collapsible disclosure section.

extern crate alloc;
use alloc::{boxed::Box, string::String, vec::Vec};
use core::cell::Cell;

use crate::canvas::Paint;
use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx, KeyCode, MouseButton};
use crate::layout::{Constraints, Point, Rect, Size};
use crate::node::{translate_children, IntoNode, MeasureOrLayout, Node};
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;
use crate::text::{FontWeight, TextStyle};
use crate::value::Value;
use crate::widgets::icon_draw::paint_chevron;

const PAD_X: f32 = 10.0;
const BODY_PAD: f32 = 10.0;

/// Disclosure container with a clickable header that expands or collapses `child`.
pub struct Collapsible {
    focus: Option<crate::FocusHandle>,
    title: Value<String>,
    open: Value<bool>,
    child: Box<dyn Node>,
    on_toggle: Option<Box<dyn Fn(bool)>>,
    hovered: bool,
    bounds: Cell<Rect>,
    header_rect: Cell<Rect>,
}

impl Collapsible {
    /// A collapsible section titled `title` around `child` (starts closed unless
    /// [`open`](Self::open) is set).
    pub fn new(title: impl Into<Value<String>>, child: impl IntoNode) -> Self {
        Self {
            focus: None,
            title: title.into(),
            open: Value::constant(false),
            child: child.into_node(),
            on_toggle: None,
            hovered: false,
            bounds: Cell::new(Rect::ZERO),
            header_rect: Cell::new(Rect::ZERO),
        }
    }

    /// Expanded state (`true`: open, `false`: collapsed).
    pub fn open(mut self, open: impl Into<Value<bool>>) -> Self {
        self.open = open.into();
        self
    }

    /// Callback fired with the new open state when toggled.
    pub fn on_toggled(mut self, f: impl Fn(bool) + 'static) -> Self {
        self.on_toggle = Some(Box::new(f));
        self
    }

    /// Let `handle.focus()` give this section's header the keyboard focus.
    pub fn focus_handle(mut self, handle: &crate::FocusHandle) -> Self {
        self.focus = Some(handle.clone());
        self
    }

    fn toggle(&self, cx: &EventCx<'_>) {
        let next = !*self.open.get();
        self.open.set(next);
        cx.relayout();
        if let Some(cb) = &self.on_toggle {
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
        let fonts = cx.font.fonts();
        let title_w = fonts.measure(&self.title.get(), o.font, o.px);
        let header_h = (fonts.line_height(o.font, o.px) + 12.0).max(m.row_height);
        let header_w = PAD_X * 2.0 + 16.0 + 6.0 + title_w;

        let open = *self.open.get();
        let max_w = if constraints.max.w.is_finite() {
            constraints.max.w
        } else {
            header_w
        };
        let (body_w, body_h) = if open {
            let inner = Constraints::new(
                Point::new(
                    constraints.origin.x + BODY_PAD,
                    constraints.origin.y + header_h + BODY_PAD * 0.5,
                ),
                Size::new(
                    (max_w - BODY_PAD * 2.0).max(0.0),
                    (constraints.max.h - header_h - BODY_PAD).max(0.0),
                ),
            );
            let s = self.child.measure_or_layout(place, inner, cx);
            (s.w + BODY_PAD * 2.0, s.h + BODY_PAD)
        } else {
            (0.0, 0.0)
        };
        let w = if constraints.max.w.is_finite() {
            constraints.max.w
        } else {
            header_w.max(body_w)
        };
        let size = constraints.constrain(Size::new(w, header_h + body_h));
        if place {
            self.bounds
                .set(Rect::from_origin_size(constraints.origin, size));
            self.header_rect.set(Rect::new(
                constraints.origin.x,
                constraints.origin.y,
                size.w,
                header_h,
            ));
        }
        size
    }
}

impl Node for Collapsible {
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
        self.header_rect
            .set(self.header_rect.get().offset(d.x, d.y));
        translate_children(self, d)
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let b = self.bounds.get();
        let hdr = self.header_rect.get();
        let theme = cx.theme;
        let open = *self.open.get();
        let radii = theme.shape().panel();

        cx.canvas
            .fill_round_rect(b, radii, &Paint::from(theme.surface()));
        if self.hovered {
            cx.canvas
                .fill_round_rect(hdr, radii, &Paint::from(theme.button_hovered()));
        }
        cx.canvas
            .stroke_round_rect(b, radii, 1.0, &Paint::from(theme.border()));

        let chev = Rect::new(hdr.x + PAD_X, hdr.y + (hdr.h - 14.0) * 0.5, 14.0, 14.0);
        paint_chevron(cx.canvas, chev, open, theme.text_secondary());

        let ts = Self::title_style();
        let o = cx.font.options(&ts);
        let run = cx.font.fonts().shape(&self.title.get(), o.font, o.px);
        cx.draw_run(
            Point::new(
                hdr.x + PAD_X + 20.0,
                hdr.y + (hdr.h - run.line_height) * 0.5,
            ),
            &run,
            theme.text_primary(),
        );

        if open {
            cx.canvas.draw_line(
                Point::new(b.x + 1.0, hdr.y + hdr.h),
                Point::new(b.x + b.w - 1.0, hdr.y + hdr.h),
                theme.divider(),
            );
            self.child.paint(cx);
        }
    }

    fn is_focusable(&self) -> bool {
        true
    }

    fn take_focus_request(&mut self) -> bool {
        self.focus.as_ref().is_some_and(crate::FocusHandle::take)
    }

    fn accessibility(&self, node: &mut crate::access::AccessNode) {
        node.role = Some(crate::access::AccessRole::Button);
        node.label.clone_from(&self.title.get());
        node.expanded = Some(*self.open.get());
        node.clickable = true;
    }

    fn activate(&mut self, cx: &EventCx<'_>) -> bool {
        self.toggle(cx);
        true
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        let hdr = self.header_rect.get();
        match event {
            Event::MouseMove { pos } => {
                let h = hdr.contains(*pos);
                if h != self.hovered {
                    self.hovered = h;
                    cx.repaint(hdr);
                }
                if *self.open.get() {
                    self.child.event(event, cx);
                }
                false
            }
            Event::MousePress {
                pos,
                button: MouseButton::Left,
            }
            | Event::TouchBegin { pos, .. }
                if hdr.contains(*pos) =>
            {
                self.toggle(cx);
                true
            }
            Event::KeyPress {
                key: KeyCode::Space | KeyCode::Enter,
                ..
            } => {
                self.toggle(cx);
                true
            }
            Event::Blur => {
                if self.hovered {
                    self.hovered = false;
                    cx.repaint(hdr);
                }
                false
            }
            _ => {
                if *self.open.get() {
                    self.child.event(event, cx)
                } else {
                    false
                }
            }
        }
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let mut handles = self
            .focus
            .as_ref()
            .map_or_else(Vec::new, |f| f.watch(&region));
        let r2 = region.clone();
        handles.push(
            self.open
                .subscribe(move || region.borrow_mut().request_layout()),
        );
        handles.push(
            self.title
                .subscribe(move || r2.borrow_mut().request_layout()),
        );
        handles
    }

    fn child_count(&self) -> usize {
        1
    }

    fn child(&self, index: usize) -> Option<&dyn Node> {
        (*self.open.get() && index == 0).then_some(&*self.child)
    }

    fn child_mut(&mut self, index: usize) -> Option<&mut dyn Node> {
        (*self.open.get() && index == 0).then_some(&mut *self.child)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signal::Signal;
    use crate::testing::Harness;
    use crate::widgets::Text;

    #[test]
    fn collapsible_toggles_open_and_relayouts() {
        let open = Signal::new(false);
        let mut h = Harness::new(
            Collapsible::new("Details", Text::new("Hidden body")).open(&open),
            (220, 120),
        );
        let closed = h.frame();
        assert!(!*open.get());
        h.click(20.0, 14.0);
        assert!(*open.get());
        let expanded = h.frame();
        assert_ne!(closed, expanded);
    }
}
