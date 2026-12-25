// SPDX-License-Identifier: MIT OR Apache-2.0
//! Sparkline — compact inline trend line with optional shaded area fill.

extern crate alloc;
use alloc::vec::Vec;
use core::cell::Cell;

use crate::canvas::Color;
use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx};
use crate::layout::{Constraints, Length, Point, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;
use crate::value::Value;

/// Compact inline polyline/area chart driven by `Value<Vec<f32>>`.
pub struct Sparkline {
    data: Value<Vec<f32>>,
    color: Option<Color>,
    fill_area: bool,
    width: Length,
    height: Length,
    bounds: Cell<Rect>,
}

impl Sparkline {
    /// A sparkline plotting `data` (120 × 32 px by default).
    pub fn new(data: impl Into<Value<Vec<f32>>>) -> Self {
        Self {
            data: data.into(),
            color: None,
            fill_area: true,
            width: Length::Fixed(120.0),
            height: Length::Fixed(32.0),
            bounds: Cell::new(Rect::ZERO),
        }
    }

    /// Stroke colour, replacing `theme.accent()`.
    pub fn color(mut self, color: Color) -> Self {
        self.color = Some(color);
        self
    }

    /// Whether to shade the area under the line (default: `true`).
    pub fn fill_area(mut self, fill: bool) -> Self {
        self.fill_area = fill;
        self
    }

    /// Width (default `120.0`).
    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    /// Height (default `32.0`).
    pub fn height(mut self, height: impl Into<Length>) -> Self {
        self.height = height.into();
        self
    }
}

impl Node for Sparkline {
    fn layout(&mut self, constraints: Constraints, _cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let w = self.width.resolve(constraints.max.w, 120.0);
        let h = self.height.resolve(constraints.max.h, 32.0);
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
        let data = self.data.get();
        if data.len() < 2 || b.w <= 2.0 || b.h <= 2.0 {
            return;
        }
        let color = self.color.unwrap_or_else(|| cx.theme.accent());
        let mut lo = f32::INFINITY;
        let mut hi = f32::NEG_INFINITY;
        for &v in data.iter() {
            if v < lo {
                lo = v;
            }
            if v > hi {
                hi = v;
            }
        }
        let span = (hi - lo).max(0.000_1);
        let pad = 2.0;
        let plot_h = (b.h - pad * 2.0).max(1.0);
        let bottom = b.y + b.h - pad;
        let n = data.len();

        let pt = |i: usize| -> Point {
            let x = b.x + pad + (i as f32 / (n - 1) as f32) * (b.w - pad * 2.0);
            let t = ((data[i] - lo) / span).clamp(0.0, 1.0);
            let y = bottom - t * plot_h;
            Point::new(x, y)
        };

        if self.fill_area {
            let shade = color.with_alpha(48);
            let cols = (b.w - pad * 2.0).max(1.0) as usize;
            for col in 0..=cols {
                let u = col as f32 / cols.max(1) as f32;
                let pos = u * (n - 1) as f32;
                let idx = (pos as usize).min(n - 2);
                let frac = pos - idx as f32;
                let v = data[idx] + (data[idx + 1] - data[idx]) * frac;
                let t = ((v - lo) / span).clamp(0.0, 1.0);
                let y = bottom - t * plot_h;
                let x = b.x + pad + col as f32;
                cx.canvas
                    .fill_rect(Rect::new(x, y, 1.0, (bottom - y).max(0.0)), shade);
            }
        }

        for i in 1..n {
            cx.canvas.stroke_line(pt(i - 1), pt(i), 1.5, color);
        }
    }

    fn event(&mut self, _event: &Event, _cx: &EventCx<'_>) -> bool {
        false
    }

    fn accessibility(&self, node: &mut crate::access::AccessNode) {
        node.role = Some(crate::access::AccessRole::Image);
        node.label = alloc::string::String::from("Sparkline");
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let b = self.bounds.get();
        alloc::vec![self.data.subscribe(move || region.borrow_mut().mark(b))]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signal::Signal;
    use crate::theme::{Theme, LIGHT_THEME};
    use crate::widgets::style::test_support::{lines, paint_node};

    #[test]
    fn sparkline_draws_polyline_and_area_fill() {
        let mut s = Sparkline::new(Signal::new(alloc::vec![1.0, 4.0, 2.0, 5.0]));
        let buf = paint_node(&mut s, &LIGHT_THEME);
        assert_eq!(lines(&buf).len(), 3);
        assert_eq!(lines(&buf)[0], LIGHT_THEME.accent());

        // Also accepts a plain Vec<f32> constant directly.
        let mut s_const = Sparkline::new(alloc::vec![2.0, 3.0, 1.0]);
        let buf2 = paint_node(&mut s_const, &LIGHT_THEME);
        assert_eq!(lines(&buf2).len(), 2);
    }
}
