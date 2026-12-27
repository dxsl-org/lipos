// SPDX-License-Identifier: MIT OR Apache-2.0
//! `textDocument/semanticTokens/full` and `textDocument/semanticTokens/range`.

use std::collections::HashMap;
use std::ops::Range;

use lipos_compiler::analysis::{FileAnalysis, SymbolKind};
use lsp_types::{
    Range as LspRange, SemanticToken, SemanticTokenModifier, SemanticTokenType,
    SemanticTokensLegend,
};
use tree_sitter::{Node, Tree};

use crate::line_index::{Encoding, LineIndex};

/// Semantic token types advertised by `lipos-lsp`.
pub(crate) const TOKEN_TYPES: &[SemanticTokenType] = &[
    SemanticTokenType::KEYWORD,     // 0
    SemanticTokenType::TYPE,        // 1
    SemanticTokenType::CLASS,       // 2
    SemanticTokenType::STRUCT,      // 3
    SemanticTokenType::ENUM,        // 4
    SemanticTokenType::ENUM_MEMBER, // 5
    SemanticTokenType::PROPERTY,    // 6
    SemanticTokenType::VARIABLE,    // 7
    SemanticTokenType::PARAMETER,   // 8
    SemanticTokenType::FUNCTION,    // 9
    SemanticTokenType::METHOD,      // 10
    SemanticTokenType::EVENT,       // 11
    SemanticTokenType::STRING,      // 12
    SemanticTokenType::NUMBER,      // 13
    SemanticTokenType::OPERATOR,    // 14
    SemanticTokenType::COMMENT,     // 15
    SemanticTokenType::DECORATOR,   // 16
];

/// Semantic token modifiers advertised by `lipos-lsp`.
pub(crate) const TOKEN_MODIFIERS: &[SemanticTokenModifier] = &[
    SemanticTokenModifier::DECLARATION,     // bit 0
    SemanticTokenModifier::DEFINITION,      // bit 1
    SemanticTokenModifier::READONLY,        // bit 2
    SemanticTokenModifier::DEFAULT_LIBRARY, // bit 3
];

const TT_KEYWORD: u32 = 0;
const TT_TYPE: u32 = 1;
const TT_CLASS: u32 = 2;
const TT_STRUCT: u32 = 3;
const TT_ENUM: u32 = 4;
const TT_ENUM_MEMBER: u32 = 5;
const TT_PROPERTY: u32 = 6;
const TT_VARIABLE: u32 = 7;
const TT_PARAMETER: u32 = 8;
const TT_FUNCTION: u32 = 9;
const TT_METHOD: u32 = 10;
const TT_EVENT: u32 = 11;
const TT_STRING: u32 = 12;
const TT_NUMBER: u32 = 13;
const TT_OPERATOR: u32 = 14;
const TT_COMMENT: u32 = 15;
const TT_DECORATOR: u32 = 16;

const MOD_DECLARATION: u32 = 1 << 0;
const MOD_DEFAULT_LIBRARY: u32 = 1 << 3;

/// Build the LSP [`SemanticTokensLegend`].
pub(crate) fn legend() -> SemanticTokensLegend {
    SemanticTokensLegend {
        token_types: TOKEN_TYPES.to_vec(),
        token_modifiers: TOKEN_MODIFIERS.to_vec(),
    }
}

#[derive(Debug, Clone, Copy)]
struct RawToken {
    line: u32,
    start: u32,
    length: u32,
    token_type: u32,
    modifiers: u32,
}

/// Compute delta-encoded semantic tokens for `src`, optionally restricted to `filter_range`.
pub(crate) fn semantic_tokens(
    src: &str,
    index: &LineIndex,
    tree: &Tree,
    analysis: Option<&FileAnalysis>,
    encoding: Encoding,
    filter_range: Option<LspRange>,
) -> Vec<SemanticToken> {
    let mut sem_by_span: HashMap<(usize, usize), (u32, u32)> = HashMap::new();
    if let Some(a) = analysis {
        for sym in &a.symbols {
            let (tt, mut mods) = map_symbol_kind(sym.kind);
            if sym.is_definition {
                mods |= MOD_DECLARATION;
            }
            sem_by_span.insert((sym.span.start, sym.span.end), (tt, mods));
        }
    }

    let mut raw = Vec::new();
    let mut cursor = tree.walk();
    collect_cst_tokens(&mut cursor, src, index, encoding, &sem_by_span, &mut raw);

    if let Some(fr) = filter_range {
        raw.retain(|t| t.line >= fr.start.line && t.line <= fr.end.line);
    }

    raw.sort_by_key(|t| (t.line, t.start));
    // Deduplicate overlapping tokens at the exact same position (first wins).
    let mut deduped: Vec<RawToken> = Vec::with_capacity(raw.len());
    for tok in raw {
        if let Some(prev) = deduped.last() {
            if prev.line == tok.line && tok.start < prev.start + prev.length {
                continue;
            }
        }
        deduped.push(tok);
    }

    let mut out = Vec::with_capacity(deduped.len());
    let mut prev_line = 0u32;
    let mut prev_start = 0u32;
    for tok in deduped {
        let delta_line = tok.line - prev_line;
        let delta_start = if delta_line == 0 {
            tok.start - prev_start
        } else {
            tok.start
        };
        out.push(SemanticToken {
            delta_line,
            delta_start,
            length: tok.length,
            token_type: tok.token_type,
            token_modifiers_bitset: tok.modifiers,
        });
        prev_line = tok.line;
        prev_start = tok.start;
    }
    out
}

fn map_symbol_kind(kind: SymbolKind) -> (u32, u32) {
    match kind {
        SymbolKind::Component => (TT_CLASS, 0),
        SymbolKind::Widget | SymbolKind::SubElement => (TT_TYPE, MOD_DEFAULT_LIBRARY),
        SymbolKind::Struct => (TT_STRUCT, 0),
        SymbolKind::Enum => (TT_ENUM, 0),
        SymbolKind::EnumVariant => (TT_ENUM_MEMBER, 0),
        SymbolKind::ExternType => (TT_TYPE, 0),
        SymbolKind::BuiltinType => (TT_TYPE, MOD_DEFAULT_LIBRARY),
        SymbolKind::Property => (TT_PROPERTY, 0),
        SymbolKind::Callback => (TT_EVENT, 0),
        SymbolKind::Function => (TT_FUNCTION, 0),
        SymbolKind::BuiltinFunction => (TT_FUNCTION, MOD_DEFAULT_LIBRARY),
        SymbolKind::ElementAlias => (TT_DECORATOR, 0),
        SymbolKind::Parameter => (TT_PARAMETER, 0),
        SymbolKind::LoopVar => (TT_VARIABLE, 0),
        SymbolKind::WidgetProperty | SymbolKind::BoxProperty | SymbolKind::FlexProperty => {
            (TT_PROPERTY, 0)
        }
        SymbolKind::WidgetHandler => (TT_EVENT, 0),
        SymbolKind::EnumKeyword => (TT_ENUM_MEMBER, MOD_DEFAULT_LIBRARY),
        SymbolKind::Field => (TT_PROPERTY, 0),
        SymbolKind::ImportPath => (TT_STRING, 0),
        _ => (TT_VARIABLE, 0),
    }
}

fn collect_cst_tokens(
    cursor: &mut tree_sitter::TreeCursor<'_>,
    src: &str,
    index: &LineIndex,
    encoding: Encoding,
    sem_by_span: &HashMap<(usize, usize), (u32, u32)>,
    out: &mut Vec<RawToken>,
) {
    loop {
        let node = cursor.node();
        let range = node.byte_range();
        if node.kind() == "rust_code" {
            // Skip raw embedded Rust body so host/injection highlighters own it.
        } else if let Some(&(tt, mods)) = sem_by_span.get(&(range.start, range.end)) {
            push_span_tokens(src, index, range, encoding, tt, mods, out);
        } else if node.child_count() == 0 && !range.is_empty() {
            if let Some((tt, mods)) = classify_leaf(node, src) {
                push_span_tokens(src, index, range, encoding, tt, mods, out);
            }
        } else if cursor.goto_first_child() {
            collect_cst_tokens(cursor, src, index, encoding, sem_by_span, out);
            cursor.goto_parent();
        }
        if !cursor.goto_next_sibling() {
            break;
        }
    }
}

fn classify_leaf(node: Node<'_>, src: &str) -> Option<(u32, u32)> {
    match node.kind() {
        "line_comment" | "block_comment" => Some((TT_COMMENT, 0)),
        "string_content" | "\"" => Some((TT_STRING, 0)),
        "escape_sequence" => Some((TT_OPERATOR, 0)),
        "int_literal" | "float_literal" | "length_literal" | "duration_literal" => {
            Some((TT_NUMBER, 0))
        }
        "boolean_literal" => Some((TT_KEYWORD, 0)),
        "color_literal" => Some((TT_ENUM_MEMBER, 0)),
        "primitive_type" => Some((TT_TYPE, MOD_DEFAULT_LIBRARY)),
        "self_keyword" => Some((TT_KEYWORD, 0)),
        "element_name" => {
            let text = src.get(node.byte_range()).unwrap_or("");
            if lipos_compiler::analysis::find_widget(text).is_some()
                || lipos_compiler::analysis::find_sub_element(text).is_some()
            {
                Some((TT_TYPE, MOD_DEFAULT_LIBRARY))
            } else {
                Some((TT_CLASS, 0))
            }
        }
        "type_identifier" => {
            let text = src.get(node.byte_range()).unwrap_or("");
            if matches!(text, "Date" | "Time" | "KeyEvent") {
                Some((TT_TYPE, MOD_DEFAULT_LIBRARY))
            } else {
                Some((TT_TYPE, 0))
            }
        }
        "identifier" => {
            if let Some(parent) = node.parent() {
                let text = src.get(node.byte_range()).unwrap_or("");
                match parent.kind() {
                    "binding"
                    | "property_declaration"
                    | "field_declaration"
                    | "struct_field_init" => {
                        if parent.child_by_field_name("name").map(|n| n.id()) == Some(node.id()) {
                            return Some((TT_PROPERTY, 0));
                        }
                    }
                    "handler" => {
                        if parent.child_by_field_name("name").map(|n| n.id()) == Some(node.id()) {
                            return Some((TT_EVENT, 0));
                        }
                    }
                    "call_expr" => {
                        if parent.child_by_field_name("function").map(|n| n.id()) == Some(node.id())
                        {
                            let is_builtin = lipos_compiler::analysis::builtin_functions()
                                .iter()
                                .any(|f| f.name == text);
                            return Some((
                                TT_FUNCTION,
                                if is_builtin { MOD_DEFAULT_LIBRARY } else { 0 },
                            ));
                        }
                    }
                    "method_call_expr" => {
                        if parent.child_by_field_name("method").map(|n| n.id()) == Some(node.id()) {
                            return Some((TT_METHOD, 0));
                        }
                    }
                    "parameter" | "handler_parameters" => return Some((TT_PARAMETER, 0)),
                    "element"
                        if parent.child_by_field_name("alias").map(|n| n.id())
                            == Some(node.id()) =>
                    {
                        return Some((TT_DECORATOR, 0));
                    }
                    _ => {}
                }
            }
            Some((TT_VARIABLE, 0))
        }
        "component" | "property" | "pub" | "callback" | "fn" | "return" | "as" | "struct"
        | "enum" | "extern" | "type" | "import" | "from" | "slot" | "if" | "else" | "for"
        | "in" | "rust" | "animate" | "states" | "when" => Some((TT_KEYWORD, 0)),
        "@=" | "=>" | "->" | "+=" | "-=" | "==" | "!=" | "<=" | ">=" | "&&" | "||" | "::" | "?"
        | "\\{" => Some((TT_OPERATOR, 0)),
        _ => None,
    }
}

/// Split `span` across line breaks so every emitted LSP semantic token lives on one line.
fn push_span_tokens(
    src: &str,
    index: &LineIndex,
    span: Range<usize>,
    encoding: Encoding,
    token_type: u32,
    modifiers: u32,
    out: &mut Vec<RawToken>,
) {
    let start = LineIndex::clamp_boundary(src, span.start);
    let end = LineIndex::clamp_boundary(src, span.end);
    if end <= start {
        return;
    }
    let mut cursor = start;
    while cursor < end {
        let seg_end = src[cursor..end].find('\n').map_or(end, |rel| cursor + rel);
        let seg = src[cursor..seg_end].trim_end_matches('\r');
        if !seg.is_empty() {
            let pos = index.position(src, cursor, encoding);
            let len = match encoding {
                Encoding::Utf8 => seg.len() as u32,
                Encoding::Utf16 => seg.encode_utf16().count() as u32,
            };
            if len > 0 {
                out.push(RawToken {
                    line: pos.line,
                    start: pos.character,
                    length: len,
                    token_type,
                    modifiers,
                });
            }
        }
        cursor = (seg_end + 1).min(end);
    }
}
