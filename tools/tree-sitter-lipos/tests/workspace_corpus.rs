// SPDX-License-Identifier: MIT OR Apache-2.0
//! Verifies that `tree-sitter-lipos` parses every `.lipos` example and compiler
//! fixture in the workspace with zero syntax errors (`ERROR` / `MISSING` nodes).

use std::path::{Path, PathBuf};

fn collect_lipos_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_lipos_files(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("lipos") {
            out.push(path);
        }
    }
}

#[test]
fn parses_all_workspace_lipos_files_without_errors() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let roots = [
        manifest_dir.join("../../examples/ui"),
        manifest_dir.join("../../examples/mobile-showcase/ui"),
        manifest_dir.join("../lipos-compiler/tests/fixtures"),
    ];

    let mut files = Vec::new();
    for root in &roots {
        collect_lipos_files(root, &mut files);
    }
    files.sort();
    assert!(
        files.len() >= 50,
        "expected >= 50 workspace .lipos files, found {}",
        files.len()
    );

    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&tree_sitter_lipos::LANGUAGE.into())
        .expect("load lipos grammar");

    for file in &files {
        let src = std::fs::read_to_string(file).expect("read .lipos file");
        let tree = parser.parse(&src, None).expect("parse .lipos file");
        assert!(
            !tree.root_node().has_error(),
            "tree-sitter-lipos reported parse error in {}:\n{}",
            file.display(),
            tree.root_node().to_sexp()
        );
    }
}
