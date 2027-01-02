// SPDX-License-Identifier: MIT OR Apache-2.0
//! Drawing a [`TableView`](super::TableView): the header, the rows in view
//! and the scroll bars.

use super::{TableCell, TableView, BAR};
use crate::canvas::{Paint, Radii};
use crate::layout::{Point, Rect};
use crate::render_ctx::RenderCtx;
use crate::theme::Elevation;

const CELL_PAD: f32 = 6.0;

pub(super) fn table<T: Clone + 'static>(t: &TableView<T>, cx: &mut RenderCtx<'_>) {
    let b = t.bounds;
    let theme = cx.theme;
    let body = t.body();
    let xs = t.column_xs();
    let line_h = cx.line_height();
    let text_y = |row_y: f32| row_y + (t.row_h - line_h) * 0.5;

    cx.canvas.fill_rect(b, theme.input_bg());
    cx.canvas
        .push_clip(Rect::new(b.x, b.y, body.w, b.h), Radii::ZERO);

    // Rows in view only.
    let rows = t.rows.get();
    let s = t.scroll.get();
    let first = (s.y / t.row_h) as usize;
    let shown = (body.h / t.row_h) as usize + 2;
    let current = *t.current.get();
    let mut elided_tip: Option<(Rect, alloc::string::String)> = None;
    let hovered = t.hovered_cell.get();
    cx.canvas.push_clip(body, Radii::ZERO);
    for i in first..(first + shown).min(rows.len()) {
        let Some(row) = rows.get(i) else { continue };
        let y = body.y + i as f32 * t.row_h - s.y;
        let selected = i as i32 == current;
        if selected {
            let r = Rect::new(body.x, y, body.w, t.row_h);
            cx.canvas.fill_rect(r, theme.list_selected_bg());
        }
        let fg = if selected {
            theme.list_selected_fg()
        } else {
            theme.text_primary()
        };
        for (col_idx, (col, x)) in t.columns.iter().zip(&xs).enumerate() {
            let w = col.width.get();
            let cell_rect = Rect::new(*x, y, w, t.row_h);
            let value = (col.cell)(&row);
            cx.canvas.push_clip(cell_rect, Radii::ZERO);
            match &value {
                TableCell::Text(text) => {
                    cx.draw_text(Point::new(x + CELL_PAD, text_y(y)), text, fg);
                    if hovered == Some((i, col_idx))
                        && cx.measure(text) > (w - CELL_PAD * 2.0).max(0.0)
                    {
                        elided_tip = Some((cell_rect, text.clone()));
                    }
                }
                TableCell::Badge { text, color } => {
                    let tw = cx.measure(text);
                    let bw = (tw + 12.0).min((w - CELL_PAD * 2.0).max(0.0));
                    let bh = (line_h + 4.0).min((t.row_h - 4.0).max(12.0));
                    let by = y + (t.row_h - bh) * 0.5;
                    cx.canvas.fill_round_rect(
                        Rect::new(x + CELL_PAD, by, bw, bh),
                        Radii::all(4.0),
                        &Paint::from(color.with_alpha(36)),
                    );
                    cx.draw_text(
                        Point::new(x + CELL_PAD + 6.0, by + (bh - line_h) * 0.5),
                        text,
                        *color,
                    );
                }
                TableCell::Meter {
                    ratio,
                    label,
                    color,
                } => {
                    let track_w = ((w - CELL_PAD * 2.0) * 0.55).max(20.0);
                    let track_h = 6.0;
                    let ty = y + (t.row_h - track_h) * 0.5;
                    let track = Rect::new(x + CELL_PAD, ty, track_w, track_h);
                    cx.canvas.fill_round_rect(
                        track,
                        Radii::all(3.0),
                        &Paint::from(theme.divider()),
                    );
                    let fill_w = track_w * ratio.clamp(0.0, 1.0);
                    if fill_w > 0.5 {
                        cx.canvas.fill_round_rect(
                            Rect::new(track.x, ty, fill_w, track_h),
                            Radii::all(3.0),
                            &Paint::from(*color),
                        );
                    }
                    cx.draw_text(Point::new(track.x + track_w + 6.0, text_y(y)), label, fg);
                }
                TableCell::Link { label, .. } => {
                    let lc = if selected { fg } else { theme.accent() };
                    let at = Point::new(x + CELL_PAD, text_y(y));
                    cx.draw_text(at, label, lc);
                    let lw = cx.measure(label);
                    cx.canvas.draw_line(
                        Point::new(at.x, at.y + line_h - 1.0),
                        Point::new(at.x + lw, at.y + line_h - 1.0),
                        lc,
                    );
                }
                TableCell::Action { label, .. } => {
                    let tw = cx.measure(label);
                    let bw = (tw + 14.0).min((w - CELL_PAD * 2.0).max(0.0));
                    let bh = (line_h + 4.0).min((t.row_h - 4.0).max(12.0));
                    let by = y + (t.row_h - bh) * 0.5;
                    let btn = Rect::new(x + CELL_PAD, by, bw, bh);
                    cx.canvas.fill_round_rect(
                        btn,
                        Radii::all(4.0),
                        &Paint::from(theme.button_normal()),
                    );
                    cx.canvas.stroke_round_rect(
                        btn,
                        Radii::all(4.0),
                        1.0,
                        &Paint::from(theme.border()),
                    );
                    cx.draw_text(
                        Point::new(btn.x + 7.0, by + (bh - line_h) * 0.5),
                        label,
                        theme.text_primary(),
                    );
                }
            }
            cx.canvas.pop_clip();
        }
    }
    cx.canvas.pop_clip();

    // The header, over the rows' horizontal scrolling.
    let header = Rect::new(b.x, b.y, b.w, t.row_h);
    cx.canvas.fill_rect(header, theme.surface());
    for (i, (col, x)) in t.columns.iter().zip(&xs).enumerate() {
        let w = col.width.get();
        cx.canvas
            .push_clip(Rect::new(*x, b.y, w, t.row_h), Radii::ZERO);
        let mut title = col.title.clone();
        if let Some((c, ascending)) = t.sorted.get() {
            if c == i {
                title.push_str(if ascending { " ▲" } else { " ▼" });
            }
        }
        cx.draw_text(
            Point::new(x + CELL_PAD, text_y(b.y)),
            &title,
            theme.text_secondary(),
        );
        cx.canvas.pop_clip();
        let edge = x + w - 0.5;
        cx.canvas.draw_line(
            Point::new(edge, b.y + 4.0),
            Point::new(edge, b.y + t.row_h - 4.0),
            theme.divider(),
        );
    }
    cx.canvas.draw_line(
        Point::new(b.x, b.y + t.row_h - 0.5),
        Point::new(b.x + b.w, b.y + t.row_h - 0.5),
        theme.border(),
    );
    cx.canvas.pop_clip();

    // Scroll bars, when the content overflows.
    let dragging = t.scrollbar_drag.get();
    if let Some(v) = t.v_scrollbar() {
        let alpha =
            if dragging.is_some_and(|d| d.axis == super::super::scrollbar::ScrollAxis::Vertical) {
                200
            } else {
                140
            };
        let thumb = theme.text_secondary().with_alpha(alpha);
        cx.canvas.fill_rect(
            Rect::new(b.x + b.w - BAR + 1.0, v.thumb_start, BAR - 2.0, v.thumb_len),
            thumb,
        );
    }
    if let Some(h) = t.h_scrollbar() {
        let alpha = if dragging
            .is_some_and(|d| d.axis == super::super::scrollbar::ScrollAxis::Horizontal)
        {
            200
        } else {
            140
        };
        let thumb = theme.text_secondary().with_alpha(alpha);
        cx.canvas.fill_rect(
            Rect::new(h.thumb_start, b.y + b.h - BAR + 1.0, h.thumb_len, BAR - 2.0),
            thumb,
        );
    }
    cx.canvas.stroke_round_rect(
        b,
        Radii::ZERO,
        1.0,
        &crate::canvas::Paint::from(theme.border()),
    );

    if let Some((cell, full_text)) = elided_tip {
        let tw = cx.measure(&full_text) + 12.0;
        let th = line_h + 8.0;
        let tip_y = if cell.y - th - 2.0 >= body.y {
            cell.y - th - 2.0
        } else {
            (cell.y + cell.h + 2.0).min((b.y + b.h - th).max(b.y))
        };
        let tip = Rect::new(
            cell.x.min((b.x + b.w - tw).max(b.x)),
            tip_y,
            tw.min(b.w),
            th,
        );
        crate::theme::draw_elevation(cx, Elevation::Popup, tip, Radii::all(4.0));
        cx.canvas
            .fill_round_rect(tip, Radii::all(4.0), &Paint::from(theme.surface()));
        cx.canvas
            .stroke_round_rect(tip, Radii::all(4.0), 1.0, &Paint::from(theme.border()));
        cx.canvas.push_clip(tip, Radii::all(4.0));
        cx.draw_text(
            Point::new(tip.x + 6.0, tip.y + 4.0),
            &full_text,
            theme.text_primary(),
        );
        cx.canvas.pop_clip();
    }
}
