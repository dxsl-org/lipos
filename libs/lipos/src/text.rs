// SPDX-License-Identifier: MIT OR Apache-2.0
//! Fonts and shaped text: the [`Fonts`] registry layout and paint share, and
//! [`TextRun`], a line as positioned glyphs that every backend draws
//! ([`Canvas::draw_text_run`](crate::render::Canvas::draw_text_run)).

pub use lipos_text::fonts::{FontId, Fonts};
pub use lipos_text::run::{ShapedGlyph, TextRun};
