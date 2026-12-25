// SPDX-License-Identifier: MIT OR Apache-2.0
//! StatusBar — compact bottom application status strip with left, center, and
//! right text regions.

extern crate alloc;
use alloc::{string::String, vec::Vec};
use core::cell::Cell;

use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx};
use crate::layout::{Constraints, Length, Point, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;
use crate::text::TextStyle;
use crate::value::Value;

const PAD_X: f32 = 10.0;

/// Compact horizontal status bar with `left`, `center`, and `right` text slots.
pub struct StatusBar {
    left: Value<String>,
    center: Value<String>,
    right: Value<String>,
    height: Length,
    width: Length,
    bounds: Cell<Rect>,
}

impl Default for StatusBar {
    fn default() -> Self {
        Self::new()
    }
}

impl StatusBar {
    /// An empty full-width status bar (`26.0` px tall).
    pub fn new() -> Self {
        Self {
            left: Value::constant(String::new()),
            center: Value::constant(String::new()),
            right: Value::constant(String::new()),
            height: Length::Fixed(26.0),
            width: Length::Fill,
            bounds: Cell::new(Rect::ZERO),
        }
    }

    /// Left-aligned primary status text.
    pub fn left(mut self, text: impl Into<Value<String>>) -> Self {
        self.left = text.into();
        self
    }

    /// Center-aligned status text.
    pub fn center(mut self, text: impl Into<Value<String>>) -> Self {
        self.center = text.into();
        self
    }

    /// Right-aligned status text.
    pub fn right(mut self, text: impl Into<Value<String>>) -> Self {
        self.right = text.into();
        self
    }

    /// Bar height (default: `Length::Fixed(26.0)`, clamped to at least `18.0` px).
    pub fn height(mut self, height: impl Into<Length>) -> Self {
        self.height = height.into();
        self
    }

    /// Bar width (default: [`Length::Fill`]).
    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    fn text_style() -> TextStyle {
        TextStyle {
            size: Some(12.0),
            ..TextStyle::default()
        }
    }
}

impl Node for StatusBar {
    fn layout(&mut self, constraints: Constraints, _cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let w = self.width.resolve(constraints.max.w, 320.0);
        let h = self.height.resolve(constraints.max.h, 26.0).max(18.0);
        let size = constraints.constrain(Size::new(w, h));
        self.bounds
            .set(Rect::from_origin_size(constraints.origin, size));
        size
    }

    fn bounds(&self) -> Rect {
        self.bounds.get()
    }

    fn translate(&mut self, d: Point) -> bool {
        self.bounds.set(self.bounds.get().offset(d.x, d.y));
        true
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let b = self.bounds.get();
        let theme = cx.theme;
        cx.canvas.fill_rect(b, theme.surface());
        cx.canvas.draw_line(
            Point::new(b.x, b.y),
            Point::new(b.x + b.w, b.y),
            theme.border(),
        );

        let ts = Self::text_style();
        let o = cx.font.options(&ts);

        let left = self.left.get();
        if !left.is_empty() {
            let run = cx.font.fonts().shape(&left, o.font, o.px);
            cx.draw_run(
                Point::new(b.x + PAD_X, b.y + (b.h - run.line_height) * 0.5),
                &run,
                theme.text_primary(),
            );
        }

        let center = self.center.get();
        if !center.is_empty() {
            let run = cx.font.fonts().shape(&center, o.font, o.px);
            cx.draw_run(
                Point::new(
                    b.x + (b.w - run.width) * 0.5,
                    b.y + (b.h - run.line_height) * 0.5,
                ),
                &run,
                theme.text_secondary(),
            );
        }

        let right = self.right.get();
        if !right.is_empty() {
            let run = cx.font.fonts().shape(&right, o.font, o.px);
            cx.draw_run(
                Point::new(
                    b.x + b.w - PAD_X - run.width,
                    b.y + (b.h - run.line_height) * 0.5,
                ),
                &run,
                theme.text_secondary(),
            );
        }
    }

    fn event(&mut self, _event: &Event, _cx: &EventCx<'_>) -> bool {
        false
    }

    fn accessibility(&self, node: &mut crate::access::AccessNode) {
        node.role = Some(crate::access::AccessRole::Group);
        node.label.clone_from(&self.left.get());
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let b = self.bounds.get();
        let r2 = region.clone();
        let r3 = region.clone();
        alloc::vec![
            self.left.subscribe(move || region.borrow_mut().mark(b)),
            self.center.subscribe(move || r2.borrow_mut().mark(b)),
            self.right.subscribe(move || r3.borrow_mut().mark(b)),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{Theme, LIGHT_THEME};
    use crate::widgets::style::test_support::{paint_node, text_color};

    #[test]
    fn status_bar_draws_left_center_and_right_regions() {
        let mut sb = StatusBar::new().left("main*").center("UTF8").right("Ln 42");
        let buf = paint_node(&mut sb, &LIGHT_THEME);
        assert_eq!(text_color(&buf, "main*"), Some(LIGHT_THEME.text_primary()));
        assert_eq!(text_color(&buf, "UTF8"), Some(LIGHT_THEME.text_secondary()));
        assert_eq!(
            text_color(&buf, "Ln 42"),
            Some(LIGHT_THEME.text_secondary())
        );
    }
}
