// SPDX-License-Identifier: MIT OR Apache-2.0
//! Icon — a built-in vector icon drawn from [`LineIcon`] without needing the
//! optional `svg` feature.

extern crate alloc;
use alloc::vec::Vec;
use core::cell::Cell;

use lipos_raster::icons::LineIcon;

use crate::canvas::Color;
use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx};
use crate::layout::{Constraints, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;
use crate::value::Value;
use crate::widgets::icon_draw::paint_line_icon;

/// A built-in scalable line icon.
///
/// Drawn directly onto the [`Canvas`](crate::render::Canvas) at any [`size`](Self::size)
/// using the theme's primary text colour unless [`color`](Self::color) overrides it.
pub struct Icon {
    icon: LineIcon,
    size: f32,
    color: Option<Value<Color>>,
    bounds: Cell<Rect>,
}

impl Icon {
    /// An icon displaying `icon` at 16 × 16 logical pixels.
    pub fn new(icon: LineIcon) -> Self {
        Self {
            icon,
            size: 16.0,
            color: None,
            bounds: Cell::new(Rect::ZERO),
        }
    }

    /// Square side length in logical pixels (default 16).
    pub fn size(mut self, px: f32) -> Self {
        self.size = px.max(4.0);
        self
    }

    /// Stroke colour, replacing `theme.text_primary()`.
    pub fn color(mut self, color: impl Into<Value<Color>>) -> Self {
        self.color = Some(color.into());
        self
    }
}

impl Node for Icon {
    fn layout(&mut self, constraints: Constraints, _cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let size = constraints.constrain(Size::new(self.size, self.size));
        self.bounds
            .set(Rect::from_origin_size(constraints.origin, size));
        size
    }

    fn bounds(&self) -> Rect {
        self.bounds.get()
    }

    fn translate(&mut self, d: crate::layout::Point) -> bool {
        self.bounds.set(self.bounds.get().offset(d.x, d.y));
        true
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let b = self.bounds.get();
        let side = b.w.min(b.h);
        let dest = Rect::new(
            b.x + (b.w - side) * 0.5,
            b.y + (b.h - side) * 0.5,
            side,
            side,
        );
        let color = self
            .color
            .as_ref()
            .map_or_else(|| cx.theme.text_primary(), |c| *c.get());
        paint_line_icon(cx.canvas, self.icon, dest, color);
    }

    fn event(&mut self, _event: &Event, _cx: &EventCx<'_>) -> bool {
        false
    }

    fn accessibility(&self, node: &mut crate::access::AccessNode) {
        node.role = Some(crate::access::AccessRole::Image);
        node.label = alloc::format!("{:?}", self.icon);
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let b = self.bounds.get();
        let Some(c) = &self.color else {
            return Vec::new();
        };
        alloc::vec![c.subscribe(move || region.borrow_mut().mark(b))]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{DARK_THEME, LIGHT_THEME};
    use crate::widgets::style::test_support::{lines, paint_node};

    #[test]
    fn icon_renders_all_variants_with_theme_or_custom_color() {
        for icon in LineIcon::ALL {
            let mut widget = Icon::new(icon).size(20.0);
            let buf = paint_node(&mut widget, &LIGHT_THEME);
            assert_eq!(widget.bounds().size(), Size::new(20.0, 20.0));
            assert!(
                !lines(&buf).is_empty() || !buf.0.is_empty(),
                "{icon:?} drew nothing"
            );
        }
        let custom = Color::rgb(10, 120, 240);
        let mut widget = Icon::new(LineIcon::Search).color(custom);
        let buf = paint_node(&mut widget, &DARK_THEME);
        assert!(lines(&buf).contains(&custom));
    }
}
