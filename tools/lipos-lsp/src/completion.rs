// SPDX-License-Identifier: MIT OR Apache-2.0
//! Fault-tolerant, context-aware completion driven by Tree-sitter CST + `lipos-compiler::analysis`.

use std::collections::HashSet;
use std::ffi::OsStr;
use std::path::Path;

use lipos_compiler::analysis::{
    self, ChildRule, FileAnalysis, ProjectAnalysis, PropKind, TypeDeclKind,
};
use lsp_types::{
    CompletionItem, CompletionItemKind, Documentation, InsertTextFormat, MarkupContent, MarkupKind,
    Position,
};
use tree_sitter::{Node, Tree};

use crate::line_index::{Encoding, LineIndex};
use crate::uri::normalize_fs_path;

/// Maximum number of `.lipos` import path candidates collected in one scan.
const MAX_IMPORT_PATH_CANDIDATES: usize = 1024;

/// Compute completion items at `pos` (works on both valid and syntactically incomplete buffers).
#[allow(clippy::too_many_arguments)]
pub(crate) fn complete<F>(
    current_path: Option<&Path>,
    crate_root: Option<&Path>,
    src: &str,
    index: &LineIndex,
    tree: &Tree,
    analysis: Option<&FileAnalysis>,
    project: Option<&ProjectAnalysis>,
    pos: Position,
    encoding: Encoding,
    load_text: F,
) -> Vec<CompletionItem>
where
    F: Fn(&Path) -> Option<String>,
{
    let offset = index.offset(src, pos, encoding);
    let prefix_before = &src[..offset];
    let line_start = prefix_before.rfind('\n').map_or(0, |i| i + 1);
    let line_prefix = &src[line_start..offset];

    // 1. Inside `import { ... } from "|"` → suggest relative `.lipos` files.
    if let Some(items) = complete_import_path(current_path, line_prefix) {
        return items;
    }

    // 2. Inside `import { | } from "parts/row.lipos"` → suggest exported items from target.
    if let Some(items) =
        complete_import_names(current_path, crate_root, src, offset, project, &load_text)
    {
        return items;
    }

    // 3. Dot member access (`target.|`) — works even inside incomplete expressions/handlers.
    if let Some(receiver) = dot_receiver(line_prefix) {
        return complete_dot_member(receiver, src, tree, offset, analysis, project);
    }

    // 4. Inside `< | >` type angle brackets on a property declaration.
    if is_in_property_type(line_prefix) {
        return complete_types(analysis, project);
    }

    // Find enclosing Tree-sitter CST context around `offset`.
    let probe = offset.saturating_sub(1).min(src.len().saturating_sub(1));
    let leaf = tree.root_node().descendant_for_byte_range(probe, probe);

    // 5. Inside `animate prop { easing: | }`
    if let Some(node) = leaf {
        if find_ancestor(node, "animation").is_some() {
            if let Some(prop) = binding_lhs_on_line(line_prefix) {
                if prop == "easing" {
                    return analysis::easing_names()
                        .iter()
                        .map(|e| simple_item(e, CompletionItemKind::ENUM_MEMBER, "easing"))
                        .collect();
                }
            }
            return vec![
                snippet_item("duration", "duration: ${1:200ms};", "animation duration"),
                snippet_item("easing", "easing: ${1:ease_out};", "animation easing"),
            ];
        }
    }

    // 6. Inside an `element` (`Widget { ... }` or `MyComp { ... }`):
    //    Check whether the cursor is on the RHS of `prop: |` / `prop @= |` or at item start.
    if let Some(el_node) = leaf.and_then(|n| find_ancestor(n, "element")) {
        let el_name = el_node
            .child_by_field_name("type")
            .and_then(|n| src.get(n.byte_range()))
            .unwrap_or("");
        let in_handler = leaf.and_then(|n| find_ancestor(n, "handler")).is_some();

        if in_handler {
            return complete_expression_values(analysis, project, true);
        }

        if let Some(prop_name) = binding_lhs_on_line(line_prefix) {
            return complete_binding_rhs(el_name, prop_name, analysis, project);
        }

        let parent_el_name = el_node
            .parent()
            .and_then(|p| find_ancestor(p, "element"))
            .and_then(|p| p.child_by_field_name("type"))
            .and_then(|n| src.get(n.byte_range()));
        let existing_bindings = collect_existing_bindings(el_node, src);
        return complete_element_body(
            el_name,
            parent_el_name,
            &existing_bindings,
            analysis,
            project,
        );
    }

    // 7. Inside a `function_declaration` body or expression.
    if let Some(fn_node) = leaf.and_then(|n| find_ancestor(n, "function_declaration")) {
        let is_action = fn_node.child_by_field_name("body").is_some();
        return complete_expression_values(analysis, project, is_action);
    }

    // 8. Inside a `component_declaration` body.
    if leaf
        .and_then(|n| find_ancestor(n, "component_declaration"))
        .is_some()
    {
        return complete_component_body(analysis, project);
    }

    // 9. Top-level file items.
    complete_top_level()
}

fn find_ancestor<'a>(mut node: Node<'a>, kind: &str) -> Option<Node<'a>> {
    loop {
        if node.kind() == kind {
            return Some(node);
        }
        node = node.parent()?;
    }
}

fn dot_receiver(line_prefix: &str) -> Option<&str> {
    let trimmed = line_prefix.trim_end_matches(|c: char| c.is_ascii_alphanumeric() || c == '_');
    let before_dot = trimmed.strip_suffix('.')?;
    let start = before_dot
        .rfind(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .map_or(0, |i| i + 1);
    let ident = &before_dot[start..];
    (!ident.is_empty()).then_some(ident)
}

fn is_in_property_type(line_prefix: &str) -> bool {
    if let Some(lt) = line_prefix.rfind('<') {
        let after = &line_prefix[lt + 1..];
        let before = &line_prefix[..lt];
        return before.contains("property") && !after.contains('>');
    }
    false
}

/// If `line_prefix` looks like `    prop_name: ...` or `    prop_name @= ...` without a `;`,
/// return `Some("prop_name")`.
fn binding_lhs_on_line(line_prefix: &str) -> Option<&str> {
    // Only look after the last `{` or `;` on this line.
    let seg_start = line_prefix.rfind(['{', ';']).map_or(0, |i| i + 1);
    let seg = line_prefix[seg_start..].trim_start();
    let op_idx = seg.find("@=").or_else(|| seg.find(':'))?;
    // Ignore `::` paths and `=>` handlers.
    if seg[op_idx..].starts_with("::") || seg[..op_idx].contains("=>") {
        return None;
    }
    let lhs = seg[..op_idx].trim();
    if !lhs.is_empty() && lhs.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        Some(lhs)
    } else {
        None
    }
}

fn collect_existing_bindings(el_node: Node<'_>, src: &str) -> HashSet<String> {
    let mut out = HashSet::new();
    let mut cursor = el_node.walk();
    for child in el_node.children(&mut cursor) {
        if child.kind() == "binding" {
            if let Some(name) = child
                .child_by_field_name("name")
                .and_then(|n| src.get(n.byte_range()))
            {
                out.insert(name.to_string());
            }
        }
    }
    out
}

fn complete_top_level() -> Vec<CompletionItem> {
    vec![
        snippet_item(
            "component",
            "component ${1:App} {\n    $0\n}",
            "Declare a Lipos component",
        ),
        snippet_item(
            "import",
            "import { ${1:Name} } from \"${2:parts/item.lipos}\";",
            "Import components or types from another .lipos file",
        ),
        snippet_item(
            "struct",
            "struct ${1:Item} { ${2:name}: ${3:string} }",
            "Declare a data struct",
        ),
        snippet_item(
            "enum",
            "enum ${1:Status} { ${2:Active}, ${3:Idle} }",
            "Declare an enum",
        ),
        snippet_item(
            "extern struct",
            "extern struct ${1:Point} { ${2:x}: ${3:float} }",
            "Reference an external Rust struct",
        ),
        snippet_item(
            "extern enum",
            "extern enum ${1:Mode} { ${2:Light}, ${3:Dark} }",
            "Reference an external Rust enum",
        ),
        snippet_item(
            "extern type",
            "extern type ${1:Handle};",
            "Reference an opaque Rust type",
        ),
    ]
}

fn complete_types(
    analysis: Option<&FileAnalysis>,
    project: Option<&ProjectAnalysis>,
) -> Vec<CompletionItem> {
    let mut items: Vec<CompletionItem> = analysis::builtin_types()
        .iter()
        .map(|t| simple_item(t, CompletionItemKind::TYPE_PARAMETER, "built-in type"))
        .collect();
    let mut seen: HashSet<String> = items.iter().map(|i| i.label.clone()).collect();
    if let Some(a) = analysis {
        for t in &a.types {
            if seen.insert(t.name.clone()) {
                let kind = match t.kind {
                    TypeDeclKind::Struct(_) => CompletionItemKind::STRUCT,
                    TypeDeclKind::Enum(_) => CompletionItemKind::ENUM,
                    _ => CompletionItemKind::INTERFACE,
                };
                items.push(simple_item(&t.name, kind, "declared type"));
            }
        }
    }
    if let Some(proj) = project {
        for f in &proj.files {
            for t in &f.types {
                if seen.insert(t.name.clone()) {
                    items.push(simple_item(
                        &t.name,
                        CompletionItemKind::STRUCT,
                        &f.relative,
                    ));
                }
            }
        }
    }
    items
}

fn complete_component_body(
    analysis: Option<&FileAnalysis>,
    project: Option<&ProjectAnalysis>,
) -> Vec<CompletionItem> {
    let mut items = vec![
        snippet_item(
            "pub property",
            "pub property <${1:string}> ${2:name}: ${3:\"\"};",
            "Public reactive Signal property",
        ),
        snippet_item(
            "property",
            "property <${1:int}> ${2:count}: ${3:0};",
            "Private reactive Signal property",
        ),
        snippet_item(
            "callback",
            "callback ${1:submitted}(${2:value: string});",
            "Component callback event",
        ),
        snippet_item(
            "fn (pure)",
            "fn ${1:label}(${2:x: int}) -> ${3:string} { $0 }",
            "Pure reactive helper function",
        ),
        snippet_item(
            "pub fn",
            "pub fn ${1:reset}() {\n    $0\n}",
            "Public action method callable from Rust or parent",
        ),
        snippet_item("slot", "slot;", "Child slot placeholder"),
        snippet_item("if", "if ${1:cond} {\n    $0\n}", "Conditional UI node"),
        snippet_item(
            "for",
            "for ${1:item}[${2:i}] in ${3:items} {\n    $0\n}",
            "Repeated UI list node",
        ),
    ];
    append_elements(&mut items, analysis, project);
    items
}

fn complete_element_body(
    el_name: &str,
    parent_el_name: Option<&str>,
    existing: &HashSet<String>,
    analysis: Option<&FileAnalysis>,
    project: Option<&ProjectAnalysis>,
) -> Vec<CompletionItem> {
    let mut items = Vec::new();

    if let Some(w) = analysis::find_widget(el_name) {
        for p in &w.properties {
            if !existing.contains(p.name) {
                let op = if matches!(p.kind, PropKind::Out(_)) {
                    "@="
                } else {
                    ":"
                };
                items.push(prop_completion(p.name, op, &p.kind.to_string(), "0_"));
            }
        }
        for h in &w.handlers {
            let params_snip = if h.params.is_empty() {
                String::new()
            } else {
                let names: Vec<String> = (0..h.params.len())
                    .map(|i| format!("${{{}:arg{}}}", i + 1, i + 1))
                    .collect();
                format!("({})", names.join(", "))
            };
            let insert = format!("{}{params_snip} => {{\n    $0\n}}", h.name);
            let mut item = snippet_item(h.name, &insert, "widget event handler");
            item.kind = Some(CompletionItemKind::EVENT);
            item.sort_text = Some(format!("1_{}", h.name));
            items.push(item);
        }

        // Structured child suggestions when appropriate.
        match w.children {
            ChildRule::Tabs => items.push(snippet_item(
                "Tab",
                "Tab {\n    title: \"${1:Title}\";\n    $0\n}",
                "Tab page inside TabWidget",
            )),
            ChildRule::Table => items.push(snippet_item(
                "TableColumn",
                "TableColumn { title: \"${1:Name}\"; field: ${2:name}; width: ${3:120px}; }",
                "Column inside TableView",
            )),
            ChildRule::Accordion => items.push(snippet_item(
                "AccordionItem",
                "AccordionItem {\n    title: \"${1:Section}\";\n    $0\n}",
                "Section inside Accordion",
            )),
            ChildRule::Tree => items.push(snippet_item(
                "TreeItem",
                "TreeItem { label: \"${1:Item}\"; }",
                "Node inside TreeView",
            )),
            ChildRule::Sidebar => items.push(snippet_item(
                "SidebarItem",
                "SidebarItem { label: \"${1:Home}\"; }",
                "Item inside Sidebar",
            )),
            ChildRule::Descriptions => items.push(snippet_item(
                "DescriptionItem",
                "DescriptionItem { label: \"${1:Key}\"; Text { text: \"${2:Value}\"; } }",
                "Row inside DescriptionList",
            )),
            ChildRule::Pie => items.push(snippet_item(
                "PieSlice",
                "PieSlice { label: \"${1:Slice}\"; value: ${2:1.0}; }",
                "Slice inside PieChart",
            )),
            ChildRule::Menu => {
                items.push(snippet_item(
                    "MenuItem",
                    "MenuItem { title: \"${1:Action}\"; activated => { $0 } }",
                    "Menu entry",
                ));
                items.push(snippet_item(
                    "MenuSeparator",
                    "MenuSeparator {}",
                    "Menu divider",
                ));
            }
            ChildRule::Menus => items.push(snippet_item(
                "Menu",
                "Menu {\n    title: \"${1:File}\";\n    $0\n}",
                "Top-level menu inside MenuBar",
            )),
            ChildRule::None => {}
            _ => {
                items.push(snippet_item(
                    "if",
                    "if ${1:cond} {\n    $0\n}",
                    "Conditional node",
                ));
                items.push(snippet_item(
                    "for",
                    "for ${1:item} in ${2:items} {\n    $0\n}",
                    "Repeated node",
                ));
                items.push(snippet_item(
                    "PopupWindow",
                    "PopupWindow as ${1:menu} {\n    $0\n}",
                    "Anchored popup window",
                ));
                append_elements(&mut items, analysis, project);
            }
        }
    } else if let Some(sub) = analysis::find_sub_element(el_name) {
        for p in &sub.properties {
            if !existing.contains(p.name) {
                items.push(prop_completion(p.name, ":", &p.kind.to_string(), "0_"));
            }
        }
    } else {
        // Custom component: offer its `pub property`s and `callback`s.
        let comp = find_component(el_name, analysis, project);
        if let Some(c) = comp {
            for p in c.properties.iter().filter(|p| p.public) {
                if !existing.contains(&p.name) {
                    items.push(prop_completion(&p.name, ":", &p.ty, "0_"));
                }
            }
            for cb in &c.callbacks {
                let insert = format!("{} => {{\n    $0\n}}", cb.name);
                let mut item = snippet_item(&cb.name, &insert, "component callback");
                item.kind = Some(CompletionItemKind::EVENT);
                item.sort_text = Some(format!("1_{}", cb.name));
                items.push(item);
            }
            if c.slotted {
                append_elements(&mut items, analysis, project);
            }
        }
    }

    // Flex child properties when direct child of FlexRow / FlexColumn / Toolbar.
    if matches!(parent_el_name, Some("FlexRow" | "FlexColumn" | "Toolbar")) {
        for p in analysis::flex_child_properties() {
            if !existing.contains(p.name) {
                items.push(prop_completion(
                    p.name,
                    ":",
                    &format!("flex child: {}", p.kind),
                    "2_",
                ));
            }
        }
    }
    if parent_el_name == Some("Row") {
        for span_prop in ["colspan", "rowspan"] {
            if !existing.contains(span_prop) {
                items.push(prop_completion(
                    span_prop,
                    ":",
                    "grid cell span (int >= 1)",
                    "2_",
                ));
            }
        }
    }

    // Universal box decoration properties + `animate` / `states`.
    for p in analysis::box_properties() {
        if !existing.contains(p.name) && !items.iter().any(|i| i.label == p.name) {
            items.push(prop_completion(
                p.name,
                ":",
                &format!("box: {}", p.kind),
                "3_",
            ));
        }
    }
    items.push(snippet_item(
        "animate",
        "animate ${1:background} {\n    duration: ${2:200ms};\n    easing: ${3:ease_out};\n}",
        "Animate a value property",
    ));
    items.push(snippet_item(
        "states",
        "states {\n    ${1:active} when ${2:cond} {\n        $0\n    }\n}",
        "Conditional state overrides",
    ));

    items
}

fn complete_binding_rhs(
    el_name: &str,
    prop_name: &str,
    analysis: Option<&FileAnalysis>,
    project: Option<&ProjectAnalysis>,
) -> Vec<CompletionItem> {
    let mut items = Vec::new();
    let prop_kind = analysis::find_widget(el_name)
        .and_then(|w| w.properties.into_iter().find(|p| p.name == prop_name))
        .or_else(|| {
            analysis::find_sub_element(el_name)
                .and_then(|s| s.properties.into_iter().find(|p| p.name == prop_name))
        })
        .or_else(|| {
            analysis::flex_child_properties()
                .into_iter()
                .find(|p| p.name == prop_name)
        })
        .or_else(|| {
            analysis::box_properties()
                .into_iter()
                .find(|p| p.name == prop_name)
        })
        .map(|p| p.kind);

    if let Some(kind) = prop_kind {
        for kw in kind.keywords() {
            let mut item = simple_item(kw, CompletionItemKind::ENUM_MEMBER, &kind.to_string());
            item.sort_text = Some(format!("0_{kw}"));
            items.push(item);
        }
        if matches!(kind, PropKind::AssetImage | PropKind::AssetBytes) {
            let mut item = snippet_item(
                "image_url",
                "image_url(\"${1:icon.png}\")",
                "Embed local image/SVG asset",
            );
            item.sort_text = Some("0_image_url".to_string());
            items.push(item);
        }
        if matches!(kind, PropKind::Value(analysis::ValueKind::Brush)) {
            let mut item = snippet_item(
                "linear_gradient",
                "linear_gradient(${1:90}, ${2:#ff8800}, ${3:#ff0088})",
                "Linear gradient brush",
            );
            item.sort_text = Some("0_linear_gradient".to_string());
            items.push(item);
        }
    }

    items.extend(complete_expression_values(analysis, project, false));
    items
}

fn complete_expression_values(
    analysis: Option<&FileAnalysis>,
    project: Option<&ProjectAnalysis>,
    in_handler: bool,
) -> Vec<CompletionItem> {
    let mut items = Vec::new();
    let mut seen = HashSet::new();

    if let Some(a) = analysis {
        for c in &a.components {
            for p in &c.properties {
                if seen.insert(p.name.clone()) {
                    let mut it = simple_item(&p.name, CompletionItemKind::PROPERTY, &p.ty);
                    it.sort_text = Some(format!("1_{}", p.name));
                    items.push(it);
                }
            }
            for f in &c.functions {
                if (in_handler || f.is_pure) && seen.insert(f.name.clone()) {
                    let mut it = simple_item(&f.name, CompletionItemKind::FUNCTION, "component fn");
                    it.sort_text = Some(format!("2_{}", f.name));
                    items.push(it);
                }
            }
            if in_handler {
                for cb in &c.callbacks {
                    if seen.insert(cb.name.clone()) {
                        let mut it = simple_item(&cb.name, CompletionItemKind::EVENT, "callback");
                        it.sort_text = Some(format!("2_{}", cb.name));
                        items.push(it);
                    }
                }
            }
        }
        for t in &a.types {
            if seen.insert(t.name.clone()) {
                let kind = match t.kind {
                    TypeDeclKind::Enum(_) => CompletionItemKind::ENUM,
                    _ => CompletionItemKind::STRUCT,
                };
                items.push(simple_item(&t.name, kind, "type"));
            }
        }
    }
    if let Some(proj) = project {
        for f in &proj.files {
            for t in &f.types {
                if seen.insert(t.name.clone()) {
                    items.push(simple_item(
                        &t.name,
                        CompletionItemKind::STRUCT,
                        &f.relative,
                    ));
                }
            }
        }
    }

    for bf in analysis::builtin_functions() {
        let mut it = simple_item(bf.name, CompletionItemKind::FUNCTION, bf.signature);
        it.documentation = Some(Documentation::MarkupContent(MarkupContent {
            kind: MarkupKind::Markdown,
            value: bf.description.to_string(),
        }));
        it.sort_text = Some(format!("3_{}", bf.name));
        items.push(it);
    }
    items.push(simple_item("true", CompletionItemKind::KEYWORD, "bool"));
    items.push(simple_item("false", CompletionItemKind::KEYWORD, "bool"));
    items.push(simple_item(
        "self",
        CompletionItemKind::KEYWORD,
        "current component",
    ));
    items.push(snippet_item(
        "rust",
        "rust { $0 }",
        "Embedded Rust expression/statement",
    ));
    items
}

fn complete_dot_member(
    receiver: &str,
    src: &str,
    tree: &Tree,
    offset: usize,
    analysis: Option<&FileAnalysis>,
    project: Option<&ProjectAnalysis>,
) -> Vec<CompletionItem> {
    let mut items = Vec::new();

    // `self.` → all properties of enclosing component.
    if receiver == "self" {
        if let Some(a) = analysis {
            for c in &a.components {
                for p in &c.properties {
                    items.push(simple_item(&p.name, CompletionItemKind::PROPERTY, &p.ty));
                }
            }
        }
        return items;
    }

    // Enum variants (`Mood.`)
    if let Some(variants) = find_enum_variants(receiver, analysis, project) {
        for v in variants {
            items.push(simple_item(&v, CompletionItemKind::ENUM_MEMBER, receiver));
        }
        return items;
    }

    // Check if `receiver` is a named element (`Element as receiver`) in CST or analysis.
    if let Some(el_ty) = find_alias_element_type(receiver, src, tree, offset) {
        if el_ty == "PopupWindow" {
            return vec![
                snippet_item("show", "show()", "Open popup below anchor element"),
                snippet_item("show_at", "show_at(${1:x}, ${2:y})", "Open popup at (x, y)"),
                snippet_item("close", "close()", "Close popup"),
            ];
        }
        if let Some(w) = analysis::find_widget(&el_ty) {
            for m in &w.members {
                let ro = if m.read_only { " (read-only)" } else { "" };
                items.push(simple_item(
                    m.name,
                    CompletionItemKind::PROPERTY,
                    &format!("{}{ro}", m.kind),
                ));
            }
            if w.focusable {
                items.push(snippet_item(
                    "focus",
                    "focus()",
                    "Give keyboard focus to element",
                ));
            }
            return items;
        }
        if let Some(comp) = find_component(&el_ty, analysis, project) {
            for p in comp.properties.iter().filter(|p| p.public) {
                items.push(simple_item(&p.name, CompletionItemKind::PROPERTY, &p.ty));
            }
            for f in comp.functions.iter().filter(|f| f.public) {
                items.push(simple_item(&f.name, CompletionItemKind::METHOD, "pub fn"));
            }
            return items;
        }
    }

    // Check property type: list model methods (`push`, `length`, ...) or struct fields (`Date`, `Time`, user struct).
    if let Some(a) = analysis {
        for c in &a.components {
            if let Some(p) = c.properties.iter().find(|p| p.name == receiver) {
                if p.ty.starts_with('[') && p.ty.ends_with(']') {
                    return vec![
                        simple_item("length", CompletionItemKind::PROPERTY, "int (row count)"),
                        snippet_item("push", "push(${1:item})", "Append a row"),
                        snippet_item(
                            "insert",
                            "insert(${1:index}, ${2:item})",
                            "Insert row at index",
                        ),
                        snippet_item("remove", "remove(${1:index})", "Remove row at index"),
                        snippet_item("clear", "clear()", "Remove all rows"),
                    ];
                }
                append_struct_fields(&p.ty, analysis, project, &mut items);
                return items;
            }
        }
    }

    // Built-in `KeyEvent` fields (`event.`).
    if receiver == "event" {
        for (name, ty) in [
            ("text", "string"),
            ("key", "string"),
            ("shift", "bool"),
            ("ctrl", "bool"),
            ("alt", "bool"),
            ("logo", "bool"),
        ] {
            items.push(simple_item(name, CompletionItemKind::FIELD, ty));
        }
    }

    items
}

fn find_alias_element_type(
    receiver: &str,
    src: &str,
    tree: &Tree,
    _offset: usize,
) -> Option<String> {
    fn walk(node: Node<'_>, receiver: &str, src: &str) -> Option<String> {
        if node.kind() == "element" {
            if let Some(alias) = node.child_by_field_name("alias") {
                if src.get(alias.byte_range()) == Some(receiver) {
                    return node
                        .child_by_field_name("type")
                        .and_then(|t| src.get(t.byte_range()))
                        .map(String::from);
                }
            }
        }
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            if let Some(found) = walk(child, receiver, src) {
                return Some(found);
            }
        }
        None
    }
    walk(tree.root_node(), receiver, src)
}

fn append_struct_fields(
    ty_name: &str,
    analysis: Option<&FileAnalysis>,
    project: Option<&ProjectAnalysis>,
    out: &mut Vec<CompletionItem>,
) {
    match ty_name {
        "Date" => {
            for f in ["year", "month", "day"] {
                out.push(simple_item(f, CompletionItemKind::FIELD, "int"));
            }
            return;
        }
        "Time" => {
            for f in ["hour", "minute"] {
                out.push(simple_item(f, CompletionItemKind::FIELD, "int"));
            }
            return;
        }
        _ => {}
    }
    let all_types = analysis.into_iter().flat_map(|a| a.types.iter()).chain(
        project
            .into_iter()
            .flat_map(|p| p.files.iter().flat_map(|f| f.types.iter())),
    );
    for t in all_types {
        if t.name == ty_name {
            if let TypeDeclKind::Struct(fields) = &t.kind {
                for f in fields {
                    out.push(simple_item(&f.name, CompletionItemKind::FIELD, &f.ty));
                }
                return;
            }
        }
    }
}

fn find_enum_variants(
    name: &str,
    analysis: Option<&FileAnalysis>,
    project: Option<&ProjectAnalysis>,
) -> Option<Vec<String>> {
    let all_types = analysis.into_iter().flat_map(|a| a.types.iter()).chain(
        project
            .into_iter()
            .flat_map(|p| p.files.iter().flat_map(|f| f.types.iter())),
    );
    for t in all_types {
        if t.name == name {
            if let TypeDeclKind::Enum(vs) = &t.kind {
                return Some(vs.iter().map(|(v, _)| v.clone()).collect());
            }
        }
    }
    None
}

fn find_component<'a>(
    name: &str,
    analysis: Option<&'a FileAnalysis>,
    project: Option<&'a ProjectAnalysis>,
) -> Option<&'a analysis::ComponentInfo> {
    if let Some(a) = analysis {
        if let Some(c) = a.components.iter().find(|c| c.name == name) {
            return Some(c);
        }
    }
    if let Some(p) = project {
        for f in &p.files {
            if let Some(c) = f.components.iter().find(|c| c.name == name) {
                return Some(c);
            }
        }
    }
    None
}

fn append_elements(
    items: &mut Vec<CompletionItem>,
    analysis: Option<&FileAnalysis>,
    project: Option<&ProjectAnalysis>,
) {
    let mut seen: HashSet<String> = items.iter().map(|i| i.label.clone()).collect();
    for w in analysis::widgets() {
        if seen.insert(w.name.to_string()) {
            let mut it = snippet_item(
                w.name,
                &format!("{} {{\n    $0\n}}", w.name),
                "built-in widget",
            );
            it.kind = Some(CompletionItemKind::CLASS);
            it.sort_text = Some(format!("4_{}", w.name));
            items.push(it);
        }
    }
    let comps = analysis
        .into_iter()
        .flat_map(|a| a.components.iter())
        .chain(
            project
                .into_iter()
                .flat_map(|p| p.files.iter().flat_map(|f| f.components.iter())),
        );
    for c in comps {
        if seen.insert(c.name.clone()) {
            let mut it = snippet_item(&c.name, &format!("{} {{\n    $0\n}}", c.name), "component");
            it.kind = Some(CompletionItemKind::CLASS);
            it.sort_text = Some(format!("3_{}", c.name));
            items.push(it);
        }
    }
}

fn complete_import_path(
    current_path: Option<&Path>,
    line_prefix: &str,
) -> Option<Vec<CompletionItem>> {
    let trimmed = line_prefix.trim_start();
    if !trimmed.starts_with("import") {
        return None;
    }
    let from_idx = trimmed.find("from")?;
    let after_from = &trimmed[from_idx + 4..];
    let q = after_from.find('"')?;
    let typed = &after_from[q + 1..];
    if typed.contains('"') {
        return None;
    }
    let dir = current_path?.parent()?;
    let mut out = Vec::new();
    collect_relative_lipos(dir, dir, current_path, &mut out);
    Some(
        out.into_iter()
            .map(|rel| simple_item(&rel, CompletionItemKind::FILE, ".lipos module"))
            .collect(),
    )
}

fn is_skipped_import_dir(name: &OsStr) -> bool {
    matches!(
        name.to_str(),
        Some("target" | ".git" | "node_modules" | "build" | ".gradle" | ".vscode")
    )
}

fn collect_relative_lipos(base: &Path, dir: &Path, exclude: Option<&Path>, out: &mut Vec<String>) {
    if out.len() >= MAX_IMPORT_PATH_CANDIDATES {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let exclude_norm = exclude.map(normalize_fs_path);
    for entry in entries.flatten() {
        if out.len() >= MAX_IMPORT_PATH_CANDIDATES {
            break;
        }
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_symlink() {
            continue;
        }
        let p = entry.path();
        if ft.is_dir() {
            if !is_skipped_import_dir(&entry.file_name()) {
                collect_relative_lipos(base, &p, exclude, out);
            }
        } else if ft.is_file()
            && p.extension().and_then(|e| e.to_str()) == Some("lipos")
            && exclude_norm.as_deref() != Some(normalize_fs_path(&p).as_path())
        {
            if let Ok(rel) = p.strip_prefix(base) {
                let s = rel
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("/");
                out.push(s);
            }
        }
    }
}

fn complete_import_names<F>(
    current_path: Option<&Path>,
    crate_root: Option<&Path>,
    src: &str,
    offset: usize,
    project: Option<&ProjectAnalysis>,
    load_text: &F,
) -> Option<Vec<CompletionItem>>
where
    F: Fn(&Path) -> Option<String>,
{
    let line_start = src[..offset].rfind('\n').map_or(0, |i| i + 1);
    let line_end = src[offset..].find('\n').map_or(src.len(), |i| offset + i);
    let line = &src[line_start..line_end];
    let col = offset - line_start;
    let trimmed = line.trim_start();
    if !trimmed.starts_with("import") {
        return None;
    }
    let open = line.find('{')?;
    let close = line.find('}')?;
    if !(open < col && col <= close) {
        return None;
    }
    let after_from = line[close..].split("from").nth(1)?;
    let q1 = after_from.find('"')?;
    let rest = &after_from[q1 + 1..];
    let q2 = rest.find('"')?;
    let rel_path = &rest[..q2];
    let raw_target = current_path?.parent()?.join(rel_path);
    let target = normalize_fs_path(&raw_target);

    // Ensure the resolved import target stays within the crate root.
    if let Some(root) = crate_root {
        let norm_root = normalize_fs_path(root);
        if !target.starts_with(&norm_root) {
            return Some(Vec::new());
        }
    }

    let project_file = project.and_then(|p| {
        p.file(&target).or_else(|| {
            p.files.iter().find(|f| {
                f.path
                    .as_deref()
                    .is_some_and(|fp| normalize_fs_path(fp) == target)
            })
        })
    });

    let owned_fallback;
    let file = if let Some(f) = project_file {
        f
    } else {
        let text = load_text(&target)?;
        owned_fallback = analysis::analyze_source(&text, target.to_str());
        &owned_fallback
    };

    let mut items = Vec::new();
    for c in &file.components {
        items.push(simple_item(&c.name, CompletionItemKind::CLASS, "component"));
    }
    for t in &file.types {
        items.push(simple_item(&t.name, CompletionItemKind::STRUCT, "type"));
    }
    Some(items)
}

fn simple_item(label: &str, kind: CompletionItemKind, detail: &str) -> CompletionItem {
    CompletionItem {
        label: label.to_string(),
        kind: Some(kind),
        detail: Some(detail.to_string()),
        ..CompletionItem::default()
    }
}

fn prop_completion(name: &str, op: &str, detail: &str, sort_prefix: &str) -> CompletionItem {
    CompletionItem {
        label: name.to_string(),
        kind: Some(CompletionItemKind::PROPERTY),
        detail: Some(detail.to_string()),
        insert_text: Some(format!("{name}{op} $0;")),
        insert_text_format: Some(InsertTextFormat::SNIPPET),
        sort_text: Some(format!("{sort_prefix}{name}")),
        ..CompletionItem::default()
    }
}

fn snippet_item(label: &str, snippet: &str, detail: &str) -> CompletionItem {
    CompletionItem {
        label: label.to_string(),
        kind: Some(CompletionItemKind::SNIPPET),
        detail: Some(detail.to_string()),
        insert_text: Some(snippet.to_string()),
        insert_text_format: Some(InsertTextFormat::SNIPPET),
        ..CompletionItem::default()
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    #[test]
    fn completes_import_names_from_fallback_loader_when_project_lacks_target() {
        let root = PathBuf::from("/tmp/lipos-comp-unit");
        let app_path = root.join("ui/app.lipos");
        let badge_path = root.join("ui/parts/badge.lipos");
        let badge_src = "\
struct BadgeTone { label: string }
component ToneBadge {
    pub property <string> label: \"ok\";
    Text { text: label; }
}
";
        let src =
            "import {  } from \"./parts/badge.lipos\";\ncomponent App { Text { text: \"hi\"; } }\n";
        let idx = LineIndex::new(src);
        let mut parser = tree_sitter::Parser::new();
        parser
            .set_language(&tree_sitter_lipos::LANGUAGE.into())
            .unwrap();
        let tree = parser.parse(src, None).unwrap();

        // Cursor inside `{ | }` on line 0, col 9, with `project = None`.
        let items = complete(
            Some(&app_path),
            Some(&root),
            src,
            &idx,
            &tree,
            None,
            None,
            Position::new(0, 9),
            Encoding::Utf16,
            |p| (p == badge_path).then(|| badge_src.to_string()),
        );
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert!(
            labels.contains(&"ToneBadge") && labels.contains(&"BadgeTone"),
            "expected ToneBadge & BadgeTone in import completion, got: {labels:?}"
        );

        // Path traversal outside crate root is blocked.
        let escape_src = "import {  } from \"../../secret.lipos\";\n";
        let escape_idx = LineIndex::new(escape_src);
        let escape_tree = parser.parse(escape_src, None).unwrap();
        let escape_items = complete(
            Some(&app_path),
            Some(&root),
            escape_src,
            &escape_idx,
            &escape_tree,
            None,
            None,
            Position::new(0, 9),
            Encoding::Utf16,
            |_| Some("component Secret { Text { text: \"x\"; } }\n".to_string()),
        );
        assert!(
            escape_items.is_empty(),
            "import completion must not read outside crate root"
        );
    }
}
