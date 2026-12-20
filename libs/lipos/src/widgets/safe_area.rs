// SPDX-License-Identifier: MIT OR Apache-2.0
//! `SafeArea` — pads its child by the window's safe-area and (optionally)
//! virtual keyboard insets so content avoids notches, home indicators and
//! soft keyboards.

extern crate alloc;
use alloc::boxed::Box;
use core::cell::Cell;

use crate::event::{Event, EventCx};
use crate::insets::{EdgeInsets, SafeEdges};
use crate::layout::{Constraints, LayoutCx, Point, Rect, Size};
use crate::node::{IntoNode, Node};
use crate::render_ctx::RenderCtx;

/// Pads its single child by the app's [`EdgeInsets`] (safe area and, by
/// default, bottom virtual keyboard inset).
pub struct SafeArea {
    child: Box<dyn Node>,
    edges: SafeEdges,
    avoid_keyboard: bool,
    padding: f32,
    bounds: Cell<Rect>,
}

impl SafeArea {
    /// Wrap `child`, padding all safe-area edges and avoiding the virtual keyboard.
    pub fn new(child: impl IntoNode) -> Self {
        Self {
            child: child.into_node(),
            edges: SafeEdges::ALL,
            avoid_keyboard: true,
            padding: 0.0,
            bounds: Cell::new(Rect::ZERO),
        }
    }

    /// Which safe-area edges to pad (default: [`SafeEdges::ALL`]).
    pub fn edges(mut self, edges: SafeEdges) -> Self {
        self.edges = edges;
        self
    }

    /// Whether to also pad the bottom by the virtual keyboard inset (default: `true`).
    pub fn avoid_keyboard(mut self, avoid: bool) -> Self {
        self.avoid_keyboard = avoid;
        self
    }

    /// Extra base padding added on all four sides on top of the safe insets.
    pub fn padding(mut self, px: f32) -> Self {
        self.padding = if px.is_finite() && px > 0.0 { px } else { 0.0 };
        self
    }

    fn effective(&self, cx: &LayoutCx<'_>) -> EdgeInsets {
        let safe = cx.safe_area();
        let kbd = cx.keyboard_insets();
        let base = self.padding;
        let top = base
            + if self.edges.contains(SafeEdges::TOP) {
                safe.top
            } else {
                0.0
            };
        let right = base
            + if self.edges.contains(SafeEdges::RIGHT) {
                safe.right
            } else {
                0.0
            };
        let left = base
            + if self.edges.contains(SafeEdges::LEFT) {
                safe.left
            } else {
                0.0
            };
        let safe_bottom = if self.edges.contains(SafeEdges::BOTTOM) {
            safe.bottom
        } else {
            0.0
        };
        let kbd_bottom = if self.avoid_keyboard { kbd.bottom } else { 0.0 };
        let bottom = base + safe_bottom.max(kbd_bottom);
        EdgeInsets::new(top, right, bottom, left)
    }
}

impl Node for SafeArea {
    fn layout(&mut self, constraints: Constraints, cx: &mut LayoutCx<'_>) -> Size {
        let pad = self.effective(cx);
        let inner_max = Size::new(
            (constraints.max.w - pad.horizontal()).max(0.0),
            (constraints.max.h - pad.vertical()).max(0.0),
        );
        let inner_origin = Point::new(
            constraints.origin.x + pad.left,
            constraints.origin.y + pad.top,
        );
        let child_size = self
            .child
            .layout(Constraints::new(inner_origin, inner_max), cx);
        let size = constraints.constrain(Size::new(
            constraints.fill_w(child_size.w + pad.horizontal()),
            constraints.fill_h(child_size.h + pad.vertical()),
        ));
        self.bounds
            .set(Rect::from_origin_size(constraints.origin, size));
        size
    }

    fn measure(&mut self, constraints: Constraints, cx: &mut LayoutCx<'_>) -> Size {
        let pad = self.effective(cx);
        let inner_max = Size::new(
            (constraints.max.w - pad.horizontal()).max(0.0),
            (constraints.max.h - pad.vertical()).max(0.0),
        );
        let child_size = self
            .child
            .measure(Constraints::new(constraints.origin, inner_max), cx);
        constraints.constrain(Size::new(
            constraints.fill_w(child_size.w + pad.horizontal()),
            constraints.fill_h(child_size.h + pad.vertical()),
        ))
    }

    fn bounds(&self) -> Rect {
        self.bounds.get()
    }

    fn paints_over_children(&self) -> bool {
        false
    }

    fn translate(&mut self, d: Point) -> bool {
        self.bounds.set(self.bounds.get().offset(d.x, d.y));
        self.child.translate(d)
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        self.child.paint(cx);
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        self.child.event(event, cx)
    }

    fn child_count(&self) -> usize {
        1
    }

    fn child(&self, index: usize) -> Option<&dyn Node> {
        (index == 0).then_some(&*self.child)
    }

    fn child_mut(&mut self, index: usize) -> Option<&mut dyn Node> {
        (index == 0).then_some(&mut *self.child)
    }
}
