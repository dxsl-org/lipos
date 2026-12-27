// SPDX-License-Identifier: MIT OR Apache-2.0
//! `ResponsiveBox` — container-width query widget switching between `narrow`
//! and `wide` child subtrees at a configurable pixel breakpoint.

extern crate alloc;
use alloc::{boxed::Box, vec::Vec};
use core::cell::Cell;

use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx};
use crate::layout::{Constraints, LayoutCx, Point, Rect, Size};
use crate::node::{IntoNode, Node};
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;
use crate::value::Value;

/// Switches between two child subtrees (`narrow` when available width is
/// strictly below `breakpoint`, `wide` otherwise), mirroring CSS container
/// queries (`@container (max-width: ...)`).
pub struct ResponsiveBox {
    narrow: Box<dyn Node>,
    wide: Box<dyn Node>,
    breakpoint: Value<f32>,
    is_narrow: Cell<bool>,
    bounds: Cell<Rect>,
}

impl ResponsiveBox {
    /// Create a responsive container choosing `narrow` below `520px` and
    /// `wide` at or above `520px`. Use [`breakpoint`](Self::breakpoint) to
    /// change the threshold.
    pub fn new(narrow: impl IntoNode, wide: impl IntoNode) -> Self {
        Self {
            narrow: narrow.into_node(),
            wide: wide.into_node(),
            breakpoint: Value::constant(520.0),
            is_narrow: Cell::new(false),
            bounds: Cell::new(Rect::ZERO),
        }
    }

    /// Width threshold in logical pixels below which `narrow` is shown
    /// (default `520.0`).
    pub fn breakpoint(mut self, px: impl Into<Value<f32>>) -> Self {
        self.breakpoint = px.into();
        self
    }

    fn choose(&self, constraints: Constraints) -> bool {
        constraints.max.w.is_finite() && constraints.max.w < *self.breakpoint.get()
    }
}

impl Node for ResponsiveBox {
    fn layout(&mut self, constraints: Constraints, cx: &mut LayoutCx<'_>) -> Size {
        let narrow = self.choose(constraints);
        self.is_narrow.set(narrow);
        let child = if narrow {
            &mut *self.narrow
        } else {
            &mut *self.wide
        };
        let size = child.layout(constraints, cx);
        self.bounds.set(child.bounds());
        size
    }

    fn measure(&mut self, constraints: Constraints, cx: &mut LayoutCx<'_>) -> Size {
        if self.choose(constraints) {
            self.narrow.measure(constraints, cx)
        } else {
            self.wide.measure(constraints, cx)
        }
    }

    fn bounds(&self) -> Rect {
        self.bounds.get()
    }

    fn translate(&mut self, d: Point) -> bool {
        self.bounds.set(self.bounds.get().offset(d.x, d.y));
        if self.is_narrow.get() {
            self.narrow.translate(d)
        } else {
            self.wide.translate(d)
        }
    }

    fn paints_over_children(&self) -> bool {
        false
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        if self.is_narrow.get() {
            self.narrow.paint(cx);
        } else {
            self.wide.paint(cx);
        }
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        if self.is_narrow.get() {
            self.narrow.event(event, cx)
        } else {
            self.wide.event(event, cx)
        }
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        alloc::vec![self
            .breakpoint
            .subscribe(move || region.borrow_mut().request_layout())]
    }

    fn child_count(&self) -> usize {
        1
    }

    fn child(&self, index: usize) -> Option<&dyn Node> {
        if index != 0 {
            return None;
        }
        Some(if self.is_narrow.get() {
            &*self.narrow
        } else {
            &*self.wide
        })
    }

    fn child_mut(&mut self, index: usize) -> Option<&mut dyn Node> {
        if index != 0 {
            return None;
        }
        Some(if self.is_narrow.get() {
            &mut *self.narrow
        } else {
            &mut *self.wide
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::font_context::FontContext;
    use crate::theme::LIGHT_THEME;
    use crate::widgets::Space;

    #[test]
    fn responsive_box_switches_branch_at_breakpoint() {
        let mut box_w =
            ResponsiveBox::new(Space::new(100.0, 20.0), Space::new(200.0, 40.0)).breakpoint(520.0);
        let mut font = FontContext::from_fonts(crate::text::Fonts::new());
        let mut lcx = LayoutCx::with_theme(&mut font, &LIGHT_THEME);

        let narrow = box_w.layout(Constraints::root(Size::new(400.0, 300.0)), &mut lcx);
        assert_eq!(narrow, Size::new(100.0, 20.0));
        assert!(box_w.is_narrow.get());

        let wide = box_w.layout(Constraints::root(Size::new(600.0, 300.0)), &mut lcx);
        assert_eq!(wide, Size::new(200.0, 40.0));
        assert!(!box_w.is_narrow.get());
    }
}
