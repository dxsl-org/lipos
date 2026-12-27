// SPDX-License-Identifier: MIT OR Apache-2.0
//! PieChart — anti-aliased pie and donut chart with optional legend.

extern crate alloc;
use alloc::{format, string::String, vec::Vec};
use core::cell::{Cell, RefCell};

use crate::canvas::{Bitmap, Color, Paint, Radii};
use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx};
use crate::layout::{Constraints, Length, Point, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;
use crate::theme::Theme;
use crate::value::Value;

/// One wedge of a [`PieChart`].
pub struct PieSlice {
    label: Value<String>,
    value: Value<f32>,
    color: Option<Color>,
}

impl PieSlice {
    /// A slice named `label` with magnitude `value`.
    pub fn new(label: impl Into<Value<String>>, value: impl Into<Value<f32>>) -> Self {
        Self {
            label: label.into(),
            value: value.into(),
            color: None,
        }
    }

    /// Explicit fill colour for this slice.
    pub fn color(mut self, color: Color) -> Self {
        self.color = Some(color);
        self
    }
}

fn default_slice_color(index: usize, theme: &dyn Theme) -> Color {
    match index % 6 {
        0 => theme.accent(),
        1 => theme.badge_success(),
        2 => theme.badge_dirty(),
        3 => theme.badge_error(),
        4 => Color::rgb(139, 92, 246),
        _ => Color::rgb(20, 184, 166),
    }
}

#[derive(Default)]
struct PieCache {
    side: u32,
    hole_bits: u32,
    key_vals: Vec<u32>,
    key_colors: Vec<u32>,
    bmp: Option<Bitmap>,
}

fn rasterize_pie(side: u32, hole_ratio: f32, fractions: &[(f32, Color)]) -> Option<Bitmap> {
    let side = side.max(16);
    let mut px = alloc::vec![0u8; (side * side * 4) as usize];
    let center = side as f32 * 0.5;
    let outer_r = center - 1.5;
    let inner_r = outer_r * hole_ratio;
    let mut cumulative = Vec::with_capacity(fractions.len());
    let mut acc = 0.0f32;
    for &(f, c) in fractions {
        acc += f;
        cumulative.push((acc, c));
    }
    let tau = core::f32::consts::TAU;
    for py in 0..side {
        for px_x in 0..side {
            let dx = px_x as f32 + 0.5 - center;
            let dy = py as f32 + 0.5 - center;
            let dist = libm::sqrtf(dx * dx + dy * dy);
            if dist > outer_r + 1.0 || (inner_r > 0.0 && dist < inner_r - 1.0) {
                continue;
            }
            let outer_cov = (outer_r + 0.5 - dist).clamp(0.0, 1.0);
            let inner_cov = if inner_r > 0.0 {
                (dist - (inner_r - 0.5)).clamp(0.0, 1.0)
            } else {
                1.0
            };
            let cov = outer_cov.min(inner_cov);
            if cov <= 0.0 {
                continue;
            }
            // Start at 12 o'clock going clockwise: angle in [0, 1)
            let mut angle = libm::atan2f(dy, dx) + core::f32::consts::FRAC_PI_2;
            if angle < 0.0 {
                angle += tau;
            }
            let t = (angle / tau).clamp(0.0, 0.999_999);
            let color = cumulative
                .iter()
                .find(|(end, _)| t <= *end)
                .or_else(|| cumulative.last())
                .map_or(Color::TRANSPARENT, |(_, c)| *c);
            let [b, g, r, a] = color.as_bgra_bytes();
            let idx = ((py * side + px_x) * 4) as usize;
            px[idx] = b;
            px[idx + 1] = g;
            px[idx + 2] = r;
            px[idx + 3] = libm::roundf(f32::from(a) * cov) as u8;
        }
    }
    Bitmap::from_bgra(side, side, px)
}

/// Anti-aliased pie or donut chart with an optional legend.
pub struct PieChart {
    slices: Vec<PieSlice>,
    hole_ratio: f32,
    show_legend: bool,
    width: Length,
    height: Length,
    bounds: Cell<Rect>,
    cache: RefCell<PieCache>,
}

impl Default for PieChart {
    fn default() -> Self {
        Self::new()
    }
}

impl PieChart {
    /// An empty pie chart; add wedges with [`slice`](Self::slice).
    pub fn new() -> Self {
        Self {
            slices: Vec::new(),
            hole_ratio: 0.0,
            show_legend: true,
            width: Length::Fixed(260.0),
            height: Length::Fixed(140.0),
            bounds: Cell::new(Rect::ZERO),
            cache: RefCell::new(PieCache::default()),
        }
    }

    /// Add one [`PieSlice`].
    pub fn slice(mut self, slice: PieSlice) -> Self {
        self.slices.push(slice);
        self
    }

    /// Inner cutout ratio (`0.0` for a solid pie, e.g. `0.55` for a donut; clamped to `0.0..=0.82`).
    pub fn hole_ratio(mut self, ratio: f32) -> Self {
        self.hole_ratio = ratio.clamp(0.0, 0.82);
        self
    }

    /// Whether to display the legend beside the chart (default: `true`).
    pub fn show_legend(mut self, show: bool) -> Self {
        self.show_legend = show;
        self
    }

    /// Chart width (default `260.0`).
    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    /// Chart height (default `140.0`).
    pub fn height(mut self, height: impl Into<Length>) -> Self {
        self.height = height.into();
        self
    }
}

impl Node for PieChart {
    fn layout(&mut self, constraints: Constraints, _cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let w = self.width.resolve(constraints.max.w, 260.0);
        let h = self.height.resolve(constraints.max.h, 140.0);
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
        let radii = theme.shape().panel();
        cx.canvas
            .fill_round_rect(b, radii, &Paint::from(theme.surface()));
        cx.canvas
            .stroke_round_rect(b, radii, 1.0, &Paint::from(theme.border()));

        let pad = 10.0;
        let resolved: Vec<(String, f32, Color)> = self
            .slices
            .iter()
            .enumerate()
            .map(|(i, s)| {
                (
                    s.label.get().clone(),
                    (*s.value.get()).max(0.0),
                    s.color.unwrap_or_else(|| default_slice_color(i, theme)),
                )
            })
            .collect();
        let total: f32 = resolved.iter().map(|(_, v, _)| *v).sum();
        if total <= 0.0 {
            return;
        }

        let legend_w = if self.show_legend {
            (b.w * 0.45).clamp(90.0, 150.0)
        } else {
            0.0
        };
        let avail_w = (b.w - pad * 2.0 - legend_w).max(20.0);
        let avail_h = (b.h - pad * 2.0).max(20.0);
        let diam = avail_w.min(avail_h);
        let pie_rect = Rect::new(
            b.x + pad + (avail_w - diam) * 0.5,
            b.y + (b.h - diam) * 0.5,
            diam,
            diam,
        );

        let px_side = libm::roundf(diam * cx.canvas.scale()).max(16.0) as u32;
        let key_vals: Vec<u32> = resolved.iter().map(|(_, v, _)| v.to_bits()).collect();
        let key_colors: Vec<u32> = resolved.iter().map(|(_, _, c)| c.0).collect();
        let hole_bits = self.hole_ratio.to_bits();
        {
            let mut cache = self.cache.borrow_mut();
            if cache.side != px_side
                || cache.hole_bits != hole_bits
                || cache.key_vals != key_vals
                || cache.key_colors != key_colors
            {
                let fracs: Vec<(f32, Color)> =
                    resolved.iter().map(|(_, v, c)| (*v / total, *c)).collect();
                cache.side = px_side;
                cache.hole_bits = hole_bits;
                cache.key_vals = key_vals;
                cache.key_colors = key_colors;
                cache.bmp = rasterize_pie(px_side, self.hole_ratio, &fracs);
            }
            if let Some(bmp) = &cache.bmp {
                cx.canvas.draw_bitmap(pie_rect, bmp);
            }
        }

        if self.show_legend {
            let lx = b.x + b.w - legend_w + 4.0;
            let row_h = (cx.line_height() + 4.0).max(18.0);
            let total_lh = resolved.len() as f32 * row_h;
            let mut ly = b.y + ((b.h - total_lh) * 0.5).max(pad);
            for (label, v, color) in &resolved {
                if ly + row_h > b.y + b.h - 4.0 {
                    break;
                }
                let pct = libm::roundf((*v / total) * 100.0) as i32;
                let dot = Rect::new(lx, ly + (row_h - 8.0) * 0.5, 8.0, 8.0);
                cx.canvas
                    .fill_round_rect(dot, Radii::all(4.0), &Paint::from(*color));
                let text = format!("{label} {pct}%");
                cx.draw_text(
                    Point::new(lx + 14.0, ly + (row_h - cx.line_height()) * 0.5),
                    &text,
                    theme.text_primary(),
                );
                ly += row_h;
            }
        }
    }

    fn event(&mut self, _event: &Event, _cx: &EventCx<'_>) -> bool {
        false
    }

    fn accessibility(&self, node: &mut crate::access::AccessNode) {
        node.role = Some(crate::access::AccessRole::Image);
        node.label = String::from("Pie chart");
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let b = self.bounds.get();
        let mut handles = Vec::new();
        for s in &self.slices {
            let r1 = region.clone();
            let r2 = region.clone();
            handles.push(s.label.subscribe(move || r1.borrow_mut().mark(b)));
            handles.push(s.value.subscribe(move || r2.borrow_mut().mark(b)));
        }
        handles
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::LIGHT_THEME;
    use crate::widgets::style::test_support::{paint_node, text_color};

    #[test]
    fn pie_chart_draws_bitmap_and_legend_percentages() {
        let mut chart = PieChart::new()
            .hole_ratio(0.5)
            .slice(PieSlice::new("Rust", 75.0))
            .slice(PieSlice::new("Other", 25.0));
        let buf = paint_node(&mut chart, &LIGHT_THEME);
        assert!(text_color(&buf, "Rust 75%").is_some());
        assert!(text_color(&buf, "Other 25%").is_some());
    }
}
