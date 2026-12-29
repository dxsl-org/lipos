// SPDX-License-Identifier: MIT OR Apache-2.0
//! `textDocument/documentSymbol` and `textDocument/foldingRange`.

use lipos_compiler::analysis::{ElementInfo, FileAnalysis, TypeDeclKind};
use lsp_types::{DocumentSymbol, FoldingRange, FoldingRangeKind, SymbolKind};
use tree_sitter::{Node, Tree};

use crate::line_index::{Encoding, LineIndex};

/// Build hierarchical document symbols from semantic analysis (or Tree-sitter fallback).
pub(crate) fn document_symbols(
    src: &str,
    index: &LineIndex,
    tree: &Tree,
    analysis: Option<&FileAnalysis>,
    encoding: Encoding,
) -> Vec<DocumentSymbol> {
    if let Some(a) = analysis {
        if !a.components.is_empty() || !a.types.is_empty() {
            return symbols_from_analysis(src, index, a, encoding);
        }
    }
    symbols_from_tree(src, index, tree.root_node(), encoding)
}

#[allow(deprecated)]
fn make_sym(
    name: String,
    detail: Option<String>,
    kind: SymbolKind,
    range: lsp_types::Range,
    selection_range: lsp_types::Range,
    children: Option<Vec<DocumentSymbol>>,
) -> DocumentSymbol {
    DocumentSymbol {
        name,
        detail,
        kind,
        tags: None,
        deprecated: None,
        range,
        selection_range,
        children,
    }
}

fn symbols_from_analysis(
    src: &str,
    index: &LineIndex,
    analysis: &FileAnalysis,
    encoding: Encoding,
) -> Vec<DocumentSymbol> {
    let mut out = Vec::new();
    for t in &analysis.types {
        let sel = index.range(src, t.name_span.clone(), encoding);
        let full = if t.span.start <= t.name_span.start && t.span.end >= t.name_span.end {
            index.range(src, t.span.clone(), encoding)
        } else {
            sel
        };
        let (kind, children) = match &t.kind {
            TypeDeclKind::Struct(fields) => {
                let kids = fields
                    .iter()
                    .map(|f| {
                        let r = index.range(src, f.name_span.clone(), encoding);
                        make_sym(
                            f.name.clone(),
                            Some(f.ty.clone()),
                            SymbolKind::FIELD,
                            r,
                            r,
                            None,
                        )
                    })
                    .collect();
                (SymbolKind::STRUCT, Some(kids))
            }
            TypeDeclKind::Enum(variants) => {
                let kids = variants
                    .iter()
                    .map(|(v, sp)| {
                        let r = index.range(src, sp.clone(), encoding);
                        make_sym(v.clone(), None, SymbolKind::ENUM_MEMBER, r, r, None)
                    })
                    .collect();
                (SymbolKind::ENUM, Some(kids))
            }
            TypeDeclKind::Opaque => (SymbolKind::INTERFACE, None),
            _ => (SymbolKind::INTERFACE, None),
        };
        out.push(make_sym(
            t.name.clone(),
            t.external.then(|| "extern".to_string()),
            kind,
            full,
            sel,
            children,
        ));
    }

    for c in &analysis.components {
        let sel = index.range(src, c.name_span.clone(), encoding);
        let full = if c.span.start <= c.name_span.start && c.span.end >= c.name_span.end {
            index.range(src, c.span.clone(), encoding)
        } else {
            sel
        };
        let mut children = Vec::new();
        for p in &c.properties {
            let r = index.range(src, p.name_span.clone(), encoding);
            let detail = if p.public {
                format!("pub <{}>", p.ty)
            } else {
                format!("<{}>", p.ty)
            };
            children.push(make_sym(
                p.name.clone(),
                Some(detail),
                SymbolKind::PROPERTY,
                r,
                r,
                None,
            ));
        }
        for cb in &c.callbacks {
            let r = index.range(src, cb.name_span.clone(), encoding);
            children.push(make_sym(
                cb.name.clone(),
                Some("callback".to_string()),
                SymbolKind::EVENT,
                r,
                r,
                None,
            ));
        }
        for f in &c.functions {
            let r = index.range(src, f.name_span.clone(), encoding);
            let detail = match (&f.ret, f.public) {
                (Some((rt, _)), true) => format!("pub fn -> {rt}"),
                (Some((rt, _)), false) => format!("fn -> {rt}"),
                (None, true) => "pub fn".to_string(),
                (None, false) => "fn".to_string(),
            };
            children.push(make_sym(
                f.name.clone(),
                Some(detail),
                SymbolKind::FUNCTION,
                r,
                r,
                None,
            ));
        }
        for el in &c.elements {
            children.push(element_symbol(src, index, el, encoding));
        }
        out.push(make_sym(
            c.name.clone(),
            c.slotted.then(|| "slotted".to_string()),
            SymbolKind::CLASS,
            full,
            sel,
            Some(children),
        ));
    }
    out
}

fn element_symbol(
    src: &str,
    index: &LineIndex,
    el: &ElementInfo,
    encoding: Encoding,
) -> DocumentSymbol {
    let range = index.range(src, el.span.clone(), encoding);
    let sel = index.range(src, el.name_span.clone(), encoding);
    let (name, detail) = match &el.alias {
        Some((alias, _)) => (format!("{} as {alias}", el.name), None),
        None => (el.name.clone(), None),
    };
    let children: Vec<DocumentSymbol> = el
        .children
        .iter()
        .map(|c| element_symbol(src, index, c, encoding))
        .collect();
    make_sym(
        name,
        detail,
        SymbolKind::OBJECT,
        range,
        sel,
        (!children.is_empty()).then_some(children),
    )
}

fn symbols_from_tree(
    src: &str,
    index: &LineIndex,
    root: Node<'_>,
    encoding: Encoding,
) -> Vec<DocumentSymbol> {
    let mut out = Vec::new();
    let mut cursor = root.walk();
    for child in root.children(&mut cursor) {
        let kind = match child.kind() {
            "component_declaration" => SymbolKind::CLASS,
            "struct_declaration" => SymbolKind::STRUCT,
            "enum_declaration" => SymbolKind::ENUM,
            "extern_type_declaration" => SymbolKind::INTERFACE,
            _ => continue,
        };
        let Some(name_node) = child.child_by_field_name("name") else {
            continue;
        };
        let name = src.get(name_node.byte_range()).unwrap_or("").to_string();
        let range = index.range(src, child.byte_range(), encoding);
        let sel = index.range(src, name_node.byte_range(), encoding);
        out.push(make_sym(name, None, kind, range, sel, None));
    }
    out
}

/// Extract folding ranges directly from the Tree-sitter CST.
pub(crate) fn folding_ranges(tree: &Tree) -> Vec<FoldingRange> {
    let mut out = Vec::new();
    let mut cursor = tree.walk();
    walk_folds(&mut cursor, &mut out);
    out
}

fn walk_folds(cursor: &mut tree_sitter::TreeCursor<'_>, out: &mut Vec<FoldingRange>) {
    loop {
        let node = cursor.node();
        let kind = match node.kind() {
            "block_comment" => Some(FoldingRangeKind::Comment),
            "component_declaration"
            | "struct_declaration"
            | "enum_declaration"
            | "function_declaration"
            | "element"
            | "handler"
            | "if_node"
            | "for_node"
            | "if_stmt"
            | "states_block"
            | "state_arm"
            | "animation"
            | "rust_block" => Some(FoldingRangeKind::Region),
            _ => None,
        };
        if let Some(kind) = kind {
            let start = node.start_position().row as u32;
            let end = node.end_position().row as u32;
            if end > start {
                out.push(FoldingRange {
                    start_line: start,
                    start_character: None,
                    end_line: end,
                    end_character: None,
                    kind: Some(kind),
                    collapsed_text: None,
                });
            }
        }
        if cursor.goto_first_child() {
            walk_folds(cursor, out);
            cursor.goto_parent();
        }
        if !cursor.goto_next_sibling() {
            break;
        }
    }
}
