// SPDX-License-Identifier: MIT OR Apache-2.0
//! `Modal` — declarative modal container wrapping any widget tree (`IntoNode`)
//! over a dimmed scrim, with focus trapping, nested stacking, optional top
//! offset, and close-lock (`dismissible` / `on_close_requested`).

extern crate alloc;
use alloc::{boxed::Box, vec::Vec};
use core::cell::Cell;

use crate::canvas::{Color, Paint};
use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx, KeyCode, MouseButton};
use crate::layout::{Constraints, LayoutCx, Length, Point, Rect, Size};
use crate::node::{translate_children, IntoNode, MeasureOrLayout, Node};
use crate::render_ctx::RenderCtx;
use crate::signal::{Signal, SubscriptionHandle};
use crate::theme::Elevation;
use crate::value::Value;

/// Wrapper around the background body keeping reactive subscriptions alive
/// while preventing keyboard focus traversal from reaching behind an open modal.
struct ModalBody {
    inner: Box<dyn Node>,
    open: Signal<bool>,
}

impl Node for ModalBody {
    fn layout(&mut self, constraints: Constraints, cx: &mut LayoutCx<'_>) -> Size {
        self.inner.layout(constraints, cx)
    }

    fn measure(&mut self, constraints: Constraints, cx: &mut LayoutCx<'_>) -> Size {
        self.inner.measure(constraints, cx)
    }

    fn bounds(&self) -> Rect {
        self.inner.bounds()
    }

    fn translate(&mut self, d: Point) -> bool {
        self.inner.translate(d)
    }

    fn paint_overflow(&self) -> f32 {
        self.inner.paint_overflow()
    }

    fn paints_over_children(&self) -> bool {
        self.inner.paints_over_children()
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        self.inner.paint(cx);
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        self.inner.event(event, cx)
    }

    fn children_focusable(&self) -> bool {
        !*self.open.get()
    }

    fn child_count(&self) -> usize {
        1
    }

    fn child(&self, index: usize) -> Option<&dyn Node> {
        (index == 0).then_some(&*self.inner)
    }

    fn child_mut(&mut self, index: usize) -> Option<&mut dyn Node> {
        (index == 0).then_some(&mut *self.inner)
    }
}

/// Hosts `body` and shows an arbitrary custom `dialog` widget tree over a
/// dimmed backdrop when [`open`](Self::open) is `true`.
///
/// Supports nested modals (Escape closes the innermost open modal first) and
/// close-locking via [`dismissible`](Self::dismissible) +
/// [`on_close_requested`](Self::on_close_requested) (preventing forced closes
/// while saving or when a form has unsaved edits).
pub struct Modal {
    body: ModalBody,
    dialog: Box<dyn Node>,
    open: Value<bool>,
    dismissible: Value<bool>,
    close_on_backdrop: Value<bool>,
    dialog_width: Option<Length>,
    dialog_height: Option<Length>,
    max_width: f32,
    max_height: f32,
    top_offset: Option<Value<f32>>,
    on_close: Option<Box<dyn Fn()>>,
    on_close_requested: Option<Box<dyn Fn()>>,
    bounds: Cell<Rect>,
    dialog_rect: Cell<Rect>,
}

impl Modal {
    /// Wrap `body` with a modal `dialog` tree (starts closed until
    /// [`open`](Self::open) is `true`).
    pub fn new(body: impl IntoNode, dialog: impl IntoNode) -> Self {
        let open = Value::constant(false);
        Self {
            body: ModalBody {
                inner: body.into_node(),
                open: Signal::clone(&open),
            },
            dialog: dialog.into_node(),
            open,
            dismissible: Value::constant(true),
            close_on_backdrop: Value::constant(true),
            dialog_width: None,
            dialog_height: None,
            max_width: 820.0,
            max_height: 640.0,
            top_offset: None,
            on_close: None,
            on_close_requested: None,
            bounds: Cell::new(Rect::ZERO),
            dialog_rect: Cell::new(Rect::ZERO),
        }
    }

    /// Whether the modal is shown.
    pub fn open(mut self, open: impl Into<Value<bool>>) -> Self {
        self.open = open.into();
        self.body.open = Signal::clone(&self.open);
        self
    }

    /// Whether Escape / backdrop clicks may close this modal immediately
    /// (default: `true`). When `false`, those gestures fire
    /// [`on_close_requested`](Self::on_close_requested) without closing `open`.
    pub fn dismissible(mut self, on: impl Into<Value<bool>>) -> Self {
        self.dismissible = on.into();
        self
    }

    /// Whether clicking the dimmed backdrop outside `dialog` requests closing
    /// (default: `true`).
    pub fn close_on_backdrop(mut self, on: impl Into<Value<bool>>) -> Self {
        self.close_on_backdrop = on.into();
        self
    }

    /// Explicit width of the dialog container (default: fits `dialog` up to
    /// `max_width` and 95% of viewport width).
    pub fn dialog_width(mut self, width: impl Into<Length>) -> Self {
        self.dialog_width = Some(width.into());
        self
    }

    /// Explicit height of the dialog container (default: fits `dialog` up to
    /// `max_height` and 95% of viewport height).
    pub fn dialog_height(mut self, height: impl Into<Length>) -> Self {
        self.dialog_height = Some(height.into());
        self
    }

    /// Maximum width in logical pixels (default: `820.0`).
    pub fn max_width(mut self, px: f32) -> Self {
        self.max_width = px.max(120.0);
        self
    }

    /// Maximum height in logical pixels (default: `640.0`).
    pub fn max_height(mut self, px: f32) -> Self {
        self.max_height = px.max(80.0);
        self
    }

    /// Place the dialog at `px` from the top edge instead of vertically centered
    /// (e.g. a top-anchored command palette).
    pub fn top_offset(mut self, px: impl Into<Value<f32>>) -> Self {
        self.top_offset = Some(px.into());
        self
    }

    /// Fired after the modal closes via Escape or backdrop click.
    pub fn on_closed(mut self, f: impl Fn() + 'static) -> Self {
        self.on_close = Some(Box::new(f));
        self
    }

    /// Fired when Escape or backdrop click requests closing while
    /// [`dismissible`](Self::dismissible) is `false` (or before closing).
    pub fn on_close_requested(mut self, f: impl Fn() + 'static) -> Self {
        self.on_close_requested = Some(Box::new(f));
        self
    }

    fn request_dismiss(&self, cx: &EventCx<'_>) {
        if !*self.open.get() {
            return;
        }
        if let Some(cb) = &self.on_close_requested {
            cb();
        }
        if *self.dismissible.get() {
            self.open.set(false);
            cx.relayout();
            if let Some(cb) = &self.on_close {
                cb();
            }
        }
    }
}

impl Node for Modal {
    fn layout(&mut self, constraints: Constraints, cx: &mut LayoutCx<'_>) -> Size {
        let body_size = self.body.layout(constraints, cx);
        let b = Rect::from_origin_size(constraints.origin, body_size);
        self.bounds.set(b);

        if *self.open.get() {
            let cap_w = (b.w * 0.95).min(self.max_width).max(0.0);
            let cap_h = (b.h * 0.95).min(self.max_height).max(0.0);
            let measured = self
                .dialog
                .measure(Constraints::new(Point::ZERO, Size::new(cap_w, cap_h)), cx);
            let w = self
                .dialog_width
                .map_or(measured.w, |l| l.resolve(cap_w, measured.w))
                .min(cap_w);
            let h = self
                .dialog_height
                .map_or(measured.h, |l| l.resolve(cap_h, measured.h))
                .min(cap_h);
            let x = b.x + (b.w - w) * 0.5;
            let y = match &self.top_offset {
                Some(off) => b.y + (*off.get()).clamp(0.0, (b.h - h).max(0.0)),
                None => b.y + (b.h - h) * 0.5,
            };
            let dr = Rect::new(x, y, w, h);
            self.dialog_rect.set(dr);
            let mut dc = Constraints::new(Point::new(dr.x, dr.y), Size::new(dr.w, dr.h));
            dc.min = Size::new(dr.w, dr.h);
            self.dialog.measure_or_layout(true, dc, cx);
        } else {
            self.dialog_rect.set(Rect::ZERO);
        }
        body_size
    }

    fn measure(&mut self, constraints: Constraints, cx: &mut LayoutCx<'_>) -> Size {
        self.body.measure(constraints, cx)
    }

    fn bounds(&self) -> Rect {
        self.bounds.get()
    }

    fn translate(&mut self, d: Point) -> bool {
        self.bounds.set(self.bounds.get().offset(d.x, d.y));
        self.dialog_rect
            .set(self.dialog_rect.get().offset(d.x, d.y));
        translate_children(self, d)
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        self.body.paint(cx);
        if !*self.open.get() {
            return;
        }
        let b = self.bounds.get();
        let dr = self.dialog_rect.get();
        let theme = cx.theme;
        let radii = theme.shape().panel();

        cx.canvas.push_clip(b, crate::canvas::Radii::ZERO);
        cx.canvas.fill_rect(b, Color::rgba(0, 0, 0, 140));
        crate::theme::draw_elevation(cx, Elevation::Dialog, dr, radii);
        cx.canvas
            .fill_round_rect(dr, radii, &Paint::from(theme.surface()));
        cx.canvas.push_clip(dr, radii);
        self.dialog.paint(cx);
        cx.canvas.pop_clip();
        cx.canvas
            .stroke_round_rect(dr, radii, 1.0, &Paint::from(theme.border()));
        cx.canvas.pop_clip();
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        if !*self.open.get() {
            return self.body.event(event, cx);
        }
        let b = self.bounds.get();
        let dr = self.dialog_rect.get();
        match event {
            Event::MousePress {
                pos,
                button: MouseButton::Left,
            }
            | Event::TouchBegin { pos, .. }
                if b.contains(*pos) =>
            {
                if !dr.contains(*pos) {
                    if *self.close_on_backdrop.get() {
                        self.request_dismiss(cx);
                    }
                    return true;
                }
                self.dialog.event(event, cx);
                true
            }
            Event::KeyPress {
                key: KeyCode::Escape,
                ..
            } => {
                if self.dialog.event(event, cx) {
                    return true;
                }
                self.request_dismiss(cx);
                true
            }
            _ => {
                self.dialog.event(event, cx);
                // Block pointer/wheel events from reaching the background while modal is open.
                matches!(
                    event,
                    Event::MousePress { .. }
                        | Event::MouseRelease { .. }
                        | Event::Scroll { .. }
                        | Event::DoubleClick { .. }
                        | Event::TripleClick { .. }
                )
            }
        }
    }

    fn is_focusable(&self) -> bool {
        *self.open.get()
    }

    fn draws_focus_ring(&self) -> bool {
        false
    }

    fn unhandled_key(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        if *self.open.get()
            && matches!(
                event,
                Event::KeyPress {
                    key: KeyCode::Escape,
                    ..
                }
            )
        {
            self.request_dismiss(cx);
            return true;
        }
        false
    }

    fn accessibility(&self, node: &mut crate::access::AccessNode) {
        if *self.open.get() {
            node.role = Some(crate::access::AccessRole::Dialog);
            node.modal = true;
        }
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let r1 = region.clone();
        let r2 = region.clone();
        let r3 = region.clone();
        let mut handles = alloc::vec![
            self.open
                .subscribe(move || r1.borrow_mut().request_layout()),
            self.dismissible
                .subscribe(move || r2.borrow_mut().request_layout()),
            self.close_on_backdrop
                .subscribe(move || r3.borrow_mut().request_layout()),
        ];
        if let Some(top) = &self.top_offset {
            handles.push(top.subscribe(move || region.borrow_mut().request_layout()));
        }
        handles
    }

    fn child_count(&self) -> usize {
        2
    }

    fn child(&self, index: usize) -> Option<&dyn Node> {
        match index {
            0 => Some(&self.body),
            1 if *self.open.get() => Some(&*self.dialog),
            _ => None,
        }
    }

    fn child_mut(&mut self, index: usize) -> Option<&mut dyn Node> {
        match index {
            0 => Some(&mut self.body),
            1 if *self.open.get() => Some(&mut *self.dialog),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Harness;
    use crate::widgets::{Button, Space, Text};
    use alloc::rc::Rc;

    #[test]
    fn modal_locks_escape_and_backdrop_when_not_dismissible() {
        let open = Signal::new(true);
        let dismissible = Signal::new(false);
        let requests = Rc::new(Cell::new(0u32));
        let req = requests.clone();
        let modal = Modal::new(Space::new(400.0, 300.0), Button::new("Save"))
            .dialog_width(120.0)
            .open(&open)
            .dismissible(&dismissible)
            .on_close_requested(move || req.set(req.get() + 1));

        let mut h = Harness::new(modal, (400, 300));
        h.frame();
        // Focus button inside modal and press Escape: stays open, fires on_close_requested.
        h.press(KeyCode::Tab);
        h.press(KeyCode::Escape);
        assert!(*open.get());
        assert_eq!(requests.get(), 1);

        // Backdrop click outside centered dialog also blocked while dismissible == false.
        h.click(5.0, 5.0);
        assert!(*open.get());
        assert_eq!(requests.get(), 2);

        // Once dismissible turns true, Escape closes the modal.
        dismissible.set(true);
        h.frame();
        h.press(KeyCode::Escape);
        assert!(!*open.get());
    }

    #[test]
    fn nested_modals_close_inner_first_on_escape() {
        let outer_open = Signal::new(true);
        let inner_open = Signal::new(true);
        let inner = Modal::new(Button::new("OuterBtn"), Button::new("InnerBtn")).open(&inner_open);
        let outer = Modal::new(Space::new(400.0, 300.0), inner).open(&outer_open);

        let mut h = Harness::new(outer, (400, 300));
        h.frame();
        h.press(KeyCode::Tab);
        h.press(KeyCode::Escape);
        assert!(!*inner_open.get(), "inner modal closes first");
        assert!(*outer_open.get(), "outer modal remains open");

        h.frame();
        h.press(KeyCode::Tab);
        h.press(KeyCode::Escape);
        assert!(!*outer_open.get(), "second Escape closes outer modal");
    }

    #[test]
    fn push_modal_guarded_blocks_app_escape_when_guard_returns_false() {
        let allow = Rc::new(Cell::new(false));
        let guard = allow.clone();
        let mut h = Harness::new(Text::new("base"), (200, 120));
        h.app()
            .push_modal_guarded(Text::new("locked"), move || guard.get());
        h.frame();
        h.press(KeyCode::Escape);
        assert!(h.app().back_requested());
        allow.set(true);
        h.press(KeyCode::Escape);
        assert!(
            !h.app().back_requested(),
            "overlay popped once guard allowed"
        );
    }
}
