// SPDX-License-Identifier: MIT OR Apache-2.0
//! Elements, `if` and `for` → builder expressions. Each element is one
//! builder call (see the widget table), so the output is what a person would
//! write with the Rust builder.

use super::element_checks::{flex_child, Item};
use super::emit::{block, call, chain, stack};
use super::expr::Mode;
use super::ty::Ty;
use super::widgets::{self, Call, Children, Kind, Slot, FLEX_CHILD};
use super::Lower;
use crate::syntax::ast::{Binding, Element, ExprKind, For, If, Node};

/// What `ui::column![..]` / `ui::row![..]` expand to, spelled out for children
/// built in steps.
const COLUMN: &str = "ui::FlexBox::column().hug()";
const ROW: &str = "ui::FlexBox::row().hug()";

fn with_children(hug: &str, children: String) -> String {
    chain(hug.to_string(), &[call(".with_children", &[children])])
}

impl Lower<'_> {
    /// One node for a list of them: several are stacked in a column.
    pub fn single(&mut self, nodes: &[Node]) -> String {
        match nodes {
            [only] => self.node(only, false).code,
            many => self.stack("ui::column![", COLUMN, many),
        }
    }

    fn node(&mut self, node: &Node, in_flex: bool) -> Item {
        let code = match node {
            Node::Element(el) => return self.element(el, in_flex),
            Node::If(i) => self.if_node(i),
            Node::For(_) | Node::Slot(_) => {
                let items = self.spread(node).unwrap_or_default();
                with_children(COLUMN, items)
            }
        };
        Item {
            code,
            flex: Vec::new(),
        }
    }

    /// The children a `for` or `slot;` stands for, as an iterator of nodes;
    /// `None` for a node that is one child.
    pub(super) fn spread(&mut self, node: &Node) -> Option<String> {
        match node {
            Node::For(f) => Some(self.for_iter(f)),
            Node::Slot(span) => {
                if !self.slotted {
                    self.error(span.clone(), "`slot;` belongs in a component's own tree");
                }
                Some("__lps_slot".into())
            }
            _ => None,
        }
    }

    /// `macro![children]`; with a `for` or `slot;` among them,
    /// `hug.with_children(vec)` built in steps.
    fn stack(&mut self, open: &str, hug: &str, nodes: &[Node]) -> String {
        if !nodes
            .iter()
            .any(|n| matches!(n, Node::For(_) | Node::Slot(_)))
        {
            let items: Vec<String> = nodes.iter().map(|n| self.node(n, false).code).collect();
            return stack(open, &items);
        }
        with_children(hug, self.children_vec(nodes))
    }

    /// A block building `Vec<Box<dyn Node>>` of `nodes`, `for` and `slot;`
    /// spread in place.
    pub(super) fn children_vec(&mut self, nodes: &[Node]) -> String {
        let mut lines = vec!["let mut children: Vec<Box<dyn Node>> = Vec::new();".to_string()];
        for node in nodes {
            match self.spread(node) {
                Some(items) => lines.push(format!("children.extend({items});")),
                None => lines.push(format!(
                    "children.push({}.into_node());",
                    self.node(node, false).code
                )),
            }
        }
        lines.push("children".into());
        block(&lines)
    }

    /// An iterator of the loop's nodes: `[..].into_iter().map(|v| node)`.
    fn for_iter(&mut self, f: &For) -> String {
        let Some(iter) = self.expr(&f.iter, Mode::Fixed) else {
            return "core::iter::empty()".into();
        };
        let item = match &iter.ty {
            Ty::List(item) => (**item).clone(),
            Ty::Rust => Ty::Rust,
            other => {
                self.error(
                    f.iter.span.clone(),
                    format!("`for` goes over a list, not {other}"),
                );
                return "core::iter::empty()".into();
            }
        };
        self.push_local(&f.var, item, true);
        let body = self.scoped(&f.body);
        self.locals.pop();
        chain(
            format!("{}.into_iter()", iter.operand()),
            &[call(
                ".map",
                &[format!("|{}| {body}.into_node()", f.var.text)],
            )],
        )
    }

    fn if_node(&mut self, i: &If) -> String {
        let cond = self
            .reactive(&i.cond, Kind::Bool, false)
            .unwrap_or_else(|| "false".into());
        let then = self.scoped(&i.then);
        let mut calls = Vec::new();
        if let Some(otherwise) = &i.otherwise {
            calls.push(call(".otherwise", &[self.scoped(otherwise)]));
        }
        chain(call("ui::When::new", &[cond, then]), &calls)
    }

    fn element(&mut self, el: &Element, in_flex: bool) -> Item {
        let name = el.name.text.as_str();
        let Some(widget) = widgets::find(name) else {
            return Item {
                code: self.component_use(el),
                flex: Vec::new(),
            };
        };
        let mut args: Vec<Option<String>> = Vec::new();
        let mut calls = Vec::new();
        let mut flex = Vec::new();
        self.check_bindings(el, widget, in_flex);
        for spec in widget.props {
            let binding = el.bindings.iter().find(|b| b.name.text == spec.name);
            if let Some(code) = self.member_slot(el, spec.name, spec.slot, binding) {
                match spec.call {
                    Call::Arg(_) => args.push(Some(code)),
                    Call::Method(m) => calls.push(call(&format!(".{m}"), &[code])),
                }
                continue;
            }
            match spec.call {
                Call::Arg(default) => args.push(match binding {
                    Some(b) => self.slot(b, spec.slot),
                    None if default.is_some() => default.map(String::from),
                    None => {
                        self.error(
                            el.name.span.clone(),
                            format!("{name} needs `{}`", spec.name),
                        );
                        None
                    }
                }),
                Call::Method(method) => {
                    if let Some(b) = binding {
                        calls.extend(self.method(b, spec.slot, method));
                    }
                }
            }
        }
        if in_flex {
            for spec in FLEX_CHILD {
                if let Some(b) = el.bindings.iter().find(|b| b.name.text == spec.name) {
                    if let Some(code) = self.slot(b, spec.slot) {
                        flex.push((spec, code));
                    }
                }
            }
        }
        calls.extend(self.handlers(el, widget));
        let args: Vec<String> = args.into_iter().map(|a| a.unwrap_or_default()).collect();
        let base = match widget.children {
            Children::None => {
                if let Some(child) = el.children.first() {
                    self.error(child.span(), format!("{name} holds no children"));
                }
                call(widget.builder, &args)
            }
            Children::One => {
                if el.children.is_empty() {
                    self.error(el.name.span.clone(), format!("{name} needs a child"));
                }
                let child = self.single(&el.children);
                call(widget.builder, &[args, vec![child]].concat())
            }
            Children::Stack(open) => {
                let hug = if open == "ui::row![" { ROW } else { COLUMN };
                self.stack(open, hug, &el.children)
            }
            Children::Flex => {
                let mut children = Vec::new();
                for node in &el.children {
                    children.push(match node {
                        Node::For(_) | Node::Slot(_) => {
                            let items = self.spread(node).unwrap_or_default();
                            call(".with_children", &[items])
                        }
                        other => flex_child(self.node(other, true)),
                    });
                }
                calls.splice(0..0, children);
                widget.builder.to_string()
            }
        };
        Item {
            code: chain(base, &calls),
            flex,
        }
    }

    /// `.method(value)` calls for one property binding.
    fn method(&mut self, b: &Binding, slot: Slot, method: &str) -> Vec<String> {
        match slot {
            Slot::Flag => match b.value.kind {
                ExprKind::Bool(true) => vec![format!(".{method}()")],
                ExprKind::Bool(false) => Vec::new(),
                _ => {
                    self.error(b.value.span.clone(), "this is `true` or `false`");
                    Vec::new()
                }
            },
            Slot::Redraw => {
                let items: Vec<&crate::syntax::ast::Expr> = match &b.value.kind {
                    ExprKind::List(items) => items.iter().collect(),
                    _ => vec![&b.value],
                };
                let mut calls = Vec::new();
                for item in items {
                    match self.prop_name(item) {
                        Some(p) => calls.push(format!(".{method}(&{p})")),
                        None => self.error(item.span.clone(), "`redraw` lists properties"),
                    }
                }
                calls
            }
            _ => self
                .slot(b, slot)
                .map(|code| call(&format!(".{method}"), &[code]))
                .into_iter()
                .collect(),
        }
    }
}
