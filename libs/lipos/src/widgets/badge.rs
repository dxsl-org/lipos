// SPDX-License-Identifier: MIT OR Apache-2.0
//! Badge — a compact pill or status dot showing counts, tags, or states.

extern crate alloc;
use alloc::{string::String, vec::Vec};
use core::cell::Cell;

use crate::canvas::{Color, Paint, Radii};
use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx};
use crate::layout::{Constraints, Point, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;
use crate::text::{FontWeight, TextStyle};
use crate::theme::Theme;
use crate::value::Value;
use crate::widgets::style;

/// Semantic tone of a [`Badge`] or [`Tag`](super::Tag).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum BadgeKind {
    /// Theme accent highlight.
    #[default]
    Accent,
    /// Neutral muted surface pill.
    Neutral,
    /// Informational blue highlight (`badge_attention`).
    Info,
    /// Positive / healthy status (`badge_success`).
    Success,
    /// Caution / dirty state (`badge_dirty`).
    Warning,
    /// Failure / destructive alert (`badge_error`).
    Error,
}

impl BadgeKind {
    pub(crate) fn color(self, theme: &dyn Theme) -> Color {
        match self {
            Self::Accent => theme.accent(),
            Self::Neutral => theme.button_normal(),
            Self::Info => theme.badge_attention(),
            Self::Success => theme.badge_success(),
            Self::Warning => theme.badge_dirty(),
            Self::Error => theme.badge_error(),
        }
    }
}

const PAD_X: f32 = 8.0;
const PAD_Y: f32 = 2.0;
const DOT_SIZE: f32 = 8.0;
const DOT_GAP: f32 = 6.0;

/// Compact status pill or indicator dot.
pub struct Badge {
    text: Value<String>,
    kind: BadgeKind,
    dot: bool,
    bounds: Cell<Rect>,
}

impl Badge {
    /// A badge displaying `text`.
    pub fn new(text: impl Into<Value<String>>) -> Self {
        Self {
            text: text.into(),
            kind: BadgeKind::Accent,
            dot: false,
            bounds: Cell::new(Rect::ZERO),
        }
    }

    /// Semantic colour tone (default: [`BadgeKind::Accent`]).
    pub fn kind(mut self, kind: BadgeKind) -> Self {
        self.kind = kind;
        self
    }

    /// Render as a small status dot (with optional label beside it).
    pub fn dot(mut self) -> Self {
        self.dot = true;
        self
    }

    fn text_style() -> TextStyle {
        TextStyle {
            size: Some(12.0),
            weight: FontWeight::SemiBold,
            ..TextStyle::default()
        }
    }
}

impl Node for Badge {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let style = Self::text_style();
        let o = cx.font.options(&style);
        let fonts = cx.font.fonts();
        let label = self.text.get();
        let desired = if self.dot {
            if label.is_empty() {
                Size::new(DOT_SIZE, DOT_SIZE)
            } else {
                let run = fonts.shape(&label, o.font, o.px);
                Size::new(
                    PAD_X * 2.0 + DOT_SIZE + DOT_GAP + run.width,
                    (run.line_height + PAD_Y * 2.0).max(20.0),
                )
            }
        } else {
            let run = fonts.shape(&label, o.font, o.px);
            Size::new(
                (run.width + PAD_X * 2.0).max(20.0),
                (run.line_height + PAD_Y * 2.0).max(20.0),
            )
        };
        let size = constraints.constrain(desired);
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
        let tone = self.kind.color(theme);
        let label = self.text.get();
        let pill = Radii::all(b.h * 0.5);

        if self.dot {
            if label.is_empty() {
                let d = b.w.min(b.h);
                let dot_rect = Rect::new(b.x + (b.w - d) * 0.5, b.y + (b.h - d) * 0.5, d, d);
                cx.canvas
                    .fill_round_rect(dot_rect, Radii::all(d * 0.5), &Paint::from(tone));
                return;
            }
            cx.canvas
                .fill_round_rect(b, pill, &Paint::from(theme.surface()));
            cx.canvas
                .stroke_round_rect(b, pill, 1.0, &Paint::from(theme.border()));
            let dot_rect = Rect::new(
                b.x + PAD_X,
                b.y + (b.h - DOT_SIZE) * 0.5,
                DOT_SIZE,
                DOT_SIZE,
            );
            cx.canvas
                .fill_round_rect(dot_rect, Radii::all(DOT_SIZE * 0.5), &Paint::from(tone));
            let ts = Self::text_style();
            let o = cx.font.options(&ts);
            let run = cx.font.fonts().shape(&label, o.font, o.px);
            let tx = b.x + PAD_X + DOT_SIZE + DOT_GAP;
            let ty = b.y + (b.h - run.line_height) * 0.5;
            cx.draw_run(Point::new(tx, ty), &run, theme.text_primary());
            return;
        }

        let fg = if self.kind == BadgeKind::Neutral {
            cx.canvas
                .fill_round_rect(b, pill, &Paint::from(theme.button_normal()));
            cx.canvas
                .stroke_round_rect(b, pill, 1.0, &Paint::from(theme.border()));
            theme.text_primary()
        } else {
            cx.canvas.fill_round_rect(b, pill, &Paint::from(tone));
            style::text_on(theme, tone)
        };

        if !label.is_empty() {
            let ts = Self::text_style();
            let o = cx.font.options(&ts);
            let run = cx.font.fonts().shape(&label, o.font, o.px);
            let tx = b.x + (b.w - run.width) * 0.5;
            let ty = b.y + (b.h - run.line_height) * 0.5;
            cx.draw_run(Point::new(tx, ty), &run, fg);
        }
    }

    fn event(&mut self, _event: &Event, _cx: &EventCx<'_>) -> bool {
        false
    }

    fn accessibility(&self, node: &mut crate::access::AccessNode) {
        node.role = Some(crate::access::AccessRole::Label);
        node.label.clone_from(&self.text.get());
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        alloc::vec![self
            .text
            .subscribe(move || region.borrow_mut().request_layout())]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{DARK_THEME, LIGHT_THEME};
    use crate::widgets::style::test_support::{fills, paint_node, text_color};

    #[test]
    fn badge_paints_semantic_colors_and_dot_mode() {
        for theme in [&LIGHT_THEME as &dyn Theme, &DARK_THEME] {
            let mut b = Badge::new("Beta").kind(BadgeKind::Success);
            let buf = paint_node(&mut b, theme);
            assert_eq!(fills(&buf)[0].1, theme.badge_success());
            assert_eq!(
                text_color(&buf, "Beta"),
                Some(style::text_on(theme, theme.badge_success()))
            );

            let mut dot = Badge::new("Live").kind(BadgeKind::Error).dot();
            let buf = paint_node(&mut dot, theme);
            assert_eq!(fills(&buf)[1].1, theme.badge_error());
            assert_eq!(text_color(&buf, "Live"), Some(theme.text_primary()));
        }
    }
}
