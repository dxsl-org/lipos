// SPDX-License-Identifier: MIT OR Apache-2.0
//! Verifies every bundled `.scm` query compiles against `tree-sitter-lipos`
//! and that `highlights.scm` stays in sync with `lipos-compiler`'s widget table.

use std::path::Path;

use tree_sitter::{Language, Query};

#[test]
fn all_lipos_queries_compile() {
    let language: Language = tree_sitter_lipos::LANGUAGE.into();
    let queries = [
        ("highlights.scm", tree_sitter_lipos::HIGHLIGHTS_QUERY),
        ("injections.scm", tree_sitter_lipos::INJECTIONS_QUERY),
        ("locals.scm", tree_sitter_lipos::LOCALS_QUERY),
        ("folds.scm", tree_sitter_lipos::FOLDS_QUERY),
        ("indents.scm", tree_sitter_lipos::INDENTS_QUERY),
        ("textobjects.scm", tree_sitter_lipos::TEXTOBJECTS_QUERY),
        ("tags.scm", tree_sitter_lipos::TAGS_QUERY),
    ];
    for (name, src) in queries {
        Query::new(&language, src)
            .unwrap_or_else(|e| panic!("query `{name}` failed to compile: {e}"));
    }
}

#[test]
fn zed_and_helix_queries_compile_and_exclude_neovim_only_captures() {
    let language: Language = tree_sitter_lipos::LANGUAGE.into();
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let editors_dir = manifest_dir.join("../../editors");

    // Zed must not ship a bare `languages/rust/` directory without `config.toml`.
    assert!(
        !editors_dir.join("zed/languages/rust").exists(),
        "editors/zed/languages/rust must not exist (missing config.toml breaks Zed extension loader)"
    );

    // Helix Rust injections must inherit built-in Rust injections.
    let helix_rust_inj =
        std::fs::read_to_string(editors_dir.join("helix/runtime/queries/rust/injections.scm"))
            .expect("read helix rust injections.scm");
    assert!(
        helix_rust_inj.starts_with("; inherits: rust"),
        "editors/helix/runtime/queries/rust/injections.scm must begin with `; inherits: rust`"
    );

    let editor_query_dirs = [
        ("zed", editors_dir.join("zed/languages/lipos")),
        ("helix", editors_dir.join("helix/runtime/queries/lipos")),
    ];

    let neovim_only_captures = [
        "@indent.begin",
        "@indent.branch",
        "@indent.end",
        "@indent.ignore",
        ".outer",
        ".inner",
    ];

    for (editor, dir) in editor_query_dirs {
        let mut count = 0usize;
        for entry in std::fs::read_dir(&dir)
            .unwrap_or_else(|e| panic!("failed to read `{}`: {e}", dir.display()))
        {
            let path = entry.expect("dir entry").path();
            if path.extension().and_then(|e| e.to_str()) != Some("scm") {
                continue;
            }
            count += 1;
            let src = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("failed to read `{}`: {e}", path.display()));
            Query::new(&language, &src).unwrap_or_else(|e| {
                panic!("{editor} query `{}` failed to compile: {e}", path.display())
            });
            for forbidden in neovim_only_captures {
                assert!(
                    !src.contains(forbidden),
                    "{editor} query `{}` still contains Neovim-only capture `{forbidden}`",
                    path.display()
                );
            }
        }
        assert!(
            count >= 4,
            "expected >= 4 .scm query files in `{}`",
            dir.display()
        );
    }
}

#[test]
fn highlights_query_covers_every_compiler_widget_and_sub_element() {
    let highlights = tree_sitter_lipos::HIGHLIGHTS_QUERY;
    for w in lipos_compiler::analysis::widgets() {
        let needle = format!("\"{}\"", w.name);
        assert!(
            highlights.contains(&needle),
            "queries/highlights.scm is missing built-in widget `{}`",
            w.name
        );
    }
    for sub in lipos_compiler::analysis::sub_elements() {
        let needle = format!("\"{}\"", sub.name);
        assert!(
            highlights.contains(&needle),
            "queries/highlights.scm is missing built-in sub-element `{}`",
            sub.name
        );
    }
    for f in lipos_compiler::analysis::builtin_functions() {
        let needle = format!("\"{}\"", f.name);
        assert!(
            highlights.contains(&needle),
            "queries/highlights.scm is missing built-in function `{}`",
            f.name
        );
    }
}
