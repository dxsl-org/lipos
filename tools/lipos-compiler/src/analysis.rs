// SPDX-License-Identifier: MIT OR Apache-2.0
//! Read-only language catalog and IDE/LSP analysis API.
//!
//! Exposes the compiler's widget table, box/flex property specifications,
//! built-in types/functions, and multi-file semantic analysis (with in-memory
//! buffer overlays) so editors and `lipos-lsp` share the exact same source of
//! truth as `lipos-compiler` without duplicating grammar or widget metadata.

use std::collections::HashMap;
use std::fmt;
use std::ops::Range;
use std::path::{Path, PathBuf};

use crate::diagnostic::Diagnostic;
use crate::lower::brush::DECORATION;
use crate::lower::focus::FOCUSABLE;
use crate::lower::slot::exposed;
use crate::lower::ty::Ty;
use crate::lower::types::{TypeDef, Types, BUILT_IN, KEY_EVENT};
use crate::lower::widget_table::{LINE_ICONS, WIDGETS};
use crate::lower::widgets::{
    self, Asset, Call, Children, HandlerSpec, Kind, PropSpec, Slot, Widget, FLEX_CHILD,
};
use crate::lower::{self, Imported};
use crate::project::{analyze_units_with, AnalyzedUnit};
use crate::syntax;
use crate::syntax::ast::{
    Binding, Component, Element, Expr, ExprKind, FnBody, Handler, Node, Param, Property, Stmt,
    StrPart, TypeDecl, TypeKind,
};

// ── Static language catalog ───────────────────────────────────────────────────

/// Scalar or built-in value kind accepted by a widget property or handler parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ValueKind {
    /// `.lipos` `int` (`i32`).
    Int,
    /// `.lipos` `float` / `length` (`f32`).
    Float,
    /// `.lipos` `string` (`String`).
    Str,
    /// `.lipos` `bool`.
    Bool,
    /// `.lipos` `color` (`Color`).
    Color,
    /// `.lipos` `brush` (`Paint`).
    Brush,
    /// `.lipos` `[string]` (`Vec<String>`).
    StrList,
    /// Built-in `KeyEvent` struct passed to `KeyArea` handlers.
    KeyEvent,
    /// Non-negative integer count (`usize`).
    Count,
    /// Built-in `Date` struct (`lipos::date::Date`).
    Date,
    /// Built-in `Time` struct (`lipos::date::Time`).
    Time,
}

impl ValueKind {
    fn from_kind(k: Kind) -> Self {
        match k {
            Kind::Int => Self::Int,
            Kind::Float => Self::Float,
            Kind::Str => Self::Str,
            Kind::Bool => Self::Bool,
            Kind::Color => Self::Color,
            Kind::Brush => Self::Brush,
            Kind::StrList => Self::StrList,
            Kind::KeyEvent => Self::KeyEvent,
            Kind::Count => Self::Count,
            Kind::Date => Self::Date,
            Kind::Time => Self::Time,
        }
    }
}

impl fmt::Display for ValueKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Int | Self::Count => "int",
            Self::Float => "float",
            Self::Str => "string",
            Self::Bool => "bool",
            Self::Color => "color",
            Self::Brush => "brush",
            Self::StrList => "[string]",
            Self::KeyEvent => "KeyEvent",
            Self::Date => "Date",
            Self::Time => "Time",
        })
    }
}

/// How a widget property receives or shares its value.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum PropKind {
    /// Reactive one-way value (`prop: expr;`).
    Value(ValueKind),
    /// Two-way bindable value (`prop: expr;` or `prop @= p;`).
    Bound(ValueKind),
    /// Output signal written by the widget (`prop @= p;` or `name.prop`).
    Out(ValueKind),
    /// Selection index (`-1` for none), readable/writable via `name.prop`.
    Index,
    /// Fixed expression evaluated once when the widget is constructed.
    Fixed(ValueKind),
    /// Length in `px`, `fill`, or `shrink`.
    Length,
    /// Boolean flag (`true` or `false`).
    Flag,
    /// Closed set of keyword choices (e.g. `primary`, `center`, `word_wrap`).
    Enum(Vec<&'static str>),
    /// Rust function name/path or `rust { ... }`.
    Function,
    /// Rust value expression or `rust { ... }`.
    RustValue,
    /// Property or list of properties that trigger repaint (`Drawing.redraw`).
    Redraw,
    /// List property of struct rows (`TableView.rows`).
    Rows,
    /// Image asset (`image_url("...")`) or Rust bitmap value.
    AssetImage,
    /// Raw asset bytes (`image_url("...")`) or Rust SVG text/bytes.
    AssetBytes,
}

impl PropKind {
    fn from_slot(slot: Slot) -> Self {
        match slot {
            Slot::Value(k) => Self::Value(ValueKind::from_kind(k)),
            Slot::Bound(k) => Self::Bound(ValueKind::from_kind(k)),
            Slot::Out(k) => Self::Out(ValueKind::from_kind(k)),
            Slot::Index => Self::Index,
            Slot::Fixed(k) => Self::Fixed(ValueKind::from_kind(k)),
            Slot::Length => Self::Length,
            Slot::Flag => Self::Flag,
            Slot::Enum(_, variants) => Self::Enum(variants.iter().map(|(kw, _)| *kw).collect()),
            Slot::Function => Self::Function,
            Slot::RustValue => Self::RustValue,
            Slot::Redraw => Self::Redraw,
            Slot::Rows => Self::Rows,
            Slot::Asset(Asset::Image) => Self::AssetImage,
            Slot::Asset(Asset::Bytes) => Self::AssetBytes,
        }
    }

    /// Keyword choices accepted directly on the right-hand side of this property, if any.
    pub fn keywords(&self) -> Vec<&'static str> {
        match self {
            Self::Enum(variants) => variants.clone(),
            Self::Length => vec!["fill", "shrink"],
            Self::Flag
            | Self::Value(ValueKind::Bool)
            | Self::Bound(ValueKind::Bool)
            | Self::Fixed(ValueKind::Bool) => vec!["true", "false"],
            _ => Vec::new(),
        }
    }
}

impl fmt::Display for PropKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Value(k) => write!(f, "value {k}"),
            Self::Bound(k) => write!(f, "bound {k} (supports `@=`)"),
            Self::Out(k) => write!(f, "out {k} (read-only / `@=`)"),
            Self::Index => f.write_str("index int (`-1` for none)"),
            Self::Fixed(k) => write!(f, "fixed {k}"),
            Self::Length => f.write_str("length (`px` | `fill` | `shrink`)"),
            Self::Flag => f.write_str("flag (`true` | `false`)"),
            Self::Enum(vs) => write!(f, "enum ({})", vs.join(" | ")),
            Self::Function => f.write_str("Rust function or `rust { .. }`"),
            Self::RustValue => f.write_str("Rust value or `rust { .. }`"),
            Self::Redraw => f.write_str("property or `[prop, ..]`"),
            Self::Rows => f.write_str("list property of struct rows"),
            Self::AssetImage => f.write_str("`image_url(\"..\")` or Rust bitmap"),
            Self::AssetBytes => f.write_str("`image_url(\"..\")` or Rust SVG"),
        }
    }
}

/// What children a widget accepts in `.lipos`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ChildRule {
    /// Holds no children (except `ListView` with `for`).
    None,
    /// Exactly one child node.
    One,
    /// Any number of stacked child nodes.
    Many,
    /// Flex container whose children accept `grow`, `shrink`, `min_size`, `max_size`, `align_self`.
    Flex,
    /// `Tab { title: ..; .. }` children.
    Tabs,
    /// `MenuItem`, `MenuSeparator`, and nested `Menu` children.
    Menu,
    /// One `Menu` and one content child.
    ContextMenu,
    /// `Menu { title: ..; .. }` children.
    Menus,
    /// `Row { cells }` children (cells support `colspan`/`rowspan`).
    Grid,
    /// Layered children (`Stack`).
    Layers,
    /// Exactly two children (`Splitter`, `Drawer`).
    Two,
    /// `TableColumn { title: ..; field: ..; }` children.
    Table,
    /// `AccordionItem { title: ..; .. }` children.
    Accordion,
    /// Nested `TreeItem { label: ..; .. }` children.
    Tree,
    /// `SidebarItem { label: ..; .. }` children.
    Sidebar,
    /// `DescriptionItem { label: ..; .. }` children.
    Descriptions,
    /// Two children: trigger and hover card content.
    HoverCard,
    /// `PieSlice { label: ..; value: ..; }` children.
    Pie,
}

impl ChildRule {
    fn from_children(c: Children) -> Self {
        match c {
            Children::None => Self::None,
            Children::One => Self::One,
            Children::Stack(_) => Self::Many,
            Children::Flex => Self::Flex,
            Children::Tabs => Self::Tabs,
            Children::Menu => Self::Menu,
            Children::ContextMenu => Self::ContextMenu,
            Children::Menus => Self::Menus,
            Children::Grid => Self::Grid,
            Children::Layers => Self::Layers,
            Children::Two => Self::Two,
            Children::Table => Self::Table,
            Children::Accordion => Self::Accordion,
            Children::Tree => Self::Tree,
            Children::Sidebar => Self::Sidebar,
            Children::Descriptions => Self::Descriptions,
            Children::HoverCard => Self::HoverCard,
            Children::Pie => Self::Pie,
        }
    }
}

/// Specification of a single widget or box property.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct PropInfo {
    /// Property name in `.lipos` (snake_case).
    pub name: &'static str,
    /// Expected kind of value.
    pub kind: PropKind,
    /// Whether this property must be specified when constructing the element.
    pub required: bool,
}

impl PropInfo {
    fn from_spec(spec: &PropSpec) -> Self {
        Self {
            name: spec.name,
            kind: PropKind::from_slot(spec.slot),
            required: matches!(spec.call, Call::Arg(None)),
        }
    }
}

/// Specification of a widget event handler (`name(params) => { ... }`).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct HandlerInfo {
    /// Handler name in `.lipos` (e.g. `clicked`, `edited`).
    pub name: &'static str,
    /// Parameter value kinds passed to the handler.
    pub params: Vec<ValueKind>,
    /// Whether the handler may return `bool` (e.g. `KeyArea.key_pressed`).
    pub returns_bool: bool,
}

impl HandlerInfo {
    fn from_spec(spec: &HandlerSpec) -> Self {
        Self {
            name: spec.name,
            params: spec
                .params
                .iter()
                .map(|k| ValueKind::from_kind(*k))
                .collect(),
            returns_bool: spec.ret.is_some(),
        }
    }
}

/// Member exposed on a named widget (`Element as id` → `id.member`).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct MemberInfo {
    /// Member name (e.g. `text`, `value`, `has_hover`).
    pub name: &'static str,
    /// Value kind of the member.
    pub kind: ValueKind,
    /// `true` when the widget owns writes and handlers cannot assign it (`has_hover`).
    pub read_only: bool,
}

/// Complete catalog entry for one built-in `.lipos` widget.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct WidgetInfo {
    /// Element name in `.lipos` (e.g. `Button`, `TextEdit`).
    pub name: &'static str,
    /// Widget-specific properties.
    pub properties: Vec<PropInfo>,
    /// Supported event handlers.
    pub handlers: Vec<HandlerInfo>,
    /// Child element rule.
    pub children: ChildRule,
    /// Members accessible via `as id` (`id.member`).
    pub members: Vec<MemberInfo>,
    /// Whether `id.focus();` is supported on a named instance of this widget.
    pub focusable: bool,
}

impl WidgetInfo {
    fn from_widget(w: &Widget) -> Self {
        let mut members = Vec::new();
        for p in w.props {
            if exposed(p.slot).is_some() {
                let (kind, read_only) = match p.slot {
                    Slot::Bound(k) => (ValueKind::from_kind(k), false),
                    Slot::Out(k) => (ValueKind::from_kind(k), true),
                    Slot::Index => (ValueKind::Int, false),
                    _ => continue,
                };
                members.push(MemberInfo {
                    name: p.name,
                    kind,
                    read_only,
                });
            }
        }
        Self {
            name: w.name,
            properties: w.props.iter().map(PropInfo::from_spec).collect(),
            handlers: w.handlers.iter().map(HandlerInfo::from_spec).collect(),
            children: ChildRule::from_children(w.children),
            members,
            focusable: FOCUSABLE.contains(&w.name),
        }
    }
}

/// Catalog entry for a structured child sub-element (e.g. `Tab`, `TableColumn`, `PopupWindow`).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct SubElementInfo {
    /// Element name in `.lipos`.
    pub name: &'static str,
    /// Parent element(s) where this sub-element belongs.
    pub parent: &'static str,
    /// Accepted properties.
    pub properties: Vec<PropInfo>,
    /// Whether it takes child UI nodes.
    pub takes_children: bool,
    /// Whether it must be named with `as id` (`PopupWindow`).
    pub requires_alias: bool,
}

/// Metadata for a built-in `.lipos` expression function.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct BuiltinFnInfo {
    /// Function name.
    pub name: &'static str,
    /// Human-readable signature.
    pub signature: &'static str,
    /// Concise description for hover/completion.
    pub description: &'static str,
}

const BUILTIN_FUNCTIONS: &[BuiltinFnInfo] = &[
    BuiltinFnInfo {
        name: "min",
        signature: "min(a: number, b: number) -> number",
        description: "Returns the smaller of two numbers (`int` or `float`).",
    },
    BuiltinFnInfo {
        name: "max",
        signature: "max(a: number, b: number) -> number",
        description: "Returns the larger of two numbers (`int` or `float`).",
    },
    BuiltinFnInfo {
        name: "abs",
        signature: "abs(x: number) -> number",
        description: "Returns the absolute value of a number.",
    },
    BuiltinFnInfo {
        name: "clamp",
        signature: "clamp(x: number, lo: number, hi: number) -> number",
        description: "Clamps `x` between `lo` and `hi`.",
    },
    BuiltinFnInfo {
        name: "round",
        signature: "round(x: float) -> int",
        description: "Rounds a number to the nearest `int`.",
    },
    BuiltinFnInfo {
        name: "floor",
        signature: "floor(x: float) -> int",
        description: "Rounds a number down to an `int`.",
    },
    BuiltinFnInfo {
        name: "ceil",
        signature: "ceil(x: float) -> int",
        description: "Rounds a number up to an `int`.",
    },
    BuiltinFnInfo {
        name: "linear_gradient",
        signature: "linear_gradient(angle: float, c1: color, c2: color, ..) -> brush",
        description: "Creates a linear gradient brush at `angle` degrees (0° bottom-up, 90° left-to-right).",
    },
    BuiltinFnInfo {
        name: "image_url",
        signature: "image_url(path: string) -> asset",
        description: "Embeds a PNG, JPEG, or SVG file relative to this `.lipos` file (used on `Image.source` / `Svg.source`).",
    },
];

const BUILTIN_TYPES: &[&str] = &[
    "int", "float", "length", "duration", "string", "bool", "color", "brush", "Date", "Time",
    "KeyEvent",
];

const EASINGS: &[&str] = &["linear", "ease_in", "ease_out", "ease_in_out"];

/// Every built-in widget defined in the compiler's widget table.
pub fn widgets() -> Vec<WidgetInfo> {
    WIDGETS.iter().map(WidgetInfo::from_widget).collect()
}

/// Looks up one built-in widget by name.
pub fn find_widget(name: &str) -> Option<WidgetInfo> {
    widgets::find(name).map(WidgetInfo::from_widget)
}

/// Every structured child sub-element (`Tab`, `TableColumn`, `PopupWindow`, etc.).
pub fn sub_elements() -> Vec<SubElementInfo> {
    let icon_names: Vec<&'static str> = LINE_ICONS.iter().map(|(kw, _)| *kw).collect();
    vec![
        SubElementInfo {
            name: "Tab",
            parent: "TabWidget",
            properties: vec![PropInfo {
                name: "title",
                kind: PropKind::Value(ValueKind::Str),
                required: true,
            }],
            takes_children: true,
            requires_alias: false,
        },
        SubElementInfo {
            name: "TableColumn",
            parent: "TableView",
            properties: vec![
                PropInfo {
                    name: "title",
                    kind: PropKind::Fixed(ValueKind::Str),
                    required: true,
                },
                PropInfo {
                    name: "field",
                    kind: PropKind::Fixed(ValueKind::Str),
                    required: true,
                },
                PropInfo {
                    name: "width",
                    kind: PropKind::Fixed(ValueKind::Float),
                    required: false,
                },
            ],
            takes_children: false,
            requires_alias: false,
        },
        SubElementInfo {
            name: "AccordionItem",
            parent: "Accordion",
            properties: vec![PropInfo {
                name: "title",
                kind: PropKind::Value(ValueKind::Str),
                required: true,
            }],
            takes_children: true,
            requires_alias: false,
        },
        SubElementInfo {
            name: "TreeItem",
            parent: "TreeView / TreeItem",
            properties: vec![
                PropInfo {
                    name: "label",
                    kind: PropKind::Fixed(ValueKind::Str),
                    required: true,
                },
                PropInfo {
                    name: "icon",
                    kind: PropKind::Enum(icon_names.clone()),
                    required: false,
                },
                PropInfo {
                    name: "expanded",
                    kind: PropKind::Fixed(ValueKind::Bool),
                    required: false,
                },
            ],
            takes_children: true,
            requires_alias: false,
        },
        SubElementInfo {
            name: "SidebarItem",
            parent: "Sidebar",
            properties: vec![
                PropInfo {
                    name: "label",
                    kind: PropKind::Fixed(ValueKind::Str),
                    required: true,
                },
                PropInfo {
                    name: "icon",
                    kind: PropKind::Enum(icon_names),
                    required: false,
                },
                PropInfo {
                    name: "badge",
                    kind: PropKind::Value(ValueKind::Str),
                    required: false,
                },
            ],
            takes_children: false,
            requires_alias: false,
        },
        SubElementInfo {
            name: "DescriptionItem",
            parent: "DescriptionList",
            properties: vec![PropInfo {
                name: "label",
                kind: PropKind::Value(ValueKind::Str),
                required: true,
            }],
            takes_children: true,
            requires_alias: false,
        },
        SubElementInfo {
            name: "PieSlice",
            parent: "PieChart",
            properties: vec![
                PropInfo {
                    name: "label",
                    kind: PropKind::Value(ValueKind::Str),
                    required: true,
                },
                PropInfo {
                    name: "value",
                    kind: PropKind::Value(ValueKind::Float),
                    required: true,
                },
                PropInfo {
                    name: "color",
                    kind: PropKind::Fixed(ValueKind::Color),
                    required: false,
                },
            ],
            takes_children: false,
            requires_alias: false,
        },
        SubElementInfo {
            name: "PopupWindow",
            parent: "any element",
            properties: Vec::new(),
            takes_children: true,
            requires_alias: true,
        },
        SubElementInfo {
            name: "MenuSeparator",
            parent: "Menu",
            properties: Vec::new(),
            takes_children: false,
            requires_alias: false,
        },
    ]
}

/// Looks up one structured sub-element by name.
pub fn find_sub_element(name: &str) -> Option<SubElementInfo> {
    sub_elements().into_iter().find(|s| s.name == name)
}

/// Universal box/decoration properties accepted by every element.
pub fn box_properties() -> Vec<PropInfo> {
    DECORATION.iter().map(PropInfo::from_spec).collect()
}

/// Flex child properties accepted inside `FlexRow`, `FlexColumn`, and `Toolbar`.
pub fn flex_child_properties() -> Vec<PropInfo> {
    FLEX_CHILD.iter().map(PropInfo::from_spec).collect()
}

/// Built-in `.lipos` expression functions.
pub fn builtin_functions() -> &'static [BuiltinFnInfo] {
    BUILTIN_FUNCTIONS
}

/// Built-in `.lipos` type names.
pub fn builtin_types() -> &'static [&'static str] {
    BUILTIN_TYPES
}

/// Built-in `LineIcon` keyword names accepted by `icon:` bindings.
pub fn line_icons() -> Vec<&'static str> {
    LINE_ICONS.iter().map(|(kw, _)| *kw).collect()
}

/// Built-in easing keyword names accepted inside `animate { easing: ..; }`.
pub fn easing_names() -> &'static [&'static str] {
    EASINGS
}

/// Returns the `.lipos` replacement name for a familiar Slint/Qt spelling, if any.
pub fn rename_hint(name: &str) -> Option<&'static str> {
    widgets::rename_hint(name)
}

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

// ── Internal AST & symbol walker ──────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum TopDefKey {
    /// `(file_path, name)` for top-level types and components.
    Item(Option<PathBuf>, String),
    /// `(file_path, comp_name, member_name)` for component pub props / callbacks / pub fns.
    CompMember(Option<PathBuf>, String, String),
    /// `(file_path, type_name, member_name)` for struct fields / enum variants.
    TypeMember(Option<PathBuf>, String, String),
}

#[derive(Debug, Clone)]
struct TopDefEntry {
    kind: SymbolKind,
    target: DefTarget,
    detail: String,
}

fn collect_top_defs(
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
                    },
                );
            }
        }
    }
}

fn build_file_analysis(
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

    fn walk_nodes(&mut self, nodes: &[Node], in_flex: bool, in_grid_row: bool) -> Vec<ElementInfo> {
        let mut out = Vec::new();
        for node in nodes {
            match node {
                Node::Element(el) => out.push(self.walk_element(el, in_flex, in_grid_row)),
                Node::If(i) => {
                    self.walk_expr(&i.cond);
                    self.collect_aliases_in_scope(&i.then);
                    out.extend(self.walk_nodes(&i.then, in_flex, false));
                    self.aliases.pop();
                    if let Some(alt) = &i.otherwise {
                        self.collect_aliases_in_scope(alt);
                        out.extend(self.walk_nodes(alt, in_flex, false));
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
                    out.extend(self.walk_nodes(&f.body, in_flex, false));
                    self.aliases.pop();
                    self.locals.pop();
                }
                Node::Slot(_) => {}
            }
        }
        out
    }

    fn walk_element(&mut self, el: &Element, in_flex: bool, in_grid_row: bool) -> ElementInfo {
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
        let child_in_grid_row = el.name.text == "Row";
        let is_popup = el.name.text == "PopupWindow";
        if is_popup {
            self.collect_aliases_in_scope(&el.children);
        }
        let children = self.walk_nodes(&el.children, child_in_flex, child_in_grid_row);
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
                    if let Some(b) = self.resolve_value(&root.text).cloned() {
                        self.symbols.push(SymbolOccurrence {
                            name: root.text.clone(),
                            span: root.span.clone(),
                            kind: b.kind,
                            is_definition: false,
                            target: Some(b.target),
                            detail: Some(b.detail),
                        });
                        if let Some(next) = target.path.get(1) {
                            self.record_member_ref(b.ty_name.as_deref(), next);
                        }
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

    let elements = walker.walk_nodes(&comp.body, false, false);
    walker.aliases.pop();

    ComponentInfo {
        name: comp.name.text.clone(),
        name_span: comp.name.span.clone(),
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
