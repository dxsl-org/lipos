// SPDX-License-Identifier: MIT OR Apache-2.0
//! Vector drawing helpers for built-in [`LineIcon`]s and small control glyphs
//! (chevrons, close marks) directly onto a [`Canvas`], scaling cleanly across
//! HiDPI factors and recording tests.

use lipos_raster::icons::LineIcon;

use crate::canvas::{Canvas, Color, Paint, Radii};
use crate::layout::{Point, Rect};

/// Paint `icon` (authored on a 16×16 logical grid) scaled proportionally into
/// `rect` in `color`.
pub(crate) fn paint_line_icon(canvas: &mut dyn Canvas, icon: LineIcon, rect: Rect, color: Color) {
    let sx = rect.w / 16.0;
    let sy = rect.h / 16.0;
    let sw = (sx.min(sy) * 1.2).max(1.0);
    let paint = Paint::from(color);
    let pt = |x: f32, y: f32| Point::new(rect.x + x * sx, rect.y + y * sy);
    let box_rect = |canvas: &mut dyn Canvas, rx: f32, ry: f32, w: f32, h: f32, r: f32| {
        canvas.stroke_round_rect(
            Rect::new(rect.x + rx * sx, rect.y + ry * sy, w * sx, h * sy),
            Radii::all(r * sx.min(sy)),
            sw,
            &paint,
        );
    };
    let path = |canvas: &mut dyn Canvas, pts: &[(f32, f32)]| {
        for pair in pts.windows(2) {
            let (x0, y0) = pair[0];
            let (x1, y1) = pair[1];
            canvas.stroke_line(pt(x0, y0), pt(x1, y1), sw, color);
        }
    };
    let line = |canvas: &mut dyn Canvas, x0: f32, y0: f32, x1: f32, y1: f32| {
        canvas.stroke_line(pt(x0, y0), pt(x1, y1), sw, color);
    };
    match icon {
        LineIcon::Application => {
            box_rect(canvas, 0.5, 1.5, 15.0, 13.0, 2.0);
            line(canvas, 1.5, 4.5, 14.5, 4.5);
            line(canvas, 3.0, 3.0, 3.8, 3.0);
            line(canvas, 5.5, 3.0, 6.3, 3.0);
        }
        LineIcon::Appearance => {
            box_rect(canvas, 0.5, 0.5, 15.0, 15.0, 7.5);
            line(canvas, 8.0, 1.5, 8.0, 14.5);
            for row in [4.5, 8.0, 11.5] {
                line(canvas, 9.0, row, 13.5, row);
            }
        }
        LineIcon::Blocks => {
            for (bx, by) in [(1.0, 9.5), (5.5, 9.5), (10.0, 9.5), (10.0, 5.0)] {
                box_rect(canvas, bx, by, 4.5, 4.5, 0.5);
            }
        }
        LineIcon::Code => {
            path(canvas, &[(5.0, 4.0), (1.5, 8.0), (5.0, 12.0)]);
            path(canvas, &[(11.0, 4.0), (14.5, 8.0), (11.0, 12.0)]);
            line(canvas, 9.2, 2.5, 6.8, 13.5);
        }
        LineIcon::Counter => {
            box_rect(canvas, 1.0, 1.0, 14.0, 14.0, 3.0);
            line(canvas, 4.5, 8.0, 11.5, 8.0);
            line(canvas, 8.0, 4.5, 8.0, 11.5);
        }
        LineIcon::Dashboard => {
            box_rect(canvas, 0.5, 1.5, 15.0, 13.0, 2.0);
            for (bx, top) in [(4.5, 9.5), (8.0, 5.5), (11.5, 7.5)] {
                line(canvas, bx, top, bx, 12.0);
            }
        }
        LineIcon::Document => {
            path(
                canvas,
                &[
                    (9.0, 1.0),
                    (2.5, 1.0),
                    (2.5, 15.0),
                    (13.5, 15.0),
                    (13.5, 4.5),
                    (9.0, 1.0),
                ],
            );
            path(canvas, &[(9.0, 1.0), (9.0, 4.5), (13.5, 4.5)]);
            line(canvas, 5.0, 8.5, 11.0, 8.5);
            line(canvas, 5.0, 11.5, 11.0, 11.5);
        }
        LineIcon::Folder => {
            path(canvas, &[(1.0, 4.5), (1.0, 2.5), (5.5, 2.5), (7.5, 4.5)]);
            box_rect(canvas, 1.0, 4.5, 14.0, 10.0, 1.5);
        }
        LineIcon::Globe => {
            box_rect(canvas, 0.5, 0.5, 15.0, 15.0, 7.5);
            box_rect(canvas, 4.5, 0.5, 7.0, 15.0, 3.5);
            line(canvas, 1.5, 8.0, 14.5, 8.0);
        }
        LineIcon::Image => {
            box_rect(canvas, 0.5, 1.5, 15.0, 13.0, 2.0);
            path(
                canvas,
                &[
                    (2.5, 12.0),
                    (6.0, 7.5),
                    (9.0, 10.5),
                    (11.5, 8.0),
                    (14.0, 11.0),
                ],
            );
            box_rect(canvas, 10.0, 4.0, 2.8, 2.8, 1.4);
        }
        LineIcon::Pulse => {
            path(
                canvas,
                &[
                    (1.0, 8.0),
                    (4.5, 8.0),
                    (6.5, 3.0),
                    (9.5, 13.0),
                    (11.5, 8.0),
                    (15.0, 8.0),
                ],
            );
        }
        LineIcon::Search => {
            box_rect(canvas, 1.5, 1.5, 9.5, 9.5, 4.75);
            line(canvas, 10.0, 10.0, 14.5, 14.5);
        }
        LineIcon::Terminal => {
            box_rect(canvas, 0.5, 1.5, 15.0, 13.0, 2.0);
            path(canvas, &[(3.5, 5.5), (6.0, 7.8), (3.5, 10.0)]);
            line(canvas, 7.5, 10.0, 12.5, 10.0);
        }
    }
}

/// Paint a disclosure chevron centred in `rect`: pointing down when `expanded`
/// and right when collapsed.
pub(crate) fn paint_chevron(canvas: &mut dyn Canvas, rect: Rect, expanded: bool, color: Color) {
    let cx = rect.x + rect.w * 0.5;
    let cy = rect.y + rect.h * 0.5;
    let r = (rect.w.min(rect.h) * 0.25).max(2.5);
    let sw = 1.5;
    if expanded {
        let a = Point::new(cx - r, cy - r * 0.45);
        let b = Point::new(cx, cy + r * 0.55);
        let c = Point::new(cx + r, cy - r * 0.45);
        canvas.stroke_line(a, b, sw, color);
        canvas.stroke_line(b, c, sw, color);
    } else {
        let a = Point::new(cx - r * 0.45, cy - r);
        let b = Point::new(cx + r * 0.55, cy);
        let c = Point::new(cx - r * 0.45, cy + r);
        canvas.stroke_line(a, b, sw, color);
        canvas.stroke_line(b, c, sw, color);
    }
}

/// Paint a crisp `×` close mark centred in `rect`.
pub(crate) fn paint_close_x(canvas: &mut dyn Canvas, rect: Rect, color: Color) {
    let cx = rect.x + rect.w * 0.5;
    let cy = rect.y + rect.h * 0.5;
    let r = (rect.w.min(rect.h) * 0.24).max(2.5);
    let sw = 1.5;
    canvas.stroke_line(
        Point::new(cx - r, cy - r),
        Point::new(cx + r, cy + r),
        sw,
        color,
    );
    canvas.stroke_line(
        Point::new(cx + r, cy - r),
        Point::new(cx - r, cy + r),
        sw,
        color,
    );
}
