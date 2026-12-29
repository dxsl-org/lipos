// SPDX-License-Identifier: MIT OR Apache-2.0
//! Read-only language catalog and IDE/LSP analysis API.
//!
//! Exposes the compiler's widget table, box/flex property specifications,
//! built-in types/functions, and multi-file semantic analysis (with in-memory
//! buffer overlays) so editors and `lipos-lsp` share the exact same source of
//! truth as `lipos-compiler` without duplicating grammar or widget metadata.

mod catalog;
mod walker;

pub use catalog::{
    box_properties, builtin_functions, builtin_types, easing_names, find_sub_element, find_widget,
    flex_child_properties, line_icons, rename_hint, sub_elements, widgets, BuiltinFnInfo,
    ChildRule, HandlerInfo, MemberInfo, PropInfo, PropKind, SubElementInfo, ValueKind, WidgetInfo,
};

use std::collections::HashMap;
use std::ops::Range;
use std::path::{Path, PathBuf};

use crate::diagnostic::Diagnostic;
use crate::lower::{self, Imported};
use crate::project::{analyze_units_with, AnalyzedUnit};
use crate::syntax;

use self::walker::{build_file_analysis, collect_top_defs, TopDefEntry, TopDefKey};

// ── Semantic project & file analysis ──────────────────────────────────────────

/// Canonical definition location of a symbol across a `.lipos` project.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct DefTarget {
    /// File path containing the definition (`None` for an in-memory source without a path).
    pub file: Option<PathBuf>,
    /// Byte span of the defining identifier.
    pub span: Range<usize>,
}

/// Semantic classification of a `.lipos` identifier or path occurrence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum SymbolKind {
    /// Declared or imported `.lipos` component.
    Component,
    /// Built-in Lipos widget (e.g. `Button`, `Column`).
    Widget,
    /// Structured child sub-element (e.g. `Tab`, `TableColumn`, `PopupWindow`).
    SubElement,
    /// Declared or extern `struct`.
    Struct,
    /// Declared or extern `enum`.
    Enum,
    /// Variant of an `enum`.
    EnumVariant,
    /// Opaque `extern type`.
    ExternType,
    /// Built-in type (`int`, `string`, `Date`, `Time`, `KeyEvent`, ...).
    BuiltinType,
    /// Component `property` (reactive `Signal`).
    Property,
    /// Component `callback`.
    Callback,
    /// Component `fn` (pure or action).
    Function,
    /// Built-in expression function (`min`, `linear_gradient`, ...).
    BuiltinFunction,
    /// Named element alias (`Element as alias`).
    ElementAlias,
    /// Handler or function parameter.
    Parameter,
    /// `for` loop variable or index.
    LoopVar,
    /// Widget-owned property binding (`text:`, `value @=`).
    WidgetProperty,
    /// Universal box decoration property (`background:`, `padding:`).
    BoxProperty,
    /// Flex child property (`grow:`, `align_self:`).
    FlexProperty,
    /// Widget or component event handler (`clicked =>`).
    WidgetHandler,
    /// Context-sensitive enum / length / easing keyword (`primary`, `fill`, `ease_out`).
    EnumKeyword,
    /// Field of a struct or exposed member of a named element.
    Field,
    /// Import path string literal (`"parts/badge.lipos"`).
    ImportPath,
}

/// One resolved identifier or path token inside a `.lipos` file.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct SymbolOccurrence {
    /// Source text of the symbol.
    pub name: String,
    /// Byte span in the file's source text.
    pub span: Range<usize>,
    /// Semantic role of this occurrence.
    pub kind: SymbolKind,
    /// `true` when this occurrence is the declaration/definition site.
    pub is_definition: bool,
    /// Canonical definition target (for go-to-definition, references, and rename).
    pub target: Option<DefTarget>,
    /// Optional Markdown/signature summary for hover display.
    pub detail: Option<String>,
}

/// Analyzed `import { ... } from "path.lipos";` declaration.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ImportInfo {
    /// Imported names and their byte spans.
    pub names: Vec<(String, Range<usize>)>,
    /// Raw path string inside quotes.
    pub path: String,
    /// Byte span of the string literal (quotes included).
    pub path_span: Range<usize>,
    /// Resolved target path inside the crate, if found.
    pub resolved: Option<PathBuf>,
}

/// Struct field declaration metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct FieldInfo {
    /// Field name.
    pub name: String,
    /// Byte span of `name`.
    pub name_span: Range<usize>,
    /// Declared type spelling.
    pub ty: String,
    /// Byte span of `ty`.
    pub ty_span: Range<usize>,
}

/// Kind of a top-level type declaration.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum TypeDeclKind {
    /// `struct Name { ... }`
    Struct(Vec<FieldInfo>),
    /// `enum Name { ... }`
    Enum(Vec<(String, Range<usize>)>),
    /// `extern type Name;`
    Opaque,
}

/// Analyzed top-level `struct`, `enum`, or `extern type` declaration.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct TypeInfo {
    /// Type name.
    pub name: String,
    /// Byte span of `name`.
    pub name_span: Range<usize>,
    /// Full byte span covering the declaration (`struct`/`enum`/`extern type`).
    pub span: Range<usize>,
    /// Whether declared with `extern`.
    pub external: bool,
    /// Struct fields, enum variants, or opaque marker.
    pub kind: TypeDeclKind,
}

/// Analyzed component `property` declaration.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct PropertyInfo {
    /// Property name.
    pub name: String,
    /// Byte span of `name`.
    pub name_span: Range<usize>,
    /// `.lipos` type spelling.
    pub ty: String,
    /// Byte span of `ty`.
    pub ty_span: Range<usize>,
    /// Whether marked `pub`.
    pub public: bool,
    /// Lowered Rust struct field signature (e.g. `pub count: Signal<i32>`).
    pub rust_field: String,
}

/// Analyzed parameter of a callback or function.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ParamInfo {
    /// Parameter name.
    pub name: String,
    /// Byte span of `name`.
    pub name_span: Range<usize>,
    /// `.lipos` type spelling.
    pub ty: String,
    /// Byte span of `ty`.
    pub ty_span: Range<usize>,
}

/// Analyzed component `callback` declaration.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct CallbackInfo {
    /// Callback name.
    pub name: String,
    /// Byte span of `name`.
    pub name_span: Range<usize>,
    /// Declared parameters.
    pub params: Vec<ParamInfo>,
    /// Optional return type spelling and span.
    pub ret: Option<(String, Range<usize>)>,
    /// Generated Rust registration method signature (`pub fn on_<name>(...)`).
    pub rust_setter: String,
}

/// Analyzed component `fn` declaration.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct FunctionInfo {
    /// Function name.
    pub name: String,
    /// Byte span of `name`.
    pub name_span: Range<usize>,
    /// Declared parameters.
    pub params: Vec<ParamInfo>,
    /// Return type (present for pure functions, `None` for action functions).
    pub ret: Option<(String, Range<usize>)>,
    /// Whether marked `pub`.
    pub public: bool,
    /// `true` for pure functions (`-> T { expr }`), `false` for actions (`{ stmts }`).
    pub is_pure: bool,
    /// Generated Rust method signature when `public` is `true`.
    pub rust_method: Option<String>,
}

/// Analyzed UI element tree node (for outline / document symbols).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ElementInfo {
    /// Widget or component name.
    pub name: String,
    /// Byte span of the element name.
    pub name_span: Range<usize>,
    /// Optional `as alias` name and byte span.
    pub alias: Option<(String, Range<usize>)>,
    /// Full byte span covering the element `{ ... }`.
    pub span: Range<usize>,
    /// Nested child elements.
    pub children: Vec<ElementInfo>,
}

/// Analyzed `component` declaration.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ComponentInfo {
    /// Component name.
    pub name: String,
    /// Byte span of `name`.
    pub name_span: Range<usize>,
    /// Full byte span covering the `component Name { ... }` declaration.
    pub span: Range<usize>,
    /// Whether this component contains a `slot;` node.
    pub slotted: bool,
    /// Declared properties.
    pub properties: Vec<PropertyInfo>,
    /// Declared callbacks.
    pub callbacks: Vec<CallbackInfo>,
    /// Declared functions.
    pub functions: Vec<FunctionInfo>,
    /// Top-level UI element outline.
    pub elements: Vec<ElementInfo>,
}

/// Complete semantic analysis of one `.lipos` file.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct FileAnalysis {
    /// Absolute or project path of the file (`None` for standalone `analyze_source`).
    pub path: Option<PathBuf>,
    /// Path relative to the project root (or display name).
    pub relative: String,
    /// All syntax, import, and semantic diagnostics reported for this file.
    pub diagnostics: Vec<Diagnostic>,
    /// Import declarations in this file.
    pub imports: Vec<ImportInfo>,
    /// Top-level `struct`, `enum`, and `extern type` declarations.
    pub types: Vec<TypeInfo>,
    /// Top-level `component` declarations.
    pub components: Vec<ComponentInfo>,
    /// Every semantically resolved symbol occurrence in this file.
    pub symbols: Vec<SymbolOccurrence>,
}

/// Complete semantic analysis across a multi-file `.lipos` project.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct ProjectAnalysis {
    /// Per-file analysis results, sorted by `relative`.
    pub files: Vec<FileAnalysis>,
}

impl ProjectAnalysis {
    /// Looks up the analysis for `path`.
    pub fn file(&self, path: &Path) -> Option<&FileAnalysis> {
        self.files.iter().find(|f| f.path.as_deref() == Some(path))
    }
}

/// Analyze a single `.lipos` source string without disk imports.
pub fn analyze_source(src: &str, file_name: Option<&str>) -> FileAnalysis {
    let relative = file_name.unwrap_or("<lipos>").to_string();
    let file = match syntax::parse(src) {
        Ok(f) => f,
        Err(mut d) => {
            d.file = file_name.map(String::from);
            return FileAnalysis {
                path: None,
                relative,
                diagnostics: vec![d],
                imports: Vec::new(),
                types: Vec::new(),
                components: Vec::new(),
                symbols: Vec::new(),
            };
        }
    };
    let (res, _) = lower::generate(src, &file, Imported::default());
    let diagnostics = match res {
        Ok(_) => Vec::new(),
        Err(mut errs) => {
            for d in &mut errs {
                d.file = file_name.map(String::from);
            }
            errs
        }
    };
    let unit = AnalyzedUnit {
        path: PathBuf::new(),
        relative: relative.clone(),
        file: Some(file),
        deps: Vec::new(),
        diagnostics,
        imported: Imported::default(),
    };
    let mut def_map = HashMap::new();
    collect_top_defs(&unit, false, &mut def_map);
    build_file_analysis(&unit, false, &def_map)
}

/// Analyze `files` and every `.lipos` file they transitively import under `root`,
/// reading file text via `read_file` (allowing unsaved in-memory editor buffers).
pub fn analyze_project_with<F>(root: &Path, files: &[PathBuf], read_file: F) -> ProjectAnalysis
where
    F: FnMut(&Path) -> std::io::Result<String>,
{
    let units = analyze_units_with(root, files, read_file);
    let mut def_map: HashMap<TopDefKey, TopDefEntry> = HashMap::new();
    for unit in &units {
        collect_top_defs(unit, true, &mut def_map);
    }
    let mut out: Vec<FileAnalysis> = units
        .iter()
        .map(|u| build_file_analysis(u, true, &def_map))
        .collect();
    out.sort_by(|a, b| a.relative.cmp(&b.relative));
    ProjectAnalysis { files: out }
}
