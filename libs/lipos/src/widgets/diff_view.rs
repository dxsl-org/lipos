// SPDX-License-Identifier: MIT OR Apache-2.0
//! DiffView — unified patch / diff viewer with line numbers and semantic +/-
//! highlighting (GPUI Diff).

extern crate alloc;
use alloc::{format, rc::Rc, string::String, vec::Vec};
use core::cell::Cell;

use super::touch_scroll::{TouchScrollAction, TouchScroller};
use crate::canvas::{Color, Paint};
use crate::dirty::{Clock, DirtyRegion};
use crate::event::{Event, EventCx, ScrollUnit};
use crate::layout::{Constraints, Length, Point, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;
use crate::text::{FontFamily, FontWeight, TextStyle};
use crate::value::Value;
use crate::widgets::text::SelectableText;
use core::ops::Range;

const ROW_H: f32 = 20.0;
const GUTTER_W: f32 = 76.0;
const STRIPE_W: f32 = 3.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum DiffLineKind {
    Header,
    Hunk,
    Add,
    Remove,
    Context,
}

#[derive(Clone)]
struct DiffLine {
    kind: DiffLineKind,
    old_no: Option<u32>,
    new_no: Option<u32>,
    text: String,
}

fn parse_hunk_header(line: &str) -> Option<(u32, u32, u32, u32)> {
    let rest = line.strip_prefix("@@ -")?;
    let space = rest.find(' ')?;
    let old_part = &rest[..space];
    let mut old_it = old_part.split(',');
    let old_start = old_it.next()?.parse::<u32>().ok()?;
    let old_count = old_it.next().map_or(Some(1), |s| s.parse::<u32>().ok())?;
    let after_plus = rest[space + 1..].strip_prefix('+')?;
    let end = after_plus.find(' ').unwrap_or(after_plus.len());
    let new_part = &after_plus[..end];
    let mut new_it = new_part.split(',');
    let new_start = new_it.next()?.parse::<u32>().ok()?;
    let new_count = new_it.next().map_or(Some(1), |s| s.parse::<u32>().ok())?;
    Some((old_start, old_count, new_start, new_count))
}

fn parse_unified_diff(src: &str) -> Vec<DiffLine> {
    let mut lines = Vec::new();
    let mut old_ln = 1u32;
    let mut new_ln = 1u32;
    let mut old_rem = 0u32;
    let mut new_rem = 0u32;
    for raw in src.lines() {
        let in_hunk = old_rem > 0 || new_rem > 0;
        if !in_hunk
            && (raw.starts_with("diff ") || raw.starts_with("--- ") || raw.starts_with("+++ "))
        {
            lines.push(DiffLine {
                kind: DiffLineKind::Header,
                old_no: None,
                new_no: None,
                text: String::from(raw),
            });
        } else if !in_hunk && raw.starts_with("@@") {
            if let Some((o, oc, n, nc)) = parse_hunk_header(raw) {
                old_ln = o;
                old_rem = oc;
                new_ln = n;
                new_rem = nc;
            }
            lines.push(DiffLine {
                kind: DiffLineKind::Hunk,
                old_no: None,
                new_no: None,
                text: String::from(raw),
            });
        } else if raw.starts_with('+') {
            lines.push(DiffLine {
                kind: DiffLineKind::Add,
                old_no: None,
                new_no: Some(new_ln),
                text: String::from(raw),
            });
            new_ln = new_ln.saturating_add(1);
            new_rem = new_rem.saturating_sub(1);
        } else if raw.starts_with('-') {
            lines.push(DiffLine {
                kind: DiffLineKind::Remove,
                old_no: Some(old_ln),
                new_no: None,
                text: String::from(raw),
            });
            old_ln = old_ln.saturating_add(1);
            old_rem = old_rem.saturating_sub(1);
        } else if raw.starts_with('\\') {
            lines.push(DiffLine {
                kind: DiffLineKind::Context,
                old_no: None,
                new_no: None,
                text: String::from(raw),
            });
        } else {
            lines.push(DiffLine {
                kind: DiffLineKind::Context,
                old_no: Some(old_ln),
                new_no: Some(new_ln),
                text: String::from(raw),
            });
            old_ln = old_ln.saturating_add(1);
            new_ln = new_ln.saturating_add(1);
            old_rem = old_rem.saturating_sub(1);
            new_rem = new_rem.saturating_sub(1);
        }
    }
    lines
}

/// Read-only unified diff viewer with monospace typography, line numbers, and
/// colour-coded additions/deletions.
pub struct DiffView {
    diff: Value<String>,
    show_line_numbers: bool,
    width: Length,
    height: Length,
    scroll_y: Cell<f32>,
    scroll_x: Cell<f32>,
    touch: Rc<TouchScroller>,
    cached_src: String,
    parsed: Vec<DiffLine>,
    /// Flattened text of all diff lines joined by `\n` (excluding line-number gutter),
    /// plus starting byte offset of each line for O(log n) `SelectableText` queries.
    flat_text: String,
    line_starts: Vec<usize>,
    char_w: Cell<f32>,
    bounds: Cell<Rect>,
}

fn build_flat_index(lines: &[DiffLine]) -> (String, Vec<usize>) {
    let mut flat = String::new();
    let mut starts = Vec::with_capacity(lines.len());
    for (i, line) in lines.iter().enumerate() {
        if i > 0 {
            flat.push('\n');
        }
        starts.push(flat.len());
        flat.push_str(&line.text);
    }
    (flat, starts)
}

impl DiffView {
    /// A diff viewer displaying unified patch `diff`.
    pub fn new(diff: impl Into<Value<String>>) -> Self {
        let diff: Value<String> = diff.into();
        let src = diff.get().clone();
        let parsed = parse_unified_diff(&src);
        let (flat_text, line_starts) = build_flat_index(&parsed);
        Self {
            diff,
            show_line_numbers: true,
            width: Length::Fill,
            height: Length::Fixed(180.0),
            scroll_y: Cell::new(0.0),
            scroll_x: Cell::new(0.0),
            touch: Rc::new(TouchScroller::repaint_only()),
            cached_src: src,
            parsed,
            flat_text,
            line_starts,
            char_w: Cell::new(7.2),
            bounds: Cell::new(Rect::ZERO),
        }
    }

    /// Whether to display the old/new line number gutter (default: `true`).
    pub fn show_line_numbers(mut self, show: bool) -> Self {
        self.show_line_numbers = show;
        self
    }

    /// Width of the diff viewport (default: [`Length::Fill`]).
    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    /// Height of the diff viewport (default: `180.0` px).
    pub fn height(mut self, height: impl Into<Length>) -> Self {
        self.height = height.into();
        self
    }

    fn ensure_parsed(&mut self) {
        let cur = self.diff.get();
        if *cur != self.cached_src {
            self.cached_src = cur.clone();
            self.parsed = parse_unified_diff(&self.cached_src);
            let (flat_text, line_starts) = build_flat_index(&self.parsed);
            self.flat_text = flat_text;
            self.line_starts = line_starts;
        }
    }

    fn gutter_width(&self) -> f32 {
        if self.show_line_numbers {
            GUTTER_W
        } else {
            0.0
        }
    }

    fn line_end(&self, row: usize) -> usize {
        if row + 1 < self.line_starts.len() {
            self.line_starts[row + 1].saturating_sub(1)
        } else {
            self.flat_text.len()
        }
    }

    fn clamp_boundary(&self, mut byte: usize) -> usize {
        byte = byte.min(self.flat_text.len());
        while byte > 0 && !self.flat_text.is_char_boundary(byte) {
            byte -= 1;
        }
        byte
    }

    fn mono_style(bold: bool) -> TextStyle {
        TextStyle {
            size: Some(12.0),
            weight: if bold {
                FontWeight::Bold
            } else {
                FontWeight::Normal
            },
            family: FontFamily::Mono,
            ..TextStyle::default()
        }
    }

    fn max_scroll_y(&self) -> f32 {
        let total = self.parsed.len() as f32 * ROW_H;
        (total - self.bounds.get().h).max(0.0)
    }

    fn max_scroll_x(&self) -> f32 {
        let gutter = if self.show_line_numbers {
            GUTTER_W
        } else {
            0.0
        };
        let viewport_w = (self.bounds.get().w - gutter - 16.0).max(0.0);
        let max_chars = self
            .parsed
            .iter()
            .map(|l| l.text.chars().count())
            .max()
            .unwrap_or(0);
        // Approximate 8 px per monospace character at 12 px font size with headroom.
        ((max_chars as f32 * 8.0) - viewport_w).max(0.0)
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
}

impl Node for DiffView {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        self.ensure_parsed();
        let no = cx.font.options(&Self::mono_style(false));
        let cw = cx.font.fonts().shape("M", no.font, no.px).width;
        if cw > 1.0 {
            self.char_w.set(cw);
        }
        let w = self.width.resolve(constraints.max.w, 360.0);
        let h = self.height.resolve(constraints.max.h, 180.0);
        let size = constraints.constrain(Size::new(w, h));
        self.bounds
            .set(Rect::from_origin_size(constraints.origin, size));
        self.scroll_y
            .set(self.scroll_y.get().clamp(0.0, self.max_scroll_y()));
        size
    }

    fn selectable_text(&self) -> Option<&dyn SelectableText> {
        Some(self)
    }

    fn bounds(&self) -> Rect {
        self.bounds.get()
    }

    fn translate(&mut self, d: Point) -> bool {
        self.bounds.set(self.bounds.get().offset(d.x, d.y));
        true
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        self.apply_touch_step();
        let b = self.bounds.get();
        let scroll_y = self.scroll_y.get();
        let scroll_x = self.scroll_x.get();
        let theme = cx.theme;
        let radii = theme.shape().panel();
        cx.canvas
            .fill_round_rect(b, radii, &Paint::from(theme.surface()));
        cx.canvas.push_clip(b, radii);

        let gutter = if self.show_line_numbers {
            GUTTER_W
        } else {
            0.0
        };
        let first = (scroll_y / ROW_H) as usize;
        let count = (b.h / ROW_H) as usize + 2;
        let end = (first + count).min(self.parsed.len());

        let normal_s = Self::mono_style(false);
        let bold_s = Self::mono_style(true);
        let no = cx.font.options(&normal_s);
        let bo = cx.font.options(&bold_s);

        for idx in first..end {
            let line = &self.parsed[idx];
            let ry = b.y + idx as f32 * ROW_H - scroll_y;
            let row = Rect::new(b.x, ry, b.w, ROW_H);
            let (bg, stripe, fg, opts) = match line.kind {
                DiffLineKind::Add => (
                    Some(Color::blend_over(
                        theme.badge_success().with_alpha(38),
                        theme.surface(),
                    )),
                    Some(theme.badge_success()),
                    theme.text_primary(),
                    no,
                ),
                DiffLineKind::Remove => (
                    Some(Color::blend_over(
                        theme.badge_error().with_alpha(38),
                        theme.surface(),
                    )),
                    Some(theme.badge_error()),
                    theme.text_primary(),
                    no,
                ),
                DiffLineKind::Hunk => (
                    Some(Color::blend_over(
                        theme.badge_attention().with_alpha(28),
                        theme.surface(),
                    )),
                    None,
                    theme.badge_attention(),
                    no,
                ),
                DiffLineKind::Header => (None, None, theme.text_secondary(), bo),
                DiffLineKind::Context => (None, None, theme.text_primary(), no),
            };
            if let Some(bg) = bg {
                cx.canvas.fill_rect(row, bg);
            }
            if let Some(stripe) = stripe {
                cx.canvas
                    .fill_rect(Rect::new(b.x, ry, STRIPE_W, ROW_H), stripe);
            }
            if self.show_line_numbers {
                let old_s = line
                    .old_no
                    .map_or_else(|| String::from("   "), |n| format!("{n:>3}"));
                let new_s = line
                    .new_no
                    .map_or_else(|| String::from("   "), |n| format!("{n:>3}"));
                let num_txt = format!("{old_s} {new_s}");
                let run = cx.font.fonts().shape(&num_txt, no.font, no.px);
                cx.draw_run(
                    Point::new(b.x + 6.0, ry + (ROW_H - run.line_height) * 0.5),
                    &run,
                    theme.text_secondary(),
                );
            }
            let run = cx.font.fonts().shape(&line.text, opts.font, opts.px);
            let code_clip = Rect::new(b.x + gutter, b.y, (b.w - gutter).max(0.0), b.h);
            cx.canvas.push_clip(code_clip, crate::canvas::Radii::ZERO);
            cx.draw_run(
                Point::new(
                    b.x + gutter + 8.0 - scroll_x,
                    ry + (ROW_H - run.line_height) * 0.5,
                ),
                &run,
                fg,
            );
            cx.canvas.pop_clip();
        }

        if self.show_line_numbers {
            cx.canvas.draw_line(
                Point::new(b.x + gutter, b.y),
                Point::new(b.x + gutter, b.y + b.h),
                theme.divider(),
            );
        }

        cx.canvas.pop_clip();
        cx.canvas
            .stroke_round_rect(b, radii, 1.0, &Paint::from(theme.border()));
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        self.apply_touch_step();
        let b = self.bounds.get();
        match event {
            Event::Scroll {
                pos,
                delta_x,
                delta_y,
                unit,
            } if b.contains(*pos) => {
                self.touch.stop_fling();
                let (dx, dy) = match unit {
                    ScrollUnit::Lines => (-*delta_x * 24.0, -*delta_y * ROW_H * 2.0),
                    ScrollUnit::Pixels => (-*delta_x, -*delta_y),
                };
                self.scroll_y
                    .set((self.scroll_y.get() + dy).clamp(0.0, self.max_scroll_y()));
                self.scroll_x
                    .set((self.scroll_x.get() + dx).clamp(0.0, self.max_scroll_x()));
                cx.repaint(b);
                true
            }
            Event::TouchBegin { .. }
            | Event::TouchMove { .. }
            | Event::TouchEnd { .. }
            | Event::TouchCancel { .. } => {
                match self
                    .touch
                    .on_event(event, b, true, self.max_scroll_y() > 0.0)
                {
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
        node.label = String::from("Diff");
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let clock: Rc<dyn Clock> = self.touch.clone();
        region.borrow_mut().add_clock(&clock);
        self.touch.watch(region.clone(), self.bounds.get());
        alloc::vec![self
            .diff
            .subscribe(move || region.borrow_mut().request_layout())]
    }
}

impl SelectableText for DiffView {
    fn text_len(&self) -> usize {
        self.flat_text.len()
    }

    fn text_bounds(&self) -> Rect {
        self.bounds.get()
    }

    fn hit(&self, p: Point) -> usize {
        if self.line_starts.is_empty() {
            return 0;
        }
        let b = self.bounds.get();
        let rel_y = p.y - b.y + self.scroll_y.get();
        if rel_y < 0.0 {
            return 0;
        }
        let row = ((rel_y / ROW_H) as usize).min(self.line_starts.len() - 1);
        let start = self.line_starts[row];
        let end = self.line_end(row);
        let line = &self.flat_text[start..end];
        let text_x = b.x + self.gutter_width() + 8.0 - self.scroll_x.get();
        let rel_x = (p.x - text_x).max(0.0);
        let cw = self.char_w.get().max(1.0);
        let target_col = ((rel_x + cw * 0.5) / cw) as usize;
        line.char_indices()
            .nth(target_col)
            .map_or(end, |(i, _)| start + i)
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
        let scroll_y = self.scroll_y.get();
        let scroll_x = self.scroll_x.get();
        let text_x = b.x + self.gutter_width() + 8.0 - scroll_x;
        let cw = self.char_w.get().max(1.0);
        let first_vis = (scroll_y / ROW_H) as usize;
        let last_vis = (first_vis + (b.h / ROW_H) as usize + 2).min(self.line_starts.len());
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
            let col_a = self.flat_text[ls..a].chars().count();
            let col_z = self.flat_text[ls..z].chars().count();
            let x0 = text_x + col_a as f32 * cw;
            let mut w = (col_z.saturating_sub(col_a)) as f32 * cw;
            if end > le {
                w += cw * 0.5;
            }
            let ry = b.y + row as f32 * ROW_H - scroll_y;
            let r = Rect::new(x0, ry, w.max(2.0), ROW_H);
            if let Some(clipped) = r.intersect(&b) {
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
            String::from(&self.flat_text[a..b])
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::LIGHT_THEME;
    use crate::widgets::style::test_support::{paint_node, text_color};

    #[test]
    fn diff_view_parses_hunk_numbers_and_paints_lines() {
        let patch = "--- a/main.rs\n+++ b/main.rs\n@@ -10,2 +10,2 @@\n-let x = 1;\n+let x = 2;\n";
        let lines = parse_unified_diff(patch);
        assert_eq!(lines[3].old_no, Some(10));
        assert_eq!(lines[4].new_no, Some(10));

        let mut view = DiffView::new(String::from(patch));
        let buf = paint_node(&mut view, &LIGHT_THEME);
        assert!(text_color(&buf, "+let x = 2;").is_some());
    }
}
