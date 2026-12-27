// SPDX-License-Identifier: MIT OR Apache-2.0
//! DescriptionList — structured two-column key–value metadata table.

extern crate alloc;
use alloc::{boxed::Box, string::String, vec::Vec};
use core::cell::Cell;

use crate::canvas::{Color, Paint};
use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx};
use crate::layout::{Constraints, Length, Point, Rect, Size};
use crate::node::{event_children, translate_children, IntoNode, MeasureOrLayout, Node};
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;
use crate::text::{FontWeight, TextStyle};
use crate::value::Value;

const PAD_X: f32 = 12.0;
const PAD_Y: f32 = 8.0;

struct Row {
    label: Value<String>,
    content: Box<dyn Node>,
    rect: Rect,
}

/// Two-column key–value display list holding an arbitrary widget per value cell.
pub struct DescriptionList {
    rows: Vec<Row>,
    label_width: f32,
    striped: bool,
    bordered: bool,
    width: Length,
    bounds: Cell<Rect>,
}

impl Default for DescriptionList {
    fn default() -> Self {
        Self::new()
    }
}

impl DescriptionList {
    /// An empty description list.
    pub fn new() -> Self {
        Self {
            rows: Vec::new(),
            label_width: 140.0,
            striped: false,
            bordered: false,
            width: Length::Fill,
            bounds: Cell::new(Rect::ZERO),
        }
    }

    /// Add one key–value row with `label` on the left and `content` on the right.
    pub fn row(mut self, label: impl Into<Value<String>>, content: impl IntoNode) -> Self {
        self.rows.push(Row {
            label: label.into(),
            content: content.into_node(),
            rect: Rect::ZERO,
        });
        self
    }

    /// Width of the left label column in pixels (default `140.0`).
    pub fn label_width(mut self, px: f32) -> Self {
        self.label_width = px.max(40.0);
        self
    }

    /// Shade alternating rows slightly for readability.
    pub fn striped(mut self) -> Self {
        self.striped = true;
        self
    }

    /// Draw a rounded outer border and column separator.
    pub fn bordered(mut self) -> Self {
        self.bordered = true;
        self
    }

    /// Total width (default: [`Length::Fill`]).
    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    fn label_style() -> TextStyle {
        TextStyle {
            weight: FontWeight::SemiBold,
            size: Some(13.0),
            ..TextStyle::default()
        }
    }

    fn arrange(
        &mut self,
        constraints: Constraints,
        cx: &mut crate::layout::LayoutCx<'_>,
        place: bool,
    ) -> Size {
        let max_w = if constraints.max.w.is_finite() {
            constraints.max.w
        } else {
            360.0
        };
        let w = self.width.resolve(max_w, max_w.min(360.0));
        let lw = self.label_width.min((w * 0.6).max(40.0));
        let val_w = (w - lw - PAD_X * 3.0).max(20.0);
        let ls = Self::label_style();
        let lo = cx.font.options(&ls);
        let label_lh = cx.font.fonts().line_height(lo.font, lo.px);

        let mut y = constraints.origin.y;
        for row in &mut self.rows {
            let measured = row.content.measure(
                Constraints::new(Point::ZERO, Size::new(val_w, f32::INFINITY)),
                cx,
            );
            let rh = measured.h.max(label_lh) + PAD_Y * 2.0;
            if place {
                row.rect = Rect::new(constraints.origin.x, y, w, rh);
                let cy = y + (rh - measured.h) * 0.5;
                row.content.measure_or_layout(
                    true,
                    Constraints::new(
                        Point::new(constraints.origin.x + lw + PAD_X * 2.0, cy),
                        Size::new(val_w, measured.h),
                    ),
                    cx,
                );
            }
            y += rh;
        }
        let h = (y - constraints.origin.y).max(0.0);
        let size = constraints.constrain(Size::new(w, h));
        if place {
            self.bounds
                .set(Rect::from_origin_size(constraints.origin, size));
        }
        size
    }
}

impl Node for DescriptionList {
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
        for row in &mut self.rows {
            row.rect = row.rect.offset(d.x, d.y);
        }
        translate_children(self, d)
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let b = self.bounds.get();
        let theme = cx.theme;
        let radii = theme.shape().panel();
        cx.canvas
            .fill_round_rect(b, radii, &Paint::from(theme.surface()));
        cx.canvas.push_clip(b, radii);

        let lw = self.label_width.min((b.w * 0.6).max(40.0));
        let ls = Self::label_style();
        let lo = cx.font.options(&ls);
        let stripe_bg = Color::blend_over(theme.border().with_alpha(40), theme.surface());

        for (i, row) in self.rows.iter().enumerate() {
            if self.striped && i % 2 == 1 {
                cx.canvas.fill_rect(row.rect, stripe_bg);
            }
            if i > 0 {
                cx.canvas.draw_line(
                    Point::new(row.rect.x, row.rect.y),
                    Point::new(row.rect.x + row.rect.w, row.rect.y),
                    theme.divider(),
                );
            }
            let lbl = row.label.get();
            let run = cx.font.fonts().shape(&lbl, lo.font, lo.px);
            let ly = row.rect.y + (row.rect.h - run.line_height) * 0.5;
            cx.draw_run(
                Point::new(row.rect.x + PAD_X, ly),
                &run,
                theme.text_secondary(),
            );
            row.content.paint(cx);
        }

        if self.bordered && !self.rows.is_empty() {
            let col_x = b.x + lw + PAD_X;
            cx.canvas.draw_line(
                Point::new(col_x, b.y),
                Point::new(col_x, b.y + b.h),
                theme.divider(),
            );
        }

        cx.canvas.pop_clip();
        if self.bordered {
            cx.canvas
                .stroke_round_rect(b, radii, 1.0, &Paint::from(theme.border()));
        }
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        event_children(self.rows.iter_mut().map(|r| &mut *r.content), event, cx)
    }

    fn accessibility(&self, node: &mut crate::access::AccessNode) {
        node.role = Some(crate::access::AccessRole::Table);
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let b = self.bounds.get();
        self.rows
            .iter()
            .map(|row| {
                let r = region.clone();
                row.label.subscribe(move || r.borrow_mut().mark(b))
            })
            .collect()
    }

    fn child_count(&self) -> usize {
        self.rows.len()
    }

    fn child(&self, index: usize) -> Option<&dyn Node> {
        self.rows.get(index).map(|r| &*r.content)
    }

    fn child_mut(&mut self, index: usize) -> Option<&mut dyn Node> {
        self.rows.get_mut(index).map(|r| &mut *r.content)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{Theme, LIGHT_THEME};
    use crate::widgets::style::test_support::{paint_node, text_color};
    use crate::widgets::Text;

    #[test]
    fn description_list_paints_labels_and_child_values() {
        let mut dl = DescriptionList::new()
            .striped()
            .bordered()
            .row("OS", Text::new("Linux"))
            .row("Arch", Text::new("x86_64"));
        let buf = paint_node(&mut dl, &LIGHT_THEME);
        assert_eq!(text_color(&buf, "OS"), Some(LIGHT_THEME.text_secondary()));
        assert_eq!(text_color(&buf, "Linux"), Some(LIGHT_THEME.text_primary()));
    }
}
