// SPDX-License-Identifier: MIT OR Apache-2.0
//! An element naming another component of the file: its `pub` properties
//! bound with `:` (follow) or `@=` (shared both ways), handlers attached to
//! its callbacks, then the component placed in the tree.
//!
//! ```text
//! Search as search { submitted(q) => { return q == "lipos"; } }
//! ```
//! becomes `{ search.on_submitted(move |q| { .. }); search.clone() }`: the
//! handle `search` was created with the scope's names.

use std::collections::{HashMap, HashSet};

use super::emit::block;
use super::ty::Ty;
use super::widgets::{self, Args};
use super::{Lower, Named};
use crate::syntax::ast::{Component, Element, Node, Span};

/// Every non-widget element name referenced anywhere inside `nodes`.
pub(crate) fn component_refs(nodes: &[Node]) -> Vec<(String, Span)> {
    fn walk(nodes: &[Node], out: &mut Vec<(String, Span)>) {
        for node in nodes {
            match node {
                Node::Element(el) => {
                    if widgets::find(&el.name.text).is_none() {
                        out.push((el.name.text.clone(), el.name.span.clone()));
                    }
                    walk(&el.children, out);
                }
                Node::If(i) => {
                    walk(&i.then, out);
                    if let Some(o) = &i.otherwise {
                        walk(o, out);
                    }
                }
                Node::For(f) => walk(&f.body, out),
                Node::Slot(_) => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(nodes, &mut out);
    out
}

/// White/Gray/Black DFS over `components` to detect direct and multi-hop
/// component containment cycles (e.g. `A → B → A`).
pub(super) fn check_component_cycles(lower: &mut Lower, components: &[Component]) {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Color {
        White,
        Gray,
        Black,
    }
    let mut index_by_name = HashMap::new();
    for (i, c) in components.iter().enumerate() {
        index_by_name.entry(c.name.text.as_str()).or_insert(i);
    }
    let edges: Vec<Vec<(usize, Span)>> = components
        .iter()
        .map(|c| {
            let mut seen = HashSet::new();
            let mut out = Vec::new();
            for (name, span) in component_refs(&c.body) {
                if let Some(&target) = index_by_name.get(name.as_str()) {
                    if seen.insert(target) {
                        out.push((target, span));
                    }
                }
            }
            out
        })
        .collect();

    fn dfs(
        u: usize,
        components: &[Component],
        edges: &[Vec<(usize, Span)>],
        color: &mut [Color],
        stack: &mut Vec<usize>,
        lower: &mut Lower,
    ) {
        color[u] = Color::Gray;
        stack.push(u);
        for (v, span) in &edges[u] {
            match color[*v] {
                Color::Gray => {
                    let pos = stack.iter().position(|&x| x == *v).unwrap_or(0);
                    let mut cycle: Vec<&str> = stack[pos..]
                        .iter()
                        .map(|&idx| components[idx].name.text.as_str())
                        .collect();
                    cycle.push(components[*v].name.text.as_str());
                    let target_name = &components[*v].name.text;
                    let msg = if cycle.len() == 2 {
                        format!("component `{target_name}` cannot contain itself")
                    } else {
                        format!(
                            "component `{target_name}` cannot contain itself: {}",
                            cycle.join(" → ")
                        )
                    };
                    lower.error(span.clone(), msg);
                }
                Color::White => dfs(*v, components, edges, color, stack, lower),
                Color::Black => {}
            }
        }
        stack.pop();
        color[u] = Color::Black;
    }

    let mut color = vec![Color::White; components.len()];
    let mut stack = Vec::new();
    for i in 0..components.len() {
        if color[i] == Color::White {
            dfs(i, components, &edges, &mut color, &mut stack, lower);
        }
    }
}

impl Lower<'_> {
    /// The code placing component element `el`, or an error for an unknown name.
    pub(super) fn component_use(&mut self, el: &Element) -> String {
        let name = el.name.text.clone();
        if name == self.current {
            // Direct self-recursion is already reported by `check_component_cycles`.
            return "ui::column![]".into();
        }
        if !self.ifaces.contains_key(&name) {
            let message = match widgets::rename_hint(&name) {
                Some(new) => format!("unknown widget `{name}`; did you mean `{new}`?"),
                None if widgets::missing_hint(&name).is_some() => {
                    format!(
                        "Lipos has no `{name}`: {}",
                        widgets::missing_hint(&name).unwrap_or("")
                    )
                }
                None if widgets::rust_only(&name) => {
                    format!("{name} is not available in .lipos; build it in Rust (lipos::widgets)")
                }
                None => format!("unknown widget `{name}`"),
            };
            self.error(el.name.span.clone(), message);
            return "ui::column![]".into();
        }
        let slotted = self.ifaces[&name].slotted;
        if let (Some(child), false) = (el.children.first(), slotted) {
            self.error(
                Node::span(child),
                format!("component `{name}` takes no children: it has no `slot;`"),
            );
        }
        let children = (slotted && !el.children.is_empty()).then(|| self.children(&el.children));
        let named = el
            .id
            .as_ref()
            .filter(|id| matches!(self.named(&id.text), Some(Named::Component(_))))
            .map(|id| id.text.clone());
        let handle = named.clone().unwrap_or_else(|| "__lipos_c".into());
        let mut lines = Vec::new();
        for (i, b) in el.bindings.iter().enumerate() {
            let prop = b.name.text.as_str();
            if el.bindings[..i].iter().any(|o| o.name.text == prop) {
                self.error(b.name.span.clone(), format!("`{prop}` is set twice"));
                continue;
            }
            let Some(ty) = self.ifaces[&name]
                .props
                .iter()
                .find(|(n, _)| n == prop)
                .map(|(_, t)| t.clone())
            else {
                if !super::brush::is_decoration(prop, &[]) {
                    self.error(
                        b.name.span.clone(),
                        format!("component `{name}` has no `pub property` `{prop}`"),
                    );
                }
                continue;
            };
            let target = format!("{handle}.{prop}");
            if b.two_way {
                if let Some(p) = self.shared_prop(&b.value, &ty) {
                    lines.push(format!("{target}.bind(&{p});"));
                }
            } else if let Some(line) = self.set_or_follow(&target, &b.value, &ty) {
                lines.push(line);
            }
        }
        for (i, h) in el.handlers.iter().enumerate() {
            let cb_name = h.name.text.as_str();
            if el.handlers[..i].iter().any(|o| o.name.text == cb_name) {
                self.error(
                    h.name.span.clone(),
                    format!("handler `{cb_name}` is set twice"),
                );
                continue;
            }
            let sig = self.ifaces[&name]
                .callbacks
                .iter()
                .find(|c| c.name == cb_name)
                .map(|c| (c.params.clone(), c.ret.clone()));
            let Some((params, ret)) = sig else {
                self.error(
                    h.name.span.clone(),
                    format!("component `{name}` has no callback `{cb_name}`"),
                );
                continue;
            };
            let tys: Vec<Ty> = params.into_iter().map(|(_, t)| t).collect();
            if let Some(closure) = self.closure(h, &tys, Args::Owned, ret.as_ref()) {
                lines.push(format!("{handle}.on_{cb_name}({closure});"));
            }
        }
        let built = match &children {
            Some(c) => format!("{name}::with_children({c})"),
            None => format!("{name}::new()"),
        };
        if let (Some(id), Some(c)) = (&named, &children) {
            lines.insert(0, format!("{id}.set_children({c});"));
        }
        match (named, lines.is_empty()) {
            (Some(id), true) => format!("{id}.clone()"),
            (None, true) => built,
            (Some(id), false) => {
                lines.push(format!("{id}.clone()"));
                block(&lines)
            }
            (None, false) => {
                lines.insert(0, format!("let __lipos_c = {built};"));
                lines.push("__lipos_c".into());
                block(&lines)
            }
        }
    }

    /// The property `@=` shares, of type `ty`.
    fn shared_prop(&mut self, e: &crate::syntax::ast::Expr, ty: &Ty) -> Option<String> {
        let Some(p) = self.prop_name(e) else {
            self.error(e.span.clone(), "`@=` shares a property: write its name");
            return None;
        };
        let have = self.prop(&p).map(|p| p.ty.clone())?;
        if have != *ty {
            self.error(
                e.span.clone(),
                format!("`{p}` is {have}; this binding needs {ty}"),
            );
            return None;
        }
        Some(p)
    }
}

impl Lower<'_> {
    /// The user's children of a slotted component: `vec![..]`, or a block
    /// building it when a `for` or `slot;` spreads among them.
    fn children(&mut self, nodes: &[Node]) -> String {
        if nodes
            .iter()
            .any(|n| matches!(n, Node::For(_) | Node::Slot(_)))
        {
            return self.children_vec(nodes);
        }
        let items: Vec<String> = nodes
            .iter()
            .map(|n| {
                let code = self.single(std::slice::from_ref(n));
                format!("{code}.into_node()")
            })
            .collect();
        super::emit::list("vec![", &items, "]")
    }
}
