// SPDX-License-Identifier: MIT OR Apache-2.0
//! `textDocument/definition`, `textDocument/references`, `textDocument/prepareRename`,
//! and `textDocument/rename`.

use std::collections::HashMap;
use std::path::Path;

use lipos_compiler::analysis::{DefTarget, FileAnalysis, ProjectAnalysis, SymbolKind};
use lsp_types::{
    GotoDefinitionResponse, Location, Position, PrepareRenameResponse, Range, TextEdit, Url,
    WorkspaceEdit,
};
use tree_sitter::Tree;

use crate::line_index::{Encoding, LineIndex};

/// Resolve `textDocument/definition` at `pos`, including cross-file imports and `image_url(...)`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn goto_definition<F, G>(
    uri: &Url,
    current_path: Option<&Path>,
    src: &str,
    index: &LineIndex,
    tree: &Tree,
    analysis: Option<&FileAnalysis>,
    pos: Position,
    encoding: Encoding,
    mut load_text: F,
    resolve_uri: G,
) -> Option<GotoDefinitionResponse>
where
    F: FnMut(&Path) -> Option<String>,
    G: Fn(&Path) -> Option<Url>,
{
    let offset = index.offset(src, pos, encoding);

    // 1. Check `image_url("path.png")` string literal jump.
    if let Some(loc) = image_url_target(current_path, src, tree, offset, &resolve_uri) {
        return Some(GotoDefinitionResponse::Scalar(loc));
    }

    let a = analysis?;
    let sym = symbol_at(a, offset)?;
    let target = sym.target.as_ref()?;
    let loc = target_to_location(
        uri,
        src,
        index,
        target,
        encoding,
        &mut load_text,
        &resolve_uri,
    )?;
    Some(GotoDefinitionResponse::Scalar(loc))
}

/// Resolve `textDocument/references` across all files in `project` (or single `analysis`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn find_references<F, G>(
    uri: &Url,
    src: &str,
    index: &LineIndex,
    analysis: Option<&FileAnalysis>,
    project: Option<&ProjectAnalysis>,
    pos: Position,
    include_declaration: bool,
    encoding: Encoding,
    mut load_text: F,
    resolve_uri: G,
) -> Vec<Location>
where
    F: FnMut(&Path) -> Option<String>,
    G: Fn(&Path) -> Option<Url>,
{
    let offset = index.offset(src, pos, encoding);
    let Some(a) = analysis else {
        return Vec::new();
    };
    let Some(sym) = symbol_at(a, offset) else {
        return Vec::new();
    };
    let Some(target) = &sym.target else {
        return Vec::new();
    };

    let mut out = Vec::new();
    if let Some(proj) = project {
        for file in &proj.files {
            let Some(file_path) = file.path.as_deref() else {
                continue;
            };
            let Some(file_uri) = resolve_uri(file_path) else {
                continue;
            };
            let Some(file_text) = load_text(file_path) else {
                continue;
            };
            let file_idx = LineIndex::new(&file_text);
            for occ in &file.symbols {
                if occ.target.as_ref() == Some(target)
                    && (include_declaration || !occ.is_definition)
                {
                    out.push(Location::new(
                        file_uri.clone(),
                        file_idx.range(&file_text, occ.span.clone(), encoding),
                    ));
                }
            }
        }
    } else {
        for occ in &a.symbols {
            if occ.target.as_ref() == Some(target) && (include_declaration || !occ.is_definition) {
                out.push(Location::new(
                    uri.clone(),
                    index.range(src, occ.span.clone(), encoding),
                ));
            }
        }
    }
    out
}

/// Validate whether the symbol at `pos` can be safely renamed.
pub(crate) fn prepare_rename(
    src: &str,
    index: &LineIndex,
    analysis: Option<&FileAnalysis>,
    pos: Position,
    encoding: Encoding,
) -> Option<PrepareRenameResponse> {
    let offset = index.offset(src, pos, encoding);
    let sym = symbol_at(analysis?, offset)?;
    if !is_renameable(sym.kind) || sym.target.is_none() {
        return None;
    }
    Some(PrepareRenameResponse::RangeWithPlaceholder {
        range: index.range(src, sym.span.clone(), encoding),
        placeholder: sym.name.clone(),
    })
}

/// Compute a workspace-wide rename edit for the symbol at `pos`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn rename<F, G>(
    uri: &Url,
    src: &str,
    index: &LineIndex,
    analysis: Option<&FileAnalysis>,
    project: Option<&ProjectAnalysis>,
    pos: Position,
    new_name: &str,
    encoding: Encoding,
    load_text: F,
    resolve_uri: G,
) -> Result<WorkspaceEdit, String>
where
    F: FnMut(&Path) -> Option<String>,
    G: Fn(&Path) -> Option<Url>,
{
    if !is_valid_lipos_ident(new_name) {
        return Err(format!(
            "`{new_name}` is not a valid .lipos identifier (ASCII letters, digits and `_`, not starting with a digit)"
        ));
    }
    let offset = index.offset(src, pos, encoding);
    let a = analysis.ok_or_else(|| "cannot rename while file has syntax errors".to_string())?;
    let sym = symbol_at(a, offset).ok_or_else(|| "no renameable symbol at cursor".to_string())?;
    if !is_renameable(sym.kind) || sym.target.is_none() {
        return Err(format!("`{}` cannot be renamed", sym.name));
    }
    let locs = find_references(
        uri,
        src,
        index,
        analysis,
        project,
        pos,
        true,
        encoding,
        load_text,
        resolve_uri,
    );
    let mut changes: HashMap<Url, Vec<TextEdit>> = HashMap::new();
    for loc in locs {
        changes.entry(loc.uri).or_default().push(TextEdit {
            range: loc.range,
            new_text: new_name.to_string(),
        });
    }
    Ok(WorkspaceEdit {
        changes: Some(changes),
        ..WorkspaceEdit::default()
    })
}

fn symbol_at(
    a: &FileAnalysis,
    offset: usize,
) -> Option<&lipos_compiler::analysis::SymbolOccurrence> {
    a.symbols
        .iter()
        .filter(|s| s.span.start <= offset && offset <= s.span.end && !s.span.is_empty())
        .min_by_key(|s| s.span.len())
}

fn target_to_location<F, G>(
    current_uri: &Url,
    current_src: &str,
    current_index: &LineIndex,
    target: &DefTarget,
    encoding: Encoding,
    load_text: &mut F,
    resolve_uri: &G,
) -> Option<Location>
where
    F: FnMut(&Path) -> Option<String>,
    G: Fn(&Path) -> Option<Url>,
{
    match &target.file {
        Some(path) => {
            let url = resolve_uri(path)?;
            if &url == current_uri {
                return Some(Location::new(
                    url,
                    current_index.range(current_src, target.span.clone(), encoding),
                ));
            }
            let text = load_text(path)?;
            let idx = LineIndex::new(&text);
            Some(Location::new(
                url,
                idx.range(&text, target.span.clone(), encoding),
            ))
        }
        None => Some(Location::new(
            current_uri.clone(),
            current_index.range(current_src, target.span.clone(), encoding),
        )),
    }
}

fn image_url_target<G>(
    current_path: Option<&Path>,
    src: &str,
    tree: &Tree,
    offset: usize,
    resolve_uri: &G,
) -> Option<Location>
where
    G: Fn(&Path) -> Option<Url>,
{
    let dir = current_path?.parent()?;
    let probe = offset.min(src.len().saturating_sub(1));
    let mut node = tree.root_node().descendant_for_byte_range(probe, probe)?;
    while node.kind() != "string_literal" {
        node = node.parent()?;
    }
    let arg_list = node.parent()?;
    if arg_list.kind() != "argument_list" {
        return None;
    }
    let call = arg_list.parent()?;
    if call.kind() != "call_expr" {
        return None;
    }
    let func = call.child_by_field_name("function")?;
    if src.get(func.byte_range()) != Some("image_url") {
        return None;
    }
    let raw = src.get(node.byte_range())?;
    let inner = raw.strip_prefix('"')?.strip_suffix('"')?;
    let asset = dir.join(inner);
    if !asset.is_file() {
        return None;
    }
    let url = resolve_uri(&asset)?;
    Some(Location::new(
        url,
        Range::new(Position::new(0, 0), Position::new(0, 0)),
    ))
}

fn is_renameable(kind: SymbolKind) -> bool {
    matches!(
        kind,
        SymbolKind::Component
            | SymbolKind::Struct
            | SymbolKind::Enum
            | SymbolKind::EnumVariant
            | SymbolKind::ExternType
            | SymbolKind::Property
            | SymbolKind::Callback
            | SymbolKind::Function
            | SymbolKind::ElementAlias
            | SymbolKind::Parameter
            | SymbolKind::LoopVar
            | SymbolKind::Field
    )
}

fn is_valid_lipos_ident(name: &str) -> bool {
    let mut bytes = name.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == b'_') {
        return false;
    }
    if !bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        return false;
    }
    !matches!(
        name,
        "component"
            | "property"
            | "pub"
            | "callback"
            | "fn"
            | "return"
            | "as"
            | "struct"
            | "enum"
            | "extern"
            | "type"
            | "import"
            | "from"
            | "slot"
            | "if"
            | "else"
            | "for"
            | "in"
            | "self"
            | "true"
            | "false"
            | "rust"
            | "animate"
            | "states"
            | "when"
            | "export"
            | "transitions"
            | "global"
            | "let"
            | "match"
            | "while"
            | "loop"
    )
}
