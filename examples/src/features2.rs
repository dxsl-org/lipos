// SPDX-License-Identifier: MIT OR Apache-2.0
//! Rust functions the `.lipos` files of this group name.

use lipos::prelude::widget::*;

/// Paint function for `drawing.lipos`: a rounded gauge filled to `level` (0..1).
pub fn gauge_painter(level: Signal<f32>) -> impl Fn(&mut RenderCtx<'_>, Rect) + 'static {
    move |cx, r| {
        let track = Paint::from(Color::rgb(220, 224, 230));
        let fill = Paint::from(Color::rgb(34, 139, 230));
        cx.canvas.fill_round_rect(r, Radii::all(r.h / 2.0), &track);
        let w = r.w * level.get().clamp(0.0, 1.0);
        if w > 0.0 {
            cx.canvas
                .fill_round_rect(Rect::new(r.x, r.y, w, r.h), Radii::all(r.h / 2.0), &fill);
        }
    }
}

/// Spans for `rich_text.lipos`.
pub fn intro_spans() -> Vec<TextSpan> {
    vec![
        TextSpan::bold("RichText"),
        TextSpan::plain(" mixes "),
        TextSpan::italic("styles"),
        TextSpan::plain(", "),
        TextSpan::code("code"),
        TextSpan::plain(", "),
        TextSpan::plain("colors").color(Color::rgb(200, 40, 40)),
        TextSpan::plain(" and "),
        TextSpan::link("links", "https://lipos.dev"),
        TextSpan::plain("."),
    ]
}
