// SPDX-License-Identifier: MIT OR Apache-2.0
//! Paper switches, sliders, drop-downs, popups, and book-index tabs.

use lipos::layout::{Point, Rect};
use lipos::node::RenderCtx;
use lipos::render::{BoxShadow, Color, Paint, Radii};
use lipos::theme::Elevation;

use super::PaperLook;

/// Switch knob diameter.
const KNOB: f32 = 12.0;

/// A switch: warm pill track with a paper knob and hairline edge.
pub(super) fn switch(look: &PaperLook, cx: &mut RenderCtx<'_>, track: Rect, on: bool) {
    let theme = cx.theme;
    let round = Radii::all(track.h * 0.5);
    let fill = if on {
        theme.accent()
    } else {
        theme.slider_track()
    };
    cx.canvas.fill_round_rect(track, round, &Paint::from(fill));
    if !on {
        cx.canvas
            .stroke_round_rect(track, round, 1.0, &Paint::from(look.mark_border));
    }
    let inset = (track.h - KNOB) * 0.5;
    let x = if on {
        track.x + track.w - inset - KNOB
    } else {
        track.x + inset
    };
    let knob = Rect::new(x, track.y + inset, KNOB, KNOB);
    let knob_fill = if on { look.on_accent } else { look.knob };
    cx.canvas
        .fill_round_rect(knob, Radii::all(KNOB * 0.5), &Paint::from(knob_fill));
    if !on {
        cx.canvas.stroke_round_rect(
            knob,
            Radii::all(KNOB * 0.5),
            1.0,
            &Paint::from(theme.border()),
        );
    }
}

/// A slider: warm track, terracotta fill, and a paper-stock round thumb.
pub(super) fn slider(
    look: &PaperLook,
    cx: &mut RenderCtx<'_>,
    track: Rect,
    filled: Rect,
    thumb: Point,
    dragging: bool,
) {
    let theme = cx.theme;
    let tr = Radii::all(track.h.min(track.w) * 0.5);
    cx.canvas
        .fill_round_rect(track, tr, &Paint::from(theme.slider_track()));
    if filled.w > 0.0 && filled.h > 0.0 {
        cx.canvas
            .fill_round_rect(filled, tr, &Paint::from(theme.accent()));
    }
    let r = theme.metrics().thumb_radius;
    let k = Rect::new(thumb.x - r, thumb.y - r, r * 2.0, r * 2.0);
    let round = Radii::all(r);
    let shadow = BoxShadow {
        color: Color::rgba(0, 0, 0, if dragging { 90 } else { 55 }),
        blur: 3.0,
        offset_x: 0.0,
        offset_y: 1.0,
    };
    cx.canvas.draw_shadow(k, round, &shadow);
    cx.canvas.fill_round_rect(k, round, &Paint::from(look.knob));
    let rim = if dragging {
        theme.accent()
    } else {
        look.mark_border
    };
    cx.canvas.stroke_round_rect(
        k,
        round,
        if dragging { 1.8 } else { 1.0 },
        &Paint::from(rim),
    );
}

/// A drop-down: card-stock button with a subtle chevron.
pub(super) fn dropdown(look: &PaperLook, cx: &mut RenderCtx<'_>, b: Rect, hovered: bool) -> Color {
    let theme = cx.theme;
    let (fill, edge) = if hovered {
        (theme.button_hovered(), look.border_hovered)
    } else {
        (theme.button_normal(), theme.border())
    };
    look.card_box(cx, b, fill, edge, true);
    let cx0 = b.x + b.w - 14.0;
    let cy = b.y + b.h * 0.5;
    let c = theme.text_secondary();
    cx.canvas.stroke_line(
        Point::new(cx0 - 3.5, cy - 1.5),
        Point::new(cx0, cy + 2.0),
        1.5,
        c,
    );
    cx.canvas.stroke_line(
        Point::new(cx0, cy + 2.0),
        Point::new(cx0 + 3.5, cy - 1.5),
        1.5,
        c,
    );
    theme.text_primary()
}

/// A popup: card-stock panel with soft warm shadow and ruled border.
pub(super) fn popup(look: &PaperLook, cx: &mut RenderCtx<'_>, b: Rect) {
    let theme = cx.theme;
    let shape = theme.shape();
    if let Some(shadow) = theme.elevation(Elevation::Popup) {
        cx.canvas.draw_shadow(b, shape.panel(), &shadow);
    }
    cx.canvas
        .fill_round_rect(b, shape.panel(), &Paint::from(look.well));
    cx.canvas.stroke_round_rect(
        b,
        shape.panel(),
        shape.border_width,
        &Paint::from(theme.border()),
    );
}

/// A popup row: warm wash when selected, subtle tint when hovered.
pub(super) fn popup_row(
    look: &PaperLook,
    cx: &mut RenderCtx<'_>,
    row: Rect,
    hovered: bool,
    selected: bool,
) -> Color {
    let theme = cx.theme;
    let r = Radii::all(3.0);
    let row = Rect::new(row.x + 2.0, row.y + 1.0, row.w - 4.0, row.h - 2.0);
    if selected {
        cx.canvas
            .fill_round_rect(row, r, &Paint::from(theme.list_selected_bg()));
    } else if hovered {
        cx.canvas
            .fill_round_rect(row, r, &Paint::from(look.row_hovered));
    }
    if selected {
        theme.list_selected_fg()
    } else {
        theme.text_primary()
    }
}

/// An editorial book-index tab: active tab gets a 2 px terracotta bottom rule.
pub(super) fn tab(
    _look: &PaperLook,
    cx: &mut RenderCtx<'_>,
    tab: Rect,
    bar: Rect,
    selected: bool,
) -> Color {
    let theme = cx.theme;
    if !selected {
        return theme.text_secondary();
    }
    let underline = Rect::new(
        tab.x + 4.0,
        bar.y + bar.h - 2.0,
        (tab.w - 8.0).max(0.0),
        2.0,
    );
    cx.canvas.fill_rect(underline, theme.accent());
    theme.text_primary()
}
