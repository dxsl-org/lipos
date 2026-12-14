// SPDX-License-Identifier: MIT OR Apache-2.0
//! Drawing: custom paint through the Canvas API.

use lipos::prelude::widget::*;
use lipos::render::BoxShadow;

use crate::showcase::{note, sample};

pub fn section() -> impl IntoNode {
    let radius = Signal::new(12.0f32);
    let dots: Signal<Vec<Point>> = Signal::new(Vec::new());
    crate::showcase::section(
        "Drawing",
        "Paint anything with the Canvas API, inside the widget tree (clipped to its bounds).",
        lipos::column![
            sample(
                "fill_rect / fill_round_rect / stroke_round_rect",
                Drawing::new(shapes).width(420.0).height(90.0),
            ),
            sample(
                "Paint::linear / Paint::radial (gradients)",
                Drawing::new(gradients).width(420.0).height(90.0),
            ),
            sample(
                "draw_line / stroke_line / draw_text",
                Drawing::new(lines_and_text).width(420.0).height(90.0),
            ),
            sample(
                "push_clip / push_opacity / draw_shadow",
                Drawing::new(clip_and_opacity).width(420.0).height(90.0),
            ),
            sample(
                ".redraw(&signal) — corner radius from the slider",
                lipos::column![
                    Slider::new(&radius).minimum(0.0).maximum(45.0).width(200.0),
                    Drawing::new({
                        let radius = radius.clone();
                        move |cx, b| {
                            let r = Rect::new(b.x + 8.0, b.y + 8.0, 160.0, b.h - 16.0);
                            let paint = Paint::from(cx.theme.accent());
                            cx.canvas
                                .fill_round_rect(r, Radii::all(radius.value()), &paint);
                        }
                    })
                    .redraw(&radius)
                    .width(420.0)
                    .height(90.0),
                ]
                .gap(8.0),
            ),
            sample(
                ".on_event(…) — click to drop dots",
                Drawing::new({
                    let dots = dots.clone();
                    move |cx, b| {
                        let border = Paint::from(cx.theme.border());
                        cx.canvas
                            .stroke_round_rect(b, Radii::all(6.0), 1.0, &border);
                        let dot = Paint::from(cx.theme.accent());
                        for p in dots.get().iter() {
                            let r = Rect::new(b.x + p.x - 5.0, b.y + p.y - 5.0, 10.0, 10.0);
                            cx.canvas.fill_round_rect(r, Radii::all(5.0), &dot);
                        }
                    }
                })
                .on_event({
                    let dots = dots.clone();
                    move |event, b, cx| match event {
                        Event::MousePress { pos, .. } if b.contains(*pos) => {
                            dots.update(|d| d.push(Point::new(pos.x - b.x, pos.y - b.y)));
                            cx.repaint(b);
                            true
                        }
                        _ => false,
                    }
                })
                .width(420.0)
                .height(120.0),
            ),
            note("Use theme colours (cx.theme) so a drawing follows the design and dark mode."),
        ]
        .gap(12.0),
    )
}

fn shapes(cx: &mut RenderCtx<'_>, b: Rect) {
    let t = cx.theme;
    let (accent, surface, border) = (t.accent(), t.surface(), t.border());
    cx.canvas
        .fill_rect(Rect::new(b.x, b.y + 10.0, 70.0, 70.0), accent);
    let card = Rect::new(b.x + 90.0, b.y + 10.0, 120.0, 70.0);
    cx.canvas
        .fill_round_rect(card, Radii::all(12.0), &Paint::from(surface));
    cx.canvas
        .stroke_round_rect(card, Radii::all(12.0), 2.0, &Paint::from(border));
    let pill = Rect::new(b.x + 230.0, b.y + 25.0, 120.0, 40.0);
    cx.canvas
        .fill_round_rect(pill, Radii::all(20.0), &Paint::from(accent));
    let tab = Radii {
        top_left: 16.0,
        top_right: 16.0,
        bottom_right: 0.0,
        bottom_left: 0.0,
    };
    let r = Rect::new(b.x + 365.0, b.y + 20.0, 50.0, 60.0);
    cx.canvas
        .fill_round_rect(r, tab, &Paint::from(accent.with_alpha(140)));
}

fn gradients(cx: &mut RenderCtx<'_>, b: Rect) {
    let a = cx.theme.accent();
    let s = cx.theme.surface();
    let sky = Paint::linear(
        90.0,
        [Color::rgb(0x1e, 0x88, 0xe5), Color::rgb(0xff, 0xb3, 0x47)],
    );
    let r = Radii::all(10.0);
    cx.canvas
        .fill_round_rect(Rect::new(b.x, b.y + 5.0, 130.0, 80.0), r, &sky);
    let three = Paint::linear(0.0, [a, s, a]);
    cx.canvas
        .fill_round_rect(Rect::new(b.x + 145.0, b.y + 5.0, 130.0, 80.0), r, &three);
    let glow = Paint::radial([a, a.with_alpha(0)]);
    cx.canvas.fill_round_rect(
        Rect::new(b.x + 290.0, b.y + 5.0, 80.0, 80.0),
        Radii::all(40.0),
        &glow,
    );
}

fn lines_and_text(cx: &mut RenderCtx<'_>, b: Rect) {
    let fg = cx.theme.text_primary();
    let accent = cx.theme.accent();
    for i in 0..6 {
        let x = b.x + 10.0 + i as f32 * 12.0;
        cx.canvas.draw_line(
            Point::new(x, b.y + 10.0),
            Point::new(x + 30.0, b.y + 80.0),
            fg,
        );
    }
    cx.canvas.stroke_line(
        Point::new(b.x + 110.0, b.y + 80.0),
        Point::new(b.x + 190.0, b.y + 10.0),
        4.0,
        accent,
    );
    cx.draw_text(
        Point::new(b.x + 210.0, b.y + 20.0),
        "draw_text: Xin chào!",
        fg,
    );
    cx.draw_text_at_size(
        Point::new(b.x + 210.0, b.y + 45.0),
        "at_size 22",
        accent,
        22.0,
    );
}

fn clip_and_opacity(cx: &mut RenderCtx<'_>, b: Rect) {
    let a = cx.theme.accent();
    let clip = Rect::new(b.x, b.y + 10.0, 120.0, 70.0);
    cx.canvas.push_clip(clip, Radii::all(35.0));
    for i in 0..8 {
        let x = b.x + i as f32 * 16.0;
        let c = if i % 2 == 0 {
            a
        } else {
            cx.theme.text_primary()
        };
        cx.canvas.fill_rect(Rect::new(x, b.y, 16.0, b.h), c);
    }
    cx.canvas.pop_clip();
    for (i, alpha) in [1.0, 0.6, 0.3].into_iter().enumerate() {
        cx.canvas.push_opacity(alpha);
        let r = Rect::new(b.x + 140.0 + i as f32 * 45.0, b.y + 15.0, 60.0, 60.0);
        cx.canvas
            .fill_round_rect(r, Radii::all(8.0), &Paint::from(a));
        cx.canvas.pop_opacity();
    }
    let card = Rect::new(b.x + 320.0, b.y + 20.0, 80.0, 50.0);
    let shadow = BoxShadow {
        color: Color::rgba(0, 0, 0, 90),
        blur: 12.0,
        offset_x: 0.0,
        offset_y: 4.0,
    };
    cx.canvas.draw_shadow(card, Radii::all(8.0), &shadow);
    cx.canvas
        .fill_round_rect(card, Radii::all(8.0), &Paint::from(cx.theme.surface()));
}
