// SPDX-License-Identifier: MIT OR Apache-2.0
//! Tests for `lipos_compiler::format::format_source`: comment preservation,
//! `rust { ... }` verbatim handling, idempotency, and compiled-Rust equivalence
//! across every `.lipos` file in the workspace.

use std::path::{Path, PathBuf};

use lipos_compiler::format::format_source;
use lipos_compiler::{compile, Options};

fn collect_lipos(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_lipos(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("lipos") {
            out.push(path);
        }
    }
}

#[test]
fn preserves_comments_rust_blocks_and_literals() {
    let messy = r#"// Top file comment
component   Counter{
    /* block comment */
    pub   property <  int > count :0; // inline comment
    Column{padding:8px;gap:4px;
        Text{text:"Count: \{count}";color:#ff0;}
        Button{text:"+1";clicked=>{count+=1;rust { let _x = "a // b"; }}}
    }
}
"#;
    let formatted = format_source(messy).expect("valid .lipos formats cleanly");
    assert!(formatted.contains("// Top file comment"));
    assert!(formatted.contains("/* block comment */"));
    assert!(formatted.contains("// inline comment"));
    assert!(formatted.contains(r#"rust { let _x = "a // b"; }"#));
    assert!(formatted.contains("#ff0"));
    assert!(formatted.contains("pub property <int> count: 0;"));

    // Idempotent on second pass.
    let second = format_source(&formatted).expect("second format pass succeeds");
    assert_eq!(formatted, second, "formatter must be idempotent");

    // Compiled Rust is identical before and after formatting.
    let orig_rs = compile(messy, &Options::default()).unwrap().rust;
    let fmt_rs = compile(&formatted, &Options::default()).unwrap().rust;
    assert_eq!(orig_rs, fmt_rs);
}

#[test]
fn rejects_broken_syntax_without_mutating() {
    let broken = "component Broken { Button { text: ";
    assert!(format_source(broken).is_err());
}

#[test]
fn formats_all_workspace_lipos_files_idempotently_with_identical_codegen() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let roots = [
        manifest_dir.join("../../examples/ui"),
        manifest_dir.join("../../examples/mobile-showcase/ui"),
        manifest_dir.join("tests/fixtures"),
    ];
    let mut files = Vec::new();
    for root in &roots {
        collect_lipos(root, &mut files);
    }
    files.sort();
    assert!(files.len() >= 50, "expected >= 50 .lipos files");

    for file in &files {
        let src = std::fs::read_to_string(file).expect("read .lipos");
        let once = format_source(&src)
            .unwrap_or_else(|e| panic!("format_source failed on {}: {e}", file.display()));
        let twice = format_source(&once)
            .unwrap_or_else(|e| panic!("second format_source failed on {}: {e}", file.display()));
        assert_eq!(
            once,
            twice,
            "format_source is not idempotent on {}:\n--- ONCE ---\n{once}\n--- TWICE ---\n{twice}",
            file.display()
        );

        // For standalone files without `import`, verify compiled Rust matches byte-for-byte.
        if !src.contains("import ") {
            if let Ok(orig_out) = compile(&src, &Options::default()) {
                let fmt_out = compile(&once, &Options::default()).unwrap_or_else(|e| {
                    panic!(
                        "formatted {} failed to compile: {e:?}\n--- FORMATTED ---\n{once}",
                        file.display()
                    )
                });
                assert_eq!(
                    orig_out.rust,
                    fmt_out.rust,
                    "codegen changed after formatting {}",
                    file.display()
                );
            }
        }
    }
}

fn assert_format_idempotent(src: &str) -> String {
    let once = format_source(src).unwrap_or_else(|e| panic!("format failed: {e}\n{src}"));
    let twice =
        format_source(&once).unwrap_or_else(|e| panic!("second format failed: {e}\n{once}"));
    assert_eq!(
        once, twice,
        "formatter not idempotent:\n--- ONCE ---\n{once}\n--- TWICE ---\n{twice}"
    );
    once
}

#[test]
fn preserves_rust_block_trailing_spaces_and_crlf_byte_for_byte() {
    let rust_body = " let s = \"keep trailing   \r\n   spaces  \n\"; ";
    let src = format!(
        "component T {{\r\n    /* multi\r\n     * comment */\r\n    Button {{\r\n        clicked => {{\r\n            rust {{{rust_body}}}\r\n        }}\r\n    }}\r\n}}\r\n"
    );
    let formatted = assert_format_idempotent(&src);
    assert!(
        formatted.contains(&format!("rust {{{rust_body}}}")),
        "Tok::Rust mutated:\n{formatted:?}"
    );
    // Outside `rust { ... }`, CRLF is normalized to LF.
    let without_rust = formatted.replace(rust_body, "");
    assert!(
        !without_rust.contains('\r'),
        "CRLF leaked outside Tok::Rust:\n{without_rust:?}"
    );
}

#[test]
fn inline_braces_break_lines_at_statement_element_fn_and_component_levels() {
    let src = "\
struct P { x: int }
component Empty {}
component Demo {
    property <P> p: P { x: 1 };
    fn f() -> int { 1 }
    fn g() -> int { 2 }
    Column {
        Spacer {}
        Divider {}
        Menu { MenuSeparator {} MenuItem { text: \"a\"; } }
        Button {
            clicked => {}
            text: \"hi\";
        }
        if true {} else {}
        Text { text: \"end\"; }
    }
}
";
    let formatted = assert_format_idempotent(src);
    assert!(
        formatted.contains("component Empty { }\n\ncomponent Demo {\n"),
        "{formatted}"
    );
    assert!(
        formatted.contains("    fn f() -> int { 1 }\n    fn g() -> int { 2 }\n"),
        "{formatted}"
    );
    assert!(
        formatted.contains("        Spacer { }\n        Divider { }\n"),
        "{formatted}"
    );
    assert!(
        formatted.contains("            MenuSeparator { }\n            MenuItem {\n"),
        "{formatted}"
    );
    assert!(
        formatted.contains("            clicked => { }\n            text: \"hi\";\n"),
        "{formatted}"
    );
    assert!(
        formatted.contains("        if true { } else { }\n        Text {\n"),
        "{formatted}"
    );
    assert!(
        formatted.contains("    property <P> p: P { x: 1 };\n"),
        "{formatted}"
    );
}

#[test]
fn trailing_block_comments_preserve_line_breaks() {
    let src = "\
struct S {
    /* keep multiline */
    a: int, /* after comma */
    b: int,
} /* after type */
component T { /* after open */
    Button {
        text: \"a\"; /* after semi */
        clicked => {
            rust { let _ = 1; } /* after rust */
        } /* after close */
    }
    Spacer {} /* after inline */
    Text { text: \"b\"; } /* c1 */ /* c2 */
    Divider {}
}
";
    let formatted = assert_format_idempotent(src);
    assert!(
        formatted.contains("    a: int, /* after comma */\n    b: int,\n"),
        "{formatted}"
    );
    assert!(
        formatted.contains("} /* after type */\n\ncomponent T { /* after open */\n"),
        "{formatted}"
    );
    assert!(
        formatted.contains("        text: \"a\"; /* after semi */\n        clicked => {\n"),
        "{formatted}"
    );
    assert!(
        formatted.contains(
            "            rust { let _ = 1; } /* after rust */\n        } /* after close */\n"
        ),
        "{formatted}"
    );
    assert!(
        formatted.contains("    Spacer { } /* after inline */\n    Text {\n"),
        "{formatted}"
    );
    assert!(
        formatted.contains("    } /* c1 */ /* c2 */\n    Divider { }\n"),
        "{formatted}"
    );
}

#[test]
fn ternary_stack_and_dot_property_comparison_format_accurately() {
    let src = "\
struct Foo { x: int }
struct Holder { property: int }
component T {
    property <bool> cond: true;
    property <Holder> item;
    property <Foo> f;
    fn pick() -> Foo { cond ? Foo { x: 1 } : Foo { x: 2 } }
    Column {
        Text {
            text: item.property < 5 ? \"small\" : \"big\";
        }
        Button {
            text: \"set\";
            clicked => {
                f = cond ? Foo { x: 1 } : Foo { x: 2 };
            }
        }
    }
}
";
    let formatted = assert_format_idempotent(src);
    assert!(
        formatted.contains("f = cond ? Foo { x: 1 } : Foo { x: 2 };"),
        "{formatted}"
    );
    assert!(
        formatted.contains("text: item.property < 5 ? \"small\" : \"big\";"),
        "{formatted}"
    );
    // Verify identical Rust codegen.
    let orig_rs = compile(src, &Options::default()).unwrap().rust;
    let fmt_rs = compile(&formatted, &Options::default()).unwrap().rust;
    assert_eq!(orig_rs, fmt_rs);
}

#[test]
fn doc_comments_stay_attached_to_top_level_decls_and_delimited_comments_indent() {
    let src = "\
component First {
    Text { }
}
// Doc line 1
// Doc line 2
component Second {
    property <[int]> xs: [
        // first item
        1,
        2,
    ];
    fn compute() -> int {
        min(
            // arg a
            1,
            2
        )
    }
    Text { text: \"\\{compute()}\"; }
}
/* Struct doc */
struct Pair { a: int, b: int }
";
    let formatted = assert_format_idempotent(src);
    assert!(
        formatted.contains("}\n\n// Doc line 1\n// Doc line 2\ncomponent Second {\n"),
        "doc comment detached from Second:\n{formatted}"
    );
    assert!(
        formatted.contains("}\n\n/* Struct doc */\nstruct Pair { a: int, b: int }\n"),
        "block doc comment detached from Pair:\n{formatted}"
    );
    assert!(
        formatted.contains("        // first item\n        1, 2"),
        "bracket comment not indented by bracket_depth:\n{formatted}"
    );
    assert!(
        formatted.contains("            // arg a\n            1, 2"),
        "paren comment not indented by paren_depth:\n{formatted}"
    );
}
