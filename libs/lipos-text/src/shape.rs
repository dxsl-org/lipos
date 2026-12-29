// SPDX-License-Identifier: MPL-2.0
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//! OpenType shaping: text is split into grapheme clusters, each cluster gets
//! the first font that draws it (the requested one, then the fallbacks), and
//! each run of clusters in one font is shaped by HarfRust (GSUB ligatures and
//! substitutions, GPOS kerning and mark positioning). Clusters are composed
//! (NFC) before shaping, so decomposed and composed input give the same
//! glyphs; glyph clusters stay byte offsets of the source text.
//!
//! A right-to-left run is shaped right to left (HarfRust mirrors brackets
//! and orders the glyphs visually) and its font runs are placed in reverse,
//! so its glyphs come out left to right on screen like any other run.

use alloc::vec::Vec;

use harfrust::{Buffer, Direction, ShapeOptions, ShapePlan, ShaperFont};
use unicode_segmentation::UnicodeSegmentation;

use crate::font_atlas::usable_px;
use crate::fonts::{FontId, Fonts};
use crate::run::ShapedGlyph;
use crate::typography::normalized_chars;

/// Runs longer than this many bytes are shaped in pieces, which bounds the
/// shaper's work and buffers per call on hostile input (a piece boundary
/// only loses kerning across it).
const MAX_RUN_BYTES: usize = 4096;

impl Fonts {
    /// Shapes `text`, all in one direction (`rtl`: right to left), into
    /// `out` (cleared first) in visual order; returns the pen advance.
    /// `spacing` pixels follow every cluster.
    pub(crate) fn shape_into(
        &self,
        text: &str,
        font: FontId,
        px: f32,
        spacing: f32,
        rtl: bool,
        out: &mut Vec<ShapedGlyph>,
    ) -> f32 {
        out.clear();
        let mut pen = 0.0;
        let mut buffer = Buffer::new();
        let mut run: Option<(FontId, usize)> = None;
        // Right to left: where each font run starts (glyph index, pen).
        let mut segments: Vec<(usize, f32)> = Vec::new();
        let style = (px, spacing, rtl);
        for (start, cluster) in text.grapheme_indices(true) {
            let current = run.map(|(f, _)| f);
            let cluster_font = self.cluster_font(cluster, font, current);
            if let Some((run_font, run_start)) = run {
                if run_font != cluster_font || start - run_start >= MAX_RUN_BYTES {
                    let source = (run_start, &text[run_start..start]);
                    if rtl {
                        segments.push((out.len(), pen));
                    }
                    self.shape_run(run_font, &mut buffer, source, style, &mut pen, out);
                    run = None;
                }
            }
            run.get_or_insert((cluster_font, start));
            for c in normalized_chars(cluster) {
                buffer.push(u32::from(c), start as u32);
            }
        }
        if let Some((run_font, run_start)) = run {
            let source = (run_start, &text[run_start..]);
            if rtl {
                segments.push((out.len(), pen));
            }
            self.shape_run(run_font, &mut buffer, source, style, &mut pen, out);
        }
        if segments.len() > 1 {
            reverse_segments(out, &segments, pen);
        }
        pen
    }

    /// The font a cluster draws in: whitespace and ASCII punctuation stay in
    /// the current run's font when it has them (so a fallback run is not
    /// split at every space); anything else resolves from `font`.
    fn cluster_font(&self, cluster: &str, font: FontId, current: Option<FontId>) -> FontId {
        let chars: Vec<char> = normalized_chars(cluster).collect();
        let Some(&base) = chars.first() else {
            return current.unwrap_or(font);
        };
        let is_emoji_cluster = chars.iter().any(|&c| {
            matches!(
                c,
                '\u{FE0F}'
                    | '\u{200D}'
                    | '\u{20E3}'
                    | '\u{1F3FB}'..='\u{1F3FF}'
                    | '\u{1F1E6}'..='\u{1F1FF}'
            )
        });
        if let Some(current) = current {
            let neutral =
                (base.is_whitespace() || base.is_ascii_punctuation()) && !is_emoji_cluster;
            if neutral && self.with(current, |a| a.glyph_id(base)) != 0 {
                return current;
            }
        }
        #[cfg(feature = "color-glyphs")]
        if is_emoji_cluster {
            if let Some(emoji) = self.resolve_emoji(base) {
                return emoji;
            }
        }
        // A keycap (digit + U+20E3) is an emoji: the text font has the digit.
        let key = if cluster.contains('\u{20E3}') {
            '\u{20E3}'
        } else {
            base
        };
        let primary = self.resolve(key, font).0;
        if chars.len() <= 1 || self.cluster_covered_by(&chars, primary) {
            return primary;
        }
        // If `primary` covers the base character but lacks a combining mark or
        // modifier in the cluster, prefer a fallback font that covers every
        // non-ignorable scalar in the cluster.
        for &other in self.fallback_fonts() {
            if self.cluster_covered_by(&chars, other) {
                return other;
            }
        }
        for &ch in &chars[1..] {
            if is_cluster_ignorable(ch) {
                continue;
            }
            if self.with(primary, |a| a.glyph_id(ch)) == 0 {
                let (alt, gid) = self.resolve(ch, font);
                if gid != 0 && self.cluster_covered_by(&chars, alt) {
                    return alt;
                }
            }
        }
        primary
    }

    fn cluster_covered_by(&self, chars: &[char], font: FontId) -> bool {
        chars
            .iter()
            .copied()
            .filter(|&c| !is_cluster_ignorable(c))
            .all(|c| self.with(font, |a| a.glyph_id(c)) != 0)
    }

    /// Shapes `buffer` (the characters of `source`: its byte offset and text)
    /// in `font` at `px` with `spacing` (right to left with `rtl`),
    /// appending glyphs at `pen` and advancing it; leaves the buffer empty
    /// for the next run.
    fn shape_run(
        &self,
        font: FontId,
        buffer: &mut Buffer,
        (offset, source): (usize, &str),
        (px, spacing, rtl): (f32, f32, bool),
        pen: &mut f32,
        out: &mut Vec<ShapedGlyph>,
    ) {
        let direction = if rtl {
            Direction::RightToLeft
        } else {
            Direction::LeftToRight
        };
        self.with_face(font, |index, face, atlas| {
            buffer.set_direction(direction);
            buffer.guess_segment_properties();
            let shaped = face.and_then(|face| {
                let script = buffer.script();
                let mut plans = self.plans.borrow_mut();
                let plan = plans
                    .entry((index, script, rtl))
                    .or_insert_with(|| ShapePlan::new(face, direction, script, None, &[]));
                let options = ShapeOptions::new().plan(Some(plan));
                harfrust::shape(&ShaperFont::new(face), buffer, options).ok()?;
                Some(face.units_per_em())
            });
            let Some(units_per_em) = shaped else {
                // A font the shaper rejects (ab_glyph read it): one glyph per
                // character, so the text still measures and draws.
                let mut place = |(start, cluster): (usize, &str)| {
                    for c in normalized_chars(cluster) {
                        let glyph = atlas.glyph_id(c);
                        out.push(glyph_at(glyph, font, *pen, 0.0, (offset + start) as u32));
                        *pen += atlas.glyph_advance(glyph, px);
                    }
                    *pen += spacing;
                };
                if rtl {
                    source.grapheme_indices(true).rev().for_each(&mut place);
                } else {
                    source.grapheme_indices(true).for_each(&mut place);
                }
                buffer.clear();
                return;
            };
            let scale = usable_px(px) / f32::from(units_per_em).max(1.0);
            #[cfg(feature = "color-glyphs")]
            let colorful = face.is_some_and(crate::color::is_colorful);
            let infos = buffer.glyph_infos();
            for (i, (info, pos)) in infos.iter().zip(buffer.glyph_positions()).enumerate() {
                let x = *pen + pos.x_offset as f32 * scale;
                let y = -(pos.y_offset as f32) * scale;
                let glyph = u16::try_from(info.glyph_id).unwrap_or(0);
                #[allow(unused_mut)]
                let mut shaped = glyph_at(glyph, font, x, y, info.cluster);
                #[cfg(feature = "color-glyphs")]
                if colorful {
                    shaped.color = face.is_some_and(|f| crate::color::has_color(f, glyph));
                }
                out.push(shaped);
                *pen += pos.x_advance as f32 * scale;
                if infos
                    .get(i + 1)
                    .is_none_or(|next| next.cluster != info.cluster)
                {
                    *pen += spacing;
                }
            }
            buffer.clear();
        })
    }
}

/// Puts font runs shaped one after another (`segments`: each one's first
/// glyph and pen, `width` in all) in reverse order, right to left text's
/// visual order.
fn reverse_segments(out: &mut Vec<ShapedGlyph>, segments: &[(usize, f32)], width: f32) {
    let mut placed = Vec::with_capacity(out.len());
    for (k, &(first, start_x)) in segments.iter().enumerate().rev() {
        let (end, end_x) = segments.get(k + 1).copied().unwrap_or((out.len(), width));
        let shift = width - end_x - start_x;
        placed.extend(out[first..end].iter().map(|g| ShapedGlyph {
            x: g.x + shift,
            ..*g
        }));
    }
    *out = placed;
}

fn is_cluster_ignorable(c: char) -> bool {
    matches!(
        c,
        '\u{034F}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{206F}'
            | '\u{FE00}'..='\u{FE0F}'
            | '\u{FEFF}'
            | '\u{E0100}'..='\u{E01EF}'
    )
}

fn glyph_at(glyph: u16, font: FontId, x: f32, y: f32, cluster: u32) -> ShapedGlyph {
    ShapedGlyph {
        glyph,
        font,
        x,
        y,
        cluster,
        color: false,
    }
}
