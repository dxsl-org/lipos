// SPDX-License-Identifier: MIT OR Apache-2.0
//! Checked `.lps` AST → Rust builder code, in one pass: every name, type and
//! widget property is checked as it is emitted, and each problem becomes a
//! [`Diagnostic`] (the output is discarded when there is any).
//!
//! Each component becomes a module holding `pub struct Name`, a `Clone`
//! handle whose `pub` properties are `Signal` fields, with `new()` building
//! the tree and `IntoNode` handing it to a parent. Generated code names only
//! `::lipos::__lps` items and checks `ABI_V1`.

mod component;
mod component_use;
mod element;
mod element_checks;
mod emit;
mod expr;
mod expr_ops;
mod functions;
mod handler;
mod iface;
mod names;
mod scope;
mod slot;
mod ty;
mod widget_table;
mod widgets;

use std::collections::HashMap;

use crate::diagnostic::Diagnostic;
use crate::syntax::ast::{File, Function, Name, Span};
use emit::indent;
use iface::Iface;
use ty::Ty;

/// What the generated modules import; every generated name comes from here.
const IMPORTS: &str = "use super::*;\nuse ::lipos::__lps::{\n    \
    format, ui, vec, AlignContent, AlignItems, Box, Callback, Color, FlexItem, FlexWrap,\n    \
    IntoNode, Justify, Length, Node, Rc, Signal, String, TextSpan, ToString, TreeSlot, Vec,\n};\n\
    const _: () = ::lipos::__lps::ABI_V1;\n";

/// Lint allowances for generated code: it is complete, not tidy.
const ALLOW: &str = "#[allow(non_snake_case, unused_imports, unused_variables, unused_mut, \
    unused_parens, unused_braces, dead_code, clippy::all)]";

/// How an `.lps` value is held in its signal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Conv {
    /// As the value itself.
    Plain,
    /// An int held as `Option<usize>`: `-1` is `None` (`ListView.selected`).
    Index,
}

/// A signal in scope: a property (`count`) or a member of a named element
/// (`input.text`, held in the Rust variable `input_text`).
pub(crate) struct Prop {
    /// The `.lps` name: `count`, or `input.text` for a member.
    pub name: String,
    /// The Rust variable holding the signal.
    pub var: String,
    pub ty: Ty,
    pub conv: Conv,
}

/// A `for` variable or handler parameter in scope.
pub(crate) struct Local {
    pub name: String,
    pub ty: Ty,
    /// Loop variables are cloned into closures; parameters are closure args.
    pub is_loop: bool,
}

/// What an element name refers to.
#[derive(Clone)]
pub(crate) enum Named {
    Widget(&'static widgets::Widget),
    /// Another component of the file, by name.
    Component(String),
}

/// A function of the component being lowered.
pub(crate) struct Func<'a> {
    pub def: &'a Function,
    pub name: String,
    pub public: bool,
    pub params: Vec<(String, Ty)>,
    /// `Some` for a pure function, `None` for an action.
    pub ret: Option<Ty>,
    /// Signals a pure function reads (directly or through others), as Rust
    /// variables, once it is lowered.
    pub reads: Option<Vec<String>>,
    /// Lowered (or found broken), so it is emitted once.
    pub done: bool,
}

pub(crate) struct Lower<'a> {
    pub src: &'a str,
    /// Every component of the file, with its interface.
    pub ifaces: HashMap<String, Iface>,
    /// The component being lowered.
    pub current: String,
    pub props: Vec<Prop>,
    pub locals: Vec<Local>,
    /// Element names in scope.
    pub named: Vec<(String, Named)>,
    /// Element names declared inside a `for` body or `if` branch.
    pub hidden: Vec<String>,
    pub callbacks: Vec<iface::CallbackSig>,
    pub funcs: Vec<Func<'a>>,
    /// Functions being lowered, innermost last (finds recursion).
    pub lowering: Vec<String>,
    /// Lowered pure functions (module items) and actions (`let` lines).
    pub pure_items: Vec<String>,
    pub action_lines: Vec<String>,
    pub diags: Vec<Diagnostic>,
}

impl<'a> Lower<'a> {
    pub fn error(&mut self, span: Span, message: impl Into<String>) {
        self.diags.push(Diagnostic::new(self.src, span, message));
    }

    /// The signal an `.lps` name (`count`, `input.text`) refers to.
    pub fn prop(&self, name: &str) -> Option<&Prop> {
        self.props.iter().rev().find(|p| p.name == name)
    }

    pub fn local(&self, name: &str) -> Option<&Local> {
        self.locals.iter().rev().find(|l| l.name == name)
    }

    pub fn named(&self, name: &str) -> Option<&Named> {
        self.named
            .iter()
            .rev()
            .find(|(n, _)| n == name)
            .map(|(_, k)| k)
    }

    pub fn callback(&self, name: &str) -> Option<&iface::CallbackSig> {
        self.callbacks.iter().find(|c| c.name == name)
    }

    pub fn func(&self, name: &str) -> Option<usize> {
        self.funcs.iter().position(|f| f.name == name)
    }

    /// Whether `name` already names something a new name would clash with.
    pub fn taken(&self, name: &str) -> bool {
        self.prop(name).is_some()
            || self.props.iter().any(|p| p.var == name)
            || self.local(name).is_some()
            || self.named(name).is_some()
            || self.callback(name).is_some()
            || self.func(name).is_some()
    }

    /// Bring a loop variable or parameter into scope, unless it would hide
    /// another name.
    pub fn push_local(&mut self, name: &Name, ty: Ty, is_loop: bool) {
        if self.taken(&name.text) {
            self.error(
                name.span.clone(),
                format!("`{}` is already a name here", name.text),
            );
        }
        names::check_rust_name(self, name);
        self.locals.push(Local {
            name: name.text.clone(),
            ty,
            is_loop,
        });
    }
}

/// Rust source for `file`, or every problem found in it.
pub(crate) fn generate<'a>(src: &'a str, file: &'a File) -> Result<String, Vec<Diagnostic>> {
    let mut lower = Lower {
        src,
        ifaces: iface::collect(file),
        current: String::new(),
        props: Vec::new(),
        locals: Vec::new(),
        named: Vec::new(),
        hidden: Vec::new(),
        callbacks: Vec::new(),
        funcs: Vec::new(),
        lowering: Vec::new(),
        pure_items: Vec::new(),
        action_lines: Vec::new(),
        diags: Vec::new(),
    };
    let mut out = String::from(
        "// Generated by lipos-compiler from a .lps file. Change the .lps source, or eject\n\
         // this file into the crate and stop compiling the .lps.\n",
    );
    for (i, comp) in file.components.iter().enumerate() {
        names::check_component(&mut lower, comp, &file.components[..i]);
        let body = lower.component(comp);
        let module = format!("__lps_{}", comp.name.text);
        out.push_str(&format!(
            "\n{ALLOW}\nmod {module} {{\n{}\n}}\npub use {module}::{};\n",
            indent(&format!("{IMPORTS}\n{body}")),
            comp.name.text
        ));
    }
    if lower.diags.is_empty() {
        Ok(out)
    } else {
        Err(lower.diags)
    }
}
