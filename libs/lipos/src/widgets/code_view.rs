// SPDX-License-Identifier: MIT OR Apache-2.0
//! `CodeView` — virtualized read-only source code viewer with optional line
//! numbers, pluggable syntax highlighting ([`CodeStyle`]), 2D scrolling, and
//! [`SelectableText`] (excluding gutter line numbers from copied text).

extern crate alloc;
use alloc::{format, rc::Rc, string::String, vec::Vec};
use core::cell::Cell;
use core::ops::Range;

use super::markdown::CodeStyle;
use super::scrollbar::{self, ScrollAxis, ScrollbarAction, ScrollbarBar, ScrollbarDrag};
use super::text::SelectableText;
use super::touch_scroll::{TouchScrollAction, TouchScroller};
use crate::canvas::{Color, Paint, Radii};
use crate::dirty::{Clock, DirtyRegion};
use crate::event::{Event, EventCx, ScrollUnit};
use crate::layout::{Constraints, Length, Point, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;
use crate::text::{FontFamily, FontWeight, TextStyle};
use crate::value::Value;

type Highlighter = Rc<dyn Fn(&str, &str) -> Vec<(Range<usize>, CodeStyle)>>;

const BAR_W: f32 = 6.0;
const TEXT_PAD_X: f32 = 10.0;

/// Virtualized read-only source viewer designed for large files (256 KiB+ /
/// 10,000+ lines). Only the visible line range is shaped and painted on each
/// frame. Implements [`SelectableText`] over the code content only so copying
/// inside a [`SelectableArea`](crate::widgets::SelectableArea) never includes
/// gutter line numbers.
pub struct CodeView {
    text: Value<String>,
    language: Value<String>,
    line_numbers: Value<bool>,
    start_line: Value<usize>,
    font_size: Value<f32>,
    highlighter: Option<Highlighter>,
    width: Length,
    height: Length,
    scroll_y: Cell<f32>,
    scroll_x: Cell<f32>,
    scrollbar_drag: Cell<Option<ScrollbarDrag>>,
    touch: Rc<TouchScroller>,
    cached_src: String,
    cached_lang: String,
    /// Byte offset of the start of each line in `cached_src` (`\n`-normalized).
    line_starts: Vec<usize>,
    /// Maximum line length in characters (for horizontal scroll bounds).
    max_cols: usize,
    /// Highlight spans sorted by start byte offset, refreshed when source/lang changes.
    highlights: Vec<(Range<usize>, CodeStyle)>,
    row_h: Cell<f32>,
    char_w: Cell<f32>,
    bounds: Cell<Rect>,
}

fn normalize_newlines(src: &str) -> String {
    if src.contains('\r') {
        src.replace("\r\n", "\n").replace('\r', "\n")
    } else {
        String::from(src)
    }
}

fn index_lines(src: &str) -> (Vec<usize>, usize) {
    let mut starts = Vec::new();
    let mut max_cols = 0usize;
    starts.push(0);
    let mut cur_start = 0usize;
    for (i, b) in src.bytes().enumerate() {
        if b == b'\n' {
            let cols = src[cur_start..i].chars().count();
            max_cols = max_cols.max(cols);
            cur_start = i + 1;
            if cur_start < src.len() {
                starts.push(cur_start);
            }
        }
    }
    let last_cols = src[cur_start..].chars().count();
    max_cols = max_cols.max(last_cols);
    (starts, max_cols)
}

impl CodeView {
    /// A read-only code viewer displaying `text`.
    pub fn new(text: impl Into<Value<String>>) -> Self {
        let text: Value<String> = text.into();
        let normalized = normalize_newlines(&text.get());
        let (line_starts, max_cols) = index_lines(&normalized);
        Self {
            text,
            language: Value::constant(String::new()),
            line_numbers: Value::constant(true),
            start_line: Value::constant(1),
            font_size: Value::constant(13.0),
            highlighter: None,
            width: Length::Fill,
            height: Length::Fixed(240.0),
            scroll_y: Cell::new(0.0),
            scroll_x: Cell::new(0.0),
            scrollbar_drag: Cell::new(None),
            touch: Rc::new(TouchScroller::repaint_only()),
            cached_src: normalized,
            cached_lang: String::new(),
            line_starts,
            max_cols,
            highlights: Vec::new(),
            row_h: Cell::new(20.0),
            char_w: Cell::new(7.8),
            bounds: Cell::new(Rect::ZERO),
        }
    }

    /// Language tag passed to [`highlighter`](Self::highlighter) (e.g. `"rust"`).
    pub fn language(mut self, lang: impl Into<Value<String>>) -> Self {
        self.language = lang.into();
        self
    }

    /// Whether to show the line-number gutter (default: `true`).
    pub fn line_numbers(mut self, show: impl Into<Value<bool>>) -> Self {
        self.line_numbers = show.into();
        self
    }

    /// First line number displayed in the gutter (default: `1`).
    pub fn start_line(mut self, line: impl Into<Value<usize>>) -> Self {
        self.start_line = line.into();
        self
    }

    /// Monospace font size in logical pixels (default: `13.0`).
    pub fn font_size(mut self, px: impl Into<Value<f32>>) -> Self {
        self.font_size = px.into();
        self
    }

    /// Syntax highlighter returning `(byte_range, CodeStyle)` spans for `(language, code)`.
    pub fn highlighter(
        mut self,
        f: impl Fn(&str, &str) -> Vec<(Range<usize>, CodeStyle)> + 'static,
    ) -> Self {
        self.highlighter = Some(Rc::new(f));
        self.recompute_highlights();
        self
    }

    /// Width of the viewport (default: [`Length::Fill`]).
    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    /// Height of the viewport (default: `240.0` px).
    pub fn height(mut self, height: impl Into<Length>) -> Self {
        self.height = height.into();
        self
    }

    /// Number of indexed lines in the document.
    pub fn line_count(&self) -> usize {
        self.line_starts.len()
    }

    fn ensure_synced(&mut self) {
        let normalized = normalize_newlines(&self.text.get());
        let lang = self.language.get().clone();
        let src_changed = normalized != self.cached_src;
        let lang_changed = lang != self.cached_lang;
        if src_changed {
            self.cached_src = normalized;
            let (starts, max_cols) = index_lines(&self.cached_src);
            self.line_starts = starts;
            self.max_cols = max_cols;
        }
        if lang_changed {
            self.cached_lang = lang;
        }
        if src_changed || lang_changed {
            self.recompute_highlights();
        }
    }

    fn recompute_highlights(&mut self) {
        let Some(hl) = &self.highlighter else {
            self.highlights.clear();
            return;
        };
        let mut ranges = hl(&self.cached_lang, &self.cached_src);
        ranges.sort_by_key(|(r, _)| r.start);
        let len = self.cached_src.len();
        self.highlights = ranges
            .into_iter()
            .filter(|(r, _)| {
                r.start < r.end
                    && r.end <= len
                    && self.cached_src.is_char_boundary(r.start)
                    && self.cached_src.is_char_boundary(r.end)
            })
            .collect();
    }

    fn mono_style(&self, bold: bool) -> TextStyle {
        TextStyle {
            size: Some((*self.font_size.get()).clamp(8.0, 48.0)),
            weight: if bold {
                FontWeight::Bold
            } else {
                FontWeight::Normal
            },
            family: FontFamily::Mono,
            ..TextStyle::default()
        }
    }

    fn gutter_digits(&self) -> usize {
        let last = (*self.start_line.get()).saturating_add(self.line_starts.len());
        let mut n = last.max(10);
        let mut digits = 0usize;
        while n > 0 {
            n /= 10;
            digits += 1;
        }
        digits.max(3)
    }

    fn gutter_width(&self) -> f32 {
        if !*self.line_numbers.get() {
            return 0.0;
        }
        self.gutter_digits() as f32 * self.char_w.get() + 18.0
    }

    fn line_end(&self, row: usize) -> usize {
        if row + 1 < self.line_starts.len() {
            self.line_starts[row + 1].saturating_sub(1)
        } else {
            self.cached_src.len()
        }
    }

    fn max_scroll_y(&self) -> f32 {
        let total = self.line_starts.len() as f32 * self.row_h.get();
        (total - self.bounds.get().h).max(0.0)
    }

    fn v_scrollbar(&self) -> Option<ScrollbarBar> {
        let b = self.bounds.get();
        let total = self.line_starts.len() as f32 * self.row_h.get().max(1.0);
        let hit_h = if self.max_scroll_x() > 0.0 {
            (b.h - BAR_W).max(0.0)
        } else {
            b.h
        };
        ScrollbarBar::vertical(
            b.y,
            b.h,
            total,
            20.0,
            self.scroll_y.get(),
            ScrollbarBar::right_hit(b, b.y, hit_h, BAR_W),
        )
    }

    fn h_scrollbar(&self) -> Option<ScrollbarBar> {
        let max_x = self.max_scroll_x();
        if max_x <= 0.0 {
            return None;
        }
        let b = self.bounds.get();
        let gutter = self.gutter_width();
        let code_w = (b.w - gutter).max(0.0);
        let track_w = (code_w - BAR_W).max(0.0);
        if track_w <= 0.0 {
            return None;
        }
        let total_w = self.max_cols as f32 * self.char_w.get() + TEXT_PAD_X * 2.0;
        let thumb_w = (track_w * track_w / total_w).clamp(24.0, track_w);
        ScrollbarBar::from_parts(
            ScrollAxis::Horizontal,
            b.x + gutter,
            track_w,
            thumb_w,
            max_x,
            self.scroll_x.get(),
            ScrollbarBar::bottom_hit(b, b.x + gutter, track_w, BAR_W),
        )
    }

    fn max_scroll_x(&self) -> f32 {
        let content_w = self.max_cols as f32 * self.char_w.get() + TEXT_PAD_X * 2.0;
        let view_w = (self.bounds.get().w - self.gutter_width() - BAR_W).max(0.0);
        (content_w - view_w).max(0.0)
    }

    fn clamp_boundary(&self, mut byte: usize) -> usize {
        byte = byte.min(self.cached_src.len());
        while byte > 0 && !self.cached_src.is_char_boundary(byte) {
            byte -= 1;
        }
        byte
    }

    fn apply_touch_step(&self) {
        if self.touch.has_step() {
            let step = self.touch.take_step();
            let (bx, by) = (self.scroll_x.get(), self.scroll_y.get());
            let nx = (bx - step.x).clamp(0.0, self.max_scroll_x());
            let ny = (by - step.y).clamp(0.0, self.max_scroll_y());
            self.scroll_x.set(nx);
            self.scroll_y.set(ny);
            if nx == bx && ny == by && self.touch.is_flinging() {
                self.touch.stop_fling();
            }
        }
    }

    /// Paint one line's highlighted segments starting at `(x0, y)`.
    fn paint_line_segments(
        &self,
        cx: &mut RenderCtx<'_>,
        line_range: Range<usize>,
        x0: f32,
        ry: f32,
        row_h: f32,
        default_fg: Color,
    ) {
        if line_range.is_empty() {
            return;
        }
        let no = cx.font.options(&self.mono_style(false));
        let bo = cx.font.options(&self.mono_style(true));
        if self.highlights.is_empty() {
            let run = cx
                .font
                .fonts()
                .shape(&self.cached_src[line_range], no.font, no.px);
            cx.draw_run(
                Point::new(x0, ry + (row_h - run.line_height) * 0.5),
                &run,
                default_fg,
            );
            return;
        }
        // Binary search to the first highlight span that may overlap `line_range`.
        let mut hi = self
            .highlights
            .partition_point(|(r, _)| r.end <= line_range.start);
        let mut cursor = line_range.start;
        let mut x = x0;
        while cursor < line_range.end {
            while hi < self.highlights.len() && self.highlights[hi].0.end <= cursor {
                hi += 1;
            }
            let (seg_end, style) = match self.highlights.get(hi) {
                Some((r, st)) if r.start <= cursor => (r.end.min(line_range.end), Some(*st)),
                Some((r, _)) if r.start < line_range.end => (r.start, None),
                _ => (line_range.end, None),
            };
            if seg_end <= cursor {
                break;
            }
            let opts = if style.is_some_and(|s| s.bold) {
                bo
            } else {
                no
            };
            let fg = style.and_then(|s| s.color).unwrap_or(default_fg);
            let run = cx
                .font
                .fonts()
                .shape(&self.cached_src[cursor..seg_end], opts.font, opts.px);
            cx.draw_run(
                Point::new(x, ry + (row_h - run.line_height) * 0.5),
                &run,
                fg,
            );
            x += run.width;
            cursor = seg_end;
        }
    }
}

impl Node for CodeView {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        self.ensure_synced();
        let no = cx.font.options(&self.mono_style(false));
        let sample = cx.font.fonts().shape("M", no.font, no.px);
        if sample.width > 1.0 {
            self.char_w.set(sample.width);
        }
        let rh = (sample.line_height + 4.0).max(16.0);
        self.row_h.set(rh);
        let w = self.width.resolve(constraints.max.w, 400.0);
        let natural_h = (self.line_starts.len().max(1) as f32 * rh).min(480.0);
        let h = self.height.resolve(constraints.max.h, natural_h);
        let size = constraints.constrain(Size::new(w, h));
        self.bounds
            .set(Rect::from_origin_size(constraints.origin, size));
        self.scroll_y
            .set(self.scroll_y.get().clamp(0.0, self.max_scroll_y()));
        self.scroll_x
            .set(self.scroll_x.get().clamp(0.0, self.max_scroll_x()));
        size
    }

    fn bounds(&self) -> Rect {
        self.bounds.get()
    }

    fn translate(&mut self, d: Point) -> bool {
        self.bounds.set(self.bounds.get().offset(d.x, d.y));
        true
    }

    fn selectable_text(&self) -> Option<&dyn SelectableText> {
        Some(self)
    }

    fn scroll_by(&mut self, delta: Point, cx: &EventCx<'_>) -> bool {
        let old_x = self.scroll_x.get();
        let old_y = self.scroll_y.get();
        let nx = (old_x - delta.x).clamp(0.0, self.max_scroll_x());
        let ny = (old_y - delta.y).clamp(0.0, self.max_scroll_y());
        if (nx - old_x).abs() < 0.01 && (ny - old_y).abs() < 0.01 {
            return false;
        }
        self.scroll_x.set(nx);
        self.scroll_y.set(ny);
        cx.repaint(self.bounds.get());
        true
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        self.apply_touch_step();
        let b = self.bounds.get();
        let theme = cx.theme;
        let radii = theme.shape().panel();
        cx.canvas
            .fill_round_rect(b, radii, &Paint::from(theme.surface()));
        cx.canvas.push_clip(b, radii);

        let scroll_y = self.scroll_y.get();
        let scroll_x = self.scroll_x.get();
        let row_h = self.row_h.get().max(1.0);
        let gutter = self.gutter_width();
        let show_nums = *self.line_numbers.get();
        let start_line = *self.start_line.get();
        let digits = self.gutter_digits();

        let first = (scroll_y / row_h) as usize;
        let visible = (b.h / row_h) as usize + 2;
        let end = (first + visible).min(self.line_starts.len());
        let no = cx.font.options(&self.mono_style(false));

        // Code area clipped past the gutter so horizontal scrolling never bleeds over line numbers.
        let code_clip = Rect::new(b.x + gutter, b.y, (b.w - gutter).max(0.0), b.h);
        cx.canvas.push_clip(code_clip, Radii::ZERO);
        for row in first..end {
            let ry = b.y + row as f32 * row_h - scroll_y;
            let ls = self.line_starts[row];
            let le = self.line_end(row);
            self.paint_line_segments(
                cx,
                ls..le,
                b.x + gutter + TEXT_PAD_X - scroll_x,
                ry,
                row_h,
                theme.text_primary(),
            );
        }
        cx.canvas.pop_clip();

        if show_nums && gutter > 0.0 {
            for row in first..end {
                let ry = b.y + row as f32 * row_h - scroll_y;
                let num = format!("{:>width$}", start_line.saturating_add(row), width = digits);
                let run = cx.font.fonts().shape(&num, no.font, no.px);
                cx.draw_run(
                    Point::new(b.x + 8.0, ry + (row_h - run.line_height) * 0.5),
                    &run,
                    theme.text_secondary(),
                );
            }
            cx.canvas.draw_line(
                Point::new(b.x + gutter, b.y),
                Point::new(b.x + gutter, b.y + b.h),
                theme.divider(),
            );
        }

        // Vertical scrollbar.
        if let Some(v) = self.v_scrollbar() {
            let alpha = if self
                .scrollbar_drag
                .get()
                .is_some_and(|d| d.axis == ScrollAxis::Vertical)
            {
                190
            } else {
                110
            };
            cx.canvas.fill_round_rect(
                Rect::new(b.x + b.w - BAR_W, v.thumb_start, BAR_W - 1.0, v.thumb_len),
                Radii::all(BAR_W * 0.5),
                &Paint::from(theme.text_secondary().with_alpha(alpha)),
            );
        }

        // Horizontal scrollbar.
        if let Some(h) = self.h_scrollbar() {
            let alpha = if self
                .scrollbar_drag
                .get()
                .is_some_and(|d| d.axis == ScrollAxis::Horizontal)
            {
                190
            } else {
                110
            };
            cx.canvas.fill_round_rect(
                Rect::new(h.thumb_start, b.y + b.h - BAR_W, h.thumb_len, BAR_W - 1.0),
                Radii::all(BAR_W * 0.5),
                &Paint::from(theme.text_secondary().with_alpha(alpha)),
            );
        }

        cx.canvas.pop_clip();
        cx.canvas
            .stroke_round_rect(b, radii, 1.0, &Paint::from(theme.border()));
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        self.apply_touch_step();
        let b = self.bounds.get();
        if matches!(event, Event::Blur) && self.scrollbar_drag.take().is_some() {
            cx.repaint(b);
        }
        match scrollbar::handle_event(
            &self.scrollbar_drag,
            self.v_scrollbar(),
            self.h_scrollbar(),
            event,
            cx,
        ) {
            ScrollbarAction::ScrollTo {
                axis,
                offset,
                drag_changed,
            } => {
                self.touch.stop_fling();
                let changed = match axis {
                    ScrollAxis::Vertical => {
                        let next = offset.clamp(0.0, self.max_scroll_y());
                        let diff = (next - self.scroll_y.get()).abs() > 0.01;
                        self.scroll_y.set(next);
                        diff
                    }
                    ScrollAxis::Horizontal => {
                        let next = offset.clamp(0.0, self.max_scroll_x());
                        let diff = (next - self.scroll_x.get()).abs() > 0.01;
                        self.scroll_x.set(next);
                        diff
                    }
                };
                if changed || drag_changed {
                    cx.repaint(b);
                }
                return true;
            }
            ScrollbarAction::Consumed { drag_changed } => {
                self.touch.stop_fling();
                if drag_changed {
                    cx.repaint(b);
                }
                return true;
            }
            ScrollbarAction::None => {}
        }
        match event {
            Event::Scroll {
                pos,
                delta_x,
                delta_y,
                unit,
            } if b.contains(*pos) => {
                self.touch.stop_fling();
                let (mut dx, mut dy) = match unit {
                    ScrollUnit::Lines => (*delta_x * 24.0, *delta_y * self.row_h.get() * 3.0),
                    ScrollUnit::Pixels => (*delta_x, *delta_y),
                };
                if cx.modifiers().shift && dx == 0.0 {
                    dx = dy;
                    dy = 0.0;
                }
                let old_x = self.scroll_x.get();
                let old_y = self.scroll_y.get();
                let nx = (old_x - dx).clamp(0.0, self.max_scroll_x());
                let ny = (old_y - dy).clamp(0.0, self.max_scroll_y());
                if (nx - old_x).abs() > 0.01 || (ny - old_y).abs() > 0.01 {
                    self.scroll_x.set(nx);
                    self.scroll_y.set(ny);
                    cx.repaint(b);
                    true
                } else {
                    false
                }
            }
            Event::TouchBegin { .. }
            | Event::TouchMove { .. }
            | Event::TouchEnd { .. }
            | Event::TouchCancel { .. } => {
                match self.touch.on_event(
                    event,
                    b,
                    self.max_scroll_x() > 0.0,
                    self.max_scroll_y() > 0.0,
                ) {
                    TouchScrollAction::CancelChildAndScroll { delta, .. }
                    | TouchScrollAction::Scroll(delta) => {
                        self.scroll_x
                            .set((self.scroll_x.get() - delta.x).clamp(0.0, self.max_scroll_x()));
                        self.scroll_y
                            .set((self.scroll_y.get() - delta.y).clamp(0.0, self.max_scroll_y()));
                        cx.repaint(b);
                        true
                    }
                    TouchScrollAction::Consume => true,
                    TouchScrollAction::PassToChild => false,
                }
            }
            _ => false,
        }
    }

    fn accessibility(&self, node: &mut crate::access::AccessNode) {
        node.role = Some(crate::access::AccessRole::Code);
        node.label = String::from("Code");
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let clock: Rc<dyn Clock> = self.touch.clone();
        region.borrow_mut().add_clock(&clock);
        self.touch.watch(region.clone(), self.bounds.get());
        let r1 = region.clone();
        let r2 = region.clone();
        let r3 = region.clone();
        let r4 = region.clone();
        alloc::vec![
            self.text
                .subscribe(move || r1.borrow_mut().request_layout()),
            self.language
                .subscribe(move || r2.borrow_mut().request_layout()),
            self.line_numbers
                .subscribe(move || r3.borrow_mut().request_layout()),
            self.font_size
                .subscribe(move || r4.borrow_mut().request_layout()),
            self.start_line
                .subscribe(move || region.borrow_mut().request_layout()),
        ]
    }
}

impl SelectableText for CodeView {
    fn text_len(&self) -> usize {
        self.cached_src.len()
    }

    fn text_bounds(&self) -> Rect {
        self.bounds.get()
    }

    fn hit(&self, p: Point) -> usize {
        if self.line_starts.is_empty() {
            return 0;
        }
        let b = self.bounds.get();
        let row_h = self.row_h.get().max(1.0);
        let rel_y = p.y - b.y + self.scroll_y.get();
        if rel_y < 0.0 {
            return 0;
        }
        let row = ((rel_y / row_h) as usize).min(self.line_starts.len() - 1);
        let ls = self.line_starts[row];
        let le = self.line_end(row);
        let line = &self.cached_src[ls..le];
        let text_x = b.x + self.gutter_width() + TEXT_PAD_X - self.scroll_x.get();
        let rel_x = (p.x - text_x).max(0.0);
        let cw = self.char_w.get().max(1.0);
        let target_col = ((rel_x + cw * 0.5) / cw) as usize;
        line.char_indices()
            .nth(target_col)
            .map_or(le, |(i, _)| ls + i)
    }

    fn selection_rects(&self, range: Range<usize>, out: &mut Vec<Rect>) {
        if self.line_starts.is_empty() || range.start >= range.end {
            return;
        }
        let start = self.clamp_boundary(range.start);
        let end = self.clamp_boundary(range.end);
        if start >= end {
            return;
        }
        let b = self.bounds.get();
        let row_h = self.row_h.get().max(1.0);
        let scroll_y = self.scroll_y.get();
        let scroll_x = self.scroll_x.get();
        let gutter = self.gutter_width();
        let code_clip = Rect::new(b.x + gutter, b.y, (b.w - gutter).max(0.0), b.h);
        let text_x = code_clip.x + TEXT_PAD_X - scroll_x;
        let cw = self.char_w.get().max(1.0);
        let first_vis = (scroll_y / row_h) as usize;
        let last_vis = (first_vis + (b.h / row_h) as usize + 2).min(self.line_starts.len());
        for row in first_vis..last_vis {
            let ls = self.line_starts[row];
            let le = self.line_end(row);
            if le < start {
                continue;
            }
            if ls > end {
                break;
            }
            let a = start.max(ls);
            let z = end.min(le);
            if a >= z && !(end > le && a == le) {
                continue;
            }
            let col_a = self.cached_src[ls..a].chars().count();
            let col_z = self.cached_src[ls..z].chars().count();
            let x0 = text_x + col_a as f32 * cw;
            let mut w = (col_z.saturating_sub(col_a)) as f32 * cw;
            if end > le {
                w += cw * 0.5;
            }
            let ry = b.y + row as f32 * row_h - scroll_y;
            let r = Rect::new(x0, ry, w.max(2.0), row_h);
            if let Some(clipped) = r.intersect(&code_clip) {
                out.push(clipped);
            }
        }
    }

    fn text_in(&self, range: Range<usize>) -> String {
        let a = self.clamp_boundary(range.start);
        let b = self.clamp_boundary(range.end);
        if a >= b {
            String::new()
        } else {
            String::from(&self.cached_src[a..b])
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::{KeyCode, Modifiers};
    use crate::testing::Harness;
    use crate::widgets::SelectableArea;
    use alloc::fmt::Write as _;

    #[test]
    fn code_view_virtualizes_ten_thousand_lines_and_copies_without_gutter() {
        let mut src = String::new();
        for i in 1..=10_000 {
            let _ = writeln!(src, "let line_{i} = {i};");
        }
        let view = CodeView::new(src)
            .language("rust")
            .line_numbers(true)
            .highlighter(|_, code| {
                let mut spans = Vec::new();
                if let Some(pos) = code.find("let") {
                    spans.push((
                        pos..pos + 3,
                        CodeStyle {
                            color: Some(Color::rgb(0, 0, 200)),
                            bold: true,
                            italic: false,
                        },
                    ));
                }
                spans
            });
        assert_eq!(view.line_count(), 10_000);

        let mut h = Harness::new(SelectableArea::new(view), (400, 200));
        h.frame();
        // Focus area and Select All + Copy: copied text must not contain gutter numbers.
        h.click(60.0, 20.0);
        h.press_with(
            KeyCode::Char('a'),
            Modifiers::new(false, true, false, false),
        );
        h.press_with(
            KeyCode::Char('c'),
            Modifiers::new(false, true, false, false),
        );
        let copied = h.app().platform_clipboard().expect("clipboard text");
        assert!(copied.starts_with("let line_1 = 1;\nlet line_2 = 2;"));
        assert!(!copied.starts_with("  1 "));
    }
}
