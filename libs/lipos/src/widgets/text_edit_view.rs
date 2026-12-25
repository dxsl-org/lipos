// SPDX-License-Identifier: MIT OR Apache-2.0
//! What a `TextEdit` shows and where: its lines (masked for passwords, with
//! the input method's composition in place), caret and selection geometry,
//! hit testing, and the scroll that keeps the caret in view.
//!
//! A right-to-left paragraph's lines sit at the right of the field. In
//! mixed-direction text caret x positions are not in offset order (see
//! `TextRun::boundaries`), so hits and selection boxes come from the shaped
//! runs and a selection may be several boxes on one line.

mod map;
mod paint;

extern crate alloc;
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;

use map::{displayed, Map};

use crate::font_context::FontContext;
use crate::layout::{Point, Rect};
use crate::text::{FontId, LayoutOptions, Line, TextDirection, TextLayout, TextRun, TextStyle};
use lipos_text::run::visual_neighbor;

/// The character a password shows for each of its characters.
pub(crate) const MASK: char = '•';

/// How a field shows its text.
#[derive(Clone, Debug, Default)]
pub(crate) struct Look {
    pub style: TextStyle,
    pub multiline: bool,
    pub password: bool,
}

/// Key identifying the parameters a [`View`] was built with.
#[derive(Clone, PartialEq)]
pub(crate) struct ViewKey {
    text: String,
    preedit: Option<(String, usize)>,
    width_bits: u32,
    font: FontId,
    px_bits: u32,
    letter_spacing_bits: u32,
    multiline: bool,
    password: bool,
    direction: TextDirection,
}

impl ViewKey {
    pub fn new(
        text: &str,
        preedit: Option<(&str, usize)>,
        look: &Look,
        options: &LayoutOptions,
        width: f32,
    ) -> Self {
        Self {
            text: String::from(text),
            preedit: preedit.map(|(p, at)| (String::from(p), at)),
            width_bits: width.to_bits(),
            font: options.font,
            px_bits: options.px.to_bits(),
            letter_spacing_bits: options.letter_spacing.to_bits(),
            multiline: look.multiline,
            password: look.password,
            direction: look.style.direction,
        }
    }
}

/// Key identifying the layout parameters for cached paragraphs.
#[derive(Clone, PartialEq, Eq)]
struct LayoutKey {
    font: FontId,
    px_bits: u32,
    letter_spacing_bits: u32,
    max_width_bits: u32,
    wrap: bool,
    elide: bool,
    direction: TextDirection,
}

impl LayoutKey {
    fn from_options(o: &LayoutOptions) -> Self {
        Self {
            font: o.font,
            px_bits: o.px.to_bits(),
            letter_spacing_bits: o.letter_spacing.to_bits(),
            max_width_bits: o.max_width.to_bits(),
            wrap: o.wrap,
            elide: o.elide,
            direction: o.direction,
        }
    }
}

#[derive(Clone)]
struct CachedParaLine {
    rel_range: Range<usize>,
    run: TextRun,
    rel_stops: Vec<(usize, f32)>,
    line_x: f32,
}

/// Paragraph-level layout cache for [`TextEdit`] so editing one paragraph in
/// a long document only re-shapes the edited paragraph.
#[derive(Default)]
pub(crate) struct ParagraphCache {
    key: Option<LayoutKey>,
    entries: BTreeMap<String, Vec<CachedParaLine>>,
    /// Paragraphs shaped via `Fonts::layout` during the most recent build.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) last_shapes: usize,
}

/// One field's laid-out text. Offsets kept here are source byte offsets.
#[derive(Default)]
pub(crate) struct View {
    pub layout: TextLayout,
    /// Per line: each cluster boundary as (source byte, caret x from the
    /// text origin), in source order.
    pub stops: Vec<Vec<(usize, f32)>>,
    /// Per line: where its run starts, from the text origin (right to left
    /// lines are moved to the right edge).
    pub line_x: Vec<f32>,
    map: Map,
    /// The displayed text's composition, as a display byte range, if any.
    pub preedit: Option<Range<usize>>,
    /// Content offset: `x` scrolls a single line, `y` a multiline field.
    pub scroll: Point,
    key: Option<ViewKey>,
}

impl View {
    /// Lay out `text` (with `preedit` composing at `at`) to `width` pixels.
    #[allow(dead_code)]
    pub fn build(
        text: &str,
        preedit: Option<(&str, usize)>,
        look: &Look,
        font: &FontContext,
        width: f32,
    ) -> Self {
        let mut cache = ParagraphCache::default();
        Self::build_cached(text, preedit, look, font, width, &mut cache)
    }

    /// Returns `true` when this [`View`] was built for the exact same inputs.
    pub fn matches(
        &self,
        text: &str,
        preedit: Option<(&str, usize)>,
        look: &Look,
        font: &FontContext,
        width: f32,
    ) -> bool {
        let Some(k) = &self.key else {
            return false;
        };
        let options = layout_options(look, font, width);
        k.text == text
            && match (&k.preedit, preedit) {
                (None, None) => true,
                (Some((kp, ka)), Some((p, a))) => kp == p && *ka == a,
                _ => false,
            }
            && k.width_bits == width.to_bits()
            && k.font == options.font
            && k.px_bits == options.px.to_bits()
            && k.letter_spacing_bits == options.letter_spacing.to_bits()
            && k.multiline == look.multiline
            && k.password == look.password
            && k.direction == look.style.direction
    }

    /// Lay out `text` (with `preedit` composing at `at`) to `width` pixels,
    /// reusing unchanged paragraphs from `cache`.
    pub fn build_cached(
        text: &str,
        preedit: Option<(&str, usize)>,
        look: &Look,
        font: &FontContext,
        width: f32,
        cache: &mut ParagraphCache,
    ) -> Self {
        let options = layout_options(look, font, width);
        let key = ViewKey::new(text, preedit, look, &options, width);
        let layout_key = LayoutKey::from_options(&options);
        if cache.key.as_ref() != Some(&layout_key) {
            cache.entries.clear();
            cache.key = Some(layout_key);
        }
        cache.last_shapes = 0;

        let (shown, map) = displayed(text, preedit, look.password);
        let line_height = font.fonts().line_height(options.font, options.px);

        let mut lines = Vec::new();
        let mut stops = Vec::new();
        let mut line_x = Vec::new();
        let mut max_w = 0.0f32;
        let mut next_entries = BTreeMap::new();
        let mut bounds = Vec::new();
        let mut para_start = 0usize;

        for para in shown.split('\n') {
            let cached_lines = if let Some(hit) = cache.entries.get(para) {
                hit.clone()
            } else if let Some(hit) = next_entries.get(para) {
                Vec::clone(hit)
            } else {
                cache.last_shapes += 1;
                let para_layout = font.fonts().layout(para, &options);
                let mut built = Vec::with_capacity(para_layout.lines.len());
                for line in para_layout.lines {
                    let shift = if line.run.is_rtl() {
                        (width - line.run.width).max(0.0)
                    } else {
                        0.0
                    };
                    line.run.boundaries(line.range.len(), &mut bounds);
                    let l_start = line.range.start;
                    let rel_stops = bounds
                        .iter()
                        .map(|&(b, x)| (l_start + b, shift + x))
                        .collect();
                    built.push(CachedParaLine {
                        rel_range: line.range,
                        run: line.run,
                        rel_stops,
                        line_x: shift,
                    });
                }
                built
            };

            for cl in &cached_lines {
                max_w = max_w.max(cl.run.width);
                lines.push(Line {
                    range: para_start + cl.rel_range.start..para_start + cl.rel_range.end,
                    run: cl.run.clone(),
                });
                stops.push(
                    cl.rel_stops
                        .iter()
                        .map(|&(b, x)| (map.source(para_start + b), x))
                        .collect(),
                );
                line_x.push(cl.line_x);
            }

            if !next_entries.contains_key(para) {
                next_entries.insert(String::from(para), cached_lines);
            }
            para_start += para.len() + 1;
        }
        cache.entries = next_entries;

        let layout = TextLayout {
            height: line_height * lines.len() as f32,
            lines,
            width: max_w,
            line_height,
        };
        let preedit = preedit
            .filter(|(p, _)| !p.is_empty())
            .map(|(p, at)| map.display(at)..map.display(at) + p.len());
        Self {
            layout,
            stops,
            line_x,
            map,
            preedit,
            scroll: Point::ZERO,
            key: Some(key),
        }
    }

    /// Whether any line has right-to-left text: arrow keys then move the
    /// caret visually.
    pub fn is_bidi(&self) -> bool {
        self.layout.lines.iter().any(|l| l.run.is_bidi())
    }

    /// The source byte of the caret stop on screen right (`right`) or left
    /// of the caret of `at` on its line; `None` at the line's visual end.
    /// Steps from where the caret shows, so a caret between stops (inside
    /// a ligature) moves too.
    pub fn visual_step(&self, at: usize, right: bool) -> Option<usize> {
        let (row, x) = self.locate(at);
        visual_neighbor(self.stops.get(row)?, x, right)
    }

    /// Where the caret goes from line `row` past its visual end toward
    /// `right`: the next line's start when that side is where the line's
    /// text continues (the right of a left-to-right line), else the previous
    /// line's end; `None` past the first or last line.
    pub fn step_off_line(&self, row: usize, right: bool) -> Option<usize> {
        let rtl = self.layout.lines.get(row)?.run.is_rtl();
        if right != rtl {
            return self.stops.get(row + 1)?.first().map(|s| s.0);
        }
        let here = self.stops[row].first().map(|s| s.0);
        let above = self.stops.get(row.checked_sub(1)?)?;
        // A wrapped line's end is the next line's start: one stop before it.
        above.iter().rev().map(|s| s.0).find(|&s| Some(s) != here)
    }

    pub fn line_height(&self) -> f32 {
        self.layout.line_height
    }

    /// The line showing source byte `at` and the x of `at` in it.
    pub fn locate(&self, at: usize) -> (usize, f32) {
        let mut found = (0, 0.0);
        for (i, stops) in self.stops.iter().enumerate() {
            let (first, last) = (
                stops.first().map_or(0, |s| s.0),
                stops.last().map_or(0, |s| s.0),
            );
            if at < first {
                break;
            }
            if let Some(&(_, x)) = stops.iter().rev().find(|s| s.0 <= at) {
                found = (i, x);
            }
            // A boundary shared with the next line belongs to the next line.
            if at < last {
                break;
            }
        }
        found
    }

    /// The source byte nearest to `p`, a point relative to the text origin.
    pub fn hit(&self, p: Point) -> usize {
        if self.stops.is_empty() {
            return 0;
        }
        let row = (p.y / self.line_height().max(1.0)).max(0.0) as usize;
        self.hit_in_line(row.min(self.stops.len() - 1), p.x)
    }

    /// The source byte nearest to `x` on line `row`.
    pub fn hit_in_line(&self, row: usize, x: f32) -> usize {
        let Some(line) = self.layout.lines.get(row) else {
            return 0;
        };
        let at = line.run.hit(x - self.line_x[row], line.range.len());
        self.map.source(line.range.start + at)
    }

    /// The caret rectangle of source byte `at`, relative to the text origin.
    pub fn caret(&self, at: usize) -> Rect {
        let (row, x) = self.locate(at);
        let h = self.line_height();
        Rect::new(x, row as f32 * h, 1.0, h)
    }

    /// The caret rectangle of byte `at` of the shown text (the composition
    /// included), relative to the text origin.
    pub fn display_caret(&self, at: usize) -> Rect {
        let h = self.line_height();
        let mut found = Rect::new(0.0, 0.0, 1.0, h);
        let mut bounds = Vec::new();
        for (row, line) in self.layout.lines.iter().enumerate() {
            if at < line.range.start {
                break;
            }
            // A boundary shared with the next line belongs to the next line.
            if at <= line.range.end {
                line.run.boundaries(line.range.len(), &mut bounds);
                let rel = at - line.range.start;
                if let Some(&(_, x)) = bounds.iter().rev().find(|s| s.0 <= rel) {
                    found = Rect::new(self.line_x[row] + x, row as f32 * h, 1.0, h);
                }
            }
        }
        found
    }

    /// Per line, the x spans under the composition (see [`spans`](Self::spans)).
    pub fn composition_spans(&self) -> Vec<(usize, f32, f32)> {
        self.preedit
            .clone()
            .map_or_else(Vec::new, |range| self.display_spans(range))
    }

    /// Per line, the x spans covered by the source range `sel`: one per
    /// line left to right, several where directions mix.
    pub fn spans(&self, sel: Range<usize>) -> Vec<(usize, f32, f32)> {
        self.display_spans(self.map.shown(sel.start)..self.map.shown(sel.end))
    }

    /// [`spans`](Self::spans) of a range of the shown text.
    fn display_spans(&self, shown: Range<usize>) -> Vec<(usize, f32, f32)> {
        let (from, to) = (shown.start, shown.end);
        let mut out = Vec::new();
        let mut xs = Vec::new();
        for (row, line) in self.layout.lines.iter().enumerate() {
            let r = &line.range;
            let (a, b) = (from.max(r.start), to.min(r.end));
            if a >= b {
                continue;
            }
            line.run
                .selection(a - r.start..b - r.start, r.len(), &mut xs);
            let shift = self.line_x[row];
            out.extend(
                xs.iter()
                    .filter(|&&(x0, x1)| x1 > x0)
                    .map(|&(x0, x1)| (row, shift + x0, shift + x1)),
            );
        }
        out
    }

    /// Scroll so `caret` (relative to the text origin) is inside a `view`
    /// of the given size.
    pub fn reveal(&mut self, caret: Rect, view: (f32, f32), multiline: bool) {
        let (w, h) = view;
        if multiline {
            let content = self.layout.height;
            let mut y = self.scroll.y;
            if caret.y < y {
                y = caret.y;
            } else if caret.y + caret.h > y + h {
                y = caret.y + caret.h - h;
            }
            self.scroll.y = y.min((content - h).max(0.0)).max(0.0);
        } else {
            let content = self.layout.width + 1.0;
            let mut x = self.scroll.x;
            if caret.x < x {
                x = caret.x;
            } else if caret.x + 1.0 > x + w {
                x = caret.x + 1.0 - w;
            }
            self.scroll.x = x.min((content - w).max(0.0)).max(0.0);
        }
    }

    /// Clamps scroll offsets after content or viewport changes when not snapping
    /// to the caret.
    pub fn clamp_scroll(&mut self, view: (f32, f32), multiline: bool) {
        let (w, h) = view;
        if multiline {
            let max_y = (self.layout.height - h).max(0.0);
            self.scroll.y = self.scroll.y.clamp(0.0, max_y);
        } else {
            let max_x = (self.layout.width + 1.0 - w).max(0.0);
            self.scroll.x = self.scroll.x.clamp(0.0, max_x);
        }
    }
}

fn layout_options(look: &Look, font: &FontContext, width: f32) -> LayoutOptions {
    LayoutOptions {
        max_width: if look.multiline { width } else { f32::INFINITY },
        wrap: look.multiline,
        ..font.options(&look.style)
    }
}
