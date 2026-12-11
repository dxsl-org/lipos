// SPDX-License-Identifier: MIT OR Apache-2.0
//! Typed expressions → Rust expressions.
//!
//! Where a value is read decides what a property reference means:
//! - [`Mode::Fixed`]: the value is computed once while the tree is built;
//!   properties cannot be read (the value would not follow them).
//! - [`Mode::Reactive`]: the code is the body of a `map` closure whose
//!   parameters are the read properties' values (`&T`); the slot follows them.
//! - [`Mode::Handler`]: the code runs in an event handler and reads each
//!   property's current value.

use super::emit::{f32_lit, rust_str};
use super::ty::Ty;
use super::{Conv, Lower, Named};
use crate::syntax::ast::{Expr, ExprKind, Name, Span, StrPart};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Fixed,
    Reactive,
    Handler,
}

#[derive(Debug, Clone)]
pub(crate) struct Lowered {
    pub code: String,
    pub ty: Ty,
    /// Signals read (their Rust variables), in first-use order.
    pub props: Vec<String>,
    /// Loop variables read.
    pub loops: Vec<String>,
    /// Other handles a closure running this code must hold: callbacks,
    /// action functions, named components.
    pub captures: Vec<String>,
    /// An integer literal, which becomes a float literal where one is needed.
    pub int_literal: bool,
    /// Safe as an operand without parentheses.
    pub atomic: bool,
    /// A name `format!` can capture inline (`{count}`).
    pub inline: Option<String>,
    /// The expression is exactly this property (`count` / `self.count`).
    pub prop_ref: Option<String>,
    /// It holds a `rust { .. }` block.
    pub rust: bool,
    /// A string that is already a `String` (not a `&str`).
    pub owned: bool,
}

impl Lowered {
    pub(super) fn leaf(code: String, ty: Ty) -> Self {
        Self {
            code,
            ty,
            props: Vec::new(),
            loops: Vec::new(),
            captures: Vec::new(),
            int_literal: false,
            atomic: true,
            inline: None,
            prop_ref: None,
            rust: false,
            owned: false,
        }
    }

    /// The code, parenthesized unless it is atomic.
    pub fn operand(&self) -> String {
        if self.atomic {
            self.code.clone()
        } else {
            format!("({})", self.code)
        }
    }

    fn absorb(&mut self, other: &Lowered) {
        for p in &other.props {
            if !self.props.contains(p) {
                self.props.push(p.clone());
            }
        }
        for l in &other.loops {
            if !self.loops.contains(l) {
                self.loops.push(l.clone());
            }
        }
        for c in &other.captures {
            if !self.captures.contains(c) {
                self.captures.push(c.clone());
            }
        }
        self.rust |= other.rust;
    }

    pub(super) fn compound(code: String, ty: Ty, parts: &[&Lowered]) -> Self {
        let mut out = Self::leaf(code, ty);
        out.atomic = false;
        for p in parts {
            out.absorb(p);
        }
        out
    }
}

impl Lower<'_> {
    /// `e` computed once while building, as a value of `want`.
    pub fn fixed(&mut self, e: &Expr, want: &Ty) -> Option<String> {
        let l = self.expr(e, Mode::Fixed)?;
        self.coerce(&l, want, &e.span)
    }

    /// The code of `l` as a value of `want`: an int becomes a float where a
    /// float is expected; anything else must match.
    pub fn coerce(&mut self, l: &Lowered, want: &Ty, span: &Span) -> Option<String> {
        match (&l.ty, want) {
            (a, b) if a == b => Some(l.code.clone()),
            (Ty::Rust, _) | (_, Ty::Rust) => Some(l.code.clone()),
            (Ty::Int, Ty::Float) if l.int_literal => Some(format!("{}.0", l.code)),
            (Ty::Int, Ty::Float) => Some(format!("({} as f32)", l.operand())),
            (Ty::List(a), Ty::List(b)) if **a == Ty::Int && **b == Ty::Float => {
                Some(format!("{}.map(|v| v as f32)", l.code))
            }
            (have, _) => {
                self.error(span.clone(), format!("expected {want}, found {have}"));
                None
            }
        }
    }

    pub fn expr(&mut self, e: &Expr, mode: Mode) -> Option<Lowered> {
        let lit = |code: String, ty| Some(Lowered::leaf(code, ty));
        match &e.kind {
            ExprKind::Int(n) => {
                let mut l = Lowered::leaf(n.to_string(), Ty::Int);
                l.int_literal = true;
                Some(l)
            }
            ExprKind::Float(f) | ExprKind::Px(f) => lit(f32_lit(*f), Ty::Float),
            ExprKind::Bool(b) => lit(b.to_string(), Ty::Bool),
            ExprKind::Color([r, g, b, 255]) => lit(format!("Color::rgb({r}, {g}, {b})"), Ty::Color),
            ExprKind::Color([r, g, b, a]) => {
                lit(format!("Color::rgba({r}, {g}, {b}, {a})"), Ty::Color)
            }
            ExprKind::Str(parts) => self.string(parts, mode),
            ExprKind::Name(name) | ExprKind::SelfProp(name) => self.name(e, name, mode),
            ExprKind::Member(obj, member) => self.member(e, obj, member, mode),
            ExprKind::MethodCall(obj, f, args) => self.method_call(e, obj, f, args, mode),
            ExprKind::Path(_) => {
                self.error(
                    e.span.clone(),
                    "a Rust path names a function, where a widget expects one (`paint: \
                     draw::chart;`); for a Rust value write `rust { .. }`",
                );
                None
            }
            ExprKind::Call(name, args) => self.call(e, name, args, mode),
            ExprKind::Unary(op, inner) => self.unary(e, *op, inner, mode),
            ExprKind::Binary(a, op, b) => self.binary(e, a, *op, b, mode),
            ExprKind::Ternary(c, a, b) => self.ternary(c, a, b, mode),
            ExprKind::List(items) => self.list(items, mode),
            ExprKind::Rust(span) => {
                let mut l =
                    Lowered::leaf(format!("{{ {} }}", self.src[span.clone()].trim()), Ty::Rust);
                l.rust = true;
                Some(l)
            }
        }
    }

    fn name(&mut self, e: &Expr, name: &str, mode: Mode) -> Option<Lowered> {
        let self_prop = matches!(e.kind, ExprKind::SelfProp(_));
        if let Some(local) = self.local(name).filter(|_| !self_prop) {
            let mut l = Lowered::leaf(name.to_string(), local.ty.clone());
            l.inline = Some(name.to_string());
            if local.is_loop {
                l.loops.push(name.to_string());
            }
            return Some(l);
        }
        if self.prop(name).is_some() {
            return self.read_signal(e, name, mode);
        }
        let message = if self_prop {
            format!("this component has no property `{name}`")
        } else if self.named(name).is_some() {
            format!("`{name}` names an element; read one of its members (`{name}.text`)")
        } else if self.callback(name).is_some() {
            format!(
                "callback `{name}` is an event, not a value; raise it in a handler: `{name}(..)`"
            )
        } else if self.func(name).is_some() {
            format!("`{name}` is a function; call it: `{name}(..)`")
        } else if self.hidden.iter().any(|h| h == name) {
            format!("`{name}` is declared inside a `for` body or an `if` branch and is only visible there")
        } else {
            format!("unknown name `{name}`: not a property or variable")
        };
        self.error(e.span.clone(), message);
        None
    }

    /// `obj.member`: a member of a named element.
    fn member(&mut self, e: &Expr, obj: &Name, member: &Name, mode: Mode) -> Option<Lowered> {
        let key = format!("{}.{}", obj.text, member.text);
        if self.prop(&key).is_some() {
            return self.read_signal(e, &key, mode);
        }
        let message = self.member_error(obj, &member.text);
        self.error(e.span.clone(), message);
        None
    }

    /// Why `obj.member` names nothing.
    pub(super) fn member_error(&self, obj: &Name, member: &str) -> String {
        let o = obj.text.as_str();
        match self.named(o) {
            Some(Named::Widget(w)) => {
                let members: Vec<&str> = w
                    .props
                    .iter()
                    .filter(|p| super::slot::exposed(p.slot).is_some())
                    .map(|p| p.name)
                    .collect();
                if members.is_empty() {
                    format!("{} has no members to read or set", w.name)
                } else {
                    format!(
                        "{} has no member `{member}`; it has {}",
                        w.name,
                        members.join(", ")
                    )
                }
            }
            Some(Named::Component(c)) => {
                format!("`{member}` is not a `pub property` of component `{c}`")
            }
            None if self.hidden.iter().any(|h| h == o) => format!(
                "`{o}` is declared inside a `for` body or an `if` branch and is only visible there"
            ),
            None if self.prop(o).is_some() || self.local(o).is_some() => {
                format!("`{o}` is a value, not a named element; it has no members")
            }
            None if o == "root" => format!("the component itself is `self`: write `self.{member}`"),
            None => format!("unknown element name `{o}`; name an element with `Element as {o}`"),
        }
    }

    /// The signal `.lps` calls `key` (`count`, `input.text`), read in `mode`.
    fn read_signal(&mut self, e: &Expr, key: &str, mode: Mode) -> Option<Lowered> {
        let prop = self.prop(key)?;
        let (var, ty, conv) = (prop.var.clone(), prop.ty.clone(), prop.conv);
        let code = match (mode, conv, ty.is_copy()) {
            (Mode::Fixed, ..) => {
                self.error(
                    e.span.clone(),
                    format!(
                        "{} `{key}` cannot be read here: this value is set once, when the \
                         widget is built, and would not follow it",
                        if key.contains('.') {
                            "member"
                        } else {
                            "property"
                        }
                    ),
                );
                return None;
            }
            (Mode::Reactive, Conv::Index, _) => format!("{var}.map_or(-1, |i| i as i32)"),
            (Mode::Handler, Conv::Index, _) => format!("{var}.value().map_or(-1, |i| i as i32)"),
            (Mode::Reactive, _, true) => format!("*{var}"),
            (Mode::Reactive, _, false) => format!("{var}.as_str()"),
            (Mode::Handler, ..) => format!("{var}.value()"),
        };
        let mut l = Lowered::leaf(code, ty);
        l.owned = mode == Mode::Handler && l.ty == Ty::Str;
        l.props.push(var.clone());
        if conv == Conv::Plain {
            l.prop_ref = Some(var.clone());
            if mode == Mode::Reactive {
                l.inline = Some(var);
            }
        } else {
            l.atomic = false;
        }
        Some(l)
    }

    fn string(&mut self, parts: &[StrPart], mode: Mode) -> Option<Lowered> {
        if let [StrPart::Lit(s)] = parts {
            return Some(Lowered::leaf(rust_str(s), Ty::Str));
        }
        let mut format = String::new();
        let mut args = Vec::new();
        let mut pieces = Vec::new();
        for part in parts {
            match part {
                StrPart::Lit(s) => format.push_str(&s.replace('{', "{{").replace('}', "}}")),
                StrPart::Expr(e) => {
                    let l = self.expr(e, mode)?;
                    if !l.ty.is_display() {
                        self.error(e.span.clone(), format!("{} cannot be shown as text", l.ty));
                        return None;
                    }
                    match &l.inline {
                        Some(name) => format.push_str(&format!("{{{name}}}")),
                        None => {
                            format.push_str("{}");
                            args.push(l.code.clone());
                        }
                    }
                    pieces.push(l);
                }
            }
        }
        let mut call = vec![rust_str(&format)];
        call.extend(args);
        let code = format!("format!({})", call.join(", "));
        let refs: Vec<&Lowered> = pieces.iter().collect();
        let mut l = Lowered::compound(code, Ty::Str, &refs);
        l.atomic = true;
        l.owned = true;
        Some(l)
    }
}
