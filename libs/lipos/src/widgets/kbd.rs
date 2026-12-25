// SPDX-License-Identifier: MIT OR Apache-2.0
//! Kbd — keyboard shortcut keycap display (e.g. `Ctrl+Shift+P`).

extern crate alloc;
use alloc::{string::String, vec::Vec};
use core::cell::Cell;

use crate::canvas::{Paint, Radii};
use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx};
use crate::layout::{Constraints, Point, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;
use crate::text::{FontFamily, FontWeight, TextStyle};
use crate::value::Value;

const CAP_PAD_X: f32 = 6.0;
const CAP_PAD_Y: f32 = 2.0;
const SEP_GAP: f32 = 4.0;

/// Split a shortcut string like `"Ctrl+Shift+P"` or `"Ctrl++"` into individual keycaps.
fn split_keys(keys: &str) -> Vec<&str> {
    if keys.is_empty() {
        return Vec::new();
    }
    if keys == "+" {
        return alloc::vec!["+"];
    }
    let mut parts = Vec::new();
    let mut rest = keys;
    while !rest.is_empty() {
        if rest == "+" {
            parts.push("+");
            break;
        }
        if let Some(pos) = rest.find('+') {
            let head = rest[..pos].trim();
            if !head.is_empty() {
                parts.push(head);
            }
            rest = &rest[pos + 1..];
            if rest == "+" {
                parts.push("+");
                break;
            }
        } else {
            let tail = rest.trim();
            if !tail.is_empty() {
                parts.push(tail);
            }
            break;
        }
    }
    parts
}

/// Tactile keyboard shortcut keycap widget.
pub struct Kbd {
    keys: Value<String>,
    bounds: Cell<Rect>,
}

impl Kbd {
    /// Display `keys` (separated by `+`) as keycap badges.
    pub fn new(keys: impl Into<Value<String>>) -> Self {
        Self {
            keys: keys.into(),
            bounds: Cell::new(Rect::ZERO),
        }
    }

    fn cap_style() -> TextStyle {
        TextStyle {
            size: Some(12.0),
            weight: FontWeight::SemiBold,
            family: FontFamily::Mono,
            ..TextStyle::default()
        }
    }
}

impl Node for Kbd {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let ts = Self::cap_style();
        let o = cx.font.options(&ts);
        let fonts = cx.font.fonts();
        let raw = self.keys.get();
        let parts = split_keys(&raw);
        let sep_w = fonts.measure("+", o.font, o.px);
        let line_h = fonts.line_height(o.font, o.px);
        let cap_h = (line_h + CAP_PAD_Y * 2.0 + 2.0).max(22.0);
        let mut total_w = 0.0f32;
        for (i, part) in parts.iter().enumerate() {
            if i > 0 {
                total_w += SEP_GAP + sep_w + SEP_GAP;
            }
            let w = (fonts.measure(part, o.font, o.px) + CAP_PAD_X * 2.0).max(20.0);
            total_w += w;
        }
        let size = constraints.constrain(Size::new(total_w, cap_h));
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
        let ts = Self::cap_style();
        let o = cx.font.options(&ts);
        let raw = self.keys.get();
        let parts = split_keys(&raw);
        let sep_run = cx.font.fonts().shape("+", o.font, o.px);
        let mut x = b.x;
        for (i, part) in parts.iter().enumerate() {
            if i > 0 {
                x += SEP_GAP;
                let sy = b.y + (b.h - sep_run.line_height) * 0.5;
                cx.draw_run(Point::new(x, sy), &sep_run, theme.text_secondary());
                x += sep_run.width + SEP_GAP;
            }
            let run = cx.font.fonts().shape(part, o.font, o.px);
            let w = (run.width + CAP_PAD_X * 2.0).max(20.0);
            let cap = Rect::new(x, b.y, w, b.h);
            let r = Radii::all(4.0);
            // Subtle bottom edge bevel for tactile keycap depth.
            let bevel = Rect::new(cap.x, cap.y + 1.0, cap.w, (cap.h - 1.0).max(0.0));
            cx.canvas
                .fill_round_rect(bevel, r, &Paint::from(theme.border()));
            let face = Rect::new(cap.x, cap.y, cap.w, (cap.h - 2.0).max(0.0));
            cx.canvas
                .fill_round_rect(face, r, &Paint::from(theme.button_normal()));
            cx.canvas
                .stroke_round_rect(face, r, 1.0, &Paint::from(theme.border()));
            let tx = face.x + (face.w - run.width) * 0.5;
            let ty = face.y + (face.h - run.line_height) * 0.5;
            cx.draw_run(Point::new(tx, ty), &run, theme.text_primary());
            x += w;
        }
    }

    fn event(&mut self, _event: &Event, _cx: &EventCx<'_>) -> bool {
        false
    }

    fn accessibility(&self, node: &mut crate::access::AccessNode) {
        node.role = Some(crate::access::AccessRole::Label);
        node.label.clone_from(&self.keys.get());
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        alloc::vec![self
            .keys
            .subscribe(move || region.borrow_mut().request_layout())]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{Theme, LIGHT_THEME};
    use crate::widgets::style::test_support::{paint_node, text_color};

    #[test]
    fn splits_shortcuts_including_literal_plus_and_paints_keycaps() {
        assert_eq!(split_keys("Ctrl+Shift+P"), ["Ctrl", "Shift", "P"]);
        assert_eq!(split_keys("Ctrl++"), ["Ctrl", "+"]);
        assert_eq!(split_keys("+"), ["+"]);

        let mut kbd = Kbd::new("Ctrl+K");
        let buf = paint_node(&mut kbd, &LIGHT_THEME);
        assert_eq!(text_color(&buf, "Ctrl"), Some(LIGHT_THEME.text_primary()));
        assert_eq!(text_color(&buf, "K"), Some(LIGHT_THEME.text_primary()));
        assert_eq!(text_color(&buf, "+"), Some(LIGHT_THEME.text_secondary()));
    }
}
