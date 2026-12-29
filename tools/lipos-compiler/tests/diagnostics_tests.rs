// SPDX-License-Identifier: MIT OR Apache-2.0
//! Invalid `.lipos` is an error at the offending text, never wrong output.

use lipos_compiler::{compile, Diagnostic, Options};

fn errors(src: &str) -> Vec<Diagnostic> {
    match compile(src, &Options::file("t.lipos")) {
        Ok(out) => panic!("expected errors, got:\n{}", out.rust),
        Err(diags) => diags,
    }
}

/// The single error for `body` inside a component's column, and the source
/// text it points at.
fn error_in(body: &str) -> (String, String) {
    let src = format!(
        "component T {{\n    property <int> n: 0;\n    property <string> s: \"\";\n    \
         Column {{ {body} }}\n}}"
    );
    let diags = errors(&src);
    assert_eq!(diags.len(), 1, "expected one error, got {diags:#?}");
    let d = &diags[0];
    (d.message.clone(), src[d.span.clone()].to_string())
}

fn assert_error(body: &str, message: &str, at: &str) {
    let (got, text) = error_in(body);
    assert!(
        got.contains(message),
        "`{body}`: message `{got}` lacks `{message}`"
    );
    assert_eq!(text, at, "`{body}`: error points at `{text}`");
}

#[test]
fn unsupported_values_are_errors_at_the_value() {
    assert_error(
        "Column { gap: 50%; }",
        "percentages are not supported",
        "50%",
    );
    assert_error("Column { gap: 8em; }", "unit `em` is not supported", "8em");
    assert_error("Text { color: #ff00f; }", "a colour is", "#ff00f");
    assert_error(
        "FlexRow { justify: centre; }",
        "expected one of: start, end, center",
        "centre",
    );
    assert_error(
        "FlexRow { wrap: yes; }",
        "expected one of: no_wrap, wrap",
        "yes",
    );
    assert_error("Text { text: \"a\" + 1; }", "join text with", "\"a\" + 1");
    assert_error("Column { padding: n; }", "`n` cannot be read here", "n");
    assert_error("Text { text: \"\\q\"; }", "unknown escape `\\q`", "\\q");
}

#[test]
fn malformed_expressions_are_syntax_errors() {
    assert_error(
        "Text { text: n > 0 ? \"a\" \"c\"; }",
        "expected `:`",
        "\"c\"",
    );
    assert_error("Text { text: ) ; }", "expected an expression", ")");
    assert_error("Text { text: 1 < n < 3; }", "comparisons do not chain", "<");
    assert_error("Text { text: \"\\{}\"; }", "holds no expression", "\\{}");
}

#[test]
fn reserved_and_removed_syntax_is_rejected_by_name() {
    let one = |src: &str| errors(src).remove(0).message;
    assert!(one("export component T { Text { } }").contains("drop `export`"));
    assert!(one("component T { states x { } }").contains("`states` is a reserved word"));
    assert!(one("component T { animate x { } }").contains("`animate` is a reserved word"));
    assert!(one("component T { in-out property <int> n; }")
        .contains("`in-out` is not a property visibility"));
    assert!(one("component T { Text { text #= \"a\"; } }").contains("`#=` was removed"));
    assert!(one("component T { Text { @ } }").contains("found `@`"));
}

#[test]
fn widgets_properties_and_handlers_are_checked_against_the_table() {
    assert_error("VBox { }", "did you mean `Column`?", "VBox");
    assert_error("Column { spacing: 4px; }", "did you mean `gap`?", "spacing");
    assert_error("Dialog { }", "build it in Rust", "Dialog");
    assert_error("Text { grow: 1; }", "inside FlexRow and FlexColumn", "grow");
    assert_error("Button { pressed => { } }", "it has clicked", "pressed");
    assert_error(
        "Slider { changed(a, b) => { } }",
        "takes 1 parameter",
        "changed",
    );
    assert_error(
        "Text { text: \"a\"; text: \"b\"; }",
        "`text` is set twice",
        "text",
    );
    assert_error("Text { text @= s; }", "does not write it back", "text");
    assert_error("Slider { value @= s; }", "`s` is string", "s");
    assert_error("Drawing { }", "Drawing needs `paint`", "Drawing");
    assert_error("Card { }", "Card needs a child", "Card");
    assert_error("Button { clicked => { s += 1; } }", "take numbers", "s");
    assert_error(
        "Button { clicked => { x = 1; } }",
        "only properties, members of named elements, list rows and their fields can be assigned",
        "x",
    );
}

#[test]
fn names_that_would_break_the_generated_rust_are_errors() {
    let msgs = |src: &str| -> Vec<String> { errors(src).into_iter().map(|d| d.message).collect() };
    assert!(msgs("component T { property <int> type; Text {} }")[0].contains("Rust keyword"));
    assert!(msgs("component Signal { Text {} }")[0].contains("name the generated code uses"));
    assert!(msgs("component T { Text {} } component T { Text {} }")[0].contains("declared twice"));
    assert!(
        msgs("component T { property <int> n; property <int> n; Text {} }")[0]
            .contains("declared twice")
    );
    assert!(
        msgs("component T { property <int> n; Column { for n in [1] { Text {} } } }")[0]
            .contains("already a name here")
    );
    assert!(msgs("component T { T { } }")[0].contains("cannot contain itself"));

    // Multi-hop mutual component recursion (2-hop and 3-hop).
    let two_hop = msgs("component A { B {} } component B { A {} }");
    assert_eq!(two_hop.len(), 1, "{two_hop:?}");
    assert!(
        two_hop[0].contains("cannot contain itself: A → B → A"),
        "{two_hop:?}"
    );
    let three_hop = msgs(
        "component A { Column { B {} } } component B { if true { C {} } } component C { A {} }",
    );
    assert_eq!(three_hop.len(), 1, "{three_hop:?}");
    assert!(
        three_hop[0].contains("cannot contain itself: A → B → C → A"),
        "{three_hop:?}"
    );

    // Reserved Rust prelude names cannot be declared as components, structs, or enums.
    for prelude in [
        "Default",
        "Option",
        "None",
        "Some",
        "Clone",
        "Copy",
        "Debug",
        "PartialEq",
        "Eq",
        "Result",
        "Ok",
        "Err",
        "Box",
        "Vec",
        "String",
    ] {
        let comp_err = msgs(&format!("component {prelude} {{ Text {{}} }}"));
        assert!(
            comp_err.iter().any(|m| m.contains("generated code uses")),
            "component {prelude}: {comp_err:?}"
        );
        let struct_err = msgs(&format!(
            "struct {prelude} {{ x: int }} component T {{ Text {{}} }}"
        ));
        assert!(
            struct_err.iter().any(|m| m.contains("generated code uses")),
            "struct {prelude}: {struct_err:?}"
        );
        let enum_err = msgs(&format!(
            "enum {prelude} {{ A }} component T {{ Text {{}} }}"
        ));
        assert!(
            enum_err.iter().any(|m| m.contains("generated code uses")),
            "enum {prelude}: {enum_err:?}"
        );
    }

    // Reserved inherent method names and `on_<cb>` collisions.
    assert!(msgs("component T { pub fn new() { } Text {} }")[0]
        .contains("method name the generated component uses"));
    assert!(msgs("component T { pub fn into_node() { } Text {} }")[0]
        .contains("method name the generated component uses"));
    assert!(
        msgs("component T { pub fn with_children() { } Column { slot; } }")[0]
            .contains("method name the generated component uses")
    );
    assert!(
        msgs("component T { pub fn set_children() { } Column { slot; } }")[0]
            .contains("method name the generated component uses")
    );
    // Without `slot;`, `with_children` and `set_children` are not generated.
    compile(
        "component T { pub fn with_children() { } pub fn set_children() { } Text {} }",
        &Options::default(),
    )
    .expect("with_children/set_children allowed without slot;");
    assert!(
        msgs("component T { callback saved(); pub fn on_saved() { } Text {} }")[0]
            .contains("collides with the generated `on_saved` setter")
    );
    assert!(
        msgs("component T { pub fn on_saved() { } callback saved(); Text {} }")[0]
            .contains("collides with the generated `on_saved` setter")
    );
}

#[test]
fn every_problem_is_reported_with_file_line_and_snippet() {
    let diags = errors("component T {\n    VBox { }\n    Text { colour: #fff; }\n}\n");
    assert_eq!(diags.len(), 2);
    assert_eq!((diags[1].line, diags[1].column), (3, 12));
    assert_eq!(
        diags[0].to_string(),
        "t.lipos:2:5: unknown widget `VBox`; did you mean `Column`?\n  |\n2 |     VBox { }\n  |     ^^^^"
    );
    let non_ascii = errors("component T { Text { text: 1 × 2; } }").remove(0);
    assert!(non_ascii.message.contains("unexpected character `×`"));
    let rendered = non_ascii.to_string();
    let underline = rendered.lines().last().unwrap();
    assert_eq!(
        underline.chars().filter(|&c| c == '^').count(),
        1,
        "single non-ASCII char `×` should get 1 caret, got:\n{rendered}"
    );

    // Multi-byte UTF-8 span underline counts Unicode scalar chars, not UTF-8 bytes.
    let utf8_diag = errors("component T { Text { text: \"Tiếng Việt\" + 1; } }").remove(0);
    let utf8_rendered = utf8_diag.to_string();
    let utf8_underline = utf8_rendered.lines().last().unwrap();
    assert_eq!(
        utf8_underline.chars().filter(|&c| c == '^').count(),
        "\"Tiếng Việt\" + 1".chars().count(),
        "underline should match Unicode scalar char count, got:\n{utf8_rendered}"
    );
}

#[test]
fn rust_block_with_utf8_escaped_chars_and_raw_c_string_compiles() {
    let src = r##"component T {
    Button {
        text: "go";
        clicked => {
            rust { /* Tiếng Việt */ let α = '\''; let c = cr#"a } b"#; match α { '\''|'{' => {} _ => {} } }
        }
    }
}"##;
    let out = compile(src, &Options::default()).expect("utf8 rust block compiles");
    assert!(out.rust.contains(r##"cr#"a } b"#"##));
}

#[test]
fn cli_rejects_check_and_in_place_without_fmt() {
    let bin = env!("CARGO_BIN_EXE_lipos-compiler");
    for flag in ["--check", "-i", "--in-place"] {
        let output = std::process::Command::new(bin)
            .args([flag, "nonexistent.lipos"])
            .output()
            .expect("spawn lipos-compiler");
        assert!(
            !output.status.success(),
            "expected non-zero exit for `{flag}` without `--fmt`"
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("--fmt"),
            "expected `--fmt` hint in stderr for `{flag}`, got: {stderr}"
        );
    }
}
