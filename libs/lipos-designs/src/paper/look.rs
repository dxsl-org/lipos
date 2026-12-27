// SPDX-License-Identifier: MIT OR Apache-2.0
//! Paper controls: tactile card-stock buttons, ruled editorial text fields,
//! warm ink check marks, and terracotta focus rings.

use lipos::layout::{Point, Rect, Size};
use lipos::node::RenderCtx;
use lipos::render::{Color, Paint, Radii};
use lipos::theme::{ControlKind, Look, Theme};

use super::{look_panels, PaperLook};

/// Switch track.
const SWITCH: Size = Size { w: 28.0, h: 16.0 };
/// Progress track thickness.
const PROGRESS: f32 = 4.0;

impl PaperLook {
    /// A card-stock control box: fill, ruled outline, and a tactile 1 px bottom
    /// edge when not pressed.
    pub(super) fn card_box(
        &self,
        cx: &mut RenderCtx<'_>,
        b: Rect,
        fill: Color,
        edge: Color,
        raised: bool,
    ) {
        let shape = cx.theme.shape();
        let r = shape.control();
        cx.canvas.fill_round_rect(b, r, &Paint::from(fill));
        cx.canvas
            .stroke_round_rect(b, r, shape.border_width, &Paint::from(edge));
        if raised {
            let rad = shape.control_radius;
            let y = b.y + b.h - 1.0;
            cx.canvas.draw_line(
                Point::new(b.x + rad, y),
                Point::new(b.x + b.w - rad, y),
                self.rule_bottom,
            );
        }
    }
}

impl Look for PaperLook {
    fn button(&self, cx: &mut RenderCtx<'_>, b: Rect, hovered: bool, pressed: bool) -> Color {
        let theme = cx.theme;
        let (fill, edge) = if pressed {
            (theme.button_pressed(), theme.border())
        } else if hovered {
            (theme.button_hovered(), self.border_hovered)
        } else {
            (theme.button_normal(), theme.border())
        };
        self.card_box(cx, b, fill, edge, !pressed);
        theme.text_primary()
    }

    fn text_field(&self, cx: &mut RenderCtx<'_>, b: Rect, focused: bool) {
        let theme = cx.theme;
        let shape = theme.shape();
        let r = shape.control();
        let (fill, edge) = if focused {
            (theme.input_focused_bg(), theme.input_focused_border())
        } else {
            (theme.input_bg(), theme.border())
        };
        cx.canvas.fill_round_rect(b, r, &Paint::from(fill));
        cx.canvas
            .stroke_round_rect(b, r, shape.border_width, &Paint::from(edge));
        if focused {
            let rule = Rect::new(b.x + 1.0, b.y + b.h - 2.0, (b.w - 2.0).max(0.0), 2.0);
            cx.canvas.fill_rect(rule, theme.accent());
        }
    }

    fn check_box(&self, cx: &mut RenderCtx<'_>, b: Rect, checked: bool) {
        let theme = cx.theme;
        let r = Radii::all(3.0);
        if checked {
            cx.canvas
                .fill_round_rect(b, r, &Paint::from(theme.accent()));
            let s = b.w;
            let w = theme.metrics().indicator_stroke;
            let p1 = Point::new(b.x + s * 0.24, b.y + s * 0.52);
            let p2 = Point::new(b.x + s * 0.42, b.y + s * 0.70);
            let p3 = Point::new(b.x + s * 0.76, b.y + s * 0.31);
            cx.canvas.stroke_line(p1, p2, w, self.on_accent);
            cx.canvas.stroke_line(p2, p3, w, self.on_accent);
        } else {
            cx.canvas.fill_round_rect(b, r, &Paint::from(self.well));
            cx.canvas
                .stroke_round_rect(b, r, 1.0, &Paint::from(self.mark_border));
        }
    }

    fn radio(&self, cx: &mut RenderCtx<'_>, b: Rect, selected: bool) {
        let theme = cx.theme;
        let d = b.w;
        let round = Radii::all(d * 0.5);
        if selected {
            cx.canvas
                .fill_round_rect(b, round, &Paint::from(theme.accent()));
            let dot = d * 0.4;
            let o = (d - dot) * 0.5;
            let inner = Rect::new(b.x + o, b.y + o, dot, dot);
            cx.canvas
                .fill_round_rect(inner, Radii::all(dot * 0.5), &Paint::from(self.on_accent));
        } else {
            cx.canvas.fill_round_rect(b, round, &Paint::from(self.well));
            cx.canvas
                .stroke_round_rect(b, round, 1.0, &Paint::from(self.mark_border));
        }
    }

    fn switch_size(&self, _theme: &dyn Theme) -> Size {
        SWITCH
    }

    fn switch(&self, cx: &mut RenderCtx<'_>, track: Rect, on: bool) {
        look_panels::switch(self, cx, track, on);
    }

    fn slider(
        &self,
        cx: &mut RenderCtx<'_>,
        track: Rect,
        filled: Rect,
        thumb: Point,
        dragging: bool,
    ) {
        look_panels::slider(self, cx, track, filled, thumb, dragging);
    }

    fn progress_thickness(&self, _theme: &dyn Theme) -> f32 {
        PROGRESS
    }

    fn progress(
        &self,
        cx: &mut RenderCtx<'_>,
        b: Rect,
        fill: Rect,
        track: Color,
        fill_color: Color,
    ) {
        let r = Radii::all(b.h.min(b.w) * 0.5);
        cx.canvas.fill_round_rect(b, r, &Paint::from(track));
        if fill.w > 0.0 && fill.h > 0.0 {
            cx.canvas.fill_round_rect(fill, r, &Paint::from(fill_color));
        }
    }

    fn dropdown(&self, cx: &mut RenderCtx<'_>, b: Rect, hovered: bool) -> Color {
        look_panels::dropdown(self, cx, b, hovered)
    }

    fn popup(&self, cx: &mut RenderCtx<'_>, b: Rect) {
        look_panels::popup(self, cx, b);
    }

    fn popup_row(&self, cx: &mut RenderCtx<'_>, row: Rect, hovered: bool, selected: bool) -> Color {
        look_panels::popup_row(self, cx, row, hovered, selected)
    }

    fn scrollbar(&self, cx: &mut RenderCtx<'_>, _track: Option<Rect>, thumb: Rect) {
        let r = Radii::all(thumb.w.min(thumb.h) * 0.5);
        cx.canvas
            .fill_round_rect(thumb, r, &Paint::from(self.thumb));
    }

    fn tab(&self, cx: &mut RenderCtx<'_>, tab: Rect, bar: Rect, selected: bool) -> Color {
        look_panels::tab(self, cx, tab, bar, selected)
    }

    fn tab_bar(&self, cx: &mut RenderCtx<'_>, bar: Rect) {
        let rule = Rect::new(bar.x, bar.y + bar.h - 1.0, bar.w, 1.0);
        cx.canvas.fill_rect(rule, cx.theme.divider());
    }

    fn focus_ring(&self, cx: &mut RenderCtx<'_>, b: Rect, _kind: ControlKind) {
        let theme = cx.theme;
        let ring = theme.focus_ring();
        let o = ring.offset;
        let r = Radii::all(theme.shape().control_radius + o);
        let outer = Rect::new(b.x - o, b.y - o, b.w + o * 2.0, b.h + o * 2.0);
        cx.canvas
            .stroke_round_rect(outer, r, ring.width, &Paint::from(ring.color));
    }
}
