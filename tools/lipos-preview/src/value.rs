// SPDX-License-Identifier: MIT OR Apache-2.0
//! Dynamic runtime value representation for live `.lipos` preview evaluation.

use std::collections::{BTreeMap, HashMap};

use lipos::date::{Date, Time};
use lipos::render::{Color, Paint};
use lipos_compiler::preview_ast::{TypeDecl, TypeKind};

/// Dynamic value held by `.lipos` component properties and expressions during preview.
#[derive(Clone, Debug, PartialEq)]
pub enum PreviewValue {
    /// `.lipos` `int` / `duration` (`i32`).
    Int(i32),
    /// `.lipos` `float` / `length` (`f32`).
    Float(f32),
    /// `.lipos` `string`.
    Str(String),
    /// `.lipos` `bool`.
    Bool(bool),
    /// `.lipos` `color`.
    Color(Color),
    /// `.lipos` `brush` (solid color or gradient).
    Brush(Paint),
    /// Built-in `Date`.
    Date(Date),
    /// Built-in `Time`.
    Time(Time),
    /// List `[T]`.
    List(Vec<PreviewValue>),
    /// Struct value `Name { field: val }`.
    Struct(String, BTreeMap<String, PreviewValue>),
    /// Enum variant `Enum.Variant`.
    Enum(String, String),
}

impl PreviewValue {
    /// Default value for a `.lipos` type spelling (`"int"`, `"[string]"`, etc.).
    pub fn default_for_type(ty: &str) -> Self {
        Self::default_for_type_with(ty, &HashMap::new())
    }

    /// Default value for a `.lipos` type spelling, resolving declared `struct` and `enum` types.
    pub(crate) fn default_for_type_with(ty: &str, types: &HashMap<String, TypeDecl>) -> Self {
        Self::default_for_type_depth(ty, types, 0)
    }

    fn default_for_type_depth(ty: &str, types: &HashMap<String, TypeDecl>, depth: usize) -> Self {
        let t = ty.trim();
        if t.starts_with('[') && t.ends_with(']') {
            return Self::List(Vec::new());
        }
        match t {
            "int" | "duration" => Self::Int(0),
            "float" | "length" => Self::Float(0.0),
            "string" => Self::Str(String::new()),
            "bool" => Self::Bool(false),
            "color" => Self::Color(Color::TRANSPARENT),
            "brush" => Self::Brush(Paint::Solid(Color::TRANSPARENT)),
            "Date" => Self::Date(Date::new(2026, 1, 1).unwrap_or(Date {
                year: 2026,
                month: 1,
                day: 1,
            })),
            "Time" => Self::Time(Time::new(9, 0).unwrap_or(Time { hour: 9, minute: 0 })),
            other => {
                if depth < 8 {
                    if let Some(decl) = types.get(other) {
                        match &decl.kind {
                            TypeKind::Enum(variants) => {
                                let first =
                                    variants.first().map(|v| v.text.clone()).unwrap_or_default();
                                return Self::Enum(other.to_string(), first);
                            }
                            TypeKind::Struct(fields) => {
                                let mut map = BTreeMap::new();
                                for f in fields {
                                    map.insert(
                                        f.name.text.clone(),
                                        Self::default_for_type_depth(&f.ty.text, types, depth + 1),
                                    );
                                }
                                return Self::Struct(other.to_string(), map);
                            }
                            TypeKind::Opaque => {}
                        }
                    }
                }
                Self::Struct(other.to_string(), BTreeMap::new())
            }
        }
    }

    /// Coerce to `i32`.
    pub fn as_int(&self) -> i32 {
        match self {
            Self::Int(v) => *v,
            Self::Float(v) => *v as i32,
            Self::Bool(b) => i32::from(*b),
            Self::Str(s) => s.trim().parse().unwrap_or(0),
            _ => 0,
        }
    }

    /// Coerce to `f32`.
    pub fn as_float(&self) -> f32 {
        match self {
            Self::Float(v) => *v,
            Self::Int(v) => *v as f32,
            Self::Bool(b) => {
                if *b {
                    1.0
                } else {
                    0.0
                }
            }
            Self::Str(s) => s.trim().parse().unwrap_or(0.0),
            _ => 0.0,
        }
    }

    /// Coerce to `bool`.
    pub fn as_bool(&self) -> bool {
        match self {
            Self::Bool(b) => *b,
            Self::Int(v) => *v != 0,
            Self::Float(v) => *v != 0.0,
            Self::Str(s) => !s.is_empty() && s != "false",
            Self::List(xs) => !xs.is_empty(),
            _ => false,
        }
    }

    /// Coerce to `String` (matches `.lipos` interpolation display).
    pub fn as_str(&self) -> String {
        match self {
            Self::Str(s) => s.clone(),
            Self::Int(v) => v.to_string(),
            Self::Float(v) => {
                if v.fract() == 0.0 {
                    format!("{}", *v as i64)
                } else {
                    format!("{v}")
                }
            }
            Self::Bool(b) => b.to_string(),
            Self::Color(c) => format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b()),
            Self::Brush(_) => String::from("<brush>"),
            Self::Date(d) => format!("{:04}-{:02}-{:02}", d.year, d.month, d.day),
            Self::Time(t) => format!("{:02}:{:02}", t.hour, t.minute),
            Self::List(xs) => format!("[{} items]", xs.len()),
            Self::Struct(name, _) => name.clone(),
            Self::Enum(_, variant) => variant.clone(),
        }
    }

    /// Coerce to `Color`.
    pub fn as_color(&self) -> Color {
        match self {
            Self::Color(c) => *c,
            Self::Brush(Paint::Solid(c)) => *c,
            _ => Color::TRANSPARENT,
        }
    }

    /// Coerce to `Paint`.
    pub fn as_paint(&self) -> Paint {
        match self {
            Self::Brush(p) => p.clone(),
            Self::Color(c) => Paint::Solid(*c),
            _ => Paint::Solid(Color::TRANSPARENT),
        }
    }

    /// Coerce to `Vec<String>`.
    pub fn as_str_list(&self) -> Vec<String> {
        match self {
            Self::List(xs) => xs.iter().map(Self::as_str).collect(),
            _ => Vec::new(),
        }
    }

    /// Coerce to `Vec<f32>`.
    pub fn as_float_list(&self) -> Vec<f32> {
        match self {
            Self::List(xs) => xs.iter().map(Self::as_float).collect(),
            _ => Vec::new(),
        }
    }

    /// Coerce to `Date`.
    pub fn as_date(&self) -> Date {
        match self {
            Self::Date(d) => *d,
            _ => Date::new(2026, 1, 1).unwrap_or(Date {
                year: 2026,
                month: 1,
                day: 1,
            }),
        }
    }

    /// Coerce to `Time`.
    pub fn as_time(&self) -> Time {
        match self {
            Self::Time(t) => *t,
            _ => Time::new(9, 0).unwrap_or(Time { hour: 9, minute: 0 }),
        }
    }
}
