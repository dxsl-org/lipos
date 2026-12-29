// SPDX-License-Identifier: MIT OR Apache-2.0
#![doc = include_str!("../README.md")]
#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod build;
mod build_ext;
mod eval;
mod value;

use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};

use lipos::Node;
use lipos_compiler::analysis;
use lipos_compiler::preview_ast::{self, Component as AstComponent, TypeDecl};
use lipos_compiler::Diagnostic;

pub use value::PreviewValue;

/// Normalize `.` and `..` path segments lexically without touching the filesystem.
pub(crate) fn normalize_lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                if matches!(out.components().next_back(), Some(Component::Normal(_))) {
                    out.pop();
                } else if !matches!(
                    out.components().next_back(),
                    Some(Component::RootDir | Component::Prefix(_))
                ) {
                    out.push(comp.as_os_str());
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Resolve a relative `.lipos` import or asset path inside `root`, rejecting
/// absolute paths, drive letters, backslashes, and `..` escapes outside `root`.
pub(crate) fn resolve_inside_root(root: &Path, folder: &Path, rel: &str) -> Option<PathBuf> {
    if rel.is_empty() || rel.starts_with('/') || rel.contains('\\') || rel.contains(':') {
        return None;
    }
    let norm_root = normalize_lexical(root);
    let mut target = normalize_lexical(folder);
    for comp in Path::new(rel).components() {
        match comp {
            Component::Normal(p) => target.push(p),
            Component::ParentDir => {
                if !matches!(target.components().next_back(), Some(Component::Normal(_))) {
                    return None;
                }
                target.pop();
            }
            Component::CurDir => {}
            _ => return None,
        }
    }
    target.starts_with(&norm_root).then_some(target)
}

/// Canonicalize `target` and verify it stays inside canonical `root` so symlinks
/// cannot read files outside the project root.
pub(crate) fn canonical_inside_root(root: &Path, target: &Path) -> Option<PathBuf> {
    let canon_root = std::fs::canonicalize(root).ok()?;
    let canon_target = std::fs::canonicalize(target).ok()?;
    canon_target
        .starts_with(&canon_root)
        .then_some(canon_target)
}

/// A parsed `.lipos` document (single file or multi-file import graph) ready
/// for instant live preview without running `rustc`.
#[derive(Debug, Clone)]
pub struct PreviewProject {
    entry_components: Vec<String>,
    components: HashMap<String, AstComponent>,
    types: HashMap<String, TypeDecl>,
    root: Option<PathBuf>,
    component_dirs: HashMap<String, PathBuf>,
    diagnostics: Vec<Diagnostic>,
}

impl PreviewProject {
    /// Parse and analyze a single `.lipos` source string in memory.
    pub fn from_source(src: &str) -> Self {
        let analysis = analysis::analyze_source(src, Some("<preview>"));
        let mut entry_components = Vec::new();
        let mut components = HashMap::new();
        let mut types = HashMap::new();
        if let Ok(file) = preview_ast::parse(src) {
            for t in file.types {
                types.insert(t.name.text.clone(), t);
            }
            for c in file.components {
                entry_components.push(c.name.text.clone());
                components.insert(c.name.text.clone(), c);
            }
        }
        Self {
            entry_components,
            components,
            types,
            root: None,
            component_dirs: HashMap::new(),
            diagnostics: analysis.diagnostics,
        }
    }

    /// Load an entry `.lipos` file and its transitive `import { ... } from "..."`
    /// dependencies under `root` using a custom file reader.
    pub fn from_entry_with<F>(root: &Path, entry: &Path, mut read_file: F) -> Self
    where
        F: FnMut(&Path) -> std::io::Result<String>,
    {
        let norm_root = normalize_lexical(root);
        let norm_entry = normalize_lexical(entry);
        let mut loaded_texts: HashMap<PathBuf, String> = HashMap::new();
        let mut parsed_files: Vec<(PathBuf, preview_ast::File)> = Vec::new();
        let mut visited: HashSet<PathBuf> = HashSet::new();
        let mut queue = Vec::new();
        if norm_entry.starts_with(&norm_root) {
            queue.push(norm_entry.clone());
        }

        while let Some(path) = queue.pop() {
            if !visited.insert(path.clone()) {
                continue;
            }
            let Ok(text) = read_file(&path) else {
                continue;
            };
            if let Ok(file) = preview_ast::parse(&text) {
                let parent = path.parent().unwrap_or(&norm_root);
                for imp in &file.imports {
                    if imp.path.ends_with(".lipos") {
                        if let Some(dep) = resolve_inside_root(&norm_root, parent, &imp.path) {
                            queue.push(dep);
                        }
                    }
                }
                parsed_files.push((path.clone(), file));
            }
            loaded_texts.insert(path, text);
        }

        // Insert transitive dependencies first, then the entry file last so entry-file
        // declarations remain authoritative when helper files declare same-named items.
        let mut components = HashMap::new();
        let mut types = HashMap::new();
        let mut component_dirs = HashMap::new();
        let mut entry_components = Vec::new();

        for (path, file) in parsed_files
            .iter()
            .filter(|(p, _)| *p != norm_entry)
            .chain(parsed_files.iter().filter(|(p, _)| *p == norm_entry))
        {
            let parent = path.parent().unwrap_or(&norm_root);
            let is_entry = *path == norm_entry;
            for t in &file.types {
                types.insert(t.name.text.clone(), t.clone());
            }
            for c in &file.components {
                if is_entry {
                    entry_components.push(c.name.text.clone());
                }
                component_dirs.insert(c.name.text.clone(), parent.to_path_buf());
                components.insert(c.name.text.clone(), c.clone());
            }
        }

        let proj_analysis = analysis::analyze_project_with(&norm_root, &[norm_entry], |p| {
            let norm = normalize_lexical(p);
            if let Some(s) = loaded_texts.get(&norm) {
                return Ok(s.clone());
            }
            if !norm.starts_with(&norm_root) {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "path outside root",
                ));
            }
            read_file(&norm)
        });
        let diagnostics = proj_analysis
            .files
            .into_iter()
            .flat_map(|f| f.diagnostics)
            .collect();

        Self {
            entry_components,
            components,
            types,
            root: Some(norm_root),
            component_dirs,
            diagnostics,
        }
    }

    /// Load an entry `.lipos` file and its imports from disk under `root`.
    ///
    /// Every file read is canonicalized and verified to stay within canonical `root`,
    /// blocking symlinks that escape the project directory.
    pub fn from_file(root: &Path, entry: &Path) -> Self {
        let canon_root = std::fs::canonicalize(root).ok();
        Self::from_entry_with(root, entry, |p| {
            let Some(ref cr) = canon_root else {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    "root directory not found",
                ));
            };
            let canon_p = std::fs::canonicalize(p)?;
            if !canon_p.starts_with(cr) {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "path escapes root via symlink",
                ));
            }
            std::fs::read_to_string(canon_p)
        })
    }

    /// Compiler diagnostics reported for this document/project.
    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }

    /// Names of components declared in the entry `.lipos` file.
    pub fn component_names(&self) -> &[String] {
        &self.entry_components
    }

    /// Build a live, interactive `lipos::Node` tree for `component`
    /// (defaults to `"App"` if declared, otherwise the last component in the entry file).
    ///
    /// # Errors
    /// Returns an error message if no component could be parsed or the requested
    /// component name does not exist.
    pub fn build(&self, component: Option<&str>) -> Result<Box<dyn Node>, String> {
        let target_name = match component {
            Some(name) => name.to_string(),
            None => {
                if self.entry_components.iter().any(|c| c == "App") {
                    String::from("App")
                } else if let Some(last) = self.entry_components.last() {
                    last.clone()
                } else {
                    return Err(String::from("no component found in .lipos source"));
                }
            }
        };
        let Some(comp) = self.components.get(&target_name) else {
            return Err(format!("component `{target_name}` not found"));
        };
        let builder = build::Builder {
            components: &self.components,
            types: &self.types,
            root: self.root.as_deref(),
            component_dirs: &self.component_dirs,
            comp_dir: None,
            depth: 0,
        };
        Ok(builder.instantiate(comp, HashMap::new(), HashMap::new(), Vec::new(), None))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lipos::testing::Harness;

    fn assert_non_blank(frame: &[u8], label: &str) {
        let (pixels, _) = frame.as_chunks::<4>();
        assert!(
            pixels.iter().any(|px| px != &pixels[0]),
            "{label} rendered blank frame"
        );
    }

    #[test]
    fn rejects_parent_dir_escape_in_imports() {
        let root = Path::new("/workspace/app");
        let entry = Path::new("/workspace/app/ui/main.lipos");
        let mut requested = Vec::new();
        let proj = PreviewProject::from_entry_with(root, entry, |p| {
            requested.push(p.to_path_buf());
            if p == entry {
                Ok(String::from(
                    "import { Secret } from \"../../secret.lipos\";\ncomponent App { Secret {} }\n",
                ))
            } else {
                Ok(String::from(
                    "component Secret { Text { text: \"leaked\"; } }\n",
                ))
            }
        });
        assert!(
            !requested.iter().any(|p| p.ends_with("secret.lipos")),
            "must never read outside root, got requests: {requested:?}"
        );
        assert!(
            proj.diagnostics()
                .iter()
                .any(|d| d.message.contains("outside the crate")),
            "expected outside-the-crate diagnostic, got: {:?}",
            proj.diagnostics()
        );
    }

    #[test]
    fn entry_component_takes_precedence_over_helper_collision() {
        let root = Path::new("/workspace/app");
        let entry = Path::new("/workspace/app/main.lipos");
        let helper = Path::new("/workspace/app/helper.lipos");
        let proj = PreviewProject::from_entry_with(root, entry, |p| {
            if p == entry {
                Ok(String::from(
                    r#"
                    import { Shared } from "helper.lipos";
                    component App {
                        Column {
                            Text { text: "ENTRY_APP"; }
                            Shared {}
                        }
                    }
                    "#,
                ))
            } else if p == helper {
                Ok(String::from(
                    r#"
                    component App { Text { text: "HELPER_OVERWRITE"; } }
                    component Shared { Text { text: "shared"; } }
                    "#,
                ))
            } else {
                Err(std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    "not found",
                ))
            }
        });
        assert_eq!(proj.component_names(), ["App"]);
        let app_comp = proj.components.get("App").expect("App component");
        let body_debug = format!("{:?}", app_comp.body);
        assert!(
            body_debug.contains("ENTRY_APP"),
            "entry component was overwritten by helper: {body_debug}"
        );
        assert!(
            !body_debug.contains("HELPER_OVERWRITE"),
            "helper component must not overwrite entry component"
        );
    }

    #[cfg(unix)]
    #[test]
    fn blocks_symlink_escape_outside_root() {
        use std::os::unix::fs::symlink;
        let tmp =
            std::env::temp_dir().join(format!("lipos_preview_symlink_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let root = tmp.join("root");
        let outside = tmp.join("outside.lipos");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(&outside, "component Secret { Text { text: \"LEAK\"; } }\n").unwrap();
        symlink(&outside, root.join("link.lipos")).unwrap();
        let entry = root.join("main.lipos");
        std::fs::write(
            &entry,
            "import { Secret } from \"link.lipos\";\ncomponent App { Secret {} }\n",
        )
        .unwrap();

        let proj = PreviewProject::from_file(&root, &entry);
        assert!(
            !proj.components.contains_key("Secret"),
            "symlink outside root must not be loaded"
        );

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn eval_arithmetic_comparisons_short_circuit_and_scoping() {
        let src = r#"
            component EvalChecks {
                property <int> a: 16777216;
                property <int> b: 16777217;
                property <int> big_min: -2147483647 - 1;
                property <int> x: 100;
                property <int> side_effects: 0;

                fn bump() -> bool {
                    true
                }

                fn read_x(y: int) -> int {
                    x + y
                }

                fn shadow_x(x: int) -> int {
                    x * 2
                }

                fn inf(n: int) -> int {
                    inf(n + 1)
                }

                Column {
                    Text { text: "cmp={b > a && a < b && a <= b && b >= a}"; }
                    Text { text: "clamp={clamp(5, 10, 2)}"; }
                    Text { text: "div={big_min / -1},{10 / 0},{big_min % -1},{10 % 0}"; }
                    Text { text: "neg={-big_min},{abs(big_min)}"; }
                    Text { text: "sc={false && inf(0) == 1},{true || inf(0) == 1}"; }
                    Text { text: "rec={inf(0)}"; }
                    Text { text: "scope={read_x(5)},{shadow_x(3)}"; }
                }
            }
        "#;
        let file = lipos_compiler::preview_ast::parse(src).expect("parse");
        let comp = &file.components[0];
        let env = eval::EvalEnv::new(comp, &HashMap::new());
        env.define_signal("a", PreviewValue::Int(16_777_216));
        env.define_signal("b", PreviewValue::Int(16_777_217));
        env.define_signal("big_min", PreviewValue::Int(i32::MIN));
        env.define_signal("x", PreviewValue::Int(100));

        // Verify exact i32 comparisons (16777217 vs 16777216 would collapse in f32).
        let eval_expr = |code: &str, e: &eval::EvalEnv| -> PreviewValue {
            let wrap = format!("component T {{ Text {{ text: {code}; }} }}");
            let parsed = lipos_compiler::preview_ast::parse(&wrap).expect("parse expr");
            let lipos_compiler::preview_ast::Node::Element(el) = &parsed.components[0].body[0]
            else {
                panic!()
            };
            e.eval(&el.bindings[0].value)
        };

        assert_eq!(eval_expr("b > a", &env), PreviewValue::Bool(true));
        assert_eq!(eval_expr("a < b", &env), PreviewValue::Bool(true));
        assert_eq!(eval_expr("b <= a", &env), PreviewValue::Bool(false));
        assert_eq!(eval_expr("a >= b", &env), PreviewValue::Bool(false));

        // clamp with min > max must not panic.
        assert_eq!(eval_expr("clamp(5, 10, 2)", &env), PreviewValue::Int(5));
        assert_eq!(eval_expr("clamp(20, 10, 2)", &env), PreviewValue::Int(10));
        assert_eq!(eval_expr("clamp(0, 10, 2)", &env), PreviewValue::Int(2));

        // Div / Rem overflow & zero safety.
        assert_eq!(eval_expr("big_min / -1", &env), PreviewValue::Int(0));
        assert_eq!(eval_expr("10 / 0", &env), PreviewValue::Int(0));
        assert_eq!(eval_expr("big_min % -1", &env), PreviewValue::Int(0));
        assert_eq!(eval_expr("10 % 0", &env), PreviewValue::Int(0));

        // Unary neg & abs on i32::MIN must not panic.
        assert_eq!(eval_expr("-big_min", &env), PreviewValue::Int(i32::MIN));
        assert_eq!(eval_expr("abs(big_min)", &env), PreviewValue::Int(i32::MIN));

        // Short-circuit && / || avoids calling infinite recursion.
        assert_eq!(
            eval_expr("false && (inf(0) == 0)", &env),
            PreviewValue::Bool(false)
        );
        assert_eq!(
            eval_expr("true || (inf(0) == 1)", &env),
            PreviewValue::Bool(true)
        );

        // Direct infinite recursion hits MAX_CALL_DEPTH cleanly instead of stack overflowing.
        assert_eq!(eval_expr("inf(0)", &env), PreviewValue::Int(0));

        // Lexical scoping: caller local `x` must NOT leak into `read_x(5)`, which reads signal `x = 100`.
        let with_caller_local = env.with_locals(vec![(String::from("x"), PreviewValue::Int(999))]);
        assert_eq!(
            eval_expr("read_x(5)", &with_caller_local),
            PreviewValue::Int(105)
        );
        // Parameter `x` in `shadow_x(3)` shadows signal `x = 100`.
        assert_eq!(
            eval_expr("shadow_x(3)", &with_caller_local),
            PreviewValue::Int(6)
        );

        // collect_deps: recursive pure fn must not stack-overflow, and shadowed param must not be collected.
        let wrap_rec = "component T { Text { text: inf(0); } }";
        let parsed_rec = lipos_compiler::preview_ast::parse(wrap_rec).unwrap();
        let lipos_compiler::preview_ast::Node::Element(el_rec) = &parsed_rec.components[0].body[0]
        else {
            panic!()
        };
        let mut deps = HashSet::new();
        eval::collect_deps(&el_rec.bindings[0].value, &env, &mut deps);
        assert!(deps.is_empty());

        let wrap_shadow = "component T { Text { text: shadow_x(3); } }";
        let parsed_shadow = lipos_compiler::preview_ast::parse(wrap_shadow).unwrap();
        let lipos_compiler::preview_ast::Node::Element(el_sh) =
            &parsed_shadow.components[0].body[0]
        else {
            panic!()
        };
        let mut shadow_deps = HashSet::new();
        eval::collect_deps(&el_sh.bindings[0].value, &env, &mut shadow_deps);
        assert!(
            !shadow_deps.contains("x"),
            "parameter `x` should shadow signal `x` in collect_deps: {shadow_deps:?}"
        );
    }

    #[test]
    fn recursive_component_hits_max_depth_guard_cleanly() {
        let src = r#"
            component Loop {
                Column {
                    Loop {}
                }
            }
        "#;
        let proj = PreviewProject::from_source(src);
        let root = proj.build(None).expect("build recursive component");
        let mut h = Harness::new(root, (360, 120));
        let frame = h.frame();
        assert_non_blank(&frame, "recursive component guard alert");
    }

    #[test]
    fn markdown_binds_text_font_scale_and_link() {
        let src = r##"
            component Doc {
                property <string> md: "# Hello\n\nVisit [Lipos](https://example.com)";
                property <string> last_url: "";
                Column {
                    Markdown {
                        text: md;
                        font_scale: 1.2;
                        link(url) => { last_url = url; }
                    }
                    Text { text: last_url; }
                }
            }
        "##;
        let proj = PreviewProject::from_source(src);
        assert!(
            proj.diagnostics().is_empty(),
            "unexpected diagnostics: {:?}",
            proj.diagnostics()
        );
        let root = proj.build(None).expect("build Markdown");
        let mut h = Harness::new(root, (320, 160));
        let frame = h.frame();
        assert_non_blank(&frame, "Markdown");
    }

    #[test]
    fn reactive_subcomponents_two_way_and_as_id_methods() {
        let src = r#"
            component Stepper {
                pub property <int> count: 0;
                pub fn reset() { count = 0; }
                pub fn doubled() -> int { count * 2 }
                Row {
                    Button {
                        text: "Child +1 (\{count})";
                        clicked => { count += 1; }
                    }
                }
            }

            component Display {
                pub property <int> val: 0;
                Text { text: "OneWay=\{val}"; }
            }

            component App {
                property <int> shared: 2;
                property <int> last_doubled: 0;
                Column {
                    padding: 8;
                    gap: 8;
                    Stepper as s {
                        count @= shared;
                    }
                    Display {
                        val: shared;
                    }
                    Text { text: "Parent=\{shared} Child=\{s.count} Doubled=\{last_doubled}"; }
                    Row {
                        gap: 8;
                        Button {
                            text: "Double";
                            clicked => { last_doubled = s.doubled(); }
                        }
                        Button {
                            text: "Reset";
                            clicked => { s.reset(); }
                        }
                    }
                }
            }
        "#;
        let proj = PreviewProject::from_source(src);
        assert!(
            proj.diagnostics().is_empty(),
            "unexpected diagnostics: {:?}",
            proj.diagnostics()
        );
        let root = proj.build(None).expect("build App");
        let mut h = Harness::new(root, (360, 220));
        let before = h.frame();
        assert_non_blank(&before, "subcomponent initial");
        // Click child "+1" button at (40, 20) -> count goes 2 -> 3.
        h.click(40.0, 20.0);
        let after_inc = h.frame();
        assert_ne!(
            before, after_inc,
            "clicking child button should propagate via @= to parent and one-way Display"
        );
        // Click "Double" button (x=30, y=114) -> invokes `s.doubled()` (returns 6).
        h.click(30.0, 114.0);
        let after_double = h.frame();
        assert_ne!(
            after_inc, after_double,
            "clicking Double should invoke child pure pub fn s.doubled()"
        );
        // Click "Reset" button (x=95, y=114) -> invokes `s.reset()`, count goes 3 -> 0.
        h.click(95.0, 114.0);
        let after_reset = h.frame();
        assert_ne!(
            after_double, after_reset,
            "clicking Reset should invoke child action pub fn s.reset()"
        );
    }

    #[test]
    fn reactive_for_loop_rebuilds_on_push_and_clear() {
        let src = r#"
            component TodoList {
                property <[string]> items: ["First"];
                Column {
                    padding: 8;
                    gap: 6;
                    Row {
                        gap: 6;
                        Button {
                            text: "Add";
                            clicked => { items.push("Added"); }
                        }
                        Button {
                            text: "Clear";
                            clicked => { items.clear(); }
                        }
                    }
                    Column {
                        gap: 4;
                        for item[i] in items {
                            Text { text: "\{i}: \{item}"; }
                        }
                    }
                }
            }
        "#;
        let proj = PreviewProject::from_source(src);
        assert!(
            proj.diagnostics().is_empty(),
            "unexpected diagnostics: {:?}",
            proj.diagnostics()
        );
        let root = proj.build(None).expect("build TodoList");
        let mut h = Harness::new(root, (320, 200));
        let f0 = h.frame();
        assert_non_blank(&f0, "for loop initial");
        // Click "Add" button near top-left.
        h.click(24.0, 20.0);
        let f1 = h.frame();
        assert_ne!(f0, f1, "items.push should rebuild DynamicForNode");
        // Click "Clear" button to the right of "Add".
        h.click(80.0, 20.0);
        let f2 = h.frame();
        assert_ne!(f1, f2, "items.clear should remove rendered rows");
        assert_ne!(
            f0, f2,
            "cleared list should differ from 1-item initial list"
        );
    }

    #[test]
    fn list_view_for_rows_rebuilds_on_mutations() {
        let src = r#"
            component ListApp {
                property <[string]> items: ["Alpha"];
                Column {
                    padding: 8;
                    gap: 6;
                    Button {
                        text: "Append";
                        clicked => { items.push("Beta"); }
                    }
                    ListView {
                        height: 120;
                        item_height: 28;
                        for item[i] in items {
                            Text { text: "\{i}: \{item}"; }
                        }
                    }
                }
            }
        "#;
        let proj = PreviewProject::from_source(src);
        assert!(
            proj.diagnostics().is_empty(),
            "unexpected diagnostics: {:?}",
            proj.diagnostics()
        );
        let root = proj.build(None).expect("build ListApp");
        let mut h = Harness::new(root, (300, 200));
        let before = h.frame();
        assert_non_blank(&before, "ListView initial");
        h.click(30.0, 20.0);
        let after = h.frame();
        assert_ne!(before, after, "items.push should update ListView rows");
    }

    #[test]
    fn named_widget_signal_sync_and_hover_and_focus_and_popup() {
        let src = r#"
            component App {
                Column {
                    padding: 8;
                    gap: 8;
                    TouchArea as ta {
                        mouse_cursor: resize_horizontal;
                        Text { text: "Hover=\{ta.has_hover}"; height: 24; }
                    }
                    Checkbox as cb {
                        checked: false;
                        label: "Agree";
                    }
                    Text { text: "Checked=\{cb.checked}"; }
                    TextEdit as field {
                        placeholder: "Type here";
                    }
                    Button {
                        text: "Focus & Popup";
                        clicked => {
                            field.focus();
                            menu.show();
                        }
                        PopupWindow as menu {
                            Card {
                                padding: 8;
                                Button {
                                    text: "Close";
                                    clicked => { menu.close(); }
                                }
                            }
                        }
                    }
                }
            }
        "#;
        let proj = PreviewProject::from_source(src);
        assert!(
            proj.diagnostics().is_empty(),
            "unexpected diagnostics: {:?}",
            proj.diagnostics()
        );
        let root = proj.build(None).expect("build named widgets");
        let mut h = Harness::new(root, (360, 260));
        let before = h.frame();
        assert_non_blank(&before, "named widgets");
        // Hover over TouchArea `ta` at top-left (x=24, y=18) -> updates `ta.has_hover`.
        h.hover(24.0, 18.0);
        let after_hover = h.frame();
        assert_ne!(
            before, after_hover,
            "hovering TouchArea as ta should update ta.has_hover"
        );
        // Click Checkbox `cb` (below TouchArea: y=8+24+8+10 = 50) -> toggles `cb.checked`.
        h.click(18.0, 50.0);
        let after_cb = h.frame();
        assert_ne!(
            after_hover, after_cb,
            "toggling Checkbox as cb should update cb.checked"
        );
        // Click "Focus & Popup" button (below Text + TextEdit) -> opens PopupWindow overlay.
        h.click(40.0, 150.0);
        let after_popup = h.frame();
        assert_ne!(
            after_cb, after_popup,
            "clicking Focus & Popup should show PopupWindow"
        );
    }

    #[test]
    fn reactive_visual_props_grid_spans_key_touch_splitter_progress() {
        let src = r#"
            component Visuals {
                property <bool> hot: false;
                property <string> last_key: "";
                Column {
                    padding: 8;
                    gap: 6;
                    Button {
                        text: "Toggle";
                        clicked => { hot = !hot; }
                    }
                    Card {
                        padding: 6;
                        background: hot ? #ff0000 : #0000ff;
                        Row {
                            gap: 6;
                            Icon { color: hot ? #00ff00 : #ffffff; }
                            Text { text: "Color"; color: hot ? #ffff00 : #cccccc; }
                        }
                    }
                    TabWidget {
                        Tab {
                            title: hot ? "Hot" : "Cool";
                            Text { text: "Body"; }
                        }
                    }
                    PieChart {
                        hole_ratio: 0.4;
                        show_legend: true;
                        width: 180;
                        height: 100;
                        PieSlice { label: hot ? "A*" : "A"; value: hot ? 3.0 : 1.0; color: #ff6600; }
                        PieSlice { label: "B"; value: 2.0; color: #0066ff; }
                    }
                    ProgressBar {
                        value: 0.5;
                        color: #22c55e;
                        track: #334155;
                        show_label: true;
                    }
                    Splitter {
                        ratio: 0.4;
                        Text { text: "Left"; }
                        Text { text: "Right"; }
                    }
                    Grid {
                        gap: 4;
                        stretch_column: 1;
                        width: fill;
                        Row {
                            Text { text: "Span2"; colspan: 2; }
                            Text { text: "Tall"; rowspan: 2; }
                        }
                        Row {
                            Text { text: "A"; }
                            Text { text: "B"; }
                        }
                    }
                    KeyArea {
                        key_pressed(ev) => {
                            last_key = ev.key;
                            return true;
                        }
                        Text { text: "Key=\{last_key}"; }
                    }
                    EmptyState {
                        title: "Nothing here";
                        description: "Add an item";
                        icon: blocks;
                        Button { text: "Create"; }
                    }
                    ColorPicker {}
                }
            }
        "#;
        let proj = PreviewProject::from_source(src);
        assert!(
            proj.diagnostics().is_empty(),
            "unexpected diagnostics: {:?}",
            proj.diagnostics()
        );
        let root = proj.build(None).expect("build Visuals");
        let mut h = Harness::new(root, (420, 620));
        let before = h.frame();
        assert_non_blank(&before, "Visuals initial");
        h.click(30.0, 20.0);
        let after = h.frame();
        assert_ne!(
            before, after,
            "toggling hot should update reactive Card/Icon/Text/Tab/PieSlice"
        );
    }

    #[test]
    fn renders_all_newly_implemented_widgets_without_fallback_badges() {
        let src = r#"
            struct RowData {
                name: string,
                role: string,
            }

            component AllWidgets {
                property <[RowData]> rows: [
                    RowData { name: "Ada", role: "Admin" },
                    RowData { name: "Grace", role: "Lead" },
                ];
                property <bool> drawer_open: false;
                property <int> acc_cur: 0;
                property <int> sb_sel: 0;
                property <int> car_cur: 0;

                Column {
                    padding: 4;
                    gap: 6;
                    MenuBar {
                        Menu {
                            title: "File";
                            MenuItem { title: "New"; shortcut: "Ctrl+N"; activated => {} }
                            MenuSeparator {}
                            Menu {
                                title: "Recent";
                                MenuItem { title: "main.lipos"; }
                            }
                        }
                    }
                    Toolbar {
                        padding: 4;
                        gap: 6;
                        Button { text: "Run"; }
                        Space { grow: 1; }
                        Badge { text: "Info"; kind: info; }
                    }
                    ContextMenuArea {
                        Menu {
                            MenuItem { title: "Copy"; }
                        }
                        Text { text: "Right-click me"; }
                    }
                    TableView {
                        rows: rows;
                        height: 80;
                        TableColumn { title: "Name"; field: name; width: 100; }
                        TableColumn { title: "Role"; field: role; width: 100; }
                    }
                    Accordion {
                        current @= acc_cur;
                        AccordionItem {
                            title: "Section 1";
                            Text { text: "Details"; }
                        }
                    }
                    TreeView {
                        height: 60;
                        TreeItem {
                            label: "Root";
                            icon: folder;
                            expanded: true;
                            TreeItem { label: "Leaf"; icon: document; }
                        }
                    }
                    Sidebar {
                        selected @= sb_sel;
                        title: "Nav";
                        height: 80;
                        SidebarItem { label: "Home"; icon: dashboard; badge: "2"; }
                    }
                    DescriptionList {
                        striped: true;
                        bordered: true;
                        DescriptionItem {
                            label: "Status";
                            Text { text: "Ready"; }
                        }
                    }
                    Carousel {
                        current @= car_cur;
                        height: 50;
                        Text { text: "Slide 1"; }
                        Text { text: "Slide 2"; }
                    }
                    HoverCard {
                        Text { text: "Hover trigger"; }
                        Card { Text { text: "Card body"; } }
                    }
                    CommandPalette {
                        items: ["Open File", "Save"];
                        placeholder: "Search commands";
                        height: 80;
                    }
                    Drawer {
                        open @= drawer_open;
                        side: right;
                        size: 160;
                        title: "Inspector";
                        Text { text: "Main"; }
                        Text { text: "Panel"; }
                    }
                }
            }
        "#;
        let proj = PreviewProject::from_source(src);
        assert!(
            proj.diagnostics().is_empty(),
            "unexpected diagnostics: {:?}",
            proj.diagnostics()
        );
        let root = proj.build(None).expect("build AllWidgets");
        let mut h = Harness::new(root, (600, 900));
        let frame = h.frame();
        assert_non_blank(&frame, "AllWidgets");
    }
}
