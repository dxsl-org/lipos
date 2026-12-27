// SPDX-License-Identifier: MIT OR Apache-2.0
//! `textDocument/documentColor` and `textDocument/colorPresentation` for `.lipos` hex colors.

use lsp_types::{Color, ColorInformation, ColorPresentation, ColorPresentationParams, TextEdit};
use tree_sitter::Tree;

use crate::line_index::{Encoding, LineIndex};

/// Collect all valid `#rgb`, `#rgba`, `#rrggbb`, and `#rrggbbaa` color literals in `tree`.
pub(crate) fn document_colors(
    src: &str,
    index: &LineIndex,
    tree: &Tree,
    encoding: Encoding,
) -> Vec<ColorInformation> {
    let mut out = Vec::new();
    let mut cursor = tree.walk();
    walk_colors(&mut cursor, src, index, encoding, &mut out);
    out
}

fn walk_colors(
    cursor: &mut tree_sitter::TreeCursor<'_>,
    src: &str,
    index: &LineIndex,
    encoding: Encoding,
    out: &mut Vec<ColorInformation>,
) {
    loop {
        let node = cursor.node();
        if node.kind() == "color_literal" {
            let range = node.byte_range();
            if let Some(hex) = src.get(range.clone()) {
                if let Some(color) = parse_hex_color(hex) {
                    out.push(ColorInformation {
                        range: index.range(src, range, encoding),
                        color,
                    });
                }
            }
        }
        if cursor.goto_first_child() {
            walk_colors(cursor, src, index, encoding, out);
            cursor.goto_parent();
        }
        if !cursor.goto_next_sibling() {
            break;
        }
    }
}

/// Format an edited color back to `.lipos` `#rrggbb` / `#rrggbbaa` notation.
pub(crate) fn color_presentations(params: &ColorPresentationParams) -> Vec<ColorPresentation> {
    let c = params.color;
    let r = (c.red.clamp(0.0, 1.0) * 255.0).round() as u8;
    let g = (c.green.clamp(0.0, 1.0) * 255.0).round() as u8;
    let b = (c.blue.clamp(0.0, 1.0) * 255.0).round() as u8;
    let a = (c.alpha.clamp(0.0, 1.0) * 255.0).round() as u8;

    let mut labels = Vec::new();
    if a == 255 {
        labels.push(format!("#{r:02x}{g:02x}{b:02x}"));
        labels.push(format!("#{r:02x}{g:02x}{b:02x}ff"));
    } else {
        labels.push(format!("#{r:02x}{g:02x}{b:02x}{a:02x}"));
    }

    labels
        .into_iter()
        .map(|label| ColorPresentation {
            text_edit: Some(TextEdit {
                range: params.range,
                new_text: label.clone(),
            }),
            label,
            additional_text_edits: None,
        })
        .collect()
}

fn parse_hex_color(raw: &str) -> Option<Color> {
    let hex = raw.strip_prefix('#')?;
    let digits: Option<Vec<u8>> = hex
        .bytes()
        .map(|b| (b as char).to_digit(16).map(|d| d as u8))
        .collect();
    let d = digits?;
    let [r, g, b, a] = match d.as_slice() {
        [r, g, b] => [r * 17, g * 17, b * 17, 255],
        [r, g, b, a] => [r * 17, g * 17, b * 17, a * 17],
        [r1, r2, g1, g2, b1, b2] => [r1 * 16 + r2, g1 * 16 + g2, b1 * 16 + b2, 255],
        [r1, r2, g1, g2, b1, b2, a1, a2] => {
            [r1 * 16 + r2, g1 * 16 + g2, b1 * 16 + b2, a1 * 16 + a2]
        }
        _ => return None,
    };
    Some(Color {
        red: f32::from(r) / 255.0,
        green: f32::from(g) / 255.0,
        blue: f32::from(b) / 255.0,
        alpha: f32::from(a) / 255.0,
    })
}
