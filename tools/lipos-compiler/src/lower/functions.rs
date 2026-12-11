// SPDX-License-Identifier: MIT OR Apache-2.0
//! Functions and calls: pure functions (module items taking the signals they
//! read as trailing `&T` parameters), action functions (`Rc<dyn Fn>` locals of
//! `new()`), raising callbacks and calling a named component's `pub fn`s.

use super::component::{action_ty, param_ty};
use super::emit::block;
use super::expr::{Lowered, Mode};
use super::handler::{add_captures, capturing, closure_params, tail};
use super::ty::Ty;
use super::widgets::Args;
use super::{Lower, Named};
use crate::syntax::ast::{Expr, ExprKind, FnBody, Name};

/// A function's parameters and result (`None` for an action).
type Signature = (Vec<(String, Ty)>, Option<Ty>);

impl Lower<'_> {
    /// Lowers function `i` once, after the ones it uses.
    pub(super) fn function(&mut self, i: usize) {
        if self.funcs[i].ret.is_some() {
            self.ensure_pure(i);
        } else {
            self.ensure_action(i);
        }
    }

    /// Starts lowering function `i`; `false` if it is done or part of a cycle.
    fn enter(&mut self, i: usize, at: &Name) -> bool {
        let name = self.funcs[i].name.clone();
        if let Some(pos) = self.lowering.iter().position(|n| *n == name) {
            let mut cycle = self.lowering[pos..].to_vec();
            cycle.push(name.clone());
            self.error(
                at.span.clone(),
                format!("functions cannot call themselves: {}", cycle.join(" → ")),
            );
            self.funcs[i].done = true;
            return false;
        }
        if self.funcs[i].done {
            return false;
        }
        self.lowering.push(name);
        true
    }

    /// Pushes function `i`'s parameters as the only locals; returns the
    /// locals to restore.
    fn params_in_scope(&mut self, i: usize) -> Vec<super::Local> {
        let saved = std::mem::take(&mut self.locals);
        for p in &self.funcs[i].def.params {
            if let Some((_, ty)) = self.funcs[i].params.iter().find(|(n, _)| *n == p.name.text) {
                let ty = ty.clone();
                self.push_local(&p.name, ty, false);
            }
        }
        saved
    }

    /// The signals pure function `i` reads, lowering it first if needed.
    fn ensure_pure(&mut self, i: usize) -> Vec<String> {
        let def = self.funcs[i].def;
        if self.enter(i, &def.name) {
            let FnBody::Pure { expr, .. } = &def.body else {
                unreachable!("pure functions have an expression body")
            };
            let saved = self.params_in_scope(i);
            let ret = self.funcs[i].ret.clone().unwrap_or(Ty::Unit);
            let body = self.expr(expr, Mode::Reactive).and_then(|l| {
                let code = self.coerce(&l, &ret, &expr.span)?;
                let code = if ret == Ty::Str && !l.owned {
                    format!("String::from({code})")
                } else {
                    code
                };
                Some((code, l.props))
            });
            self.locals = saved;
            self.lowering.pop();
            let f = &mut self.funcs[i];
            f.done = true;
            if let Some((code, reads)) = body {
                let mut params: Vec<String> = f
                    .params
                    .iter()
                    .map(|(n, t)| format!("{n}: {}", param_ty(t)))
                    .collect();
                f.reads = Some(reads.clone());
                let name = f.name.clone();
                for var in &reads {
                    params.push(format!("{var}: &{}", self.var_ty(var)));
                }
                self.pure_items.push(format!(
                    "fn {name}({}) -> {} {}",
                    params.join(", "),
                    ret.rust(),
                    block(&[code])
                ));
            }
        }
        self.funcs[i].reads.clone().unwrap_or_default()
    }

    /// Lowers action function `i` into `let name: Rc<dyn Fn(..)> = ..;`.
    fn ensure_action(&mut self, i: usize) {
        let def = self.funcs[i].def;
        if !self.enter(i, &def.name) {
            return;
        }
        let FnBody::Action(stmts) = &def.body else {
            unreachable!("actions have a statement body")
        };
        let saved = self.params_in_scope(i);
        let mut captures = Vec::new();
        let lines = self.body(stmts, None, &def.name.span, &mut captures);
        self.locals = saved;
        self.lowering.pop();
        self.funcs[i].done = true;
        let f = &self.funcs[i];
        let names: Vec<String> = f.params.iter().map(|(n, _)| n.clone()).collect();
        let tys: Vec<Ty> = f.params.iter().map(|(_, t)| t.clone()).collect();
        let (pattern, prelude) = closure_params(Args::Owned, &tys, &names);
        let typed: Vec<String> = pattern
            .split(", ")
            .filter(|p| !p.is_empty())
            .zip(&tys)
            .map(|(p, t)| format!("{p}: {}", t.rust()))
            .collect();
        let closure = format!("move |{}| {}", typed.join(", "), tail(prelude, lines));
        let line = format!(
            "let {}: {} = Rc::new({});",
            f.name,
            action_ty(&f.params),
            capturing(&captures, closure)
        );
        self.action_lines.push(line);
    }

    /// `name(args)` that is not a built-in: a pure function or a callback.
    pub(super) fn user_call(
        &mut self,
        e: &Expr,
        name: &Name,
        args: &[Expr],
        mode: Mode,
    ) -> Option<Lowered> {
        if let Some(cb) = self.callback(&name.text) {
            let (params, ret) = (cb.params.clone(), cb.ret.clone().unwrap_or(Ty::Unit));
            if mode != Mode::Handler {
                self.error(
                    e.span.clone(),
                    format!(
                        "callback `{}` runs code outside the component; raise it in a handler \
                         or an action function, not in a value",
                        name.text
                    ),
                );
                return None;
            }
            let (codes, parts) = self.args(e, name, args, &params, mode, true)?;
            let tuple = match codes.as_slice() {
                [one] => format!("({one},)"),
                _ => format!("({})", codes.join(", ")),
            };
            let refs: Vec<&Lowered> = parts.iter().collect();
            let mut l = Lowered::compound(format!("{}.call({tuple})", name.text), ret, &refs);
            l.captures.push(name.text.clone());
            l.atomic = true;
            l.owned = l.ty == Ty::Str;
            return Some(l);
        }
        let Some(i) = self.func(&name.text) else {
            self.error(
                name.span.clone(),
                format!(
                    "unknown function `{}`; expressions call the component's functions and \
                     callbacks, min, max, abs and clamp (Rust goes in `rust {{ .. }}`)",
                    name.text
                ),
            );
            return None;
        };
        let Some(ret) = self.funcs[i].ret.clone() else {
            self.error(
                e.span.clone(),
                format!(
                    "`{}` changes state and gives no value; call it as a statement in a \
                     handler: `{}(..);`",
                    name.text, name.text
                ),
            );
            return None;
        };
        let params = self.funcs[i].params.clone();
        let reads = self.ensure_pure(i);
        if mode == Mode::Fixed && !reads.is_empty() {
            self.error(
                e.span.clone(),
                format!(
                    "`{}` reads properties, which cannot be read here: this value is set once",
                    name.text
                ),
            );
            return None;
        }
        let (mut codes, parts) = self.args(e, name, args, &params, mode, false)?;
        for var in &reads {
            codes.push(match mode {
                Mode::Handler => format!("&{var}.value()"),
                _ => var.clone(),
            });
        }
        let refs: Vec<&Lowered> = parts.iter().collect();
        let mut l = Lowered::compound(format!("{}({})", name.text, codes.join(", ")), ret, &refs);
        for var in reads {
            if !l.props.contains(&var) {
                l.props.push(var);
            }
        }
        l.atomic = true;
        l.owned = l.ty == Ty::Str;
        Some(l)
    }

    /// `obj.f(args)` in a value: a `pub fn` of a named component, read in a handler.
    pub(super) fn method_call(
        &mut self,
        e: &Expr,
        obj: &Name,
        f: &Name,
        args: &[Expr],
        mode: Mode,
    ) -> Option<Lowered> {
        let (params, ret) = self.component_fn(obj, f)?;
        let Some(ret) = ret else {
            self.error(
                e.span.clone(),
                format!(
                    "`{}.{}` changes state and gives no value; call it as a statement",
                    obj.text, f.text
                ),
            );
            return None;
        };
        if mode != Mode::Handler {
            self.error(
                e.span.clone(),
                format!(
                    "`{}.{}` is called in handlers; values read the component's properties",
                    obj.text, f.text
                ),
            );
            return None;
        }
        let (codes, parts) = self.args(e, f, args, &params, mode, false)?;
        let refs: Vec<&Lowered> = parts.iter().collect();
        let code = format!("{}.{}({})", obj.text, f.text, codes.join(", "));
        let mut l = Lowered::compound(code, ret, &refs);
        l.captures.push(obj.text.clone());
        l.atomic = true;
        l.owned = l.ty == Ty::Str;
        Some(l)
    }

    /// A call standing as a statement: an action, a callback, or a named
    /// component's action.
    pub(super) fn call_stmt(&mut self, e: &Expr, captures: &mut Vec<String>) -> Option<String> {
        let code = match &e.kind {
            ExprKind::Call(name, args)
                if self
                    .func(&name.text)
                    .is_some_and(|i| self.funcs[i].ret.is_none()) =>
            {
                let i = self.func(&name.text)?;
                self.ensure_action(i);
                let params = self.funcs[i].params.clone();
                let (codes, parts) = self.args(e, name, args, &params, Mode::Handler, true)?;
                parts.iter().for_each(|p| add_captures(captures, p));
                if !captures.contains(&name.text) {
                    captures.push(name.text.clone());
                }
                format!("{}({});", name.text, codes.join(", "))
            }
            ExprKind::Call(name, args) if self.callback(&name.text).is_some() => {
                let l = self.user_call(e, name, args, Mode::Handler)?;
                add_captures(captures, &l);
                format!("{};", l.code)
            }
            ExprKind::MethodCall(obj, f, args) => {
                let (params, ret) = self.component_fn(obj, f)?;
                if ret.is_some() {
                    self.error(
                        e.span.clone(),
                        format!(
                            "`{}.{}` computes a value; calling it alone does nothing",
                            obj.text, f.text
                        ),
                    );
                    return None;
                }
                let (codes, parts) = self.args(e, f, args, &params, Mode::Handler, false)?;
                parts.iter().for_each(|p| add_captures(captures, p));
                if !captures.contains(&obj.text) {
                    captures.push(obj.text.clone());
                }
                format!("{}.{}({});", obj.text, f.text, codes.join(", "))
            }
            ExprKind::Call(name, _) => {
                self.error(
                    e.span.clone(),
                    format!(
                        "`{}` computes a value; calling it alone does nothing",
                        name.text
                    ),
                );
                return None;
            }
            _ => unreachable!("the parser makes call statements of calls only"),
        };
        Some(code)
    }

    /// The parameters and result of `pub fn f` of the component `obj` names.
    fn component_fn(&mut self, obj: &Name, f: &Name) -> Option<Signature> {
        let Some(Named::Component(comp)) = self.named(&obj.text).cloned() else {
            let message = match self.named(&obj.text) {
                Some(Named::Widget(w)) => {
                    format!("{} has no functions; only components do", w.name)
                }
                _ => self.member_error(obj, &f.text),
            };
            self.error(obj.span.clone(), message);
            return None;
        };
        let found = self.ifaces[&comp]
            .fns
            .iter()
            .find(|s| s.name == f.text)
            .map(|s| (s.params.clone(), s.ret.clone()));
        if found.is_none() {
            self.error(
                f.span.clone(),
                format!("component `{comp}` has no `pub fn {}`", f.text),
            );
        }
        found
    }

    /// Arguments checked against `params`: text as `String` when `owned`,
    /// else as `&str`.
    fn args(
        &mut self,
        e: &Expr,
        name: &Name,
        args: &[Expr],
        params: &[(String, Ty)],
        mode: Mode,
        owned: bool,
    ) -> Option<(Vec<String>, Vec<Lowered>)> {
        if args.len() != params.len() {
            self.error(
                e.span.clone(),
                format!(
                    "`{}` takes {} argument(s), not {}",
                    name.text,
                    params.len(),
                    args.len()
                ),
            );
            return None;
        }
        let mut codes = Vec::new();
        let mut parts = Vec::new();
        for (a, (_, ty)) in args.iter().zip(params) {
            let l = self.expr(a, mode)?;
            let code = self.coerce(&l, ty, &a.span)?;
            codes.push(match ty {
                Ty::Str if owned && !l.owned => format!("String::from({code})"),
                Ty::Str if owned => code,
                Ty::Str => format!("&{}", l.operand()),
                _ => code,
            });
            parts.push(l);
        }
        Some((codes, parts))
    }
}
