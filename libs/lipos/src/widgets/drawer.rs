// SPDX-License-Identifier: MIT OR Apache-2.0
//! Drawer — edge-anchored slide-over sheet panel with translucent scrim (GPUI Sheet).

extern crate alloc;
use alloc::{boxed::Box, string::String, vec::Vec};
use core::cell::Cell;

use crate::canvas::{Color, Paint, Radii};
use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx, KeyCode, MouseButton};
use crate::layout::{Constraints, Point, Rect, Size};
use crate::node::{translate_children, IntoNode, MeasureOrLayout, Node};
use crate::render_ctx::RenderCtx;
use crate::signal::{Signal, SubscriptionHandle};
use crate::text::{FontWeight, TextStyle};
use crate::theme::Elevation;
use crate::value::Value;
use crate::widgets::icon_draw::paint_close_x;

const HEADER_H: f32 = 40.0;
const PAD: f32 = 12.0;
const CLOSE_D: f32 = 24.0;

/// Edge of the container to which a [`Drawer`] attaches.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DrawerSide {
    /// Anchored to the right edge.
    #[default]
    Right,
    /// Anchored to the left edge.
    Left,
    /// Anchored to the bottom edge.
    Bottom,
    /// Anchored to the top edge.
    Top,
}

/// Wrapper around the drawer's background `body` that keeps its reactive signal
/// subscriptions alive behind the translucent scrim while preventing keyboard
/// focus traversal and focus hit-testing from leaking behind an open sheet.
struct DrawerBody {
    inner: Box<dyn Node>,
    open: Signal<bool>,
}

impl Node for DrawerBody {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        self.inner.layout(constraints, cx)
    }

    fn measure(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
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

/// Container hosting main `body` content and an edge-anchored overlay `panel`
/// (sheet) toggled by [`open`](Self::open).
///
/// Clicking the scrim outside the sheet, clicking the header close button, or
/// pressing Escape closes the sheet and fires [`on_closed`](Self::on_closed).
pub struct Drawer {
    body: DrawerBody,
    panel: Box<dyn Node>,
    open: Value<bool>,
    side: DrawerSide,
    size: f32,
    title: Value<String>,
    chromeless: Value<bool>,
    on_close: Option<Box<dyn Fn()>>,
    close_hovered: bool,
    bounds: Cell<Rect>,
    panel_rect: Cell<Rect>,
    close_rect: Cell<Rect>,
}

impl Drawer {
    /// Wrap `body` with a slide-over sheet `panel` (starts closed unless
    /// [`open`](Self::open) is set).
    pub fn new(body: impl IntoNode, panel: impl IntoNode) -> Self {
        let open = Value::constant(false);
        Self {
            body: DrawerBody {
                inner: body.into_node(),
                open: Signal::clone(&open),
            },
            panel: panel.into_node(),
            open,
            side: DrawerSide::Right,
            size: 260.0,
            title: Value::constant(String::new()),
            chromeless: Value::constant(false),
            on_close: None,
            close_hovered: false,
            bounds: Cell::new(Rect::ZERO),
            panel_rect: Cell::new(Rect::ZERO),
            close_rect: Cell::new(Rect::ZERO),
        }
    }

    /// Whether the drawer sheet is currently shown.
    pub fn open(mut self, open: impl Into<Value<bool>>) -> Self {
        self.open = open.into();
        self.body.open = Signal::clone(&self.open);
        self
    }

    /// Edge the sheet attaches to (default: [`DrawerSide::Right`]).
    pub fn side(mut self, side: DrawerSide) -> Self {
        self.side = side;
        self
    }

    /// Width (for Left/Right) or height (for Top/Bottom) of the sheet in pixels
    /// (default `260.0`).
    pub fn size(mut self, px: f32) -> Self {
        self.size = px.max(120.0);
        self
    }

    /// Header title displayed at the top of the sheet.
    pub fn title(mut self, title: impl Into<Value<String>>) -> Self {
        self.title = title.into();
        self
    }

    /// Omit the built-in 40 px header bar and close button so `panel` fills
    /// the entire sheet rect (useful when the panel renders its own header).
    pub fn chromeless(mut self, on: impl Into<Value<bool>>) -> Self {
        self.chromeless = on.into();
        self
    }

    /// Callback fired when the user closes the sheet via scrim, `×`, or Escape.
    pub fn on_closed(mut self, f: impl Fn() + 'static) -> Self {
        self.on_close = Some(Box::new(f));
        self
    }

    fn dismiss(&self, cx: &EventCx<'_>) {
        if *self.open.get() {
            self.open.set(false);
            cx.relayout();
            if let Some(cb) = &self.on_close {
                cb();
            }
        }
    }

    fn compute_panel_rect(&self, b: Rect) -> Rect {
        match self.side {
            DrawerSide::Right => {
                let w = self.size.min(b.w);
                Rect::new(b.x + b.w - w, b.y, w, b.h)
            }
            DrawerSide::Left => {
                let w = self.size.min(b.w);
                Rect::new(b.x, b.y, w, b.h)
            }
            DrawerSide::Bottom => {
                let h = self.size.min(b.h);
                Rect::new(b.x, b.y + b.h - h, b.w, h)
            }
            DrawerSide::Top => {
                let h = self.size.min(b.h);
                Rect::new(b.x, b.y, b.w, h)
            }
        }
    }
}

impl Node for Drawer {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let body_size = self.body.layout(constraints, cx);
        let b = Rect::from_origin_size(constraints.origin, body_size);
        self.bounds.set(b);

        if *self.open.get() {
            let pr = self.compute_panel_rect(b);
            self.panel_rect.set(pr);
            let content_c = if *self.chromeless.get() {
                self.close_rect.set(Rect::ZERO);
                Constraints::new(Point::new(pr.x, pr.y), Size::new(pr.w, pr.h))
            } else {
                self.close_rect.set(Rect::new(
                    pr.x + pr.w - PAD - CLOSE_D,
                    pr.y + (HEADER_H - CLOSE_D) * 0.5,
                    CLOSE_D,
                    CLOSE_D,
                ));
                Constraints::new(
                    Point::new(pr.x + PAD, pr.y + HEADER_H + PAD * 0.5),
                    Size::new(
                        (pr.w - PAD * 2.0).max(0.0),
                        (pr.h - HEADER_H - PAD * 1.5).max(0.0),
                    ),
                )
            };
            self.panel.measure_or_layout(true, content_c, cx);
        } else {
            self.panel_rect.set(Rect::ZERO);
            self.close_rect.set(Rect::ZERO);
        }
        body_size
    }

    fn measure(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        self.body.measure(constraints, cx)
    }

    fn bounds(&self) -> Rect {
        self.bounds.get()
    }

    fn translate(&mut self, d: Point) -> bool {
        self.bounds.set(self.bounds.get().offset(d.x, d.y));
        self.panel_rect.set(self.panel_rect.get().offset(d.x, d.y));
        self.close_rect.set(self.close_rect.get().offset(d.x, d.y));
        translate_children(self, d)
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        self.body.paint(cx);
        if !*self.open.get() {
            return;
        }
        let b = self.bounds.get();
        let pr = self.panel_rect.get();
        let theme = cx.theme;

        cx.canvas.push_clip(b, Radii::ZERO);
        cx.canvas.fill_rect(b, Color::rgba(0, 0, 0, 105));

        crate::theme::draw_elevation(cx, Elevation::Dialog, pr, Radii::ZERO);
        cx.canvas.fill_rect(pr, theme.surface());
        cx.canvas
            .stroke_round_rect(pr, Radii::ZERO, 1.0, &Paint::from(theme.border()));

        if !*self.chromeless.get() {
            // Header
            cx.canvas.draw_line(
                Point::new(pr.x, pr.y + HEADER_H),
                Point::new(pr.x + pr.w, pr.y + HEADER_H),
                theme.divider(),
            );
            let title = self.title.get();
            if !title.is_empty() {
                let ts = TextStyle {
                    weight: FontWeight::SemiBold,
                    ..TextStyle::default()
                };
                let o = cx.font.options(&ts);
                let run = cx.font.fonts().shape(&title, o.font, o.px);
                cx.draw_run(
                    Point::new(pr.x + PAD, pr.y + (HEADER_H - run.line_height) * 0.5),
                    &run,
                    theme.text_primary(),
                );
            }
            let cr = self.close_rect.get();
            if self.close_hovered {
                cx.canvas.fill_round_rect(
                    cr,
                    Radii::all(4.0),
                    &Paint::from(theme.button_hovered()),
                );
            }
            paint_close_x(cx.canvas, cr, theme.text_secondary());
        }

        self.panel.paint(cx);
        cx.canvas.pop_clip();
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        if !*self.open.get() {
            return self.body.event(event, cx);
        }
        let b = self.bounds.get();
        let pr = self.panel_rect.get();
        let cr = self.close_rect.get();
        match event {
            Event::MouseMove { pos } => {
                let h = cr.contains(*pos);
                if h != self.close_hovered {
                    self.close_hovered = h;
                    cx.repaint(cr);
                }
                self.panel.event(event, cx);
                false
            }
            Event::MousePress {
                pos,
                button: MouseButton::Left,
            }
            | Event::TouchBegin { pos, .. }
                if b.contains(*pos) =>
            {
                if cr.contains(*pos) || !pr.contains(*pos) {
                    self.dismiss(cx);
                    return true;
                }
                self.panel.event(event, cx);
                true
            }
            Event::Blur => {
                self.close_hovered = false;
                self.panel.event(event, cx)
            }
            _ => self.panel.event(event, cx),
        }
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
            self.dismiss(cx);
            return true;
        }
        false
    }

    fn accessibility(&self, node: &mut crate::access::AccessNode) {
        if *self.open.get() {
            node.role = Some(crate::access::AccessRole::Dialog);
            node.label.clone_from(&self.title.get());
            node.modal = true;
        }
    }

    fn access_order(&self) -> Option<&[usize]> {
        (*self.open.get()).then_some(&[1][..])
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let r2 = region.clone();
        let r3 = region.clone();
        let b = self.bounds.get();
        alloc::vec![
            self.open
                .subscribe(move || region.borrow_mut().request_layout()),
            self.title.subscribe(move || r2.borrow_mut().mark(b)),
            self.chromeless
                .subscribe(move || r3.borrow_mut().request_layout()),
        ]
    }

    fn child_count(&self) -> usize {
        2
    }

    fn child(&self, index: usize) -> Option<&dyn Node> {
        match index {
            0 => Some(&self.body),
            1 if *self.open.get() => Some(&*self.panel),
            _ => None,
        }
    }

    fn child_mut(&mut self, index: usize) -> Option<&mut dyn Node> {
        match index {
            0 => Some(&mut self.body),
            1 if *self.open.get() => Some(&mut *self.panel),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signal::Signal;
    use crate::testing::Harness;
    use crate::widgets::{Button, Space, Text};
    use alloc::rc::Rc;

    #[test]
    fn drawer_opens_overlays_and_closes_on_scrim_click() {
        let open = Signal::new(true);
        let mut h = Harness::new(
            Drawer::new(Space::new(320.0, 200.0), Text::new("Inspector"))
                .open(&open)
                .side(DrawerSide::Right)
                .size(160.0)
                .title("Details"),
            (320, 200),
        );
        let shown = h.frame();
        assert!(*open.get());
        // Click left scrim (outside right 160px panel)
        h.click(40.0, 100.0);
        assert!(!*open.get());
        assert_ne!(h.frame(), shown);
    }

    #[test]
    fn drawer_traps_tab_focus_inside_panel_while_open() {
        let open = Signal::new(true);
        let bg_hits = Rc::new(Cell::new(0));
        let panel_hits = Rc::new(Cell::new(0));
        let b = bg_hits.clone();
        let p = panel_hits.clone();
        let mut h = Harness::new(
            Drawer::new(
                Button::new("Background").on_clicked(move || b.set(b.get() + 1)),
                Button::new("SheetAction").on_clicked(move || p.set(p.get() + 1)),
            )
            .open(&open)
            .side(DrawerSide::Right)
            .size(180.0),
            (320, 200),
        );
        h.frame();
        h.press(KeyCode::Tab);
        h.press(KeyCode::Enter);
        h.press(KeyCode::Tab);
        h.press(KeyCode::Enter);
        assert_eq!(bg_hits.get(), 0, "background button must not get Tab focus");
        assert_eq!(panel_hits.get(), 2, "only panel button cycles on Tab");
    }

    #[test]
    fn chromeless_drawer_gives_panel_full_sheet_rect() {
        use crate::font_context::FontContext;
        use crate::layout::LayoutCx;
        use crate::theme::LIGHT_THEME;

        let open = Signal::new(true);
        let mut d = Drawer::new(Space::new(320.0, 200.0), Space::new(160.0, 200.0))
            .open(&open)
            .size(160.0)
            .chromeless(true);
        let mut font = FontContext::from_fonts(crate::text::Fonts::new());
        let mut lcx = LayoutCx::with_theme(&mut font, &LIGHT_THEME);
        d.layout(Constraints::root(Size::new(320.0, 200.0)), &mut lcx);
        assert_eq!(d.panel.bounds(), Rect::new(160.0, 0.0, 160.0, 200.0));
    }
}
