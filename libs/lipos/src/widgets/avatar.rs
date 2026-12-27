// SPDX-License-Identifier: MIT OR Apache-2.0
//! Avatar — circular user/entity badge displaying an image or initials with an
//! optional presence status indicator.

extern crate alloc;
use alloc::{string::String, vec::Vec};
use core::cell::Cell;

use crate::canvas::{Bitmap, Color, Paint, Radii};
use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx};
use crate::layout::{Constraints, Point, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;
use crate::text::{FontWeight, TextStyle};
use crate::value::Value;
use crate::widgets::style;

/// Presence dot displayed at the bottom-right corner of an [`Avatar`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum AvatarStatus {
    /// No presence indicator.
    #[default]
    None,
    /// Online / available (green).
    Online,
    /// Busy / do not disturb (red).
    Busy,
    /// Away / idle (amber).
    Away,
    /// Offline (muted grey).
    Offline,
}

/// Curated palette for deterministic fallback initials backgrounds.
const PALETTE: [Color; 8] = [
    Color::rgb(59, 130, 246),
    Color::rgb(16, 185, 129),
    Color::rgb(245, 158, 11),
    Color::rgb(239, 68, 68),
    Color::rgb(139, 92, 246),
    Color::rgb(236, 72, 153),
    Color::rgb(20, 184, 166),
    Color::rgb(99, 102, 241),
];

/// Extract 1–2 uppercase initials from `name` (Unicode-aware).
fn initials(name: &str) -> String {
    let mut words = name.split_whitespace();
    let Some(first) = words.next() else {
        return String::from("?");
    };
    let mut out = String::new();
    if let Some(c) = first.chars().next() {
        for uc in c.to_uppercase() {
            out.push(uc);
        }
    }
    if let Some(last) = words.last() {
        if let Some(c) = last.chars().next() {
            for uc in c.to_uppercase() {
                out.push(uc);
            }
        }
    }
    if out.is_empty() {
        String::from("?")
    } else {
        out
    }
}

fn color_for_name(name: &str) -> Color {
    let hash = name.bytes().fold(2166136261u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(16777619)
    });
    PALETTE[(hash as usize) % PALETTE.len()]
}

/// Circular avatar showing a bitmap image or auto-computed initials.
pub struct Avatar {
    name: Value<String>,
    image: Option<Value<Option<Bitmap>>>,
    size: f32,
    status: AvatarStatus,
    color: Option<Color>,
    bounds: Cell<Rect>,
}

impl Avatar {
    /// An avatar for `name` (32 × 32 logical pixels by default).
    pub fn new(name: impl Into<Value<String>>) -> Self {
        Self {
            name: name.into(),
            image: None,
            size: 32.0,
            status: AvatarStatus::None,
            color: None,
            bounds: Cell::new(Rect::ZERO),
        }
    }

    /// Optional bitmap image clipped inside the circle (falls back to initials when `None`).
    pub fn image(mut self, image: impl Into<Value<Option<Bitmap>>>) -> Self {
        self.image = Some(image.into());
        self
    }

    /// Diameter in logical pixels (default 32).
    pub fn size(mut self, px: f32) -> Self {
        self.size = px.max(16.0);
        self
    }

    /// Presence status indicator dot (default: [`AvatarStatus::None`]).
    pub fn status(mut self, status: AvatarStatus) -> Self {
        self.status = status;
        self
    }

    /// Explicit background colour for the initials circle.
    pub fn color(mut self, color: Color) -> Self {
        self.color = Some(color);
        self
    }
}

impl Node for Avatar {
    fn layout(&mut self, constraints: Constraints, _cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let size = constraints.constrain(Size::new(self.size, self.size));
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
        let side = b.w.min(b.h);
        let circle = Rect::new(
            b.x + (b.w - side) * 0.5,
            b.y + (b.h - side) * 0.5,
            side,
            side,
        );
        let radii = Radii::all(side * 0.5);
        let theme = cx.theme;

        let drawn_bitmap = self
            .image
            .as_ref()
            .and_then(|v| v.get().clone())
            .map(|bmp| {
                cx.canvas.push_clip(circle, radii);
                cx.canvas.draw_bitmap(circle, &bmp);
                cx.canvas.pop_clip();
            })
            .is_some();

        if !drawn_bitmap {
            let name = self.name.get();
            let fill = self.color.unwrap_or_else(|| color_for_name(&name));
            cx.canvas.fill_round_rect(circle, radii, &Paint::from(fill));
            let text = initials(&name);
            let ts = TextStyle {
                size: Some((side * 0.42).clamp(10.0, 28.0)),
                weight: FontWeight::SemiBold,
                ..TextStyle::default()
            };
            let o = cx.font.options(&ts);
            let run = cx.font.fonts().shape(&text, o.font, o.px);
            let tx = circle.x + (circle.w - run.width) * 0.5;
            let ty = circle.y + (circle.h - run.line_height) * 0.5;
            cx.draw_run(Point::new(tx, ty), &run, style::text_on(theme, fill));
        }

        let status_color = match self.status {
            AvatarStatus::None => None,
            AvatarStatus::Online => Some(theme.badge_success()),
            AvatarStatus::Busy => Some(theme.badge_error()),
            AvatarStatus::Away => Some(theme.badge_dirty()),
            AvatarStatus::Offline => Some(theme.text_secondary()),
        };
        if let Some(dot_color) = status_color {
            let dot_d = (side * 0.28).clamp(8.0, 14.0);
            let halo = Rect::new(
                circle.x + circle.w - dot_d,
                circle.y + circle.h - dot_d,
                dot_d,
                dot_d,
            );
            cx.canvas
                .fill_round_rect(halo, Radii::all(dot_d * 0.5), &Paint::from(theme.surface()));
            let inner = halo.inset(1.5);
            cx.canvas
                .fill_round_rect(inner, Radii::all(inner.w * 0.5), &Paint::from(dot_color));
        }
    }

    fn event(&mut self, _event: &Event, _cx: &EventCx<'_>) -> bool {
        false
    }

    fn accessibility(&self, node: &mut crate::access::AccessNode) {
        node.role = Some(crate::access::AccessRole::Image);
        node.label.clone_from(&self.name.get());
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let b = self.bounds.get();
        let r2 = region.clone();
        let mut handles = alloc::vec![self.name.subscribe(move || region.borrow_mut().mark(b))];
        if let Some(img) = &self.image {
            handles.push(img.subscribe(move || r2.borrow_mut().mark(b)));
        }
        handles
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{Theme, LIGHT_THEME};
    use crate::widgets::style::test_support::{fills, paint_node, text_color};

    #[test]
    fn computes_unicode_initials_and_paints_status_dot() {
        assert_eq!(initials("Nguyễn Văn An"), "NA");
        assert_eq!(initials("Alice"), "A");
        assert_eq!(initials(""), "?");

        let mut av = Avatar::new("Nguyễn Văn An")
            .size(40.0)
            .status(AvatarStatus::Online);
        let buf = paint_node(&mut av, &LIGHT_THEME);
        assert!(text_color(&buf, "NA").is_some());
        assert_eq!(fills(&buf).last().unwrap().1, LIGHT_THEME.badge_success());
    }
}
