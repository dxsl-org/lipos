// SPDX-License-Identifier: MIT OR Apache-2.0
//! Static `.lipos` widget, sub-element, box/flex property, and built-in catalog.

use std::fmt;

use crate::lower::brush::DECORATION;
use crate::lower::focus::FOCUSABLE;
use crate::lower::slot::exposed;
use crate::lower::widget_table::{LINE_ICONS, WIDGETS};
use crate::lower::widgets::{
    self, Asset, Call, Children, HandlerSpec, Kind, PropSpec, Slot, Widget, FLEX_CHILD,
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
    pub(super) fn from_kind(k: Kind) -> Self {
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
    pub(super) fn from_slot(slot: Slot) -> Self {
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

pub(super) const BUILTIN_FUNCTIONS: &[BuiltinFnInfo] = &[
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

pub(super) const BUILTIN_TYPES: &[&str] = &[
    "int", "float", "length", "duration", "string", "bool", "color", "brush", "Date", "Time",
    "KeyEvent",
];

pub(super) const EASINGS: &[&str] = &["linear", "ease_in", "ease_out", "ease_in_out"];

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
