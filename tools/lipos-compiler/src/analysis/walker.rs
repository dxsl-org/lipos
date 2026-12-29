// SPDX-License-Identifier: MIT OR Apache-2.0
//! Internal AST & symbol walker backing `lipos_compiler::analysis`.

use std::collections::HashMap;
use std::ops::Range;
use std::path::PathBuf;

use crate::lower;
use crate::lower::brush::DECORATION;
use crate::lower::ty::Ty;
use crate::lower::types::{TypeDef, Types, BUILT_IN, KEY_EVENT};
use crate::lower::widgets::{self, Children, Widget, FLEX_CHILD};
use crate::project::AnalyzedUnit;
use crate::syntax::ast::{
    Binding, Component, Element, Expr, ExprKind, FnBody, Handler, Node, Param, Property, Stmt,
    StrPart, TypeDecl, TypeKind,
};

use super::catalog::{
    find_sub_element, find_widget, PropKind, SubElementInfo, ValueKind, BUILTIN_FUNCTIONS,
    BUILTIN_TYPES,
};
use super::{
    CallbackInfo, ComponentInfo, DefTarget, ElementInfo, FieldInfo, FileAnalysis, FunctionInfo,
    ImportInfo, ParamInfo, PropertyInfo, SymbolKind, SymbolOccurrence, TypeDeclKind, TypeInfo,
};

// ── Internal AST & symbol walker ──────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) enum TopDefKey {
    /// `(file_path, name)` for top-level types and components.
    Item(Option<PathBuf>, String),
    /// `(file_path, comp_name, member_name)` for component pub props / callbacks / pub fns.
    CompMember(Option<PathBuf>, String, String),
    /// `(file_path, type_name, member_name)` for struct fields / enum variants.
    TypeMember(Option<PathBuf>, String, String),
}

#[derive(Debug, Clone)]
pub(super) struct TopDefEntry {
    kind: SymbolKind,
    target: DefTarget,
    detail: String,
    /// Optional `.lipos` type spelling (for component `pub property` and struct fields).
    ty_name: Option<String>,
}

pub(super) fn collect_top_defs(
    unit: &AnalyzedUnit,
    has_path: bool,
    out: &mut HashMap<TopDefKey, TopDefEntry>,
) {
    let Some(file) = &unit.file else {
        return;
    };
    let path = has_path.then(|| unit.path.clone());
    for t in &file.types {
        let (kind, detail) = match &t.kind {
            TypeKind::Struct(fields) => {
                let fs: Vec<String> = fields
                    .iter()
                    .map(|f| format!("{}: {}", f.name.text, f.ty.text))
                    .collect();
                let prefix = if t.external { "extern " } else { "" };
                for f in fields {
                    out.insert(
                        TopDefKey::TypeMember(
                            path.clone(),
                            t.name.text.clone(),
                            f.name.text.clone(),
                        ),
                        TopDefEntry {
                            kind: SymbolKind::Field,
                            target: DefTarget {
                                file: path.clone(),
                                span: f.name.span.clone(),
                            },
                            detail: format!(
                                "field `{}.{}`: `{}`",
                                t.name.text, f.name.text, f.ty.text
                            ),
                            ty_name: Some(f.ty.text.clone()),
                        },
                    );
                }
                (
                    SymbolKind::Struct,
                    format!("{prefix}struct {} {{ {} }}", t.name.text, fs.join(", ")),
                )
            }
            TypeKind::Enum(variants) => {
                let vs: Vec<&str> = variants.iter().map(|v| v.text.as_str()).collect();
                let prefix = if t.external { "extern " } else { "" };
                for v in variants {
                    out.insert(
                        TopDefKey::TypeMember(path.clone(), t.name.text.clone(), v.text.clone()),
                        TopDefEntry {
                            kind: SymbolKind::EnumVariant,
                            target: DefTarget {
                                file: path.clone(),
                                span: v.span.clone(),
                            },
                            detail: format!("variant `{}.{}`", t.name.text, v.text),
                            ty_name: None,
                        },
                    );
                }
                (
                    SymbolKind::Enum,
                    format!("{prefix}enum {} {{ {} }}", t.name.text, vs.join(", ")),
                )
            }
            TypeKind::Opaque => (
                SymbolKind::ExternType,
                format!("extern type {};", t.name.text),
            ),
        };
        out.insert(
            TopDefKey::Item(path.clone(), t.name.text.clone()),
            TopDefEntry {
                kind,
                target: DefTarget {
                    file: path.clone(),
                    span: t.name.span.clone(),
                },
                detail,
                ty_name: None,
            },
        );
    }
    for comp in &file.components {
        let pub_props: Vec<String> = comp
            .properties
            .iter()
            .filter(|p| p.public)
            .map(|p| format!("pub property <{}> {}", p.ty.text, p.name.text))
            .collect();
        let detail = if pub_props.is_empty() {
            format!("component {}", comp.name.text)
        } else {
            format!("component {}\n{}", comp.name.text, pub_props.join("\n"))
        };
        out.insert(
            TopDefKey::Item(path.clone(), comp.name.text.clone()),
            TopDefEntry {
                kind: SymbolKind::Component,
                target: DefTarget {
                    file: path.clone(),
                    span: comp.name.span.clone(),
                },
                detail,
                ty_name: None,
            },
        );
        for p in &comp.properties {
            if p.public {
                out.insert(
                    TopDefKey::CompMember(
                        path.clone(),
                        comp.name.text.clone(),
                        p.name.text.clone(),
                    ),
                    TopDefEntry {
                        kind: SymbolKind::Property,
                        target: DefTarget {
                            file: path.clone(),
                            span: p.name.span.clone(),
                        },
                        detail: format!("pub property <{}> {}", p.ty.text, p.name.text),
                        ty_name: Some(p.ty.text.clone()),
                    },
                );
            }
        }
        for cb in &comp.callbacks {
            out.insert(
                TopDefKey::CompMember(path.clone(), comp.name.text.clone(), cb.name.text.clone()),
                TopDefEntry {
                    kind: SymbolKind::Callback,
                    target: DefTarget {
                        file: path.clone(),
                        span: cb.name.span.clone(),
                    },
                    detail: format_callback_sig(cb),
                    ty_name: None,
                },
            );
        }
        for f in &comp.functions {
            if f.public {
                out.insert(
                    TopDefKey::CompMember(
                        path.clone(),
                        comp.name.text.clone(),
                        f.name.text.clone(),
                    ),
                    TopDefEntry {
                        kind: SymbolKind::Function,
                        target: DefTarget {
                            file: path.clone(),
                            span: f.name.span.clone(),
                        },
                        detail: format_fn_sig(f),
                        ty_name: None,
                    },
                );
            }
        }
    }
}

pub(super) fn build_file_analysis(
    unit: &AnalyzedUnit,
    has_path: bool,
    def_map: &HashMap<TopDefKey, TopDefEntry>,
) -> FileAnalysis {
    let path = has_path.then(|| unit.path.clone());
    let Some(file) = &unit.file else {
        return FileAnalysis {
            path,
            relative: unit.relative.clone(),
            diagnostics: unit.diagnostics.clone(),
            imports: Vec::new(),
            types: Vec::new(),
            components: Vec::new(),
            symbols: Vec::new(),
        };
    };

    // Build file-local type resolution table (imported + own).
    let mut types = unit.imported.types.clone();
    let _ = lower::types::declare(file, &mut types);

    // Map each visible top-level item name (own or imported) to its origin file path.
    let mut visible_items: HashMap<String, Option<PathBuf>> = HashMap::new();
    for t in &file.types {
        visible_items.insert(t.name.text.clone(), path.clone());
    }
    for c in &file.components {
        visible_items.insert(c.name.text.clone(), path.clone());
    }
    let mut imports = Vec::new();
    let mut symbols = Vec::new();
    for (idx, im) in file.imports.iter().enumerate() {
        let resolved = unit.deps.get(idx).and_then(|d| d.clone());
        symbols.push(SymbolOccurrence {
            name: im.path.clone(),
            span: im.path_span.clone(),
            kind: SymbolKind::ImportPath,
            is_definition: false,
            target: resolved.as_ref().map(|p| DefTarget {
                file: Some(p.clone()),
                span: 0..0,
            }),
            detail: Some(format!("import from \"{}\"", im.path)),
        });
        let mut names = Vec::new();
        for name in &im.names {
            names.push((name.text.clone(), name.span.clone()));
            if let Some(target_file) = &resolved {
                visible_items.insert(name.text.clone(), Some(target_file.clone()));
                if let Some(entry) = def_map.get(&TopDefKey::Item(
                    Some(target_file.clone()),
                    name.text.clone(),
                )) {
                    symbols.push(SymbolOccurrence {
                        name: name.text.clone(),
                        span: name.span.clone(),
                        kind: entry.kind,
                        is_definition: false,
                        target: Some(entry.target.clone()),
                        detail: Some(entry.detail.clone()),
                    });
                }
            }
        }
        imports.push(ImportInfo {
            names,
            path: im.path.clone(),
            path_span: im.path_span.clone(),
            resolved,
        });
    }

    let type_infos: Vec<TypeInfo> = file
        .types
        .iter()
        .map(|t| collect_type_info(t, &path, &visible_items, def_map, &mut symbols))
        .collect();

    let comp_infos: Vec<ComponentInfo> = file
        .components
        .iter()
        .map(|c| collect_component_info(c, &path, &types, &visible_items, def_map, &mut symbols))
        .collect();

    symbols.sort_by_key(|s| (s.span.start, s.span.end));

    FileAnalysis {
        path,
        relative: unit.relative.clone(),
        diagnostics: unit.diagnostics.clone(),
        imports,
        types: type_infos,
        components: comp_infos,
        symbols,
    }
}

fn collect_type_info(
    t: &TypeDecl,
    path: &Option<PathBuf>,
    visible_items: &HashMap<String, Option<PathBuf>>,
    def_map: &HashMap<TopDefKey, TopDefEntry>,
    symbols: &mut Vec<SymbolOccurrence>,
) -> TypeInfo {
    let entry = def_map.get(&TopDefKey::Item(path.clone(), t.name.text.clone()));
    let kind_sym = match &t.kind {
        TypeKind::Struct(_) => SymbolKind::Struct,
        TypeKind::Enum(_) => SymbolKind::Enum,
        TypeKind::Opaque => SymbolKind::ExternType,
    };
    symbols.push(SymbolOccurrence {
        name: t.name.text.clone(),
        span: t.name.span.clone(),
        kind: kind_sym,
        is_definition: true,
        target: Some(DefTarget {
            file: path.clone(),
            span: t.name.span.clone(),
        }),
        detail: entry.map(|e| e.detail.clone()),
    });
    let kind = match &t.kind {
        TypeKind::Struct(fields) => {
            let mut out = Vec::new();
            for f in fields {
                symbols.push(SymbolOccurrence {
                    name: f.name.text.clone(),
                    span: f.name.span.clone(),
                    kind: SymbolKind::Field,
                    is_definition: true,
                    target: Some(DefTarget {
                        file: path.clone(),
                        span: f.name.span.clone(),
                    }),
                    detail: Some(format!(
                        "field `{}.{}`: `{}`",
                        t.name.text, f.name.text, f.ty.text
                    )),
                });
                push_type_ref(
                    &f.ty.text,
                    f.ty.span.clone(),
                    visible_items,
                    def_map,
                    symbols,
                );
                out.push(FieldInfo {
                    name: f.name.text.clone(),
                    name_span: f.name.span.clone(),
                    ty: f.ty.text.clone(),
                    ty_span: f.ty.span.clone(),
                });
            }
            TypeDeclKind::Struct(out)
        }
        TypeKind::Enum(variants) => {
            let mut out = Vec::new();
            for v in variants {
                symbols.push(SymbolOccurrence {
                    name: v.text.clone(),
                    span: v.span.clone(),
                    kind: SymbolKind::EnumVariant,
                    is_definition: true,
                    target: Some(DefTarget {
                        file: path.clone(),
                        span: v.span.clone(),
                    }),
                    detail: Some(format!("variant `{}.{}`", t.name.text, v.text)),
                });
                out.push((v.text.clone(), v.span.clone()));
            }
            TypeDeclKind::Enum(out)
        }
        TypeKind::Opaque => TypeDeclKind::Opaque,
    };
    TypeInfo {
        name: t.name.text.clone(),
        name_span: t.name.span.clone(),
        span: t.span.clone(),
        external: t.external,
        kind,
    }
}

fn push_type_ref(
    ty_text: &str,
    span: Range<usize>,
    visible_items: &HashMap<String, Option<PathBuf>>,
    def_map: &HashMap<TopDefKey, TopDefEntry>,
    symbols: &mut Vec<SymbolOccurrence>,
) {
    let (inner, inner_span) = match ty_text.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        Some(inner) if span.len() >= 2 => (inner, (span.start + 1)..(span.end - 1)),
        _ => (ty_text, span),
    };
    if BUILTIN_TYPES.contains(&inner) || BUILT_IN.contains(&inner) || inner == KEY_EVENT {
        symbols.push(SymbolOccurrence {
            name: inner.to_string(),
            span: inner_span,
            kind: SymbolKind::BuiltinType,
            is_definition: false,
            target: None,
            detail: Some(format!("built-in type `{inner}`")),
        });
        return;
    }
    if let Some(origin) = visible_items.get(inner) {
        if let Some(entry) = def_map.get(&TopDefKey::Item(origin.clone(), inner.to_string())) {
            symbols.push(SymbolOccurrence {
                name: inner.to_string(),
                span: inner_span,
                kind: entry.kind,
                is_definition: false,
                target: Some(entry.target.clone()),
                detail: Some(entry.detail.clone()),
            });
        }
    }
}

#[derive(Clone)]
struct LocalBinding {
    kind: SymbolKind,
    target: DefTarget,
    detail: String,
    /// Optional resolved `.lipos` type name or element type for member lookup.
    ty_name: Option<String>,
}

struct CompWalker<'a> {
    path: &'a Option<PathBuf>,
    types: &'a Types,
    visible_items: &'a HashMap<String, Option<PathBuf>>,
    def_map: &'a HashMap<TopDefKey, TopDefEntry>,
    props: HashMap<String, LocalBinding>,
    callbacks: HashMap<String, LocalBinding>,
    funcs: HashMap<String, LocalBinding>,
    aliases: Vec<HashMap<String, LocalBinding>>,
    locals: Vec<HashMap<String, LocalBinding>>,
    symbols: &'a mut Vec<SymbolOccurrence>,
}

impl<'a> CompWalker<'a> {
    fn resolve_value(&self, name: &str) -> Option<&LocalBinding> {
        for scope in self.locals.iter().rev() {
            if let Some(b) = scope.get(name) {
                return Some(b);
            }
        }
        if let Some(b) = self.props.get(name) {
            return Some(b);
        }
        for scope in self.aliases.iter().rev() {
            if let Some(b) = scope.get(name) {
                return Some(b);
            }
        }
        None
    }

    fn resolve_alias(&self, name: &str) -> Option<&LocalBinding> {
        for scope in self.aliases.iter().rev() {
            if let Some(b) = scope.get(name) {
                return Some(b);
            }
        }
        None
    }

    fn collect_aliases_in_scope(&mut self, nodes: &[Node]) {
        let mut scope = HashMap::new();
        fn walk_aliases(
            nodes: &[Node],
            path: &Option<PathBuf>,
            scope: &mut HashMap<String, LocalBinding>,
        ) {
            for node in nodes {
                if let Node::Element(el) = node {
                    if let Some(alias) = &el.id {
                        scope.insert(
                            alias.text.clone(),
                            LocalBinding {
                                kind: SymbolKind::ElementAlias,
                                target: DefTarget {
                                    file: path.clone(),
                                    span: alias.span.clone(),
                                },
                                detail: format!("{} as {}", el.name.text, alias.text),
                                ty_name: Some(el.name.text.clone()),
                            },
                        );
                    }
                    if el.name.text != "PopupWindow" {
                        walk_aliases(&el.children, path, scope);
                    }
                }
            }
        }
        walk_aliases(nodes, self.path, &mut scope);
        self.aliases.push(scope);
    }

    fn walk_nodes(
        &mut self,
        nodes: &[Node],
        in_flex: bool,
        in_grid: bool,
        in_grid_row: bool,
    ) -> Vec<ElementInfo> {
        let mut out = Vec::new();
        for node in nodes {
            match node {
                Node::Element(el) => out.push(self.walk_element(el, in_flex, in_grid, in_grid_row)),
                Node::If(i) => {
                    self.walk_expr(&i.cond);
                    self.collect_aliases_in_scope(&i.then);
                    out.extend(self.walk_nodes(&i.then, in_flex, false, false));
                    self.aliases.pop();
                    if let Some(alt) = &i.otherwise {
                        self.collect_aliases_in_scope(alt);
                        out.extend(self.walk_nodes(alt, in_flex, false, false));
                        self.aliases.pop();
                    }
                }
                Node::For(f) => {
                    let row_ty = self.infer_iter_row_type(&f.iter);
                    self.walk_expr(&f.iter);
                    let mut local_scope = HashMap::new();
                    let var_detail = match &row_ty {
                        Some(t) => format!("loop variable `{}`: `{t}`", f.var.text),
                        None => format!("loop variable `{}`", f.var.text),
                    };
                    let var_target = DefTarget {
                        file: self.path.clone(),
                        span: f.var.span.clone(),
                    };
                    self.symbols.push(SymbolOccurrence {
                        name: f.var.text.clone(),
                        span: f.var.span.clone(),
                        kind: SymbolKind::LoopVar,
                        is_definition: true,
                        target: Some(var_target.clone()),
                        detail: Some(var_detail.clone()),
                    });
                    local_scope.insert(
                        f.var.text.clone(),
                        LocalBinding {
                            kind: SymbolKind::LoopVar,
                            target: var_target,
                            detail: var_detail,
                            ty_name: row_ty,
                        },
                    );
                    if let Some(idx) = &f.index {
                        let idx_target = DefTarget {
                            file: self.path.clone(),
                            span: idx.span.clone(),
                        };
                        let idx_detail = format!("loop index `{}`: `int`", idx.text);
                        self.symbols.push(SymbolOccurrence {
                            name: idx.text.clone(),
                            span: idx.span.clone(),
                            kind: SymbolKind::LoopVar,
                            is_definition: true,
                            target: Some(idx_target.clone()),
                            detail: Some(idx_detail.clone()),
                        });
                        local_scope.insert(
                            idx.text.clone(),
                            LocalBinding {
                                kind: SymbolKind::LoopVar,
                                target: idx_target,
                                detail: idx_detail,
                                ty_name: Some("int".into()),
                            },
                        );
                    }
                    self.locals.push(local_scope);
                    self.collect_aliases_in_scope(&f.body);
                    out.extend(self.walk_nodes(&f.body, in_flex, false, false));
                    self.aliases.pop();
                    self.locals.pop();
                }
                Node::Slot(_) => {}
            }
        }
        out
    }

    fn walk_element(
        &mut self,
        el: &Element,
        in_flex: bool,
        in_grid: bool,
        in_grid_row: bool,
    ) -> ElementInfo {
        let widget = widgets::find(&el.name.text);
        let sub = find_sub_element(&el.name.text);
        let comp_origin = if widget.is_none() && sub.is_none() {
            self.visible_items.get(&el.name.text).cloned()
        } else {
            None
        };

        if let Some(w) = widget {
            self.symbols.push(SymbolOccurrence {
                name: el.name.text.clone(),
                span: el.name.span.clone(),
                kind: SymbolKind::Widget,
                is_definition: false,
                target: None,
                detail: Some(format!("widget `{}`", w.name)),
            });
        } else if let Some(s) = &sub {
            self.symbols.push(SymbolOccurrence {
                name: el.name.text.clone(),
                span: el.name.span.clone(),
                kind: SymbolKind::SubElement,
                is_definition: false,
                target: None,
                detail: Some(format!("sub-element `{}` (inside `{}`)", s.name, s.parent)),
            });
        } else if let Some(origin) = &comp_origin {
            if let Some(entry) = self
                .def_map
                .get(&TopDefKey::Item(origin.clone(), el.name.text.clone()))
            {
                self.symbols.push(SymbolOccurrence {
                    name: el.name.text.clone(),
                    span: el.name.span.clone(),
                    kind: entry.kind,
                    is_definition: false,
                    target: Some(entry.target.clone()),
                    detail: Some(entry.detail.clone()),
                });
            }
        }

        if let Some(alias) = &el.id {
            self.symbols.push(SymbolOccurrence {
                name: alias.text.clone(),
                span: alias.span.clone(),
                kind: SymbolKind::ElementAlias,
                is_definition: true,
                target: Some(DefTarget {
                    file: self.path.clone(),
                    span: alias.span.clone(),
                }),
                detail: Some(format!("{} as {}", el.name.text, alias.text)),
            });
        }

        for b in &el.bindings {
            self.walk_binding(
                b,
                widget,
                sub.as_ref(),
                comp_origin.as_ref(),
                &el.name.text,
                in_flex,
                in_grid_row,
            );
        }
        for h in &el.handlers {
            self.walk_handler(h, widget, comp_origin.as_ref(), &el.name.text);
        }
        for a in &el.animations {
            self.symbols.push(SymbolOccurrence {
                name: a.prop.text.clone(),
                span: a.prop.span.clone(),
                kind: SymbolKind::WidgetProperty,
                is_definition: false,
                target: None,
                detail: Some(format!("animated property `{}`", a.prop.text)),
            });
            if let Some(d) = &a.duration {
                self.walk_expr(d);
            }
            if let Some(e) = &a.easing {
                self.symbols.push(SymbolOccurrence {
                    name: e.text.clone(),
                    span: e.span.clone(),
                    kind: SymbolKind::EnumKeyword,
                    is_definition: false,
                    target: None,
                    detail: Some(format!("easing `{}`", e.text)),
                });
            }
        }
        for s in &el.states {
            self.walk_expr(&s.when);
            for b in &s.bindings {
                self.walk_binding(
                    b,
                    widget,
                    sub.as_ref(),
                    comp_origin.as_ref(),
                    &el.name.text,
                    in_flex,
                    in_grid_row,
                );
            }
        }

        let child_in_flex = widget.is_some_and(|w| w.children == Children::Flex);
        let child_in_grid = widget.is_some_and(|w| w.children == Children::Grid);
        let child_in_grid_row = in_grid && el.name.text == "Row";
        let is_popup = el.name.text == "PopupWindow";
        if is_popup {
            self.collect_aliases_in_scope(&el.children);
        }
        let children = self.walk_nodes(
            &el.children,
            child_in_flex,
            child_in_grid,
            child_in_grid_row,
        );
        if is_popup {
            self.aliases.pop();
        }

        ElementInfo {
            name: el.name.text.clone(),
            name_span: el.name.span.clone(),
            alias: el.id.as_ref().map(|a| (a.text.clone(), a.span.clone())),
            span: el.span.clone(),
            children,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn walk_binding(
        &mut self,
        b: &Binding,
        widget: Option<&'static Widget>,
        sub: Option<&SubElementInfo>,
        comp_origin: Option<&Option<PathBuf>>,
        el_name: &str,
        in_flex: bool,
        in_grid_row: bool,
    ) {
        let mut enum_keywords: Option<Vec<&'static str>> = None;
        if let Some(w) = widget {
            if let Some(spec) = w.props.iter().find(|p| p.name == b.name.text) {
                let kind = PropKind::from_slot(spec.slot);
                let kws = kind.keywords();
                if !kws.is_empty() {
                    enum_keywords = Some(kws);
                }
                self.symbols.push(SymbolOccurrence {
                    name: b.name.text.clone(),
                    span: b.name.span.clone(),
                    kind: SymbolKind::WidgetProperty,
                    is_definition: false,
                    target: None,
                    detail: Some(format!("`{}.{}`: {kind}", w.name, spec.name)),
                });
            } else if in_flex && FLEX_CHILD.iter().any(|p| p.name == b.name.text) {
                let spec = FLEX_CHILD.iter().find(|p| p.name == b.name.text).unwrap();
                let kind = PropKind::from_slot(spec.slot);
                let kws = kind.keywords();
                if !kws.is_empty() {
                    enum_keywords = Some(kws);
                }
                self.symbols.push(SymbolOccurrence {
                    name: b.name.text.clone(),
                    span: b.name.span.clone(),
                    kind: SymbolKind::FlexProperty,
                    is_definition: false,
                    target: None,
                    detail: Some(format!("flex child `{}`: {kind}", spec.name)),
                });
            } else if in_grid_row && matches!(b.name.text.as_str(), "colspan" | "rowspan") {
                self.symbols.push(SymbolOccurrence {
                    name: b.name.text.clone(),
                    span: b.name.span.clone(),
                    kind: SymbolKind::FlexProperty,
                    is_definition: false,
                    target: None,
                    detail: Some(format!("grid cell `{}`: fixed int (>= 1)", b.name.text)),
                });
            } else if let Some(spec) = DECORATION.iter().find(|p| p.name == b.name.text) {
                let kind = PropKind::from_slot(spec.slot);
                let kws = kind.keywords();
                if !kws.is_empty() {
                    enum_keywords = Some(kws);
                }
                self.symbols.push(SymbolOccurrence {
                    name: b.name.text.clone(),
                    span: b.name.span.clone(),
                    kind: SymbolKind::BoxProperty,
                    is_definition: false,
                    target: None,
                    detail: Some(format!("box property `{}`: {kind}", spec.name)),
                });
            }
        } else if let Some(s) = sub {
            if let Some(p) = s.properties.iter().find(|p| p.name == b.name.text) {
                let kws = p.kind.keywords();
                if !kws.is_empty() {
                    enum_keywords = Some(kws);
                }
                self.symbols.push(SymbolOccurrence {
                    name: b.name.text.clone(),
                    span: b.name.span.clone(),
                    kind: SymbolKind::WidgetProperty,
                    is_definition: false,
                    target: None,
                    detail: Some(format!("`{}.{}`: {}", s.name, p.name, p.kind)),
                });
            }
        } else if let Some(origin) = comp_origin {
            if let Some(entry) = self.def_map.get(&TopDefKey::CompMember(
                origin.clone(),
                el_name.to_string(),
                b.name.text.clone(),
            )) {
                self.symbols.push(SymbolOccurrence {
                    name: b.name.text.clone(),
                    span: b.name.span.clone(),
                    kind: entry.kind,
                    is_definition: false,
                    target: Some(entry.target.clone()),
                    detail: Some(entry.detail.clone()),
                });
            } else if let Some(spec) = DECORATION.iter().find(|p| p.name == b.name.text) {
                let kind = PropKind::from_slot(spec.slot);
                self.symbols.push(SymbolOccurrence {
                    name: b.name.text.clone(),
                    span: b.name.span.clone(),
                    kind: SymbolKind::BoxProperty,
                    is_definition: false,
                    target: None,
                    detail: Some(format!("box property `{}`: {kind}", spec.name)),
                });
            }
        }

        // If the RHS is a bare keyword for an Enum or Length slot, mark it EnumKeyword.
        if let (Some(kws), ExprKind::Name(kw)) = (&enum_keywords, &b.value.kind) {
            if kws.contains(&kw.as_str()) {
                self.symbols.push(SymbolOccurrence {
                    name: kw.clone(),
                    span: b.value.span.clone(),
                    kind: SymbolKind::EnumKeyword,
                    is_definition: false,
                    target: None,
                    detail: Some(format!("keyword `{kw}` for `{el_name}.{}`", b.name.text)),
                });
                return;
            }
        }

        self.walk_expr(&b.value);
    }

    fn walk_handler(
        &mut self,
        h: &Handler,
        widget: Option<&'static Widget>,
        comp_origin: Option<&Option<PathBuf>>,
        el_name: &str,
    ) {
        let mut param_types: Vec<Option<String>> = Vec::new();
        if let Some(w) = widget {
            if let Some(spec) = w.handlers.iter().find(|hs| hs.name == h.name.text) {
                param_types = spec
                    .params
                    .iter()
                    .map(|k| Some(ValueKind::from_kind(*k).to_string()))
                    .collect();
                let params_str: Vec<String> = spec
                    .params
                    .iter()
                    .map(|k| ValueKind::from_kind(*k).to_string())
                    .collect();
                let ret = if spec.ret.is_some() { " -> bool" } else { "" };
                self.symbols.push(SymbolOccurrence {
                    name: h.name.text.clone(),
                    span: h.name.span.clone(),
                    kind: SymbolKind::WidgetHandler,
                    is_definition: false,
                    target: None,
                    detail: Some(format!(
                        "handler `{}.{}({}){ret}`",
                        w.name,
                        spec.name,
                        params_str.join(", ")
                    )),
                });
            }
        } else if let Some(origin) = comp_origin {
            if let Some(entry) = self.def_map.get(&TopDefKey::CompMember(
                origin.clone(),
                el_name.to_string(),
                h.name.text.clone(),
            )) {
                self.symbols.push(SymbolOccurrence {
                    name: h.name.text.clone(),
                    span: h.name.span.clone(),
                    kind: entry.kind,
                    is_definition: false,
                    target: Some(entry.target.clone()),
                    detail: Some(entry.detail.clone()),
                });
            }
        }

        let mut scope = HashMap::new();
        if let Some(params) = &h.params {
            for (idx, p) in params.iter().enumerate() {
                let ty_name = param_types.get(idx).and_then(|t| t.clone());
                let detail = match &ty_name {
                    Some(t) => format!("handler parameter `{}`: `{t}`", p.text),
                    None => format!("handler parameter `{}`", p.text),
                };
                let target = DefTarget {
                    file: self.path.clone(),
                    span: p.span.clone(),
                };
                self.symbols.push(SymbolOccurrence {
                    name: p.text.clone(),
                    span: p.span.clone(),
                    kind: SymbolKind::Parameter,
                    is_definition: true,
                    target: Some(target.clone()),
                    detail: Some(detail.clone()),
                });
                scope.insert(
                    p.text.clone(),
                    LocalBinding {
                        kind: SymbolKind::Parameter,
                        target,
                        detail,
                        ty_name,
                    },
                );
            }
        }
        self.locals.push(scope);
        for s in &h.body {
            self.walk_stmt(s);
        }
        self.locals.pop();
    }

    fn walk_stmt(&mut self, s: &Stmt) {
        match s {
            Stmt::Assign { target, value, .. } => {
                if let Some(root) = target.path.first() {
                    let mut cur_ty = None;
                    let mut start_idx = 1usize;
                    if root.text == "self" {
                        if let Some(prop) = target.path.get(1) {
                            if let Some(b) = self.props.get(&prop.text).cloned() {
                                self.symbols.push(SymbolOccurrence {
                                    name: prop.text.clone(),
                                    span: prop.span.clone(),
                                    kind: b.kind,
                                    is_definition: false,
                                    target: Some(b.target),
                                    detail: Some(b.detail),
                                });
                                cur_ty = b.ty_name;
                                start_idx = 2;
                            }
                        }
                    } else if let Some(b) = self.resolve_value(&root.text).cloned() {
                        self.symbols.push(SymbolOccurrence {
                            name: root.text.clone(),
                            span: root.span.clone(),
                            kind: b.kind,
                            is_definition: false,
                            target: Some(b.target),
                            detail: Some(b.detail),
                        });
                        cur_ty = b.ty_name;
                    }
                    if target.index.is_some() {
                        cur_ty = cur_ty.and_then(|ty| {
                            ty.strip_prefix('[')
                                .and_then(|s| s.strip_suffix(']'))
                                .map(String::from)
                        });
                    }
                    for seg in target.path.iter().skip(start_idx) {
                        self.record_member_ref(cur_ty.as_deref(), seg);
                        cur_ty = cur_ty
                            .as_deref()
                            .and_then(|t| self.member_type(t, &seg.text));
                    }
                }
                if let Some(idx) = &target.index {
                    self.walk_expr(idx);
                }
                self.walk_expr(value);
            }
            Stmt::Call(e) => self.walk_expr(e),
            Stmt::Return(e) => self.walk_expr(e),
            Stmt::Rust(_) => {}
            Stmt::If {
                cond,
                then,
                otherwise,
            } => {
                self.walk_expr(cond);
                for st in then {
                    self.walk_stmt(st);
                }
                for st in otherwise {
                    self.walk_stmt(st);
                }
            }
        }
    }

    fn walk_expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Str(parts) => {
                for p in parts {
                    if let StrPart::Expr(sub) = p {
                        self.walk_expr(sub);
                    }
                }
            }
            ExprKind::Name(n) => {
                if let Some(b) = self.resolve_value(n).cloned() {
                    self.symbols.push(SymbolOccurrence {
                        name: n.clone(),
                        span: e.span.clone(),
                        kind: b.kind,
                        is_definition: false,
                        target: Some(b.target),
                        detail: Some(b.detail),
                    });
                } else if let Some(origin) = self.visible_items.get(n) {
                    if let Some(entry) = self
                        .def_map
                        .get(&TopDefKey::Item(origin.clone(), n.clone()))
                    {
                        self.symbols.push(SymbolOccurrence {
                            name: n.clone(),
                            span: e.span.clone(),
                            kind: entry.kind,
                            is_definition: false,
                            target: Some(entry.target.clone()),
                            detail: Some(entry.detail.clone()),
                        });
                    }
                }
            }
            ExprKind::SelfProp(n) => {
                if let Some(b) = self.props.get(n).cloned() {
                    let prop_start = e.span.end.saturating_sub(n.len());
                    self.symbols.push(SymbolOccurrence {
                        name: n.clone(),
                        span: prop_start..e.span.end,
                        kind: b.kind,
                        is_definition: false,
                        target: Some(b.target),
                        detail: Some(b.detail),
                    });
                }
            }
            ExprKind::Call(name, args) => {
                if let Some(bf) = BUILTIN_FUNCTIONS.iter().find(|f| f.name == name.text) {
                    self.symbols.push(SymbolOccurrence {
                        name: name.text.clone(),
                        span: name.span.clone(),
                        kind: SymbolKind::BuiltinFunction,
                        is_definition: false,
                        target: None,
                        detail: Some(format!("{}\n\n{}", bf.signature, bf.description)),
                    });
                } else if let Some(cb) = self.callbacks.get(&name.text).cloned() {
                    self.symbols.push(SymbolOccurrence {
                        name: name.text.clone(),
                        span: name.span.clone(),
                        kind: cb.kind,
                        is_definition: false,
                        target: Some(cb.target),
                        detail: Some(cb.detail),
                    });
                } else if let Some(f) = self.funcs.get(&name.text).cloned() {
                    self.symbols.push(SymbolOccurrence {
                        name: name.text.clone(),
                        span: name.span.clone(),
                        kind: f.kind,
                        is_definition: false,
                        target: Some(f.target),
                        detail: Some(f.detail),
                    });
                }
                for a in args {
                    self.walk_expr(a);
                }
            }
            ExprKind::Member(obj, member) => {
                if let Some(b) = self.resolve_value(&obj.text).cloned() {
                    self.symbols.push(SymbolOccurrence {
                        name: obj.text.clone(),
                        span: obj.span.clone(),
                        kind: b.kind,
                        is_definition: false,
                        target: Some(b.target),
                        detail: Some(b.detail),
                    });
                    self.record_member_ref(b.ty_name.as_deref(), member);
                } else if let Some(origin) = self.visible_items.get(&obj.text) {
                    if let Some(entry) = self
                        .def_map
                        .get(&TopDefKey::Item(origin.clone(), obj.text.clone()))
                    {
                        self.symbols.push(SymbolOccurrence {
                            name: obj.text.clone(),
                            span: obj.span.clone(),
                            kind: entry.kind,
                            is_definition: false,
                            target: Some(entry.target.clone()),
                            detail: Some(entry.detail.clone()),
                        });
                        if let Some(v) = self.def_map.get(&TopDefKey::TypeMember(
                            origin.clone(),
                            obj.text.clone(),
                            member.text.clone(),
                        )) {
                            self.symbols.push(SymbolOccurrence {
                                name: member.text.clone(),
                                span: member.span.clone(),
                                kind: v.kind,
                                is_definition: false,
                                target: Some(v.target.clone()),
                                detail: Some(v.detail.clone()),
                            });
                        }
                    }
                }
            }
            ExprKind::MethodCall(obj, method, args) => {
                if let Some(b) = self.resolve_value(&obj.text).cloned() {
                    self.symbols.push(SymbolOccurrence {
                        name: obj.text.clone(),
                        span: obj.span.clone(),
                        kind: b.kind,
                        is_definition: false,
                        target: Some(b.target),
                        detail: Some(b.detail),
                    });
                    if let Some(ty_name) = b.ty_name.as_deref() {
                        if let Some(origin) = self.visible_items.get(ty_name) {
                            if let Some(entry) = self.def_map.get(&TopDefKey::CompMember(
                                origin.clone(),
                                ty_name.to_string(),
                                method.text.clone(),
                            )) {
                                self.symbols.push(SymbolOccurrence {
                                    name: method.text.clone(),
                                    span: method.span.clone(),
                                    kind: entry.kind,
                                    is_definition: false,
                                    target: Some(entry.target.clone()),
                                    detail: Some(entry.detail.clone()),
                                });
                            }
                        }
                    }
                }
                for a in args {
                    self.walk_expr(a);
                }
            }
            ExprKind::Field(base, field) => {
                let base_ty = self.infer_expr_type(base);
                self.walk_expr(base);
                self.record_member_ref(base_ty.as_deref(), field);
            }
            ExprKind::Index(base, idx) => {
                self.walk_expr(base);
                self.walk_expr(idx);
            }
            ExprKind::StructLit(ty_name, fields) => {
                if let Some(origin) = self.visible_items.get(&ty_name.text) {
                    if let Some(entry) = self
                        .def_map
                        .get(&TopDefKey::Item(origin.clone(), ty_name.text.clone()))
                    {
                        self.symbols.push(SymbolOccurrence {
                            name: ty_name.text.clone(),
                            span: ty_name.span.clone(),
                            kind: entry.kind,
                            is_definition: false,
                            target: Some(entry.target.clone()),
                            detail: Some(entry.detail.clone()),
                        });
                    }
                    for (fname, fval) in fields {
                        if let Some(fe) = self.def_map.get(&TopDefKey::TypeMember(
                            origin.clone(),
                            ty_name.text.clone(),
                            fname.text.clone(),
                        )) {
                            self.symbols.push(SymbolOccurrence {
                                name: fname.text.clone(),
                                span: fname.span.clone(),
                                kind: fe.kind,
                                is_definition: false,
                                target: Some(fe.target.clone()),
                                detail: Some(fe.detail.clone()),
                            });
                        }
                        self.walk_expr(fval);
                    }
                } else {
                    if BUILT_IN.contains(&ty_name.text.as_str()) {
                        self.symbols.push(SymbolOccurrence {
                            name: ty_name.text.clone(),
                            span: ty_name.span.clone(),
                            kind: SymbolKind::BuiltinType,
                            is_definition: false,
                            target: None,
                            detail: Some(format!("built-in struct `{}`", ty_name.text)),
                        });
                    }
                    for (_, fval) in fields {
                        self.walk_expr(fval);
                    }
                }
            }
            ExprKind::Unary(_, inner) => self.walk_expr(inner),
            ExprKind::Binary(l, _, r) => {
                self.walk_expr(l);
                self.walk_expr(r);
            }
            ExprKind::Ternary(c, t, f) => {
                self.walk_expr(c);
                self.walk_expr(t);
                self.walk_expr(f);
            }
            ExprKind::List(items) => {
                for item in items {
                    self.walk_expr(item);
                }
            }
            ExprKind::Int(_)
            | ExprKind::Float(_)
            | ExprKind::Px(_)
            | ExprKind::Color(_)
            | ExprKind::Bool(_)
            | ExprKind::Path(_)
            | ExprKind::Rust(_) => {}
        }
    }

    fn record_member_ref(&mut self, owner_ty: Option<&str>, member: &crate::syntax::ast::Name) {
        let Some(owner) = owner_ty else {
            return;
        };
        if let Some(origin) = self.visible_items.get(owner) {
            if let Some(entry) = self.def_map.get(&TopDefKey::TypeMember(
                origin.clone(),
                owner.to_string(),
                member.text.clone(),
            )) {
                self.symbols.push(SymbolOccurrence {
                    name: member.text.clone(),
                    span: member.span.clone(),
                    kind: entry.kind,
                    is_definition: false,
                    target: Some(entry.target.clone()),
                    detail: Some(entry.detail.clone()),
                });
                return;
            }
            if let Some(entry) = self.def_map.get(&TopDefKey::CompMember(
                origin.clone(),
                owner.to_string(),
                member.text.clone(),
            )) {
                self.symbols.push(SymbolOccurrence {
                    name: member.text.clone(),
                    span: member.span.clone(),
                    kind: entry.kind,
                    is_definition: false,
                    target: Some(entry.target.clone()),
                    detail: Some(entry.detail.clone()),
                });
                return;
            }
        }
        if let Some(w) = find_widget(owner) {
            if let Some(m) = w.members.iter().find(|m| m.name == member.text) {
                let ro = if m.read_only { " (read-only)" } else { "" };
                self.symbols.push(SymbolOccurrence {
                    name: member.text.clone(),
                    span: member.span.clone(),
                    kind: SymbolKind::Field,
                    is_definition: false,
                    target: None,
                    detail: Some(format!("member `{}.{}`: `{}`{ro}", w.name, m.name, m.kind)),
                });
            }
        } else if let Some(fields) = self.types.fields(&Ty::Struct(owner.to_string())) {
            if let Some((_, ty)) = fields.iter().find(|(n, _)| n == &member.text) {
                self.symbols.push(SymbolOccurrence {
                    name: member.text.clone(),
                    span: member.span.clone(),
                    kind: SymbolKind::Field,
                    is_definition: false,
                    target: None,
                    detail: Some(format!("field `{owner}.{}`: `{ty}`", member.text)),
                });
            }
        }
    }

    fn infer_iter_row_type(&self, iter: &Expr) -> Option<String> {
        let ty = self.infer_expr_type(iter)?;
        ty.strip_prefix('[')
            .and_then(|s| s.strip_suffix(']'))
            .map(String::from)
    }

    fn infer_expr_type(&self, e: &Expr) -> Option<String> {
        match &e.kind {
            ExprKind::Name(n) => self.resolve_value(n).and_then(|b| b.ty_name.clone()),
            ExprKind::SelfProp(n) => self.props.get(n).and_then(|b| b.ty_name.clone()),
            ExprKind::Member(obj, member) => {
                let base_ty = self
                    .resolve_value(&obj.text)
                    .or_else(|| self.resolve_alias(&obj.text))
                    .and_then(|b| b.ty_name.clone())?;
                self.member_type(&base_ty, &member.text)
            }
            ExprKind::Field(base, field) => {
                let base_ty = self.infer_expr_type(base)?;
                self.member_type(&base_ty, &field.text)
            }
            ExprKind::Index(base, _) => {
                let list_ty = self.infer_expr_type(base)?;
                list_ty
                    .strip_prefix('[')
                    .and_then(|s| s.strip_suffix(']'))
                    .map(String::from)
            }
            ExprKind::StructLit(name, _) => Some(name.text.clone()),
            _ => None,
        }
    }

    fn member_type(&self, owner: &str, member: &str) -> Option<String> {
        if let Some(TypeDef::Struct(fields)) = self.types.defs.get(owner) {
            if let Some((_, ty)) = fields.iter().find(|(n, _)| n == member) {
                return Some(ty.to_string());
            }
        }
        if let Some(fields) = self.types.fields(&Ty::Struct(owner.to_string())) {
            if let Some((_, ty)) = fields.iter().find(|(n, _)| n == member) {
                return Some(ty.to_string());
            }
        }
        if let Some(origin) = self.visible_items.get(owner) {
            if let Some(entry) = self.def_map.get(&TopDefKey::CompMember(
                origin.clone(),
                owner.to_string(),
                member.to_string(),
            )) {
                if let Some(ty) = &entry.ty_name {
                    return Some(ty.clone());
                }
            }
        }
        None
    }
}

fn collect_component_info(
    comp: &Component,
    path: &Option<PathBuf>,
    types: &Types,
    visible_items: &HashMap<String, Option<PathBuf>>,
    def_map: &HashMap<TopDefKey, TopDefEntry>,
    symbols: &mut Vec<SymbolOccurrence>,
) -> ComponentInfo {
    let comp_entry = def_map.get(&TopDefKey::Item(path.clone(), comp.name.text.clone()));
    symbols.push(SymbolOccurrence {
        name: comp.name.text.clone(),
        span: comp.name.span.clone(),
        kind: SymbolKind::Component,
        is_definition: true,
        target: Some(DefTarget {
            file: path.clone(),
            span: comp.name.span.clone(),
        }),
        detail: comp_entry.map(|e| e.detail.clone()),
    });

    let mut prop_map = HashMap::new();
    let mut properties = Vec::new();
    for p in &comp.properties {
        let rust_ty = types
            .resolve(&p.ty.text)
            .map_or_else(|| p.ty.text.clone(), |t| t.rust());
        let vis = if p.public { "pub " } else { "" };
        let rust_field = format!("{vis}{}: Signal<{rust_ty}>", p.name.text);
        let detail = format!(
            "{vis}property <{}> {}\n\nRust: `{rust_field}`",
            p.ty.text, p.name.text
        );
        let target = DefTarget {
            file: path.clone(),
            span: p.name.span.clone(),
        };
        symbols.push(SymbolOccurrence {
            name: p.name.text.clone(),
            span: p.name.span.clone(),
            kind: SymbolKind::Property,
            is_definition: true,
            target: Some(target.clone()),
            detail: Some(detail.clone()),
        });
        push_type_ref(
            &p.ty.text,
            p.ty.span.clone(),
            visible_items,
            def_map,
            symbols,
        );
        prop_map.insert(
            p.name.text.clone(),
            LocalBinding {
                kind: SymbolKind::Property,
                target,
                detail,
                ty_name: Some(p.ty.text.clone()),
            },
        );
        properties.push(PropertyInfo {
            name: p.name.text.clone(),
            name_span: p.name.span.clone(),
            ty: p.ty.text.clone(),
            ty_span: p.ty.span.clone(),
            public: p.public,
            rust_field,
        });
    }

    let mut cb_map = HashMap::new();
    let mut callbacks = Vec::new();
    for cb in &comp.callbacks {
        let rust_setter = format_callback_rust_setter(cb, types);
        let detail = format!("{}\n\nRust: `{rust_setter}`", format_callback_sig(cb));
        let target = DefTarget {
            file: path.clone(),
            span: cb.name.span.clone(),
        };
        symbols.push(SymbolOccurrence {
            name: cb.name.text.clone(),
            span: cb.name.span.clone(),
            kind: SymbolKind::Callback,
            is_definition: true,
            target: Some(target.clone()),
            detail: Some(detail.clone()),
        });
        let params = collect_params(&cb.params, path, visible_items, def_map, symbols, false);
        let ret = cb.ret.as_ref().map(|r| {
            push_type_ref(&r.text, r.span.clone(), visible_items, def_map, symbols);
            (r.text.clone(), r.span.clone())
        });
        cb_map.insert(
            cb.name.text.clone(),
            LocalBinding {
                kind: SymbolKind::Callback,
                target,
                detail,
                ty_name: cb.ret.as_ref().map(|r| r.text.clone()),
            },
        );
        callbacks.push(CallbackInfo {
            name: cb.name.text.clone(),
            name_span: cb.name.span.clone(),
            params,
            ret,
            rust_setter,
        });
    }

    let mut fn_map = HashMap::new();
    let mut functions = Vec::new();
    for f in &comp.functions {
        let is_pure = matches!(f.body, FnBody::Pure { .. });
        let rust_method = f.public.then(|| format_fn_rust_method(f, types));
        let detail = match &rust_method {
            Some(rm) => format!("{}\n\nRust: `{rm}`", format_fn_sig(f)),
            None => format_fn_sig(f),
        };
        let target = DefTarget {
            file: path.clone(),
            span: f.name.span.clone(),
        };
        symbols.push(SymbolOccurrence {
            name: f.name.text.clone(),
            span: f.name.span.clone(),
            kind: SymbolKind::Function,
            is_definition: true,
            target: Some(target.clone()),
            detail: Some(detail.clone()),
        });
        let params = collect_params(&f.params, path, visible_items, def_map, symbols, true);
        let ret = match &f.body {
            FnBody::Pure { ret, .. } => {
                push_type_ref(&ret.text, ret.span.clone(), visible_items, def_map, symbols);
                Some((ret.text.clone(), ret.span.clone()))
            }
            FnBody::Action(_) => None,
        };
        fn_map.insert(
            f.name.text.clone(),
            LocalBinding {
                kind: SymbolKind::Function,
                target,
                detail,
                ty_name: ret.as_ref().map(|(t, _)| t.clone()),
            },
        );
        functions.push(FunctionInfo {
            name: f.name.text.clone(),
            name_span: f.name.span.clone(),
            params,
            ret,
            public: f.public,
            is_pure,
            rust_method,
        });
    }

    let mut walker = CompWalker {
        path,
        types,
        visible_items,
        def_map,
        props: prop_map,
        callbacks: cb_map,
        funcs: fn_map,
        aliases: Vec::new(),
        locals: Vec::new(),
        symbols,
    };

    // Walk property defaults.
    for p in &comp.properties {
        if let Some(def) = &p.default {
            walker.walk_expr(def);
        }
    }

    // Collect component-root element aliases before walking functions and body.
    walker.collect_aliases_in_scope(&comp.body);

    for f in &comp.functions {
        let mut param_scope = HashMap::new();
        for p in &f.params {
            param_scope.insert(
                p.name.text.clone(),
                LocalBinding {
                    kind: SymbolKind::Parameter,
                    target: DefTarget {
                        file: path.clone(),
                        span: p.name.span.clone(),
                    },
                    detail: format!("parameter `{}`: `{}`", p.name.text, p.ty.text),
                    ty_name: Some(p.ty.text.clone()),
                },
            );
        }
        walker.locals.push(param_scope);
        match &f.body {
            FnBody::Pure { expr, .. } => walker.walk_expr(expr),
            FnBody::Action(stmts) => {
                for st in stmts {
                    walker.walk_stmt(st);
                }
            }
        }
        walker.locals.pop();
    }

    let elements = walker.walk_nodes(&comp.body, false, false, false);
    walker.aliases.pop();

    ComponentInfo {
        name: comp.name.text.clone(),
        name_span: comp.name.span.clone(),
        span: comp.span.clone(),
        slotted: lower::slots::has_slot(&comp.body),
        properties,
        callbacks,
        functions,
        elements,
    }
}

fn collect_params(
    params: &[Param],
    path: &Option<PathBuf>,
    visible_items: &HashMap<String, Option<PathBuf>>,
    def_map: &HashMap<TopDefKey, TopDefEntry>,
    symbols: &mut Vec<SymbolOccurrence>,
    define_param_symbols: bool,
) -> Vec<ParamInfo> {
    params
        .iter()
        .map(|p| {
            if define_param_symbols {
                symbols.push(SymbolOccurrence {
                    name: p.name.text.clone(),
                    span: p.name.span.clone(),
                    kind: SymbolKind::Parameter,
                    is_definition: true,
                    target: Some(DefTarget {
                        file: path.clone(),
                        span: p.name.span.clone(),
                    }),
                    detail: Some(format!("parameter `{}`: `{}`", p.name.text, p.ty.text)),
                });
            }
            push_type_ref(
                &p.ty.text,
                p.ty.span.clone(),
                visible_items,
                def_map,
                symbols,
            );
            ParamInfo {
                name: p.name.text.clone(),
                name_span: p.name.span.clone(),
                ty: p.ty.text.clone(),
                ty_span: p.ty.span.clone(),
            }
        })
        .collect()
}

fn format_callback_sig(cb: &crate::syntax::ast::CallbackDecl) -> String {
    let ps: Vec<String> = cb
        .params
        .iter()
        .map(|p| format!("{}: {}", p.name.text, p.ty.text))
        .collect();
    let ret = cb
        .ret
        .as_ref()
        .map_or(String::new(), |r| format!(" -> {}", r.text));
    format!("callback {}({}){ret};", cb.name.text, ps.join(", "))
}

fn format_callback_rust_setter(cb: &crate::syntax::ast::CallbackDecl, types: &Types) -> String {
    let ps: Vec<String> = cb
        .params
        .iter()
        .map(|p| {
            types
                .resolve(&p.ty.text)
                .map_or_else(|| p.ty.text.clone(), |t| t.rust())
        })
        .collect();
    let ret = cb.ret.as_ref().map_or(String::new(), |r| {
        let rt = types
            .resolve(&r.text)
            .map_or_else(|| r.text.clone(), |t| t.rust());
        format!(" -> {rt}")
    });
    format!(
        "pub fn on_{}(&self, f: impl Fn({}){ret} + 'static)",
        cb.name.text,
        ps.join(", ")
    )
}

fn format_fn_sig(f: &crate::syntax::ast::Function) -> String {
    let vis = if f.public { "pub " } else { "" };
    let ps: Vec<String> = f
        .params
        .iter()
        .map(|p| format!("{}: {}", p.name.text, p.ty.text))
        .collect();
    let ret = match &f.body {
        FnBody::Pure { ret, .. } => format!(" -> {}", ret.text),
        FnBody::Action(_) => String::new(),
    };
    format!("{vis}fn {}({}){ret}", f.name.text, ps.join(", "))
}

fn format_fn_rust_method(f: &crate::syntax::ast::Function, types: &Types) -> String {
    let ps: Vec<String> = f
        .params
        .iter()
        .map(|p| {
            let rt = match types.resolve(&p.ty.text) {
                Some(Ty::Str) => "&str".to_string(),
                Some(Ty::Struct(n) | Ty::Opaque(n)) => format!("&{n}"),
                Some(other) => other.rust(),
                None => p.ty.text.clone(),
            };
            format!(", {}: {rt}", p.name.text)
        })
        .collect();
    let ret = match &f.body {
        FnBody::Pure { ret, .. } => {
            let rt = types
                .resolve(&ret.text)
                .map_or_else(|| ret.text.clone(), |t| t.rust());
            format!(" -> {rt}")
        }
        FnBody::Action(_) => String::new(),
    };
    format!("pub fn {}(&self{}){ret}", f.name.text, ps.join(""))
}

/// Helper to check whether a property declaration is unused in `analysis.rs`.
fn _assert_property_type_used(_: &Property) {}
