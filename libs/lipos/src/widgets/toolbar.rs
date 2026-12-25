// SPDX-License-Identifier: MIT OR Apache-2.0
//! Toolbar — horizontal themed action bar wrapping a [`FlexBox`].

extern crate alloc;
use alloc::vec::Vec;

use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx};
use crate::layout::{Constraints, Length, Point, Rect, Size};
use crate::model::ModelRc;
use crate::node::{IntoNode, Node};
use crate::render_ctx::RenderCtx;
use crate::signal::{Signal, SubscriptionHandle};
use crate::widgets::{AlignItems, FlexBox, FlexItem};

/// Horizontal action bar with themed surface background and bottom divider.
///
/// Accepts the same flex children and [`FlexItem`] properties as [`FlexBox`].
pub struct Toolbar {
    inner: FlexBox,
}

impl Default for Toolbar {
    fn default() -> Self {
        Self::new()
    }
}

impl Toolbar {
    /// A full-width horizontal toolbar with 6 px padding and 6 px gap.
    pub fn new() -> Self {
        Self {
            inner: FlexBox::row()
                .padding(6.0)
                .gap(6.0)
                .width(Length::Fill)
                .align_items(AlignItems::Center),
        }
    }

    /// Inner padding on all sides (default `6.0`).
    pub fn padding(mut self, padding: f32) -> Self {
        self.inner = self.inner.padding(padding);
        self
    }

    /// Space between toolbar items (default `6.0`).
    pub fn gap(mut self, gap: f32) -> Self {
        self.inner = self.inner.gap(gap);
        self
    }

    /// Width of the toolbar (default: [`Length::Fill`]).
    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.inner = self.inner.width(width);
        self
    }

    /// Height of the toolbar.
    pub fn height(mut self, height: impl Into<Length>) -> Self {
        self.inner = self.inner.height(height);
        self
    }

    /// Append a child widget.
    pub fn child(mut self, child: impl IntoNode) -> Self {
        self.inner = self.inner.child(child);
        self
    }

    /// Append a [`FlexItem`] (for example `FlexItem::grow(Space::w(0.0), 1.0)`).
    pub fn item(mut self, item: FlexItem) -> Self {
        self.inner = self.inner.item(item);
        self
    }

    /// Append multiple children.
    pub fn with_children(
        mut self,
        children: impl IntoIterator<Item = alloc::boxed::Box<dyn Node>>,
    ) -> Self {
        self.inner = self.inner.with_children(children);
        self
    }

    /// Append dynamic repeated children backed by a [`ModelRc`].
    pub fn repeat<T: Clone + 'static, N: IntoNode>(
        mut self,
        model: &Signal<ModelRc<T>>,
        build: impl Fn(Signal<T>, Signal<i32>) -> N + 'static,
    ) -> Self {
        self.inner = self.inner.repeat(model, build);
        self
    }
}

impl Node for Toolbar {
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

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let b = self.inner.bounds();
        let theme = cx.theme;
        cx.canvas.fill_rect(b, theme.surface());
        cx.canvas.draw_line(
            Point::new(b.x, b.y + b.h - 1.0),
            Point::new(b.x + b.w, b.y + b.h - 1.0),
            theme.border(),
        );
        self.inner.paint(cx);
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        self.inner.event(event, cx)
    }

    fn accessibility(&self, node: &mut crate::access::AccessNode) {
        node.role = Some(crate::access::AccessRole::Group);
        node.label = alloc::string::String::from("Toolbar");
    }

    fn collect_dirty_handles(&mut self, _region: DirtyRegion) -> Vec<SubscriptionHandle> {
        Vec::new()
    }

    fn child_count(&self) -> usize {
        1
    }

    fn child(&self, index: usize) -> Option<&dyn Node> {
        (index == 0).then_some(&self.inner as &dyn Node)
    }

    fn child_mut(&mut self, index: usize) -> Option<&mut dyn Node> {
        (index == 0).then_some(&mut self.inner as &mut dyn Node)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{Theme, LIGHT_THEME};
    use crate::widgets::style::test_support::{fills, paint_node};
    use crate::widgets::{Button, Space};

    #[test]
    fn toolbar_paints_surface_and_lays_out_children() {
        let mut bar = Toolbar::new()
            .child(Button::new("New"))
            .item(FlexItem::grow(Space::w(0.0), 1.0))
            .child(Button::new("Run"));
        let buf = paint_node(&mut bar, &LIGHT_THEME);
        assert_eq!(fills(&buf)[0].1, LIGHT_THEME.surface());
    }
}
