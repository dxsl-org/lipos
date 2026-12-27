// SPDX-License-Identifier: MIT OR Apache-2.0
//! Verifies every bundled `.scm` query compiles against `tree-sitter-lipos`
//! and that `highlights.scm` stays in sync with `lipos-compiler`'s widget table.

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
