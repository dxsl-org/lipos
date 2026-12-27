// SPDX-License-Identifier: MIT OR Apache-2.0
//! Open document store, incremental Tree-sitter state, and multi-file compiler overlay cache.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use lipos_compiler::analysis::{self, FileAnalysis, ProjectAnalysis};
use lsp_types::{Diagnostic, TextDocumentContentChangeEvent, Url};
use tree_sitter::{Parser, Tree};

use crate::diagnostics::to_lsp_diagnostics;
use crate::line_index::{apply_incremental_edit, Encoding, LineIndex};
use crate::uri::{path_to_url, url_to_path};

/// Per-open-document editor state.
pub(crate) struct DocumentState {
    pub(crate) path: Option<PathBuf>,
    pub(crate) version: i32,
    pub(crate) text: String,
    pub(crate) line_index: LineIndex,
    pub(crate) tree: Tree,
    pub(crate) current_analysis: Option<FileAnalysis>,
    pub(crate) last_valid_analysis: Option<FileAnalysis>,
}

/// Workspace state owned by the LSP server loop.
pub(crate) struct Workspace {
    parser: Parser,
    pub(crate) encoding: Encoding,
    pub(crate) roots: Vec<PathBuf>,
    pub(crate) docs: HashMap<Url, DocumentState>,
    pub(crate) project_cache: HashMap<PathBuf, ProjectAnalysis>,
    published_uris: HashSet<Url>,
}

impl Workspace {
    /// Create a fresh workspace with a `tree-sitter-lipos` parser.
    pub(crate) fn new(encoding: Encoding, roots: Vec<PathBuf>) -> Self {
        let mut parser = Parser::new();
        parser
            .set_language(&tree_sitter_lipos::LANGUAGE.into())
            .expect("tree-sitter-lipos grammar loads cleanly");
        Self {
            parser,
            encoding,
            roots,
            docs: HashMap::new(),
            project_cache: HashMap::new(),
            published_uris: HashSet::new(),
        }
    }

    /// Open a document and return `(uri, diagnostics)` pairs to publish.
    pub(crate) fn open_document(
        &mut self,
        uri: Url,
        version: i32,
        text: String,
    ) -> Vec<(Url, Vec<Diagnostic>)> {
        let path = url_to_path(&uri);
        let line_index = LineIndex::new(&text);
        let tree = self
            .parser
            .parse(&text, None)
            .expect("tree-sitter parse returns a tree");
        self.docs.insert(
            uri.clone(),
            DocumentState {
                path,
                version,
                text,
                line_index,
                tree,
                current_analysis: None,
                last_valid_analysis: None,
            },
        );
        self.reanalyze_for(&uri)
    }

    /// Apply full or incremental edits to an open document and return updated diagnostics.
    pub(crate) fn change_document(
        &mut self,
        uri: &Url,
        version: i32,
        changes: Vec<TextDocumentContentChangeEvent>,
    ) -> Vec<(Url, Vec<Diagnostic>)> {
        let Some(doc) = self.docs.get_mut(uri) else {
            return Vec::new();
        };
        doc.version = version;
        for change in changes {
            match change.range {
                Some(range) => {
                    let (edit, new_idx) = apply_incremental_edit(
                        &mut doc.text,
                        &doc.line_index,
                        range,
                        &change.text,
                        self.encoding,
                    );
                    doc.tree.edit(&edit);
                    doc.line_index = new_idx;
                    if let Some(new_tree) = self.parser.parse(&doc.text, Some(&doc.tree)) {
                        doc.tree = new_tree;
                    }
                }
                None => {
                    doc.text = change.text;
                    doc.line_index = LineIndex::new(&doc.text);
                    if let Some(new_tree) = self.parser.parse(&doc.text, None) {
                        doc.tree = new_tree;
                    }
                }
            }
        }
        self.reanalyze_for(uri)
    }

    /// Close a document and clear its diagnostics if no longer needed.
    pub(crate) fn close_document(&mut self, uri: &Url) -> Vec<(Url, Vec<Diagnostic>)> {
        self.docs.remove(uri);
        if self.published_uris.remove(uri) {
            vec![(uri.clone(), Vec::new())]
        } else {
            Vec::new()
        }
    }

    /// Re-run multi-file compiler analysis around `uri` using in-memory open buffers as overlays.
    pub(crate) fn reanalyze_for(&mut self, uri: &Url) -> Vec<(Url, Vec<Diagnostic>)> {
        let Some(doc_path) = self.docs.get(uri).and_then(|d| d.path.clone()) else {
            // Virtual non-file URI: analyze standalone source.
            let Some(doc) = self.docs.get_mut(uri) else {
                return Vec::new();
            };
            let analysis = analysis::analyze_source(&doc.text, Some(uri.as_str()));
            let diags = to_lsp_diagnostics(
                &doc.text,
                &doc.line_index,
                &analysis.diagnostics,
                self.encoding,
            );
            if !analysis.components.is_empty() || !analysis.types.is_empty() {
                doc.last_valid_analysis = Some(analysis.clone());
            }
            doc.current_analysis = Some(analysis);
            self.published_uris.insert(uri.clone());
            return vec![(uri.clone(), diags)];
        };

        let root = self.crate_root_for(&doc_path);
        let mut entry_files: Vec<PathBuf> = vec![doc_path.clone()];
        // Include any other open `.lipos` documents inside the same crate root so cross-file edits
        // update importers immediately.
        for other in self.docs.values() {
            if let Some(p) = &other.path {
                if p.starts_with(&root) && !entry_files.contains(p) {
                    entry_files.push(p.clone());
                }
            }
        }
        // Snapshot open buffer overlays by path.
        let overlays: HashMap<PathBuf, String> = self
            .docs
            .values()
            .filter_map(|d| d.path.clone().map(|p| (p, d.text.clone())))
            .collect();

        let project = analysis::analyze_project_with(&root, &entry_files, |p| {
            if let Some(text) = overlays.get(p) {
                return Ok(text.clone());
            }
            std::fs::read_to_string(p)
        });

        let mut publish = Vec::new();
        for file in &project.files {
            let Some(fp) = file.path.as_deref() else {
                continue;
            };
            let Some(file_uri) = path_to_url(fp) else {
                continue;
            };
            let diags = if let Some(doc) = self.docs.get_mut(&file_uri) {
                let d = to_lsp_diagnostics(
                    &doc.text,
                    &doc.line_index,
                    &file.diagnostics,
                    self.encoding,
                );
                if !file.components.is_empty() || !file.types.is_empty() {
                    doc.last_valid_analysis = Some(file.clone());
                }
                doc.current_analysis = Some(file.clone());
                d
            } else if let Ok(text) = std::fs::read_to_string(fp) {
                let idx = LineIndex::new(&text);
                to_lsp_diagnostics(&text, &idx, &file.diagnostics, self.encoding)
            } else {
                Vec::new()
            };
            self.published_uris.insert(file_uri.clone());
            publish.push((file_uri, diags));
        }

        self.project_cache.insert(root, project);
        publish
    }

    /// Effective analysis for `uri`: prefers current analysis when it parsed, else last valid snapshot.
    pub(crate) fn best_analysis(&self, uri: &Url) -> Option<&FileAnalysis> {
        let doc = self.docs.get(uri)?;
        match &doc.current_analysis {
            Some(a)
                if !a.components.is_empty() || !a.types.is_empty() || a.diagnostics.is_empty() =>
            {
                Some(a)
            }
            _ => doc
                .last_valid_analysis
                .as_ref()
                .or(doc.current_analysis.as_ref()),
        }
    }

    /// Project analysis covering `uri`, if available.
    pub(crate) fn project_for(&self, uri: &Url) -> Option<&ProjectAnalysis> {
        let path = self.docs.get(uri)?.path.as_deref()?;
        let root = self.crate_root_for(path);
        self.project_cache.get(&root)
    }

    /// Read the text of `path`, preferring any unsaved open buffer over disk.
    pub(crate) fn text_for_path(&self, path: &Path) -> Option<String> {
        for doc in self.docs.values() {
            if doc.path.as_deref() == Some(path) {
                return Some(doc.text.clone());
            }
        }
        std::fs::read_to_string(path).ok()
    }

    fn crate_root_for(&self, file_path: &Path) -> PathBuf {
        // Walk ancestors looking for `Cargo.toml`.
        for ancestor in file_path.ancestors().skip(1) {
            if ancestor.join("Cargo.toml").is_file() {
                return ancestor.to_path_buf();
            }
        }
        // Next, check configured LSP workspace folders.
        for r in &self.roots {
            if file_path.starts_with(r) {
                return r.clone();
            }
        }
        // Fallback: parent directory of the file.
        file_path
            .parent()
            .unwrap_or_else(|| Path::new("/"))
            .to_path_buf()
    }
}
