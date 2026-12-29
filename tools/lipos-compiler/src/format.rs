// SPDX-License-Identifier: MIT OR Apache-2.0
//! Canonical `.lipos` source formatter.
//!
//! Validates input with the real `.lipos` parser before formatting the
//! comment-preserving token stream, guaranteeing:
//! - Syntax errors are rejected without mutating broken buffers.
//! - Every `//` and `/* ... */` comment is preserved in order.
//! - Every `rust { ... }` block and literal spelling (`250ms`, `#ff0`,
//!   `"Hello \{name}"`) is preserved byte-for-byte.
//! - Formatting is deterministic and idempotent (`format(format(s)) == format(s)`).

use crate::diagnostic::Diagnostic;
use crate::syntax::lexer::{string_end, Tok, PUNCT};
use crate::syntax::rust_block::rust_block_end;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ItemKind {
    Tok(Tok),
    LineComment,
    BlockComment,
}

#[derive(Debug, Clone)]
struct Item<'a> {
    kind: ItemKind,
    text: &'a str,
    blank_before: bool,
    same_line_as_prev: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BraceMode {
    /// Multi-line indented block (`component`, element, `if`, `for`, `states`, `animate`, handler).
    Block,
    /// Single-line `{ A, B }` list (`import { ... }`, short `struct`/`enum`, struct literals, empty `{ }`).
    Inline,
}

/// Format a `.lipos` source string into canonical 4-space indented form.
///
/// # Errors
/// Returns a [`Diagnostic`] if `src` does not parse as valid `.lipos`.
pub fn format_source(src: &str) -> Result<String, Diagnostic> {
    // Validate syntax strictly first so broken buffers are never corrupted.
    let _ = crate::syntax::parse(src)?;
    let items = scan_items(src)?;
    let mut out = render(&items);
    if !out.ends_with('\n') {
        out.push('\n');
    }
    Ok(out)
}

/// Scan `src` into tokens plus `//` and `/* ... */` comments, preserving exact
/// text slices and original blank-line / same-line relationships.
fn scan_items(src: &str) -> Result<Vec<Item<'_>>, Diagnostic> {
    let bytes = src.as_bytes();
    let end = bytes.len();
    let mut items = Vec::new();
    let mut i = 0;
    let mut newlines_since_prev = 0usize;

    while i < end {
        let c = bytes[i];
        if c.is_ascii_whitespace() {
            if c == b'\n' {
                newlines_since_prev += 1;
            }
            i += 1;
            continue;
        }
        let blank_before = !items.is_empty() && newlines_since_prev >= 2;
        let same_line_as_prev = !items.is_empty() && newlines_since_prev == 0;
        let start = i;

        if src[i..end].starts_with("//") {
            let line_end = src[i..end].find('\n').map_or(end, |n| i + n);
            let text = src[start..line_end].trim_end();
            items.push(Item {
                kind: ItemKind::LineComment,
                text,
                blank_before,
                same_line_as_prev,
            });
            i = line_end;
            newlines_since_prev = 0;
        } else if src[i..end].starts_with("/*") {
            let close = src[i + 2..end].find("*/").ok_or_else(|| {
                Diagnostic::new(src, i..i + 2, "this block comment is never closed")
            })?;
            i += close + 4;
            items.push(Item {
                kind: ItemKind::BlockComment,
                text: &src[start..i],
                blank_before,
                same_line_as_prev,
            });
            newlines_since_prev = 0;
        } else if c == b'"' {
            i = string_end(src, i, end)?;
            items.push(Item {
                kind: ItemKind::Tok(Tok::Str),
                text: &src[start..i],
                blank_before,
                same_line_as_prev,
            });
            newlines_since_prev = 0;
        } else if c == b'#' && bytes.get(i + 1).is_some_and(u8::is_ascii_hexdigit) {
            i += 1;
            while i < end && bytes[i].is_ascii_alphanumeric() {
                i += 1;
            }
            items.push(Item {
                kind: ItemKind::Tok(Tok::Color),
                text: &src[start..i],
                blank_before,
                same_line_as_prev,
            });
            newlines_since_prev = 0;
        } else if c.is_ascii_digit() {
            while i < end && bytes[i].is_ascii_digit() {
                i += 1;
            }
            let mut kind = Tok::Int;
            if i + 1 < end && bytes[i] == b'.' && bytes[i + 1].is_ascii_digit() {
                i += 1;
                while i < end && bytes[i].is_ascii_digit() {
                    i += 1;
                }
                kind = Tok::Float;
            }
            if i < end && (bytes[i].is_ascii_alphabetic() || bytes[i] == b'%') {
                i += 1;
                while i < end && bytes[i].is_ascii_alphabetic() {
                    i += 1;
                }
                kind = Tok::Dimension;
            }
            items.push(Item {
                kind: ItemKind::Tok(kind),
                text: &src[start..i],
                blank_before,
                same_line_as_prev,
            });
            newlines_since_prev = 0;
        } else if c.is_ascii_alphabetic() || c == b'_' {
            while i < end && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            if &src[start..i] == "rust" {
                let open = i + (src[i..end].len() - src[i..end].trim_start().len());
                if bytes.get(open) == Some(&b'{') {
                    let close = rust_block_end(src, open, end)?;
                    items.push(Item {
                        kind: ItemKind::Tok(Tok::Rust),
                        text: &src[open + 1..close],
                        blank_before,
                        same_line_as_prev,
                    });
                    i = close + 1;
                    newlines_since_prev = 0;
                    continue;
                }
            }
            items.push(Item {
                kind: ItemKind::Tok(Tok::Ident),
                text: &src[start..i],
                blank_before,
                same_line_as_prev,
            });
            newlines_since_prev = 0;
        } else if let Some(p) = PUNCT.iter().find(|p| src[i..end].starts_with(**p)) {
            i += p.len();
            items.push(Item {
                kind: ItemKind::Tok(Tok::Punct(p)),
                text: &src[start..i],
                blank_before,
                same_line_as_prev,
            });
            newlines_since_prev = 0;
        } else {
            let ch = src[i..].chars().next().unwrap_or('?');
            return Err(Diagnostic::new(
                src,
                i..i + ch.len_utf8(),
                format!("unexpected character `{ch}`"),
            ));
        }
    }
    Ok(items)
}

fn find_matching_brace(items: &[Item<'_>], open_idx: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (idx, item) in items.iter().enumerate().skip(open_idx) {
        match item.kind {
            ItemKind::Tok(Tok::Punct("{")) => depth += 1,
            ItemKind::Tok(Tok::Punct("}")) => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(idx);
                }
            }
            _ => {}
        }
    }
    None
}

fn prev_code_idx(items: &[Item<'_>], idx: usize) -> Option<usize> {
    (0..idx).rev().find(|&k| {
        !matches!(
            items[k].kind,
            ItemKind::LineComment | ItemKind::BlockComment
        )
    })
}

fn next_code_idx(items: &[Item<'_>], idx: usize) -> Option<usize> {
    (idx + 1..items.len()).find(|&k| {
        !matches!(
            items[k].kind,
            ItemKind::LineComment | ItemKind::BlockComment
        )
    })
}

fn classify_brace(
    items: &[Item<'_>],
    open_idx: usize,
    paren_depth: usize,
    bracket_depth: usize,
    in_type_decl: bool,
    in_import: bool,
) -> BraceMode {
    let Some(close_idx) = find_matching_brace(items, open_idx) else {
        return BraceMode::Block;
    };
    // Empty `{ }` or `{}` always formats inline as `{ }`.
    if close_idx == open_idx + 1 {
        return BraceMode::Inline;
    }
    let inner = &items[open_idx + 1..close_idx];
    let has_comments = inner
        .iter()
        .any(|it| matches!(it.kind, ItemKind::LineComment | ItemKind::BlockComment));
    if has_comments {
        return BraceMode::Block;
    }
    if in_import {
        return BraceMode::Inline;
    }
    // Struct literal inside an expression: inside `(...)` or `[...]`, or directly
    // inside a statement/binding expression where the brace contains no `;` and no nested `{`.
    let has_semi_or_brace = inner.iter().any(|it| {
        matches!(
            it.kind,
            ItemKind::Tok(Tok::Punct(";") | Tok::Punct("{") | Tok::Rust)
        )
    });
    if !has_semi_or_brace {
        let rough_len: usize = inner.iter().map(|it| it.text.len() + 2).sum();
        if in_type_decl {
            return if rough_len <= 72 {
                BraceMode::Inline
            } else {
                BraceMode::Block
            };
        }
        // Struct literal `Foo { a: 1, b: 2 }` or pure `fn` body `{ expr }`:
        if paren_depth > 0 || bracket_depth > 0 || rough_len <= 72 {
            return BraceMode::Inline;
        }
    }
    BraceMode::Block
}

fn push_indent(out: &mut String, depth: usize) {
    for _ in 0..depth {
        out.push_str("    ");
    }
}

/// Strip trailing ASCII spaces from the current formatter-generated line before
/// emitting `\n`, without ever mutating content inside `Tok::Rust` slices.
fn push_newline(out: &mut String) {
    while out.ends_with(' ') {
        out.pop();
    }
    out.push('\n');
}

fn is_same_line_comment(items: &[Item<'_>], idx: usize) -> bool {
    items.get(idx).is_some_and(|nx| {
        matches!(nx.kind, ItemKind::LineComment | ItemKind::BlockComment) && nx.same_line_as_prev
    })
}

fn is_top_decl_start(item: &Item<'_>) -> bool {
    item.kind == ItemKind::Tok(Tok::Ident)
        && matches!(item.text, "component" | "struct" | "enum" | "extern")
}

fn render(items: &[Item<'_>]) -> String {
    let mut out = String::with_capacity(items.len() * 8);
    let mut indent = 0usize;
    let mut brace_stack: Vec<BraceMode> = Vec::new();
    let mut at_line_start = true;
    let mut pending_newline = false;
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;
    let mut in_property_type = false;
    let mut in_import = false;
    let mut in_type_decl = false;
    let mut ternary_depth = 0usize;
    let mut ternary_stack: Vec<usize> = Vec::new();
    let mut expr_rhs_depth: Option<usize> = None;
    let mut prev_tok: Option<(&Item<'_>, usize)> = None;

    for i in 0..items.len() {
        let item = &items[i];

        // Comments
        if matches!(item.kind, ItemKind::LineComment | ItemKind::BlockComment) {
            let normalized;
            let text = if item.kind == ItemKind::BlockComment && item.text.contains("\r\n") {
                normalized = item.text.replace("\r\n", "\n");
                normalized.as_str()
            } else {
                item.text
            };
            if item.same_line_as_prev && !at_line_start {
                out.push(' ');
                out.push_str(text);
                if item.kind == ItemKind::LineComment
                    || (pending_newline && !is_same_line_comment(items, i + 1))
                {
                    push_newline(&mut out);
                    at_line_start = true;
                    pending_newline = false;
                }
            } else {
                pending_newline = false;
                if !at_line_start {
                    push_newline(&mut out);
                }
                let is_first_in_comment_run = i == 0
                    || !matches!(
                        items[i - 1].kind,
                        ItemKind::LineComment | ItemKind::BlockComment
                    )
                    || items[i - 1].same_line_as_prev;
                let need_top_blank_before_doc = brace_stack.is_empty()
                    && !out.is_empty()
                    && is_first_in_comment_run
                    && prev_tok.is_some_and(|(p, _)| p.text != "extern")
                    && next_code_idx(items, i).is_some_and(|n| is_top_decl_start(&items[n]));
                if (item.blank_before || need_top_blank_before_doc)
                    && !out.is_empty()
                    && !out.ends_with("\n\n")
                {
                    out.push('\n');
                }
                push_indent(&mut out, indent + paren_depth + bracket_depth);
                out.push_str(text);
                push_newline(&mut out);
                at_line_start = true;
            }
            continue;
        }

        let ItemKind::Tok(kind) = item.kind else {
            unreachable!();
        };

        // Track top-level context flags.
        if brace_stack.is_empty() && kind == Tok::Ident {
            match item.text {
                "import" => in_import = true,
                "struct" | "enum" => in_type_decl = true,
                _ => {}
            }
        }
        let prev_is_dot = prev_tok.is_some_and(|(p, _)| p.kind == ItemKind::Tok(Tok::Punct(".")));
        if kind == Tok::Ident && item.text == "property" && !prev_is_dot {
            // Next `< ... >` is a property type annotation.
            if next_code_idx(items, i).is_some_and(|n| items[n].text == "<") {
                in_property_type = true;
            }
        }

        // Handle closing `}` before emitting.
        if kind == Tok::Punct("}") {
            pending_newline = false;
            let mode = brace_stack.pop().unwrap_or(BraceMode::Block);
            ternary_depth = ternary_stack.pop().unwrap_or(0);
            if expr_rhs_depth.is_some_and(|d| brace_stack.len() < d) {
                expr_rhs_depth = None;
            }
            match mode {
                BraceMode::Block => {
                    indent = indent.saturating_sub(1);
                    if !at_line_start {
                        push_newline(&mut out);
                    }
                    push_indent(&mut out, indent);
                    out.push('}');
                    at_line_start = false;
                    // Decide whether a newline follows `}`:
                    let next = next_code_idx(items, i).map(|n| items[n].text);
                    let next_same_line_comment = is_same_line_comment(items, i + 1);
                    let stay_on_line = matches!(next, Some("else" | ";" | "," | ")" | "]"));
                    if !stay_on_line {
                        if next_same_line_comment {
                            pending_newline = true;
                        } else {
                            push_newline(&mut out);
                            at_line_start = true;
                        }
                    }
                    if brace_stack.is_empty() {
                        in_type_decl = false;
                    }
                }
                BraceMode::Inline => {
                    if !out.ends_with(' ') {
                        out.push(' ');
                    }
                    out.push('}');
                    at_line_start = false;
                    if brace_stack.is_empty() && in_type_decl {
                        in_type_decl = false;
                    }
                    let next = next_code_idx(items, i).map(|n| items[n].text);
                    let next_same_line_comment = is_same_line_comment(items, i + 1);
                    let in_expr_rhs = expr_rhs_depth.is_some();
                    let stay_on_line = paren_depth > 0
                        || bracket_depth > 0
                        || in_expr_rhs
                        || matches!(
                            next,
                            Some(
                                ";" | ","
                                    | ")"
                                    | "]"
                                    | "."
                                    | ":"
                                    | "?"
                                    | "=="
                                    | "!="
                                    | "<"
                                    | "<="
                                    | ">"
                                    | ">="
                                    | "&&"
                                    | "||"
                                    | "+"
                                    | "-"
                                    | "*"
                                    | "/"
                                    | "%"
                                    | "else"
                                    | "from"
                            )
                        );
                    if !stay_on_line {
                        if next_same_line_comment {
                            pending_newline = true;
                        } else {
                            push_newline(&mut out);
                            at_line_start = true;
                        }
                    }
                }
            }
            prev_tok = Some((item, i));
            continue;
        }

        pending_newline = false;

        // Preserve intentional blank lines between items/declarations at line start,
        // and guarantee a blank line between top-level declarations when switching kinds
        // or starting a new component/struct/enum (unless preceded by a leading doc comment).
        if at_line_start {
            if !out.is_empty() {
                let prev_was_leading_comment = i > 0
                    && matches!(
                        items[i - 1].kind,
                        ItemKind::LineComment | ItemKind::BlockComment
                    )
                    && !items[i - 1].same_line_as_prev;
                let need_top_blank = brace_stack.is_empty()
                    && !prev_was_leading_comment
                    && is_top_decl_start(item)
                    && prev_tok.is_some_and(|(p, _)| p.text != "extern");
                if (item.blank_before || need_top_blank) && !out.ends_with("\n\n") {
                    out.push('\n');
                }
            }
            let closing_delim = usize::from(matches!(kind, Tok::Punct(")" | "]")));
            let depth = (indent + paren_depth + bracket_depth).saturating_sub(closing_delim);
            push_indent(&mut out, depth);
            at_line_start = false;
        } else {
            let prev_was_inline_block_comment = i > 0
                && items[i - 1].kind == ItemKind::BlockComment
                && items[i - 1].same_line_as_prev;
            if prev_was_inline_block_comment {
                if !matches!(kind, Tok::Punct(")" | "]" | "," | ";" | "." | "::")) {
                    out.push(' ');
                }
            } else if needs_space_between(prev_tok, item, in_property_type, ternary_depth, items, i)
            {
                out.push(' ');
            }
        }

        // Emit the token itself.
        match kind {
            Tok::Rust => {
                out.push_str("rust {");
                out.push_str(item.text);
                out.push('}');
                // If this `rust { ... }` is a standalone statement (not followed by `;`, `,`, `)`, `]`, `}`, or operator),
                // break line cleanly.
                let next = next_code_idx(items, i).map(|n| items[n].kind);
                let stmt_end = !matches!(
                    next,
                    Some(ItemKind::Tok(Tok::Punct(
                        ";" | ","
                            | ")"
                            | "]"
                            | "."
                            | "+"
                            | "-"
                            | "*"
                            | "/"
                            | "%"
                            | "=="
                            | "!="
                            | "<"
                            | "<="
                            | ">"
                            | ">="
                            | "&&"
                            | "||"
                            | "?"
                            | ":"
                    )))
                ) && brace_stack.last() == Some(&BraceMode::Block);
                if stmt_end {
                    if is_same_line_comment(items, i + 1) {
                        pending_newline = true;
                    } else {
                        push_newline(&mut out);
                        at_line_start = true;
                    }
                }
            }
            Tok::Punct("{") => {
                let mode = classify_brace(
                    items,
                    i,
                    paren_depth,
                    bracket_depth,
                    in_type_decl,
                    in_import,
                );
                brace_stack.push(mode);
                ternary_stack.push(ternary_depth);
                ternary_depth = 0;
                out.push('{');
                match mode {
                    BraceMode::Block => {
                        indent += 1;
                        if is_same_line_comment(items, i + 1) {
                            pending_newline = true;
                        } else {
                            push_newline(&mut out);
                            at_line_start = true;
                        }
                    }
                    BraceMode::Inline => {
                        if next_code_idx(items, i).is_some_and(|n| items[n].text != "}") {
                            out.push(' ');
                        }
                    }
                }
            }
            Tok::Punct(";") => {
                out.push(';');
                in_import = false;
                in_property_type = false;
                if brace_stack.is_empty() {
                    in_type_decl = false;
                }
                if expr_rhs_depth.is_some_and(|d| brace_stack.len() <= d) {
                    expr_rhs_depth = None;
                }
                ternary_depth = 0;
                if brace_stack.last() != Some(&BraceMode::Inline) {
                    if is_same_line_comment(items, i + 1) {
                        pending_newline = true;
                    } else {
                        push_newline(&mut out);
                        at_line_start = true;
                    }
                }
            }
            Tok::Punct(",") => {
                out.push(',');
                // In multi-line `struct` / `enum` blocks, break after each `,`.
                if in_type_decl && brace_stack.last() == Some(&BraceMode::Block) {
                    if is_same_line_comment(items, i + 1) {
                        pending_newline = true;
                    } else {
                        push_newline(&mut out);
                        at_line_start = true;
                    }
                }
            }
            Tok::Punct("(") => {
                paren_depth += 1;
                ternary_stack.push(ternary_depth);
                ternary_depth = 0;
                out.push('(');
            }
            Tok::Punct(")") => {
                paren_depth = paren_depth.saturating_sub(1);
                ternary_depth = ternary_stack.pop().unwrap_or(0);
                out.push(')');
            }
            Tok::Punct("[") => {
                bracket_depth += 1;
                ternary_stack.push(ternary_depth);
                ternary_depth = 0;
                out.push('[');
            }
            Tok::Punct("]") => {
                bracket_depth = bracket_depth.saturating_sub(1);
                ternary_depth = ternary_stack.pop().unwrap_or(0);
                out.push(']');
            }
            Tok::Punct(">") if in_property_type => {
                in_property_type = false;
                out.push('>');
            }
            Tok::Punct("?") => {
                ternary_depth += 1;
                out.push('?');
            }
            Tok::Punct(":") => {
                let is_ternary = ternary_depth > 0;
                ternary_depth = ternary_depth.saturating_sub(1);
                if !is_ternary
                    && paren_depth == 0
                    && bracket_depth == 0
                    && !in_type_decl
                    && brace_stack.last() != Some(&BraceMode::Inline)
                    && expr_rhs_depth.is_none()
                {
                    expr_rhs_depth = Some(brace_stack.len());
                }
                out.push(':');
            }
            Tok::Punct("@=" | "=" | "+=" | "-=") => {
                if paren_depth == 0
                    && bracket_depth == 0
                    && brace_stack.last() != Some(&BraceMode::Inline)
                    && expr_rhs_depth.is_none()
                {
                    expr_rhs_depth = Some(brace_stack.len());
                }
                out.push_str(item.text);
            }
            Tok::Ident if item.text == "return" => {
                if paren_depth == 0
                    && bracket_depth == 0
                    && brace_stack.last() != Some(&BraceMode::Inline)
                    && expr_rhs_depth.is_none()
                {
                    expr_rhs_depth = Some(brace_stack.len());
                }
                out.push_str(item.text);
            }
            _ => out.push_str(item.text),
        }

        prev_tok = Some((item, i));
    }

    while out.ends_with(' ') {
        out.pop();
    }
    while out.ends_with("\n\n") {
        out.pop();
    }
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

fn is_unary_context(prev: Option<&Item<'_>>) -> bool {
    let Some(p) = prev else {
        return true;
    };
    matches!(
        p.kind,
        ItemKind::Tok(Tok::Punct(
            "(" | "["
                | ","
                | ":"
                | "?"
                | "="
                | "+="
                | "-="
                | "@="
                | "=>"
                | "&&"
                | "||"
                | "=="
                | "!="
                | "<"
                | "<="
                | ">"
                | ">="
                | "+"
                | "-"
                | "*"
                | "/"
                | "%"
                | "!"
                | "{"
                | ";"
        ))
    ) || (p.kind == ItemKind::Tok(Tok::Ident) && matches!(p.text, "return" | "if" | "when" | "in"))
}

fn needs_space_between(
    prev_tok: Option<(&Item<'_>, usize)>,
    curr: &Item<'_>,
    in_property_type: bool,
    ternary_depth: usize,
    items: &[Item<'_>],
    curr_idx: usize,
) -> bool {
    let Some((prev, prev_idx)) = prev_tok else {
        return false;
    };
    let (ItemKind::Tok(pk), ItemKind::Tok(ck)) = (prev.kind, curr.kind) else {
        return false;
    };

    // Never put spaces after `(`, `[`, `{` (inline `{` already emitted its space), `.`, `::`.
    if matches!(pk, Tok::Punct("(" | "[" | "{" | "." | "::")) {
        return false;
    }
    // Never put spaces before `)`, `]`, `,`, `;`, `.`, `::`.
    if matches!(ck, Tok::Punct(")" | "]" | "," | ";" | "." | "::")) {
        return false;
    }
    // Inside `property <[T]>`: no space after `<` or before `>`.
    if in_property_type && (pk == Tok::Punct("<") || ck == Tok::Punct(">")) {
        return false;
    }
    // Unary `!` or unary `-` clings to its operand.
    if pk == Tok::Punct("!") {
        return false;
    }
    if pk == Tok::Punct("-") {
        let before_minus = prev_code_idx(items, prev_idx).map(|k| &items[k]);
        if is_unary_context(before_minus) {
            return false;
        }
    }
    // Function/handler call or parameter list `foo(` has no space before `(`,
    // whereas keywords `if (`, `for (`, `return (`, `when (` do.
    if ck == Tok::Punct("(") {
        if pk == Tok::Ident && !matches!(prev.text, "if" | "for" | "return" | "when" | "in") {
            return false;
        }
        if matches!(pk, Tok::Punct(")" | "]")) {
            return false;
        }
    }
    // Indexing `xs[i]` / `for x[i]` has no space before `[`,
    // whereas `in [1, 2]` or `return [1, 2]` or `property <[T]>` does (except `<[` handled above).
    if ck == Tok::Punct("[") {
        if pk == Tok::Ident && !matches!(prev.text, "in" | "return" | "if" | "when") {
            return false;
        }
        if matches!(pk, Tok::Punct(")" | "]")) {
            return false;
        }
    }
    // Colon: space before `:` ONLY in ternary `cond ? a : b`, never in `name: value`.
    if ck == Tok::Punct(":") {
        return ternary_depth > 0 && curr_idx > 0;
    }
    true
}
