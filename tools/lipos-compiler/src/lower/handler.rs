// SPDX-License-Identifier: MIT OR Apache-2.0
//! Handlers (`clicked => { count += 1; }`) → `move` closures for the builder's
//! callback, capturing clones of the signals and handles they touch. Action
//! functions share the statement lowering.

use super::emit::{block, call};
use super::expr::Mode;
use super::ty::Ty;
use super::widgets::{Args, Widget};
use super::{Conv, Lower, Named};
use crate::syntax::ast::{AssignOp, Element, Handler, Span, Stmt, Target};

impl Lower<'_> {
    /// The `.on_x(closure)` calls for a widget element's handlers.
    pub fn handlers(&mut self, el: &Element, widget: &Widget) -> Vec<String> {
        let mut calls = Vec::new();
        for (i, h) in el.handlers.iter().enumerate() {
            let name = h.name.text.as_str();
            if el.handlers[..i].iter().any(|o| o.name.text == name) {
                self.error(
                    h.name.span.clone(),
                    format!("handler `{name}` is set twice"),
                );
                continue;
            }
            let Some(spec) = widget.handlers.iter().find(|s| s.name == name) else {
                let known: Vec<&str> = widget.handlers.iter().map(|s| s.name).collect();
                let hint = if known.is_empty() {
                    format!("{} has no handlers", widget.name)
                } else {
                    format!("it has {}", known.join(", "))
                };
                self.error(
                    h.name.span.clone(),
                    format!("{} has no handler `{name}`; {hint}", widget.name),
                );
                continue;
            };
            let params: Vec<Ty> = spec.params.iter().map(|k| k.ty()).collect();
            if let Some(closure) = self.closure(h, &params, spec.args, None) {
                calls.push(call(&format!(".{}", spec.method), &[closure]));
            }
        }
        calls
    }

    /// A handler's closure: `params` are the types it is called with, `ret`
    /// the type its final `return` gives (a component callback's result).
    pub(super) fn closure(
        &mut self,
        h: &Handler,
        params: &[Ty],
        args: Args,
        ret: Option<&Ty>,
    ) -> Option<String> {
        let names: Vec<String> = match &h.params {
            None => Vec::new(),
            Some(given) if given.len() == params.len() => {
                given.iter().map(|p| p.text.clone()).collect()
            }
            Some(_) => {
                self.error(
                    h.name.span.clone(),
                    format!("`{}` takes {} parameter(s)", h.name.text, params.len()),
                );
                return None;
            }
        };
        let scope = self.locals.len();
        if let Some(given) = &h.params {
            for (p, ty) in given.iter().zip(params) {
                self.push_local(p, ty.clone(), false);
            }
        }
        let mut captures: Vec<String> = Vec::new();
        let lines = self.body(&h.body, ret, &h.name.span, &mut captures);
        self.locals.truncate(scope);

        let (pattern, prelude) = closure_params(args, params, &names);
        Some(capturing(
            &captures,
            format!("move |{pattern}| {}", tail(prelude, lines)),
        ))
    }

    /// Statements in order; with `ret`, the last one must be `return e;` and
    /// becomes the tail expression.
    pub(super) fn body(
        &mut self,
        stmts: &[Stmt],
        ret: Option<&Ty>,
        at: &Span,
        captures: &mut Vec<String>,
    ) -> Vec<String> {
        let mut lines = Vec::new();
        for (i, stmt) in stmts.iter().enumerate() {
            let line = match stmt {
                Stmt::Return(value) => match ret {
                    None => {
                        self.error(
                            value.span.clone(),
                            "`return` gives a component callback its result; this code \
                             returns nothing",
                        );
                        None
                    }
                    Some(_) if i + 1 != stmts.len() => {
                        self.error(
                            value.span.clone(),
                            "`return` ends the handler: it must be the last statement",
                        );
                        None
                    }
                    Some(ty) => self.returned(value, ty, captures),
                },
                Stmt::Call(e) => self.call_stmt(e, captures),
                Stmt::Rust(span) => Some(self.rust_stmt(span, captures)),
                Stmt::Assign { target, op, value } => self.assign(target, *op, value, captures),
            };
            lines.extend(line);
        }
        if let Some(ty) = ret {
            if !stmts.iter().any(|s| matches!(s, Stmt::Return(_))) {
                self.error(
                    at.clone(),
                    format!("this handler must end with `return value;` giving {ty}"),
                );
            }
        }
        lines
    }

    fn returned(
        &mut self,
        value: &crate::syntax::ast::Expr,
        ty: &Ty,
        captures: &mut Vec<String>,
    ) -> Option<String> {
        let l = self.expr(value, Mode::Handler)?;
        let code = self.coerce(&l, ty, &value.span)?;
        add_captures(captures, &l);
        Some(if *ty == Ty::Str && !l.owned {
            format!("String::from({code})")
        } else {
            code
        })
    }

    fn rust_stmt(&mut self, span: &Span, captures: &mut Vec<String>) -> String {
        let text = self.src[span.clone()].trim();
        for word in text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) {
            let is_loop = self.local(word).is_some_and(|l| l.is_loop);
            let held = self.local(word).is_none()
                && (self.props.iter().any(|p| p.var == word)
                    || self.callback(word).is_some()
                    || self.func(word).is_some()
                    || matches!(self.named(word), Some(Named::Component(_))));
            if (is_loop || held) && !captures.iter().any(|c| c == word) {
                captures.push(word.to_string());
            }
        }
        format!("{{ {text} }}")
    }

    fn assign(
        &mut self,
        target: &Target,
        op: AssignOp,
        value: &crate::syntax::ast::Expr,
        captures: &mut Vec<String>,
    ) -> Option<String> {
        let key = match &target.object {
            None => target.name.text.clone(),
            Some(o) => format!("{}.{}", o.text, target.name.text),
        };
        let found = self
            .prop(&key)
            .filter(|_| target.object.is_some() || self.local(&key).is_none())
            .map(|p| (p.var.clone(), p.ty.clone(), p.conv));
        let Some((var, ty, conv)) = found else {
            let message = match &target.object {
                Some(o) => self.member_error(o, &target.name.text),
                None => format!(
                    "`{key}` is not a property; only properties and members of named \
                     elements can be assigned"
                ),
            };
            self.error(target.span.clone(), message);
            return None;
        };
        if op != AssignOp::Set && (!ty.is_numeric() || conv == Conv::Index) {
            self.error(
                target.span.clone(),
                format!("`{key}` is {ty}; `+=` and `-=` take numbers"),
            );
            return None;
        }
        let l = self.expr(value, Mode::Handler)?;
        if l.rust && !l.props.is_empty() {
            self.error(
                value.span.clone(),
                "a `rust { .. }` value cannot also read properties",
            );
            return None;
        }
        let mut code = self.coerce(&l, &ty, &value.span)?;
        if ty == Ty::Str && !l.owned {
            code = format!("String::from({code})");
        }
        if conv == Conv::Index {
            code = format!("usize::try_from({code}).ok()");
        }
        if !captures.contains(&var) {
            captures.push(var.clone());
        }
        add_captures(captures, &l);
        // A value read from a signal is computed before the write borrows it.
        let reads = !l.props.is_empty();
        Some(match op {
            AssignOp::Set if reads => {
                format!("{{\n    let value = {code};\n    {var}.set(value);\n}}")
            }
            AssignOp::Set => format!("{var}.set({code});"),
            AssignOp::Add | AssignOp::Sub => {
                let sym = if op == AssignOp::Add { "+=" } else { "-=" };
                if reads {
                    format!(
                        "{{\n    let delta = {code};\n    {var}.update(|n| *n {sym} delta);\n}}"
                    )
                } else {
                    format!("{var}.update(|n| *n {sym} {code});")
                }
            }
        })
    }
}

/// Adds what code `l` reads or calls to a closure's captures.
pub(super) fn add_captures(captures: &mut Vec<String>, l: &super::expr::Lowered) {
    for name in l.props.iter().chain(&l.loops).chain(&l.captures) {
        if !captures.contains(name) {
            captures.push(name.clone());
        }
    }
}

/// `{ let a = a.clone(); closure }`, or the closure alone.
pub(super) fn capturing(captures: &[String], closure: String) -> String {
    if captures.is_empty() {
        return closure;
    }
    let mut outer: Vec<String> = captures
        .iter()
        .map(|c| format!("let {c} = {c}.clone();"))
        .collect();
    outer.push(closure);
    block(&outer)
}

/// A closure body: one expression, or a block.
pub(super) fn tail(prelude: Vec<String>, lines: Vec<String>) -> String {
    match (prelude.is_empty(), lines.as_slice()) {
        (true, [one]) => one.trim_end_matches(';').to_string(),
        _ => block(&[prelude, lines].concat()),
    }
}

/// The closure's parameter pattern, and the lines turning the builder's
/// arguments into the handler's parameters.
pub(super) fn closure_params(args: Args, params: &[Ty], names: &[String]) -> (String, Vec<String>) {
    let unnamed = || vec!["_"; params.len()].join(", ");
    match (args, names) {
        (_, []) => (unnamed(), Vec::new()),
        (Args::Direct, names) => (names.join(", "), Vec::new()),
        // Text arrives owned (`String`); the handler reads it as `&str`.
        (Args::Owned, names) => {
            let prelude = names
                .iter()
                .zip(params)
                .filter(|(_, ty)| **ty == Ty::Str)
                .map(|(n, _)| format!("let {n} = {n}.as_str();"))
                .collect();
            (names.join(", "), prelude)
        }
        (Args::Index, [index]) => (
            index.clone(),
            vec![format!("let {index} = {index} as i32;")],
        ),
        (Args::Point, [x, y]) => (
            "__lps_point".into(),
            vec![format!("let ({x}, {y}) = (__lps_point.x, __lps_point.y);")],
        ),
        _ => (unnamed(), Vec::new()),
    }
}
