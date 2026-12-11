// SPDX-License-Identifier: MIT OR Apache-2.0
//! One component → its struct, `new()`, methods and private functions.
//!
//! `new()` declares, in order: properties, callbacks, the signals of named
//! elements (and handles of named components), action functions, the values
//! named elements are bound to, then the tree. Pure functions become module
//! items taking the signals they read as trailing `&T` parameters.

use super::emit::{block, indent, list};
use super::iface::{self, CallbackSig};
use super::names;
use super::ty::Ty;
use super::{Conv, Func, Lower};
use crate::syntax::ast::{Component, FnBody, Property};

/// The Rust type of a parameter of a function or method: text is borrowed.
pub(crate) fn param_ty(ty: &Ty) -> String {
    match ty {
        Ty::Str => "&str".into(),
        other => other.rust(),
    }
}

impl<'a> Lower<'a> {
    pub(super) fn component(&mut self, comp: &'a Component) -> String {
        self.props.clear();
        self.locals.clear();
        self.named.clear();
        self.callbacks.clear();
        self.funcs.clear();
        self.lowering.clear();
        self.pure_items.clear();
        self.action_lines.clear();
        self.current = comp.name.text.clone();
        self.hidden = super::scope::hidden_names(&comp.body);
        let name = comp.name.text.clone();

        let mut fields = Vec::new();
        let mut init = Vec::new();
        let mut body = Vec::new();
        for prop in &comp.properties {
            let Some((ty, value)) = self.property(prop) else {
                continue;
            };
            let rust_ty = ty.rust();
            if prop.public {
                fields.push(format!("pub {}: Signal<{rust_ty}>", prop.name.text));
                init.push(prop.name.text.clone());
            }
            body.push(format!(
                "let {}: Signal<{rust_ty}> = Signal::new({value});",
                prop.name.text
            ));
            self.props.push(super::Prop {
                name: prop.name.text.clone(),
                var: prop.name.text.clone(),
                ty,
                conv: Conv::Plain,
            });
        }
        let mut methods = Vec::new();
        for cb in &comp.callbacks {
            names::check_member_name(self, &cb.name);
            let ret = match &cb.ret {
                None => Some(None),
                Some(r) => self.decl_ty(r).map(Some),
            };
            let (Some(params), Some(ret)) = (self.decl_params(&cb.params), ret) else {
                continue;
            };
            let sig = CallbackSig {
                name: cb.name.text.clone(),
                params,
                ret,
            };
            let ty = callback_ty(&sig);
            body.push(format!("let {}: {ty} = Callback::new();", sig.name));
            fields.push(format!("{}: {ty}", sig.name));
            init.push(sig.name.clone());
            methods.push(on_method(&sig));
            self.callbacks.push(sig);
        }
        for f in &comp.functions {
            names::check_member_name(self, &f.name);
            if matches!(f.name.text.as_str(), "min" | "max" | "abs" | "clamp") {
                self.error(
                    f.name.span.clone(),
                    format!(
                        "`{}` is a built-in function; choose another name",
                        f.name.text
                    ),
                );
            }
            let ret = match &f.body {
                FnBody::Pure { ret, .. } => match self.decl_ty(ret) {
                    Some(ty) => Some(ty),
                    None => continue,
                },
                FnBody::Action(_) => None,
            };
            let Some(params) = self.decl_params(&f.params) else {
                continue;
            };
            self.funcs.push(Func {
                def: f,
                done: false,
                name: f.name.text.clone(),
                public: f.public,
                params,
                ret,
                reads: None,
            });
        }

        let (declared, bound) = self.root_scope(&comp.body);
        body.extend(declared);
        for i in 0..self.funcs.len() {
            self.function(i);
        }
        body.append(&mut self.action_lines);
        body.extend(bound);

        let tree = if comp.body.is_empty() {
            self.error(
                comp.name.span.clone(),
                format!("component `{name}` has no elements"),
            );
            "ui::column![]".to_string()
        } else {
            self.single(&comp.body)
        };
        self.public_fns(&mut fields, &mut init, &mut methods);
        body.push(format!("let __lps_root = {tree};"));
        init.push("__lps_root: TreeSlot::new(__lps_root)".into());
        body.push(list("Self {", &init, "}"));
        fields.push("__lps_root: TreeSlot".into());

        let methods: String = methods
            .iter()
            .map(|m| format!("\n\n{}", indent(m)))
            .collect();
        let items: String = self.pure_items.iter().map(|i| format!("\n\n{i}")).collect();
        format!(
            "/// Generated from `component {name}`.\n#[derive(Clone)]\n{struct_}\n\n\
             impl {name} {{\n    /// Builds the widget tree; the `pub` fields are its properties.\n    \
             pub fn new() -> Self {{\n{body}\n    }}{methods}\n}}\n\n\
             impl Default for {name} {{\n    fn default() -> Self {{\n        Self::new()\n    }}\n}}\n\n\
             impl IntoNode for {name} {{\n    fn into_node(self) -> Box<dyn Node> {{\n        \
             self.__lps_root.into_node()\n    }}\n}}{items}",
            struct_ = list(&format!("pub struct {name} {{"), &fields, "}"),
            body = indent(&indent(&body.join("\n"))),
        )
    }

    /// Methods (and the fields they use) for `pub fn`s.
    fn public_fns(
        &mut self,
        fields: &mut Vec<String>,
        init: &mut Vec<String>,
        methods: &mut Vec<String>,
    ) {
        for i in 0..self.funcs.len() {
            let f = &self.funcs[i];
            if !f.public {
                continue;
            }
            let params: Vec<String> = f
                .params
                .iter()
                .map(|(n, t)| format!("{n}: {}", param_ty(t)))
                .collect();
            let signature = format!(
                "/// Generated from `pub fn {}`.\npub fn {}(&self{})",
                f.name,
                f.name,
                prefixed(&params)
            );
            let mut args: Vec<String> = f.params.iter().map(|(n, _)| n.clone()).collect();
            let (name, ret) = (f.name.clone(), f.ret.clone());
            match ret {
                Some(ret) => {
                    for var in f.reads.clone().unwrap_or_default() {
                        args.push(format!("&self.{var}.get()"));
                        // `pub` properties are fields already; other signals become private ones.
                        if !init.contains(&var) {
                            fields.push(format!("{var}: Signal<{}>", self.var_ty(&var)));
                            init.push(var.clone());
                        }
                    }
                    methods.push(format!(
                        "{signature} -> {} {{\n    {name}({})\n}}",
                        ret.rust(),
                        args.join(", ")
                    ));
                }
                None => {
                    let ty = action_ty(&self.funcs[i].params);
                    fields.push(format!("{name}: {ty}"));
                    init.push(name.clone());
                    let owned: Vec<String> = self.funcs[i]
                        .params
                        .iter()
                        .map(|(n, t)| match t {
                            Ty::Str => format!("String::from({n})"),
                            _ => n.clone(),
                        })
                        .collect();
                    methods.push(format!(
                        "{signature} {{\n    (self.{name})({})\n}}",
                        owned.join(", ")
                    ));
                }
            }
        }
    }

    /// The Rust type of the value the signal in variable `var` holds.
    pub(super) fn var_ty(&self, var: &str) -> String {
        match self.props.iter().find(|p| p.var == var) {
            Some(p) if p.conv == Conv::Index => "Option<usize>".into(),
            Some(p) => p.ty.rust(),
            None => "_".into(),
        }
    }

    /// The type a declaration names, or an error.
    fn decl_ty(&mut self, name: &crate::syntax::ast::Name) -> Option<Ty> {
        let ty = Ty::from_decl(&name.text);
        if ty.is_none() {
            self.error(
                name.span.clone(),
                format!(
                    "unknown type `{}`; use int, float, length, string, bool or color",
                    name.text
                ),
            );
        }
        ty
    }

    fn decl_params(&mut self, params: &[crate::syntax::ast::Param]) -> Option<Vec<(String, Ty)>> {
        let mut ok = true;
        for (i, p) in params.iter().enumerate() {
            names::check_rust_name(self, &p.name);
            if params[..i].iter().any(|q| q.name.text == p.name.text) {
                self.error(
                    p.name.span.clone(),
                    format!("parameter `{}` is declared twice", p.name.text),
                );
            }
            ok &= self.decl_ty(&p.ty).is_some();
        }
        if ok {
            iface::params(params)
        } else {
            None
        }
    }

    /// The type and initial value of a property declaration.
    fn property(&mut self, prop: &Property) -> Option<(Ty, String)> {
        names::check_property(self, prop);
        let Some(ty) = Ty::from_decl(&prop.ty.text) else {
            self.error(
                prop.ty.span.clone(),
                format!(
                    "unknown type `{}`; a property is int, float, length, string, bool or color",
                    prop.ty.text
                ),
            );
            return None;
        };
        let value = match &prop.default {
            None => ty.zero().to_string(),
            Some(default) => {
                let fixed = self.fixed(default, &ty)?;
                if ty == Ty::Str {
                    format!("String::from({fixed})")
                } else {
                    fixed
                }
            }
        };
        Some((ty, value))
    }
}

/// `, a, b` for a parameter list after `&self`.
fn prefixed(items: &[String]) -> String {
    items.iter().map(|i| format!(", {i}")).collect()
}

/// `Callback<(String, i32), bool>`
pub(crate) fn callback_ty(sig: &CallbackSig) -> String {
    let args = arg_tuple(&sig.params);
    match &sig.ret {
        Some(ret) => format!("Callback<{args}, {}>", ret.rust()),
        None => format!("Callback<{args}>"),
    }
}

/// `(String, i32)`, `(String,)` or `()`.
fn arg_tuple(params: &[(String, Ty)]) -> String {
    let tys: Vec<String> = params.iter().map(|(_, t)| t.rust()).collect();
    match tys.as_slice() {
        [one] => format!("({one},)"),
        _ => format!("({})", tys.join(", ")),
    }
}

/// `Rc<dyn Fn(String, i32)>`: an action function's closure.
pub(crate) fn action_ty(params: &[(String, Ty)]) -> String {
    let tys: Vec<String> = params.iter().map(|(_, t)| t.rust()).collect();
    format!("Rc<dyn Fn({})>", tys.join(", "))
}

/// `pub fn on_name(&self, f: impl Fn(A, B) -> R + 'static)`
fn on_method(sig: &CallbackSig) -> String {
    let tys: Vec<String> = sig.params.iter().map(|(_, t)| t.rust()).collect();
    let ret = sig
        .ret
        .as_ref()
        .map_or(String::new(), |r| format!(" -> {}", r.rust()));
    let names: Vec<String> = (0..sig.params.len()).map(|i| format!("a{i}")).collect();
    let pattern = match names.as_slice() {
        [one] => format!("({one},)"),
        _ => format!("({})", names.join(", ")),
    };
    let body = block(&[format!(
        "self.{}.set(move |{pattern}| f({}));",
        sig.name,
        names.join(", ")
    )]);
    format!(
        "/// What runs when the component raises `{name}`; replaces the handler set before.\n\
         pub fn on_{name}(&self, f: impl Fn({}){ret} + 'static) {body}",
        tys.join(", "),
        name = sig.name,
    )
}
