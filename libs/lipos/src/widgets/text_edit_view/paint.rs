// SPDX-License-Identifier: MIT OR Apache-2.0
//! Painting a `TextEdit`'s text: the placeholder, the selection, the lines,
//! the input method's composition with its underline, and the caret.

extern crate alloc;

use super::View;
use crate::layout::{Point, Rect};
use crate::render_ctx::RenderCtx;
use crate::widgets::editor::floor;
use crate::widgets::text_edit::{inner, TextEdit, PADDING};
use crate::widgets::text_handles::{paint_handle, HandleEnd};

impl TextEdit {
    /// Placeholder or text, selection, composition and caret.
    pub(in crate::widgets) fn paint_text(&self, cx: &mut RenderCtx<'_>) {
        let b = self.bounds.get();
        let text = self.text.get().clone();
        let focused = self.focused.get();
        if text.is_empty() && !focused && self.preedit.is_none() {
            self.paint_placeholder(b, cx);
            self.caret_area.set(None);
            return;
        }
        let editor = self.editor.borrow();
        let cursor = editor.cursor;
        let preedit = self.preedit.as_ref().map(|(p, _)| (p.as_str(), cursor));
        let width = inner(b.w, self.pad_x.get());
        let mut view = self.view.borrow_mut();
        if !view.matches(&text, preedit, &self.look, cx.font, width) {
            let scroll = view.scroll;
            let mut cache = self.para_cache.borrow_mut();
            *view = View::build_cached(&text, preedit, &self.look, cx.font, width, &mut cache);
            view.scroll = scroll;
        }
        let caret = match (&view.preedit, &self.preedit) {
            // The caret sits in the composition, after its cursor.
            (Some(range), Some((_, c))) => {
                let end = c.map_or(range.len(), |c| c.1.min(range.len()));
                view.display_caret(range.start + end)
            }
            _ => view.caret(cursor),
        };
        let room = (width, (b.h - PADDING * 2.0).max(0.0));
        if self.reveal_caret.get() {
            view.reveal(caret, room, self.look.multiline);
        } else {
            view.clamp_scroll(room, self.look.multiline);
        }
        let top = self.top(b, view.line_height());
        let origin = Point::new(
            b.x + self.pad_x.get() - view.scroll.x,
            b.y + top - view.scroll.y,
        );
        let lh = view.line_height();
        let (clip_top, clip_bottom) = (b.y, b.y + b.h);
        let anns = self.annotations.get();
        if !anns.is_empty() && !self.is_password() {
            let len = text.len();
            for ann in anns.iter() {
                let a = floor(&text, ann.range.start.min(len));
                let b_end = floor(&text, ann.range.end.min(len));
                if a >= b_end || (ann.background.is_none() && ann.underline.is_none()) {
                    continue;
                }
                for (row, x0, x1) in view.spans(a..b_end) {
                    let y = origin.y + row as f32 * lh;
                    if y + lh < clip_top || y > clip_bottom {
                        continue;
                    }
                    if let Some(bg) = ann.background {
                        cx.canvas
                            .fill_rect(Rect::new(origin.x + x0, y, x1 - x0, lh), bg);
                    }
                    if let Some(ul) = ann.underline {
                        let uy = y + lh - 1.5;
                        cx.canvas.draw_line(
                            Point::new(origin.x + x0, uy),
                            Point::new(origin.x + x1, uy),
                            ul,
                        );
                    }
                }
            }
        }
        let mut tips = None;
        if focused && editor.has_selection() {
            let fill = cx.theme.accent().with_alpha(90);
            let sel = editor.selection();
            for (row, x0, x1) in view.spans(sel.clone()) {
                let y = origin.y + row as f32 * lh;
                if y + lh < clip_top || y > clip_bottom {
                    continue;
                }
                let r = Rect::new(origin.x + x0, y, x1 - x0, lh);
                cx.canvas.fill_rect(r, fill);
            }
            let s_caret = view.caret(sel.start).offset(origin.x, origin.y);
            let e_caret = view.caret(sel.end).offset(origin.x, origin.y);
            tips = Some((
                Point::new(s_caret.x, s_caret.y + s_caret.h),
                Point::new(e_caret.x, e_caret.y + e_caret.h),
            ));
        }
        self.handle_tips.set(tips);
        let color = cx.theme.text_primary();
        for (row, line) in view.layout.lines.iter().enumerate() {
            let y = origin.y + row as f32 * lh;
            if y + lh < clip_top || y > clip_bottom {
                continue;
            }
            let at = Point::new(origin.x + view.line_x[row], y);
            cx.draw_run(at, &line.run, color);
        }
        // Underline the composition, piece by piece where directions mix.
        for (row, x0, x1) in view.composition_spans() {
            let row_y = origin.y + row as f32 * lh;
            if row_y + lh < clip_top || row_y > clip_bottom {
                continue;
            }
            let y = row_y + lh - 1.0;
            let (a, b) = (Point::new(origin.x + x0, y), Point::new(origin.x + x1, y));
            cx.canvas.draw_line(a, b, color);
        }
        let screen = caret.offset(origin.x, origin.y);
        if focused {
            cx.canvas.draw_line(
                Point::new(screen.x, screen.y + 1.0),
                Point::new(screen.x, screen.y + screen.h - 2.0),
                color,
            );
        }
        self.caret_area.set(focused.then_some(screen));
        drop(editor);
    }

    /// Paint teardrop touch selection handles (outside the text clip so handles
    /// hanging below single-line fields stay visible).
    pub(in crate::widgets) fn paint_touch_handles(&self, cx: &mut RenderCtx<'_>) {
        if !self.touch_handles.get() || !self.focused.get() {
            return;
        }
        let Some((start, end)) = self.handle_tips.get() else {
            return;
        };
        let accent = cx.theme.accent();
        paint_handle(cx.canvas, start, HandleEnd::Start, accent);
        paint_handle(cx.canvas, end, HandleEnd::End, accent);
    }

    /// The hint of an empty field, at the side its direction starts from.
    fn paint_placeholder(&self, b: Rect, cx: &mut RenderCtx<'_>) {
        let hint = self.placeholder.get();
        if hint.is_empty() {
            return;
        }
        let run = cx.font.fonts().shape_directed(
            &hint,
            cx.font.font_id(),
            cx.font.size_px(),
            0.0,
            self.look.style.direction,
        );
        let color = cx.theme.text_secondary();
        let top = self.top(b, run.line_height);
        let pad = self.pad_x.get();
        let x = if run.is_rtl() {
            (b.w - pad - run.width).max(pad)
        } else {
            pad
        };
        cx.draw_run(Point::new(b.x + x, b.y + top), &run, color);
    }
}
