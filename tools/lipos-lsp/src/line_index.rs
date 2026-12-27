// SPDX-License-Identifier: MIT OR Apache-2.0
//! Mapping between UTF-8 byte offsets, LSP `Position`s (UTF-16 or UTF-8), and
//! Tree-sitter [`tree_sitter::Point`]s (UTF-8 byte columns).

use std::ops::Range;

use lsp_types::{Position, Range as LspRange};
use tree_sitter::{InputEdit, Point};

/// Negotiated LSP character offset encoding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Encoding {
    /// Mandatory LSP default: UTF-16 code units.
    #[default]
    Utf16,
    /// LSP 3.17 negotiated UTF-8 byte offsets.
    Utf8,
}

/// Precomputed line-start byte offsets for fast offset ↔ position conversions.
#[derive(Debug, Clone)]
pub(crate) struct LineIndex {
    /// Byte offset of the start of each line (`line_starts[0] == 0`).
    line_starts: Vec<usize>,
    /// Total byte length of the source string.
    len: usize,
}

impl LineIndex {
    /// Build a [`LineIndex`] for `text`.
    pub(crate) fn new(text: &str) -> Self {
        let mut line_starts = vec![0];
        for (idx, b) in text.bytes().enumerate() {
            if b == b'\n' {
                line_starts.push(idx + 1);
            }
        }
        Self {
            line_starts,
            len: text.len(),
        }
    }

    /// Clamp `offset` to a valid UTF-8 char boundary inside `text`.
    pub(crate) fn clamp_boundary(text: &str, offset: usize) -> usize {
        let mut i = offset.min(text.len());
        while i > 0 && !text.is_char_boundary(i) {
            i -= 1;
        }
        i
    }

    /// Convert a UTF-8 byte offset to an LSP [`Position`].
    pub(crate) fn position(&self, text: &str, offset: usize, encoding: Encoding) -> Position {
        let offset = Self::clamp_boundary(text, offset);
        let line = match self.line_starts.binary_search(&offset) {
            Ok(l) => l,
            Err(next) => next.saturating_sub(1),
        };
        let line_start = self.line_starts[line];
        let slice = &text[line_start..offset];
        let character = match encoding {
            Encoding::Utf8 => slice.len(),
            Encoding::Utf16 => slice.encode_utf16().count(),
        };
        Position::new(line as u32, character as u32)
    }

    /// Convert a byte span into an LSP [`LspRange`].
    pub(crate) fn range(&self, text: &str, span: Range<usize>, encoding: Encoding) -> LspRange {
        let start = self.position(text, span.start, encoding);
        let end = self.position(text, span.end.max(span.start), encoding);
        LspRange::new(start, end)
    }

    /// Convert an LSP [`Position`] to a UTF-8 byte offset inside `text`.
    pub(crate) fn offset(&self, text: &str, pos: Position, encoding: Encoding) -> usize {
        let line = pos.line as usize;
        if line >= self.line_starts.len() {
            return self.len;
        }
        let line_start = self.line_starts[line];
        let line_end = self.line_starts.get(line + 1).copied().unwrap_or(self.len);
        // Strip trailing line break from the searchable line text.
        let line_text = text[line_start..line_end]
            .trim_end_matches('\n')
            .trim_end_matches('\r');
        let target = pos.character as usize;
        match encoding {
            Encoding::Utf8 => Self::clamp_boundary(text, line_start + target.min(line_text.len())),
            Encoding::Utf16 => {
                let mut utf16 = 0usize;
                for (byte_idx, ch) in line_text.char_indices() {
                    if utf16 >= target {
                        return line_start + byte_idx;
                    }
                    let next = utf16 + ch.len_utf16();
                    if next > target {
                        // Target landed inside a surrogate pair: align cleanly to char boundary.
                        return line_start + byte_idx;
                    }
                    utf16 = next;
                }
                line_start + line_text.len()
            }
        }
    }

    /// Convert a UTF-8 byte offset to a Tree-sitter [`Point`] (`row`, UTF-8 byte `column`).
    pub(crate) fn point(&self, text: &str, offset: usize) -> Point {
        let offset = Self::clamp_boundary(text, offset);
        let row = match self.line_starts.binary_search(&offset) {
            Ok(l) => l,
            Err(next) => next.saturating_sub(1),
        };
        Point::new(row, offset - self.line_starts[row])
    }
}

/// Apply an incremental edit replacing `range` in `text` with `replacement`,
/// returning the matching [`InputEdit`] for `tree_sitter::Tree::edit`.
pub(crate) fn apply_incremental_edit(
    text: &mut String,
    index: &LineIndex,
    range: LspRange,
    replacement: &str,
    encoding: Encoding,
) -> (InputEdit, LineIndex) {
    let start_byte = index.offset(text, range.start, encoding);
    let old_end_byte = index.offset(text, range.end, encoding).max(start_byte);
    let start_position = index.point(text, start_byte);
    let old_end_position = index.point(text, old_end_byte);

    text.replace_range(start_byte..old_end_byte, replacement);
    let new_end_byte = start_byte + replacement.len();
    let new_index = LineIndex::new(text);
    let new_end_position = new_index.point(text, new_end_byte);

    let edit = InputEdit {
        start_byte,
        old_end_byte,
        new_end_byte,
        start_position,
        old_end_position,
        new_end_position,
    };
    (edit, new_index)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_vietnamese_and_emoji_utf16_surrogate_pairs() {
        // "Xin chào 🎉 ok"
        // "Xin chào " = 9 UTF-16 units (10 UTF-8 bytes because 'à' is 2 bytes)
        // "🎉" = 2 UTF-16 units (4 UTF-8 bytes)
        let text = "Xin chào 🎉 ok\nline2";
        let idx = LineIndex::new(text);

        let ok_byte = text.find("ok").unwrap();
        let pos_u16 = idx.position(text, ok_byte, Encoding::Utf16);
        assert_eq!(pos_u16, Position::new(0, 12));
        assert_eq!(idx.offset(text, pos_u16, Encoding::Utf16), ok_byte);

        // Mid-surrogate offset snaps cleanly to emoji start instead of panicking.
        let emoji_byte = text.find('🎉').unwrap();
        assert_eq!(
            idx.offset(text, Position::new(0, 10), Encoding::Utf16),
            emoji_byte
        );

        let pos_u8 = idx.position(text, ok_byte, Encoding::Utf8);
        assert_eq!(pos_u8.character as usize, ok_byte);
        assert_eq!(idx.offset(text, pos_u8, Encoding::Utf8), ok_byte);
    }
}
