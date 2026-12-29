// SPDX-License-Identifier: MIT OR Apache-2.0
//! Open document store, incremental Tree-sitter state, and multi-file compiler overlay cache.

use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use lipos_compiler::analysis::{self, FileAnalysis, ProjectAnalysis};
use lsp_types::{Diagnostic, FileChangeType, FileEvent, TextDocumentContentChangeEvent, Url};
use tree_sitter::{Parser, Tree};

use crate::diagnostics::to_lsp_diagnostics;
use crate::line_index::{apply_incremental_edit, Encoding, LineIndex};
use crate::uri::{normalize_fs_path, path_to_url, url_to_path};

/// Maximum number of `.lipos` files discovered per crate root during workspace scans.
const MAX_WORKSPACE_LIPOS_FILES: usize = 512;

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
    pub(crate) path_to_client_uri: HashMap<PathBuf, Url>,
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
            roots: roots.into_iter().map(|r| normalize_fs_path(&r)).collect(),
            docs: HashMap::new(),
            path_to_client_uri: HashMap::new(),
            project_cache: HashMap::new(),
            published_uris: HashSet::new(),
        }
    }

    /// Resolve a filesystem path to the client's exact open `Url` when open,
    /// falling back to a normalized `file://` URL.
    pub(crate) fn uri_for_path(&self, path: &Path) -> Option<Url> {
        let norm = normalize_fs_path(path);
        if let Some(uri) = self.path_to_client_uri.get(&norm) {
            return Some(uri.clone());
        }
        path_to_url(&norm)
    }

    /// Open a document and return `(uri, diagnostics)` pairs to publish.
    pub(crate) fn open_document(
        &mut self,
        uri: Url,
        version: i32,
        text: String,
    ) -> Vec<(Url, Vec<Diagnostic>)> {
        let path = url_to_path(&uri);
        if let Some(p) = &path {
            self.path_to_client_uri.insert(p.clone(), uri.clone());
        }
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

    /// Close a document, clear its diagnostics, and re-analyze remaining open documents in the same
    /// crate root so stale diagnostics from discarded unsaved edits clear immediately.
    pub(crate) fn close_document(&mut self, uri: &Url) -> Vec<(Url, Vec<Diagnostic>)> {
        let closed = self.docs.remove(uri);
        let closed_path = closed.as_ref().and_then(|d| d.path.clone());
        if let Some(p) = &closed_path {
            if self.path_to_client_uri.get(p) == Some(uri) {
                self.path_to_client_uri.remove(p);
            }
        }

        let mut publish: Vec<(Url, Vec<Diagnostic>)> = Vec::new();
        let was_published = self.published_uris.remove(uri);

        if let Some(path) = closed_path {
            let root = self.crate_root_for(&path);
            let survivor_uri = self.docs.iter().find_map(|(other_uri, other_doc)| {
                let p = other_doc.path.as_deref()?;
                (self.crate_root_for(p) == root).then(|| other_uri.clone())
            });
            if let Some(survivor) = survivor_uri {
                publish = self.reanalyze_for(&survivor);
            } else {
                self.project_cache.remove(&root);
            }
        }

        if was_published && !publish.iter().any(|(u, _)| u == uri) {
            publish.push((uri.clone(), Vec::new()));
        }
        publish
    }

    /// Handle `workspace/didChangeWatchedFiles` by re-analyzing open documents in affected crate
    /// roots and invalidating stale caches.
    pub(crate) fn handle_watched_files_changed(
        &mut self,
        changes: Vec<FileEvent>,
    ) -> Vec<(Url, Vec<Diagnostic>)> {
        let mut affected_roots: HashSet<PathBuf> = HashSet::new();
        let mut deleted_uris: Vec<Url> = Vec::new();

        for ev in changes {
            if let Some(path) = url_to_path(&ev.uri) {
                affected_roots.insert(self.crate_root_for(&path));
            }
            if ev.typ == FileChangeType::DELETED {
                deleted_uris.push(ev.uri);
            }
        }

        let mut publish_map: HashMap<Url, Vec<Diagnostic>> = HashMap::new();
        let mut order: Vec<Url> = Vec::new();

        for root in affected_roots {
            let open_in_root = self.docs.iter().find_map(|(u, d)| {
                let p = d.path.as_deref()?;
                (self.crate_root_for(p) == root).then(|| u.clone())
            });
            if let Some(uri) = open_in_root {
                for (u, diags) in self.reanalyze_for(&uri) {
                    if !publish_map.contains_key(&u) {
                        order.push(u.clone());
                    }
                    publish_map.insert(u, diags);
                }
            } else {
                self.project_cache.remove(&root);
            }
        }

        for del_uri in deleted_uris {
            if !self.docs.contains_key(&del_uri)
                && self.published_uris.remove(&del_uri)
                && !publish_map.contains_key(&del_uri)
            {
                order.push(del_uri.clone());
                publish_map.insert(del_uri, Vec::new());
            }
        }

        order
            .into_iter()
            .filter_map(|u| publish_map.remove(&u).map(|d| (u, d)))
            .collect()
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
        let mut entry_seen: HashSet<PathBuf> = HashSet::from([doc_path.clone()]);

        // Include any other open `.lipos` documents inside the same crate root so cross-file edits
        // update importers immediately.
        for other in self.docs.values() {
            if let Some(p) = &other.path {
                if p.starts_with(&root) && entry_seen.insert(p.clone()) {
                    entry_files.push(p.clone());
                }
            }
        }

        // Discover closed `.lipos` files under `root` so references & workspace rename find and
        // update closed importers too (skipping system temp/root fallback dirs without a project).
        if self.should_discover_under_root(&root) {
            let mut discovered = Vec::new();
            discover_lipos_files(&root, &mut discovered, MAX_WORKSPACE_LIPOS_FILES);
            for p in discovered {
                if entry_seen.insert(p.clone()) {
                    entry_files.push(p);
                }
            }
        }

        // Snapshot open buffer overlays by normalized path.
        let overlays: HashMap<PathBuf, String> = self
            .docs
            .values()
            .filter_map(|d| d.path.clone().map(|p| (p, d.text.clone())))
            .collect();

        let project = analysis::analyze_project_with(&root, &entry_files, |p| {
            let norm = normalize_fs_path(p);
            if let Some(text) = overlays.get(&norm) {
                return Ok(text.clone());
            }
            std::fs::read_to_string(p)
        });

        let mut publish = Vec::new();
        for file in &project.files {
            let Some(fp) = file.path.as_deref() else {
                continue;
            };
            let norm_fp = normalize_fs_path(fp);
            let Some(file_uri) = self
                .path_to_client_uri
                .get(&norm_fp)
                .cloned()
                .or_else(|| path_to_url(&norm_fp))
            else {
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

    /// Strict current analysis for `uri`: returns `Some` ONLY when the current buffer parsed and
    /// checked cleanly (never falls back to `last_valid_analysis`, preventing stale-offset edits).
    pub(crate) fn strict_current_analysis(&self, uri: &Url) -> Option<&FileAnalysis> {
        let doc = self.docs.get(uri)?;
        doc.current_analysis.as_ref().filter(|a| {
            a.diagnostics.is_empty() && (!a.components.is_empty() || !a.types.is_empty())
        })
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
        let norm = normalize_fs_path(path);
        if let Some(uri) = self.path_to_client_uri.get(&norm) {
            if let Some(doc) = self.docs.get(uri) {
                return Some(doc.text.clone());
            }
        }
        std::fs::read_to_string(&norm)
            .or_else(|_| std::fs::read_to_string(path))
            .ok()
    }

    /// Determine the normalized crate/workspace root directory for `file_path`.
    pub(crate) fn crate_root_for(&self, file_path: &Path) -> PathBuf {
        let norm = normalize_fs_path(file_path);
        // Walk ancestors looking for `Cargo.toml`.
        for ancestor in norm.ancestors().skip(1) {
            if ancestor.join("Cargo.toml").is_file() {
                return normalize_fs_path(ancestor);
            }
        }
        // Next, check configured LSP workspace folders.
        for r in &self.roots {
            if norm.starts_with(r) {
                return r.clone();
            }
        }
        // Fallback: parent directory of the file.
        normalize_fs_path(norm.parent().unwrap_or_else(|| Path::new("/")))
    }

    fn should_discover_under_root(&self, root: &Path) -> bool {
        if root.join("Cargo.toml").is_file() || self.roots.iter().any(|r| r == root) {
            return true;
        }
        // Avoid crawling the filesystem root or shared OS temp directory for loose standalone files.
        if root.parent().is_none() {
            return false;
        }
        let temp_root = normalize_fs_path(&std::env::temp_dir());
        root != temp_root
    }
}

fn is_skipped_workspace_dir(name: &OsStr) -> bool {
    matches!(
        name.to_str(),
        Some("target" | ".git" | "node_modules" | "build" | ".gradle")
    )
}

fn discover_lipos_files(dir: &Path, out: &mut Vec<PathBuf>, limit: usize) {
    if out.len() >= limit {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut subdirs = Vec::new();
    for entry in entries.flatten() {
        if out.len() >= limit {
            break;
        }
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_symlink() {
            continue;
        }
        if ft.is_dir() {
            if !is_skipped_workspace_dir(&entry.file_name()) {
                subdirs.push(entry.path());
            }
        } else if ft.is_file() {
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) == Some("lipos") {
                out.push(normalize_fs_path(&p));
            }
        }
    }
    subdirs.sort();
    for sub in subdirs {
        if out.len() >= limit {
            break;
        }
        discover_lipos_files(&sub, out, limit);
    }
}
