// SPDX-License-Identifier: MIT OR Apache-2.0
//! Several `.lipos` files compiled together: the given files and every file
//! they import, each checked against what its imports declare.
//!
//! Generated files find imported items through the scope that includes them,
//! so all files of one project go into one Rust module and share one
//! namespace; a name declared in two files is an error.

use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};

use crate::diagnostic::Diagnostic;
use crate::lower::{self, Exports, Imported};
use crate::syntax::{self, ast::File};

/// One compiled `.lipos` file.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct Compiled {
    /// The `.lipos` file.
    pub path: PathBuf,
    /// Its path relative to the project root, with `/` separators.
    pub relative: String,
    /// The Rust it compiles to.
    pub rust: String,
}

/// Internal per-file analysis state collected across a project.
pub(crate) struct AnalyzedUnit {
    pub path: PathBuf,
    pub relative: String,
    pub file: Option<File>,
    pub deps: Vec<Option<PathBuf>>,
    pub diagnostics: Vec<Diagnostic>,
    pub imported: Imported,
}

struct Unit {
    path: PathBuf,
    relative: String,
    src: String,
    file: Option<File>,
    /// The resolved file of each import, in order (`None`: not resolved).
    deps: Vec<Option<usize>>,
    /// Per-file diagnostics collected while reading, parsing, resolving, and lowering.
    diags: Vec<Diagnostic>,
}

/// Compile `files` and every `.lipos` file they import, transitively. Import
/// paths are relative to the importing file and must stay inside `root`.
///
/// # Errors
/// Every problem in every file: syntax, imports (missing files, paths outside
/// `root`, cycles, unknown names), and each file's own errors.
pub fn compile_files(root: &Path, files: &[PathBuf]) -> Result<Vec<Compiled>, Vec<Diagnostic>> {
    let canon_root = std::fs::canonicalize(root).ok();
    let mut loader = |p: &Path| -> std::io::Result<String> {
        if let Some(canon_root) = &canon_root {
            let canon = std::fs::canonicalize(p)?;
            if !canon.starts_with(canon_root) {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "path resolves outside the crate root",
                ));
            }
        }
        std::fs::read_to_string(p)
    };
    let (units, compiled, diags) = run_project(root, files, &mut loader, true);
    let _ = units;
    if diags.is_empty() {
        let mut out = compiled;
        out.sort_by(|a, b| a.relative.cmp(&b.relative));
        Ok(out)
    } else {
        Err(diags)
    }
}

/// Parse, resolve, and check `files` (and transitive imports) using `read_file`
/// for file contents (supporting unsaved in-memory editor buffers).
pub(crate) fn analyze_units_with<F>(
    root: &Path,
    files: &[PathBuf],
    mut read_file: F,
) -> Vec<AnalyzedUnit>
where
    F: FnMut(&Path) -> std::io::Result<String>,
{
    let (units, _, _) = run_project(root, files, &mut read_file, false);
    units
}

fn run_project(
    root: &Path,
    files: &[PathBuf],
    read_file: &mut dyn FnMut(&Path) -> std::io::Result<String>,
    collect_compiled: bool,
) -> (Vec<AnalyzedUnit>, Vec<Compiled>, Vec<Diagnostic>) {
    let mut cache: HashMap<PathBuf, Result<String, String>> = HashMap::new();
    let mut load = |path: &Path| -> Result<String, String> {
        if let Some(cached) = cache.get(path) {
            return cached.clone();
        }
        let res = read_file(path).map_err(|e| e.to_string());
        cache.insert(path.to_path_buf(), res.clone());
        res
    };

    let mut units: Vec<Unit> = Vec::new();
    let mut diags = Vec::new();
    let mut queue: Vec<PathBuf> = files.to_vec();
    while let Some(path) = queue.pop() {
        if units.iter().any(|u| u.path == path) {
            continue;
        }
        let relative = relative(root, &path);
        let mut unit_diags = Vec::new();
        let src = match load(&path) {
            Ok(src) => src,
            Err(e) => {
                let d = file_error(&relative, format!("cannot read {relative}: {e}"));
                diags.push(d.clone());
                unit_diags.push(d);
                units.push(Unit {
                    path,
                    relative,
                    src: String::new(),
                    file: None,
                    deps: Vec::new(),
                    diags: unit_diags,
                });
                continue;
            }
        };
        let file = match syntax::parse(&src) {
            Ok(file) => Some(file),
            Err(mut d) => {
                d.file = Some(relative.clone());
                diags.push(d.clone());
                unit_diags.push(d);
                None
            }
        };
        if let Some(file) = &file {
            for import in &file.imports {
                match resolve_with(root, &path, &import.path, &mut load) {
                    Ok(target) => queue.push(target),
                    Err(message) => {
                        let d = at(&src, &relative, import.path_span.clone(), message);
                        diags.push(d.clone());
                        unit_diags.push(d);
                    }
                }
            }
        }
        units.push(Unit {
            path,
            relative,
            src,
            file,
            deps: Vec::new(),
            diags: unit_diags,
        });
    }
    for i in 0..units.len() {
        let deps = match &units[i].file {
            Some(file) => file
                .imports
                .iter()
                .map(|im| {
                    let target = resolve_with(root, &units[i].path, &im.path, &mut load).ok()?;
                    units.iter().position(|u| u.path == target)
                })
                .collect(),
            None => Vec::new(),
        };
        units[i].deps = deps;
    }
    let order = topological(&mut units, &mut diags);
    check_cross_file_component_cycles(&mut units, &mut diags);
    let mut exports: HashMap<usize, Exports> = HashMap::new();
    let mut imported_by_unit: HashMap<usize, Imported> = HashMap::new();
    let mut declared: HashMap<String, String> = HashMap::new();
    let mut out = Vec::new();
    for &i in &order {
        let Some(file) = units[i].file.clone() else {
            continue;
        };
        for name in lower::declared_names(&file) {
            match declared.get(&name.text) {
                Some(other) => {
                    let d = at(
                        &units[i].src,
                        &units[i].relative,
                        name.span.clone(),
                        format!(
                            "`{}` is also declared in {other}; files compiled together share one \
                             namespace",
                            name.text
                        ),
                    );
                    diags.push(d.clone());
                    units[i].diags.push(d);
                }
                None => {
                    declared.insert(name.text.clone(), units[i].relative.clone());
                }
            }
        }
        let mut imported = Imported::default();
        let folder = units[i].path.parent().unwrap_or(root).to_path_buf();
        imported.assets = Some((root.to_path_buf(), folder));
        let deps = units[i].deps.clone();
        for (import, dep) in file.imports.iter().zip(&deps) {
            let Some(dep_exports) = dep.and_then(|d| exports.get(&d)) else {
                continue;
            };
            imported.types.defs.extend(dep_exports.types.clone());
            for name in &import.names {
                if !dep_exports.names.contains(&name.text) {
                    let d = at(
                        &units[i].src,
                        &units[i].relative,
                        name.span.clone(),
                        format!("`{}` is not declared in {}", name.text, import.path),
                    );
                    diags.push(d.clone());
                    units[i].diags.push(d);
                } else if let Some(iface) = dep_exports.ifaces.get(&name.text) {
                    imported.ifaces.insert(name.text.clone(), iface.clone());
                } else {
                    imported.types.visible.insert(name.text.clone());
                }
            }
        }
        let imported_copy = Imported {
            types: imported.types.clone(),
            ifaces: imported.ifaces.clone(),
            assets: imported.assets.clone(),
        };
        let (result, own) = lower::generate(&units[i].src, &file, imported);
        exports.insert(i, own);
        imported_by_unit.insert(i, imported_copy);
        match result {
            Ok(rust) => {
                if collect_compiled {
                    out.push(Compiled {
                        path: units[i].path.clone(),
                        relative: units[i].relative.clone(),
                        rust,
                    });
                }
            }
            Err(errors) => {
                for mut d in errors {
                    d.file = Some(units[i].relative.clone());
                    diags.push(d.clone());
                    units[i].diags.push(d);
                }
            }
        }
    }
    let dep_paths: Vec<Vec<Option<PathBuf>>> = units
        .iter()
        .map(|u| {
            u.deps
                .iter()
                .map(|d| d.map(|idx| units[idx].path.clone()))
                .collect()
        })
        .collect();
    let analyzed = units
        .into_iter()
        .enumerate()
        .map(|(idx, u)| AnalyzedUnit {
            path: u.path,
            relative: u.relative,
            file: u.file,
            deps: dep_paths[idx].clone(),
            diagnostics: u.diags,
            imported: imported_by_unit.remove(&idx).unwrap_or_default(),
        })
        .collect();
    (analyzed, out, diags)
}

/// The files in an order where each comes after those it imports; a cycle is
/// reported at the import that closes it.
fn topological(units: &mut [Unit], diags: &mut Vec<Diagnostic>) -> Vec<usize> {
    #[derive(Clone, Copy, PartialEq)]
    enum Mark {
        New,
        Open,
        Done,
    }
    fn visit(
        i: usize,
        units: &mut [Unit],
        marks: &mut [Mark],
        stack: &mut Vec<usize>,
        order: &mut Vec<usize>,
        diags: &mut Vec<Diagnostic>,
    ) {
        marks[i] = Mark::Open;
        stack.push(i);
        let imports: Vec<(std::ops::Range<usize>, Option<usize>)> = units[i]
            .file
            .as_ref()
            .map(|f| {
                f.imports
                    .iter()
                    .zip(&units[i].deps)
                    .map(|(im, &d)| (im.path_span.clone(), d))
                    .collect()
            })
            .unwrap_or_default();
        for (path_span, dep) in imports {
            let Some(d) = dep else { continue };
            match marks[d] {
                Mark::Open => {
                    let from = stack.iter().position(|&s| s == d).unwrap_or(0);
                    let mut cycle: Vec<String> = stack[from..]
                        .iter()
                        .map(|&s| units[s].relative.clone())
                        .collect();
                    cycle.push(units[d].relative.clone());
                    let diag = at(
                        &units[i].src,
                        &units[i].relative,
                        path_span,
                        format!("import cycle: {}", cycle.join(" → ")),
                    );
                    diags.push(diag.clone());
                    units[i].diags.push(diag);
                }
                Mark::New => visit(d, units, marks, stack, order, diags),
                Mark::Done => {}
            }
        }
        stack.pop();
        marks[i] = Mark::Done;
        order.push(i);
    }
    let mut marks = vec![Mark::New; units.len()];
    let mut order = Vec::new();
    for i in 0..units.len() {
        if marks[i] == Mark::New {
            visit(i, units, &mut marks, &mut Vec::new(), &mut order, diags);
        }
    }
    order
}

/// The file `path` (as written in an import of `from`) names, kept inside `root`.
fn resolve_with(
    root: &Path,
    from: &Path,
    path: &str,
    load: &mut dyn FnMut(&Path) -> Result<String, String>,
) -> Result<PathBuf, String> {
    if !path.ends_with(".lipos") {
        return Err(format!("`{path}` is not a .lipos file"));
    }
    if path.starts_with('/') || path.contains('\\') || path.contains(':') {
        return Err(format!(
            "`{path}`: an import path is relative to this file and uses `/`"
        ));
    }
    let mut target = from.parent().unwrap_or(root).to_path_buf();
    for part in Path::new(path).components() {
        match part {
            Component::Normal(p) => target.push(p),
            Component::ParentDir => {
                if !target.pop() {
                    return Err(format!("`{path}` leaves the crate"));
                }
            }
            Component::CurDir => {}
            _ => return Err(format!("`{path}`: an import path is relative to this file")),
        }
    }
    if !target.starts_with(root) {
        return Err(format!("`{path}` is outside the crate"));
    }
    if let (Ok(canon_root), Ok(canon_target)) =
        (std::fs::canonicalize(root), std::fs::canonicalize(&target))
    {
        if !canon_target.starts_with(&canon_root) {
            return Err(format!("`{path}` is outside the crate"));
        }
    }
    if !target.is_file() && load(&target).is_err() {
        return Err(format!("no file `{path}` next to this one"));
    }
    Ok(target)
}

/// White/Gray/Black DFS across all parsed units to catch multi-file component
/// containment cycles (same-file-only cycles are reported in `lower`).
fn check_cross_file_component_cycles(units: &mut [Unit], diags: &mut Vec<Diagnostic>) {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Color {
        White,
        Gray,
        Black,
    }
    let mut nodes: Vec<(usize, String)> = Vec::new();
    let mut node_index: HashMap<(usize, String), usize> = HashMap::new();
    for (u_idx, unit) in units.iter().enumerate() {
        let Some(file) = &unit.file else { continue };
        for comp in &file.components {
            let key = (u_idx, comp.name.text.clone());
            node_index.entry(key.clone()).or_insert_with(|| {
                let id = nodes.len();
                nodes.push(key);
                id
            });
        }
    }
    let mut edges: Vec<Vec<(usize, std::ops::Range<usize>)>> = vec![Vec::new(); nodes.len()];
    for (u_idx, unit) in units.iter().enumerate() {
        let Some(file) = &unit.file else { continue };
        let mut imported_from: HashMap<&str, usize> = HashMap::new();
        for (im, dep) in file.imports.iter().zip(&unit.deps) {
            let Some(dep_idx) = dep else { continue };
            for name in &im.names {
                imported_from.insert(name.text.as_str(), *dep_idx);
            }
        }
        for comp in &file.components {
            let Some(&from_id) = node_index.get(&(u_idx, comp.name.text.clone())) else {
                continue;
            };
            let mut seen = HashSet::new();
            for (ref_name, span) in lower::component_refs(&comp.body) {
                let target_id = node_index
                    .get(&(u_idx, ref_name.clone()))
                    .copied()
                    .or_else(|| {
                        let &dep_idx = imported_from.get(ref_name.as_str())?;
                        node_index.get(&(dep_idx, ref_name)).copied()
                    });
                if let Some(tid) = target_id {
                    if seen.insert(tid) {
                        edges[from_id].push((tid, span));
                    }
                }
            }
        }
    }

    fn dfs(
        u: usize,
        nodes: &[(usize, String)],
        edges: &[Vec<(usize, std::ops::Range<usize>)>],
        color: &mut [Color],
        stack: &mut Vec<usize>,
        units: &mut [Unit],
        diags: &mut Vec<Diagnostic>,
    ) {
        color[u] = Color::Gray;
        stack.push(u);
        for (v, span) in &edges[u] {
            match color[*v] {
                Color::Gray => {
                    let pos = stack.iter().position(|&x| x == *v).unwrap_or(0);
                    let spans_multiple_files =
                        stack[pos..].iter().any(|&idx| nodes[idx].0 != nodes[u].0);
                    if spans_multiple_files {
                        let mut cycle: Vec<&str> = stack[pos..]
                            .iter()
                            .map(|&idx| nodes[idx].1.as_str())
                            .collect();
                        cycle.push(nodes[*v].1.as_str());
                        let u_unit = nodes[u].0;
                        let diag = at(
                            &units[u_unit].src,
                            &units[u_unit].relative,
                            span.clone(),
                            format!(
                                "component `{}` cannot contain itself: {}",
                                nodes[*v].1,
                                cycle.join(" → ")
                            ),
                        );
                        diags.push(diag.clone());
                        units[u_unit].diags.push(diag);
                    }
                }
                Color::White => dfs(*v, nodes, edges, color, stack, units, diags),
                Color::Black => {}
            }
        }
        stack.pop();
        color[u] = Color::Black;
    }

    let mut color = vec![Color::White; nodes.len()];
    let mut stack = Vec::new();
    for i in 0..nodes.len() {
        if color[i] == Color::White {
            dfs(i, &nodes, &edges, &mut color, &mut stack, units, diags);
        }
    }
}

fn relative(root: &Path, path: &Path) -> String {
    let rel = path.strip_prefix(root).unwrap_or(path);
    rel.components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

fn at(src: &str, file: &str, span: std::ops::Range<usize>, message: String) -> Diagnostic {
    let mut d = Diagnostic::new(src, span, message);
    d.file = Some(file.to_string());
    d
}

fn file_error(file: &str, message: String) -> Diagnostic {
    at("", file, 0..0, message)
}
