// SPDX-License-Identifier: MIT OR Apache-2.0
//! `textDocument/hover` for widgets, properties, handlers, types, and user symbols.

use lipos_compiler::analysis::{self, FileAnalysis, SubElementInfo, SymbolKind, WidgetInfo};
use lsp_types::{Hover, HoverContents, MarkupContent, MarkupKind, Position};
use tree_sitter::Tree;

use crate::line_index::{Encoding, LineIndex};

/// Compute hover documentation at `pos`.
pub(crate) fn hover(
    src: &str,
    index: &LineIndex,
    tree: &Tree,
    analysis: Option<&FileAnalysis>,
    pos: Position,
    encoding: Encoding,
) -> Option<Hover> {
    let offset = index.offset(src, pos, encoding);

    // 1. Prefer compiler-resolved semantic symbol at offset.
    if let Some(a) = analysis {
        if let Some(sym) = a
            .symbols
            .iter()
            .filter(|s| s.span.start <= offset && offset <= s.span.end && !s.span.is_empty())
            .min_by_key(|s| s.span.len())
        {
            let markdown = match sym.kind {
                SymbolKind::Widget => analysis::find_widget(&sym.name)
                    .map(|w| format_widget_doc(&w))
                    .or_else(|| sym.detail.clone()),
                SymbolKind::SubElement => analysis::find_sub_element(&sym.name)
                    .map(|s| format_sub_element_doc(&s))
                    .or_else(|| sym.detail.clone()),
                _ => sym.detail.as_ref().map(|d| format!("```lipos\n{d}\n```")),
            };
            if let Some(value) = markdown {
                return Some(Hover {
                    contents: HoverContents::Markup(MarkupContent {
                        kind: MarkupKind::Markdown,
                        value,
                    }),
                    range: Some(index.range(src, sym.span.clone(), encoding)),
                });
            }
        }
    }

    // 2. Fallback to Tree-sitter node lookup (works even when the buffer has syntax errors).
    let probe = offset.min(src.len().saturating_sub(1));
    let node = tree.root_node().descendant_for_byte_range(probe, probe)?;
    let span = node.byte_range();
    let word = src.get(span.clone())?;
    if let Some(w) = analysis::find_widget(word) {
        return Some(Hover {
            contents: HoverContents::Markup(MarkupContent {
                kind: MarkupKind::Markdown,
                value: format_widget_doc(&w),
            }),
            range: Some(index.range(src, span, encoding)),
        });
    }
    if let Some(sub) = analysis::find_sub_element(word) {
        return Some(Hover {
            contents: HoverContents::Markup(MarkupContent {
                kind: MarkupKind::Markdown,
                value: format_sub_element_doc(&sub),
            }),
            range: Some(index.range(src, span, encoding)),
        });
    }
    if let Some(bf) = analysis::builtin_functions()
        .iter()
        .find(|f| f.name == word)
    {
        return Some(Hover {
            contents: HoverContents::Markup(MarkupContent {
                kind: MarkupKind::Markdown,
                value: format!("```lipos\n{}\n```\n\n{}", bf.signature, bf.description),
            }),
            range: Some(index.range(src, span, encoding)),
        });
    }
    if let Some(bp) = analysis::box_properties()
        .into_iter()
        .find(|p| p.name == word)
    {
        return Some(Hover {
            contents: HoverContents::Markup(MarkupContent {
                kind: MarkupKind::Markdown,
                value: format!("```lipos\nbox property {}: {}\n```", bp.name, bp.kind),
            }),
            range: Some(index.range(src, span, encoding)),
        });
    }
    None
}

fn format_widget_doc(w: &WidgetInfo) -> String {
    let mut out = format!("```lipos\nwidget {}\n```\n", w.name);
    if !w.properties.is_empty() {
        out.push_str("\n**Properties:**\n");
        for p in &w.properties {
            let req = if p.required { " *(required)*" } else { "" };
            out.push_str(&format!("- `{}`: {}{req}\n", p.name, p.kind));
        }
    }
    if !w.handlers.is_empty() {
        out.push_str("\n**Handlers:**\n");
        for h in &w.handlers {
            let ps: Vec<String> = h.params.iter().map(ToString::to_string).collect();
            let ret = if h.returns_bool { " -> bool" } else { "" };
            out.push_str(&format!("- `{}({}){ret}`\n", h.name, ps.join(", ")));
        }
    }
    if !w.members.is_empty() || w.focusable {
        out.push_str("\n**Named element (`as id`):** ");
        let mut items: Vec<String> = w
            .members
            .iter()
            .map(|m| {
                let ro = if m.read_only { " (read-only)" } else { "" };
                format!("`.{}` (`{}`{ro})", m.name, m.kind)
            })
            .collect();
        if w.focusable {
            items.push("`.focus()`".to_string());
        }
        out.push_str(&items.join(", "));
        out.push('\n');
    }
    out
}

fn format_sub_element_doc(s: &SubElementInfo) -> String {
    let mut out = format!(
        "```lipos\nsub-element {} (inside {})\n```\n",
        s.name, s.parent
    );
    if s.requires_alias {
        out.push_str(
            "\nMust be named with `as id` (`id.show()`, `id.show_at(x, y)`, `id.close()`).\n",
        );
    }
    if !s.properties.is_empty() {
        out.push_str("\n**Properties:**\n");
        for p in &s.properties {
            let req = if p.required { " *(required)*" } else { "" };
            out.push_str(&format!("- `{}`: {}{req}\n", p.name, p.kind));
        }
    }
    out
}
