// SPDX-License-Identifier: MIT OR Apache-2.0
//! Structured container lowering: `AccordionItem`, `TreeItem`, `SidebarItem`,
//! `DescriptionItem`, `HoverCard`, and `PieSlice`.

use super::emit::{call, chain};
use super::handler::capturing;
use super::widget_table::LINE_ICONS;
use super::widgets::{Kind, Slot};
use super::Lower;
use crate::syntax::ast::{Element, Node};

impl Lower<'_> {
    /// `Accordion { AccordionItem { title: ..; body } .. }` → `.section(title, body)`.
    pub(super) fn accordion_sections(&mut self, el: &Element) -> Vec<String> {
        let mut calls = Vec::new();
        for node in &el.children {
            let Node::Element(item) = node else {
                self.error(
                    node.span(),
                    "an `Accordion` holds `AccordionItem { title: ..; .. }` elements",
                );
                continue;
            };
            if item.name.text != "AccordionItem" {
                self.error(
                    item.name.span.clone(),
                    format!(
                        "an `Accordion` holds `AccordionItem` elements, not `{}`",
                        item.name.text
                    ),
                );
                continue;
            }
            if let Some(h) = item.handlers.first() {
                self.error(
                    h.name.span.clone(),
                    "an `AccordionItem` takes no handlers; `Accordion` has `changed`",
                );
            }
            let mut title = None;
            for b in &item.bindings {
                if b.name.text == "title" {
                    title = self.slot(b, Slot::Value(Kind::Str));
                } else {
                    self.error(
                        b.name.span.clone(),
                        format!(
                            "`AccordionItem` has no property `{}`; it takes title",
                            b.name.text
                        ),
                    );
                }
            }
            if !item.bindings.iter().any(|b| b.name.text == "title") {
                self.error(item.name.span.clone(), "AccordionItem needs `title`");
            }
            if item.children.is_empty() {
                self.error(item.name.span.clone(), "AccordionItem needs a child");
                continue;
            }
            let body = self.scoped(&item.children);
            calls.push(call(".section", &[title.unwrap_or_default(), body]));
        }
        calls
    }

    /// `TreeView { TreeItem { label: ..; TreeItem { .. } } }` → `.item(ui::TreeNode::new(..))`.
    pub(super) fn tree_items(&mut self, el: &Element) -> Vec<String> {
        let mut calls = Vec::new();
        for node in &el.children {
            if let Some(code) = self.tree_node(node) {
                calls.push(call(".item", &[code]));
            }
        }
        calls
    }

    fn tree_node(&mut self, node: &Node) -> Option<String> {
        let Node::Element(item) = node else {
            self.error(
                node.span(),
                "a `TreeView` holds `TreeItem { label: ..; .. }` elements",
            );
            return None;
        };
        if item.name.text != "TreeItem" {
            self.error(
                item.name.span.clone(),
                format!("expected `TreeItem`, not `{}`", item.name.text),
            );
            return None;
        }
        if let Some(h) = item.handlers.first() {
            self.error(
                h.name.span.clone(),
                "a `TreeItem` takes no handlers; `TreeView` has `selected` and `activated`",
            );
        }
        let mut label = None;
        let mut calls = Vec::new();
        for b in &item.bindings {
            match b.name.text.as_str() {
                "label" => label = self.slot(b, Slot::Fixed(Kind::Str)),
                "icon" => {
                    if let Some(v) = self.slot(b, Slot::Enum("ui::LineIcon", LINE_ICONS)) {
                        calls.push(call(".icon", &[v]));
                    }
                }
                "expanded" => {
                    if let Some(v) = self.slot(b, Slot::Fixed(Kind::Bool)) {
                        calls.push(call(".expanded", &[v]));
                    }
                }
                other => self.error(
                    b.name.span.clone(),
                    format!("`TreeItem` has no property `{other}`; it takes label, icon, expanded"),
                ),
            }
        }
        if !item.bindings.iter().any(|b| b.name.text == "label") {
            self.error(item.name.span.clone(), "TreeItem needs `label`");
        }
        for child in &item.children {
            if let Some(code) = self.tree_node(child) {
                calls.push(call(".child", &[code]));
            }
        }
        let base = call(
            "ui::TreeNode::new",
            &[label.unwrap_or_else(|| "\"\"".into())],
        );
        Some(chain(base, &calls))
    }

    /// `Sidebar { SidebarItem { label: ..; icon: ..; badge: ..; } }` → `.item(ui::SidebarItem::new(..))`.
    pub(super) fn sidebar_items(&mut self, el: &Element) -> Vec<String> {
        let mut calls = Vec::new();
        for node in &el.children {
            let Node::Element(item) = node else {
                self.error(
                    node.span(),
                    "a `Sidebar` holds `SidebarItem { label: ..; .. }` elements",
                );
                continue;
            };
            if item.name.text != "SidebarItem" || !item.children.is_empty() {
                self.error(
                    item.name.span.clone(),
                    "a `Sidebar` holds `SidebarItem { label: ..; .. }` elements",
                );
                continue;
            }
            if let Some(h) = item.handlers.first() {
                self.error(
                    h.name.span.clone(),
                    "a `SidebarItem` takes no handlers; `Sidebar` has `changed`",
                );
            }
            let mut label = None;
            let mut item_calls = Vec::new();
            for b in &item.bindings {
                match b.name.text.as_str() {
                    "label" => label = self.slot(b, Slot::Fixed(Kind::Str)),
                    "icon" => {
                        if let Some(v) = self.slot(b, Slot::Enum("ui::LineIcon", LINE_ICONS)) {
                            item_calls.push(call(".icon", &[v]));
                        }
                    }
                    "badge" => {
                        if let Some(v) = self.slot(b, Slot::Value(Kind::Str)) {
                            item_calls.push(call(".badge", &[v]));
                        }
                    }
                    other => self.error(
                        b.name.span.clone(),
                        format!(
                            "`SidebarItem` has no property `{other}`; it takes label, icon, badge"
                        ),
                    ),
                }
            }
            if !item.bindings.iter().any(|b| b.name.text == "label") {
                self.error(item.name.span.clone(), "SidebarItem needs `label`");
            }
            let base = call(
                "ui::SidebarItem::new",
                &[label.unwrap_or_else(|| "\"\"".into())],
            );
            calls.push(call(".item", &[chain(base, &item_calls)]));
        }
        calls
    }

    /// `DescriptionList { DescriptionItem { label: ..; child } }` → `.row(label, child)`.
    pub(super) fn description_rows(&mut self, el: &Element) -> Vec<String> {
        let mut calls = Vec::new();
        for node in &el.children {
            let Node::Element(item) = node else {
                self.error(
                    node.span(),
                    "a `DescriptionList` holds `DescriptionItem { label: ..; .. }` elements",
                );
                continue;
            };
            if item.name.text != "DescriptionItem" {
                self.error(
                    item.name.span.clone(),
                    format!(
                        "a `DescriptionList` holds `DescriptionItem` elements, not `{}`",
                        item.name.text
                    ),
                );
                continue;
            }
            let mut label = None;
            for b in &item.bindings {
                if b.name.text == "label" {
                    label = self.slot(b, Slot::Value(Kind::Str));
                } else {
                    self.error(
                        b.name.span.clone(),
                        format!(
                            "`DescriptionItem` has no property `{}`; it takes label",
                            b.name.text
                        ),
                    );
                }
            }
            if !item.bindings.iter().any(|b| b.name.text == "label") {
                self.error(item.name.span.clone(), "DescriptionItem needs `label`");
            }
            if item.children.is_empty() {
                self.error(item.name.span.clone(), "DescriptionItem needs a child");
                continue;
            }
            let content = self.scoped(&item.children);
            calls.push(call(".row", &[label.unwrap_or_default(), content]));
        }
        calls
    }

    /// `HoverCard { trigger card }` → `[trigger, move || card]`.
    pub(super) fn hover_card_args(&mut self, el: &Element) -> Vec<String> {
        if el.children.len() != 2 {
            self.error(
                el.name.span.clone(),
                "HoverCard holds two children: the trigger and the hover card content",
            );
            return Vec::new();
        }
        let trigger = self.single(core::slice::from_ref(&el.children[0]));
        let body = self.scoped(core::slice::from_ref(&el.children[1]));
        let captures = self.held_words(&body);
        let content = capturing(&captures, format!("move || {body}"));
        vec![trigger, content]
    }

    /// `PieChart { PieSlice { label: ..; value: ..; color: ..; } }` → `.slice(ui::PieSlice::new(..))`.
    pub(super) fn pie_slices(&mut self, el: &Element) -> Vec<String> {
        let mut calls = Vec::new();
        for node in &el.children {
            let Node::Element(item) = node else {
                self.error(
                    node.span(),
                    "a `PieChart` holds `PieSlice { label: ..; value: ..; }` elements",
                );
                continue;
            };
            if item.name.text != "PieSlice" || !item.children.is_empty() {
                self.error(
                    item.name.span.clone(),
                    "a `PieChart` holds `PieSlice { label: ..; value: ..; }` elements",
                );
                continue;
            }
            let mut label = None;
            let mut value = None;
            let mut slice_calls = Vec::new();
            for b in &item.bindings {
                match b.name.text.as_str() {
                    "label" => label = self.slot(b, Slot::Value(Kind::Str)),
                    "value" => value = self.slot(b, Slot::Value(Kind::Float)),
                    "color" => {
                        if let Some(v) = self.slot(b, Slot::Fixed(Kind::Color)) {
                            slice_calls.push(call(".color", &[v]));
                        }
                    }
                    other => self.error(
                        b.name.span.clone(),
                        format!(
                            "`PieSlice` has no property `{other}`; it takes label, value, color"
                        ),
                    ),
                }
            }
            if !item.bindings.iter().any(|b| b.name.text == "label") {
                self.error(item.name.span.clone(), "PieSlice needs `label`");
            }
            if !item.bindings.iter().any(|b| b.name.text == "value") {
                self.error(item.name.span.clone(), "PieSlice needs `value`");
            }
            let base = call(
                "ui::PieSlice::new",
                &[
                    label.unwrap_or_else(|| "\"\"".into()),
                    value.unwrap_or_else(|| "0.0".into()),
                ],
            );
            calls.push(call(".slice", &[chain(base, &slice_calls)]));
        }
        calls
    }
}
