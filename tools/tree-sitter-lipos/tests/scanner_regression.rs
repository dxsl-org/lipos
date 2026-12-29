// SPDX-License-Identifier: MIT OR Apache-2.0
//! Regression tests for the `tree-sitter-lipos` external scanner (`scanner.c`).

use tree_sitter::{Node, Parser};

fn lipos_parser() -> Parser {
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_lipos::LANGUAGE.into())
        .expect("load tree-sitter-lipos grammar");
    parser
}

fn collect_string_contents<'a>(node: Node<'a>, src: &'a str, out: &mut Vec<(&'a str, bool)>) {
    if node.kind() == "string_content" {
        let in_string = node.parent().is_some_and(|p| p.kind() == "string_literal");
        out.push((&src[node.byte_range()], in_string));
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        collect_string_contents(child, src, out);
    }
}

#[test]
fn incomplete_buffer_does_not_swallow_code_as_string_content() {
    let mut parser = lipos_parser();
    let samples = [
        "component App {\n    Button {\n        variant: \n    }\n    Text { text: \"ok\"; }\n}\n",
        "component App {\n    Button {\n        text:\n",
        "import {  } from \"./parts/badge.lipos\";\ncomponent App { Column { Button { text: \"hi\"; } } }\n",
    ];

    for src in samples {
        let tree = parser.parse(src, None).expect("parse incomplete buffer");
        let mut contents = Vec::new();
        collect_string_contents(tree.root_node(), src, &mut contents);
        for (text, in_string) in &contents {
            assert!(
                *in_string,
                "error recovery produced stray `string_content` outside `string_literal`: `{text}` in:\n{}",
                tree.root_node().to_sexp()
            );
            assert!(
                !text.contains("Button") && !text.contains("component") && !text.contains("Text"),
                "code was swallowed into `string_content`: `{text}` in:\n{}",
                tree.root_node().to_sexp()
            );
        }
    }
}

#[test]
fn rust_block_parses_raw_and_quoted_c_strings_with_braces() {
    let mut parser = lipos_parser();
    let src = "\
component App {
    pub fn run() {
        rust {
            let s = cr#\"a } b\"#;
            let s2 = cr\"x } y\";
            let s3 = c\"p } q\";
            let s4 = br#\"m } n\"#;
            let count = 42;
            let crate_val = crate::foo();
        }
    }
    Text { text: \"done\"; }
}
";
    let tree = parser.parse(src, None).expect("parse rust block");
    assert!(
        !tree.root_node().has_error(),
        "expected zero parse errors for raw C-string inside rust block, got:\n{}",
        tree.root_node().to_sexp()
    );
}
