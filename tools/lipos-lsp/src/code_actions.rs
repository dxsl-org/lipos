// SPDX-License-Identifier: MIT OR Apache-2.0
//! Slint-to-Lipos and syntax quick-fix LSP code actions.

use std::collections::HashMap;

use lsp_types::{
    CodeAction, CodeActionKind, CodeActionOrCommand, CodeActionParams, Diagnostic, Range, TextEdit,
    Url, WorkspaceEdit,
};

use crate::line_index::{Encoding, LineIndex};

/// Build quick-fix code actions for diagnostics intersecting `params.range`.
pub(crate) fn code_actions(
    uri: &Url,
    src: &str,
    index: &LineIndex,
    encoding: Encoding,
    params: &CodeActionParams,
) -> Vec<CodeActionOrCommand> {
    let mut actions = Vec::new();
    for diag in &params.context.diagnostics {
        if let Some(action) = fix_for_diagnostic(uri, src, index, encoding, diag) {
            actions.push(CodeActionOrCommand::CodeAction(action));
        }
    }
    actions
}

fn fix_for_diagnostic(
    uri: &Url,
    src: &str,
    index: &LineIndex,
    encoding: Encoding,
    diag: &Diagnostic,
) -> Option<CodeAction> {
    let msg = diag.message.as_str();
    let start = index.offset(src, diag.range.start, encoding);
    let end = index.offset(src, diag.range.end, encoding);

    // 1. `export component` → drop `export`
    if msg.contains("drop `export`") {
        let mut del_end = end;
        if src.as_bytes().get(del_end) == Some(&b' ') {
            del_end += 1;
        }
        return Some(make_edit(
            "Remove `export`",
            uri,
            index.range(src, start..del_end, encoding),
            String::new(),
            diag,
        ));
    }

    // 2. `in` / `out` / `in-out` / `private` property → `pub property` or `property`
    if msg.contains("is not a property visibility") {
        let rest = &src[start..];
        let (replace_len, replacement, title) = if rest.starts_with("in-out") {
            (6, "pub", "Replace `in-out` with `pub`")
        } else if rest.starts_with("private") {
            let extra = usize::from(rest.as_bytes().get(7) == Some(&b' '));
            (
                7 + extra,
                "",
                "Remove `private` (properties are private by default)",
            )
        } else if rest.starts_with("in") {
            (2, "pub", "Replace `in` with `pub`")
        } else if rest.starts_with("out") {
            (3, "pub", "Replace `out` with `pub`")
        } else {
            return None;
        };
        return Some(make_edit(
            title,
            uri,
            index.range(src, start..(start + replace_len), encoding),
            replacement.to_string(),
            diag,
        ));
    }

    // 3. `<=>` → `@=`
    if msg.contains("share a property with `@=`, not `<=>`") {
        return Some(make_edit(
            "Replace `<=>` with `@=`",
            uri,
            diag.range,
            "@=".to_string(),
            diag,
        ));
    }

    // 4. `#=` → `:`
    if msg.contains("`#=` was removed") {
        return Some(make_edit(
            "Replace `#=` with `:`",
            uri,
            diag.range,
            ":".to_string(),
            diag,
        ));
    }

    // 5. `@children` → `slot;`
    if msg.contains("mark where children go with `slot;`") {
        let mut del_end = end;
        if src.as_bytes().get(del_end) == Some(&b';') {
            del_end += 1;
        }
        return Some(make_edit(
            "Replace `@children` with `slot;`",
            uri,
            index.range(src, start..del_end, encoding),
            "slot;".to_string(),
            diag,
        ));
    }

    // 6. kebab-case property (`names use `_`, not `-`: write `font_size``)
    if let Some(suggested) = extract_backtick_after(msg, "not `-`: write `") {
        let kebab = suggested.replace('_', "-");
        if src[start..].starts_with(&kebab) {
            return Some(make_edit(
                &format!("Replace `{kebab}` with `{suggested}`"),
                uri,
                index.range(src, start..(start + kebab.len()), encoding),
                suggested.to_string(),
                diag,
            ));
        }
    }

    // 7. `id := Widget` → `Widget as id`
    if msg.contains("name an element with `as`: write `") {
        if let Some(after) = msg.split("write `").nth(1) {
            if let Some(prefix) = after.split(" { .. }`").next() {
                // Find the end of the widget identifier following `:=`.
                let rest = &src[end..];
                let ws = rest.len() - rest.trim_start().len();
                let after_ws = &rest[ws..];
                let widget_len = after_ws
                    .bytes()
                    .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
                    .count();
                if widget_len > 0 {
                    return Some(make_edit(
                        &format!("Rewrite as `{prefix}`"),
                        uri,
                        index.range(src, start..(end + ws + widget_len), encoding),
                        prefix.to_string(),
                        diag,
                    ));
                }
            }
        }
    }

    // 8. `callback f;` → `callback f();`
    if let Some(suggested) = extract_backtick_after(msg, "write `") {
        if suggested.starts_with("callback ") && suggested.ends_with("();") {
            return Some(make_edit(
                &format!("Insert `()` (`{suggested}`)"),
                uri,
                index.range(src, start..start, encoding),
                "()".to_string(),
                diag,
            ));
        }
    }

    // 9. Familiar Slint/Qt widget rename (`unknown element `VBox`; ... use `Column``)
    let token = src.get(start..end).unwrap_or("");
    if let Some(replacement) = lipos_compiler::analysis::rename_hint(token) {
        return Some(make_edit(
            &format!("Replace `{token}` with `{replacement}`"),
            uri,
            diag.range,
            replacement.to_string(),
            diag,
        ));
    }

    None
}

fn extract_backtick_after<'a>(msg: &'a str, marker: &str) -> Option<&'a str> {
    let rest = msg.split(marker).nth(1)?;
    rest.split('`').next()
}

fn make_edit(
    title: &str,
    uri: &Url,
    range: Range,
    new_text: String,
    diag: &Diagnostic,
) -> CodeAction {
    let mut changes = HashMap::new();
    changes.insert(uri.clone(), vec![TextEdit { range, new_text }]);
    CodeAction {
        title: title.to_string(),
        kind: Some(CodeActionKind::QUICKFIX),
        diagnostics: Some(vec![diag.clone()]),
        edit: Some(WorkspaceEdit {
            changes: Some(changes),
            ..WorkspaceEdit::default()
        }),
        command: None,
        is_preferred: Some(true),
        disabled: None,
        data: None,
    }
}
