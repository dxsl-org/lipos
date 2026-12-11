// SPDX-License-Identifier: MIT OR Apache-2.0
//! Assignment statements: a property, a member of a named element, or a
//! field inside either (`me.name = "Bob";`).

use super::expr::Mode;
use super::handler::add_captures;
use super::ty::Ty;
use super::{Conv, Lower};
use crate::syntax::ast::{AssignOp, Expr, Target};

impl Lower<'_> {
    pub(super) fn assign(
        &mut self,
        target: &Target,
        op: AssignOp,
        value: &Expr,
        captures: &mut Vec<String>,
    ) -> Option<String> {
        let path = &target.path;
        // `input.text` (a member), else `count` (a property), then fields.
        let member = (path.len() >= 2)
            .then(|| format!("{}.{}", path[0].text, path[1].text))
            .filter(|k| self.prop(k).is_some());
        let (key, fields) = match member {
            Some(k) => (k, &path[2..]),
            None => (path[0].text.clone(), &path[1..]),
        };
        let found = self
            .prop(&key)
            .filter(|_| key.contains('.') || self.local(&key).is_none())
            .map(|p| (p.var.clone(), p.ty.clone(), p.conv));
        let Some((var, mut ty, conv)) = found else {
            let message = match path.as_slice() {
                [o, m, ..] if self.named(&o.text).is_some() || self.prop(&o.text).is_none() => {
                    self.member_error(o, &m.text)
                }
                _ => format!(
                    "`{key}` is not a property; only properties, members of named elements \
                     and their fields can be assigned"
                ),
            };
            self.error(target.span.clone(), message);
            return None;
        };
        let mut place = String::from("v");
        for f in fields {
            let Some(fty) = self
                .types
                .fields(&ty)
                .and_then(|fs| fs.iter().find(|(n, _)| *n == f.text))
                .map(|(_, t)| t.clone())
            else {
                let message = match &ty {
                    Ty::Struct(_) => format!("{ty} has no field `{}`", f.text),
                    other => format!("{other} has no fields"),
                };
                self.error(f.span.clone(), message);
                return None;
            };
            place = format!("{place}.{}", f.text);
            ty = fty;
        }
        let what = path
            .iter()
            .map(|n| n.text.as_str())
            .collect::<Vec<_>>()
            .join(".");
        if op != AssignOp::Set && (!ty.is_numeric() || conv == Conv::Index) {
            self.error(
                target.span.clone(),
                format!("`{what}` is {ty}; `+=` and `-=` take numbers"),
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
        let sym = match op {
            AssignOp::Set => "=",
            AssignOp::Add => "+=",
            AssignOp::Sub => "-=",
        };
        let write = |value: &str| match (op, fields.is_empty()) {
            (AssignOp::Set, true) => format!("{var}.set({value});"),
            (_, true) => format!("{var}.update(|n| *n {sym} {value});"),
            (_, false) => format!("{var}.update(|v| {place} {sym} {value});"),
        };
        Some(if reads {
            let name = if op == AssignOp::Set {
                "value"
            } else {
                "delta"
            };
            format!("{{\n    let {name} = {code};\n    {}\n}}", write(name))
        } else {
            write(&code)
        })
    }
}
