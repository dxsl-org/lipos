// SPDX-License-Identifier: MIT OR Apache-2.0
//! Diagnostics for structured containers: `Accordion`, `TreeView`, `Sidebar`,
//! `DescriptionList`, `HoverCard`, and `PieChart`.

use lipos_compiler::{compile, Options};

fn one_error(body: &str) -> String {
    let src = format!("component T {{\n    Column {{ {body} }}\n}}");
    let diags = match compile(&src, &Options::file("t.lipos")) {
        Ok(out) => panic!("expected error for `{body}`, got:\n{}", out.rust),
        Err(d) => d,
    };
    assert_eq!(
        diags.len(),
        1,
        "expected 1 error for `{body}`, got {diags:#?}"
    );
    diags[0].message.clone()
}

#[test]
fn stray_container_items_name_their_parent_widget() {
    assert!(
        one_error("AccordionItem { title: \"a\"; Text { text: \"x\"; } }")
            .contains("inside an `Accordion`")
    );
    assert!(one_error("TreeItem { label: \"a\"; }").contains("inside a `TreeView`"));
    assert!(one_error("SidebarItem { label: \"a\"; }").contains("inside a `Sidebar`"));
    assert!(
        one_error("DescriptionItem { label: \"a\"; Text { text: \"x\"; } }")
            .contains("inside a `DescriptionList`")
    );
    assert!(one_error("PieSlice { label: \"a\"; value: 1; }").contains("inside a `PieChart`"));
}

#[test]
fn container_items_require_mandatory_properties_and_children() {
    assert!(
        one_error("Accordion { AccordionItem { Text { text: \"x\"; } } }")
            .contains("AccordionItem needs `title`")
    );
    assert!(one_error("TreeView { TreeItem { } }").contains("TreeItem needs `label`"));
    assert!(one_error("Sidebar { SidebarItem { } }").contains("SidebarItem needs `label`"));
    assert!(
        one_error("DescriptionList { DescriptionItem { Text { text: \"x\"; } } }")
            .contains("DescriptionItem needs `label`")
    );
    assert!(one_error("PieChart { PieSlice { label: \"a\"; } }").contains("PieSlice needs `value`"));
    assert!(one_error("HoverCard { Text { text: \"only one\"; } }")
        .contains("HoverCard holds two children"));
}
