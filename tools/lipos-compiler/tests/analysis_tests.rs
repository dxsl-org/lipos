// SPDX-License-Identifier: MIT OR Apache-2.0
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use lipos_compiler::analysis::{self, SymbolKind};

#[test]
fn static_catalog_covers_widgets_sub_elements_and_decorations() {
    let ws = analysis::widgets();
    assert!(
        ws.len() >= 70,
        "expected full widget catalog, got {}",
        ws.len()
    );
    let btn = analysis::find_widget("Button").expect("Button exists");
    assert!(btn.focusable);
    assert!(btn.properties.iter().any(|p| p.name == "variant"));
    assert!(btn.handlers.iter().any(|h| h.name == "clicked"));

    let subs = analysis::sub_elements();
    assert!(subs.iter().any(|s| s.name == "Tab"));
    assert!(subs
        .iter()
        .any(|s| s.name == "PopupWindow" && s.requires_alias));
    assert!(analysis::box_properties()
        .iter()
        .any(|p| p.name == "background"));
    assert!(analysis::flex_child_properties()
        .iter()
        .any(|p| p.name == "grow"));
    assert!(analysis::builtin_functions()
        .iter()
        .any(|f| f.name == "linear_gradient"));
    assert_eq!(analysis::rename_hint("VBox"), Some("Column"));
}

#[test]
fn project_analysis_resolves_in_memory_overlays_and_cross_file_targets() {
    let root = Path::new("/virtual-crate");
    let badge_path = root.join("ui/parts/badge.lipos");
    let app_path = root.join("ui/app.lipos");

    let mut files = HashMap::new();
    files.insert(
        badge_path.clone(),
        "struct Tag { label: string }\ncomponent ToneBadge { pub property <Tag> tag; Text { text: tag.label; } }\n"
            .to_string(),
    );
    files.insert(
        app_path.clone(),
        "import { ToneBadge, Tag } from \"parts/badge.lipos\";\ncomponent App { ToneBadge { tag: Tag { label: \"ok\" }; } }\n"
            .to_string(),
    );

    let proj = analysis::analyze_project_with(root, std::slice::from_ref(&app_path), |p| {
        files.get(p).cloned().ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::NotFound,
                format!("missing {}", p.display()),
            )
        })
    });

    let app = proj.file(&app_path).expect("app analyzed");
    assert!(
        app.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        app.diagnostics
    );
    assert_eq!(app.imports.len(), 1);
    assert_eq!(
        app.imports[0].resolved.as_deref(),
        Some(badge_path.as_path())
    );

    // Component usage `ToneBadge` resolves to its definition in `badge.lipos`.
    let badge_use = app
        .symbols
        .iter()
        .find(|s| s.name == "ToneBadge" && s.span.start > 50)
        .expect("ToneBadge usage symbol");
    assert_eq!(badge_use.kind, SymbolKind::Component);
    assert_eq!(
        badge_use.target.as_ref().and_then(|t| t.file.as_deref()),
        Some(badge_path.as_path())
    );

    // Property binding `tag:` resolves to `pub property <Tag> tag` in `badge.lipos`.
    let tag_bind = app
        .symbols
        .iter()
        .find(|s| s.name == "tag")
        .expect("tag binding symbol");
    assert_eq!(tag_bind.kind, SymbolKind::Property);
    assert_eq!(
        tag_bind.target.as_ref().and_then(|t| t.file.as_deref()),
        Some(badge_path.as_path())
    );

    // Unsaved in-memory edits introduce a diagnostic immediately without touching disk.
    files.insert(
        app_path.clone(),
        "import { Missing } from \"parts/badge.lipos\";\ncomponent App { Text { text: \"hi\"; } }\n"
            .to_string(),
    );
    let broken = analysis::analyze_project_with(root, &[PathBuf::from(&app_path)], |p| {
        files
            .get(p)
            .cloned()
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "missing"))
    });
    let app2 = broken.file(&app_path).unwrap();
    assert!(!app2.diagnostics.is_empty());
    assert!(app2.diagnostics[0].message.contains("Missing"));
}

#[test]
fn walker_resolves_indexed_nested_assigns_component_pub_props_grid_rows_and_decl_spans() {
    let src = "\
struct Pos { x: int }
struct Item { pos: Pos }
enum Mode { On, Off }
extern type Native;
component Child {
    pub property <Item> current;
    Text { }
}
component App {
    property <[Item]> items;
    Column {
        Child as c { }
        Grid {
            Row {
                Text { colspan: 2; }
            }
        }
        Row {
            Text { text: c.current.pos.x == 0 ? \"a\" : \"b\"; }
        }
        Button {
            clicked => {
                items[0].pos.x = 42;
                c.current.pos.x = 7;
            }
        }
    }
}
";
    let fa = analysis::analyze_source(src, Some("app.lipos"));
    assert!(
        fa.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        fa.diagnostics
    );

    // Full declaration spans alongside name_span on TypeInfo and ComponentInfo.
    assert_eq!(fa.types.len(), 4);
    assert_eq!(&src[fa.types[0].span.clone()], "struct Pos { x: int }");
    assert_eq!(&src[fa.types[0].name_span.clone()], "Pos");
    assert_eq!(&src[fa.types[2].span.clone()], "enum Mode { On, Off }");
    assert_eq!(&src[fa.types[2].name_span.clone()], "Mode");
    assert_eq!(&src[fa.types[3].span.clone()], "extern type Native;");
    assert_eq!(&src[fa.types[3].name_span.clone()], "Native");
    assert_eq!(fa.components.len(), 2);
    assert!(src[fa.components[0].span.clone()].starts_with("component Child {"));
    assert!(src[fa.components[0].span.clone()].ends_with('}'));
    assert_eq!(&src[fa.components[0].name_span.clone()], "Child");
    assert!(src[fa.components[1].span.clone()].starts_with("component App {"));
    assert!(src[fa.components[1].span.clone()].ends_with('}'));
    assert_eq!(&src[fa.components[1].name_span.clone()], "App");

    // `items[0].pos.x = 42;` resolves `pos` (Item.pos) and `x` (Pos.x).
    let x_def_span = src.find("x: int").unwrap()..src.find("x: int").unwrap() + 1;
    let x_uses: Vec<_> = fa
        .symbols
        .iter()
        .filter(|s| {
            s.name == "x"
                && !s.is_definition
                && s.kind == SymbolKind::Field
                && s.target.as_ref().is_some_and(|t| t.span == x_def_span)
        })
        .collect();
    // Used in `c.current.pos.x == 0`, `items[0].pos.x = 42`, and `c.current.pos.x = 7`.
    assert_eq!(
        x_uses.len(),
        3,
        "expected 3 resolved `x` field refs: {x_uses:#?}"
    );

    // `colspan` inside `Grid { Row { ... } }` is recognized as a grid cell property.
    assert!(
        fa.symbols
            .iter()
            .any(|s| s.name == "colspan" && s.kind == SymbolKind::FlexProperty),
        "expected colspan inside Grid > Row to be FlexProperty"
    );

    // `colspan` inside a plain `Row` (NOT inside `Grid`) is NOT treated as a grid cell property.
    let plain_row_src = "component T { Row { Text { colspan: 2; } } }\n";
    let plain_fa = analysis::analyze_source(plain_row_src, Some("t.lipos"));
    assert!(
        !plain_fa
            .symbols
            .iter()
            .any(|s| s.name == "colspan" && s.kind == SymbolKind::FlexProperty),
        "colspan outside Grid > Row must not be classified as FlexProperty: {:#?}",
        plain_fa.symbols
    );
}
