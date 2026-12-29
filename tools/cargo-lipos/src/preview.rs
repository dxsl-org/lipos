// SPDX-License-Identifier: MIT OR Apache-2.0
//! `cargo lipos preview`: headless PNG renderer and desktop live hot-reload
//! preview window for `.lipos` UI files across all 6 built-in design systems.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use lipos::theme::{Design, SystemPalette};
use lipos_preview::PreviewProject;

use crate::cli::PreviewOptions;

/// Built-in design system names supported by `--design`.
pub const DESIGN_NAMES: [&str; 6] = [
    "fluent",
    "material",
    "cupertino",
    "cellos",
    "classic",
    "paper",
];

/// Resolve a `--design` name (case-insensitive) to a built-in [`Design`].
pub fn design_by_name(name: &str) -> Result<&'static dyn Design, String> {
    match name.to_ascii_lowercase().as_str() {
        "fluent" => Ok(&lipos_designs::FLUENT),
        "material" | "material3" | "m3" => Ok(&lipos_designs::MATERIAL),
        "cupertino" | "macos" => Ok(&lipos_designs::CUPERTINO),
        "cellos" | "lipos" => Ok(&lipos_designs::CELLOS),
        "classic" | "win32" => Ok(&lipos_designs::CLASSIC),
        "paper" => Ok(&lipos_designs::PAPER),
        other => Err(format!(
            "unknown design `{other}` (expected one of: {})",
            DESIGN_NAMES.join(", ")
        )),
    }
}

fn find_project_root(file: &Path) -> PathBuf {
    let abs = fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf());
    for anc in abs.ancestors().skip(1) {
        if anc.join("Cargo.toml").is_file() {
            return anc.to_path_buf();
        }
    }
    abs.parent().unwrap_or_else(|| Path::new(".")).to_path_buf()
}

/// Render a `.lipos` file headlessly into PNG bytes using `lipos::testing::Harness`.
pub fn render_preview_png(opts: &PreviewOptions) -> Result<Vec<u8>, String> {
    let entry = fs::canonicalize(&opts.file).unwrap_or_else(|_| opts.file.clone());
    if !entry.is_file() {
        return Err(format!("file `{}` not found", opts.file.display()));
    }
    let root = find_project_root(&entry);
    let project = PreviewProject::from_file(&root, &entry);
    if !project.diagnostics().is_empty() {
        let msg = project
            .diagnostics()
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n");
        return Err(msg);
    }
    let node = project.build(opts.component.as_deref())?;
    let design = design_by_name(&opts.design)?;
    let palette = if opts.dark {
        SystemPalette::Dark
    } else {
        SystemPalette::Light
    };
    let scale = if opts.scale.is_finite() && opts.scale > 0.0 {
        opts.scale.clamp(0.5, 4.0)
    } else {
        1.0
    };
    let (w, h) = opts.size;
    let phys_w = ((w as f32) * scale).round().clamp(1.0, 4096.0) as u32;
    let phys_h = ((h as f32) * scale).round().clamp(1.0, 4096.0) as u32;
    if u64::from(phys_w).saturating_mul(u64::from(phys_h)) > 16_777_216 {
        return Err(format!(
            "preview framebuffer {phys_w}x{phys_h} exceeds maximum 16,777,216 pixels"
        ));
    }

    let mut harness = lipos::testing::Harness::with_scale(node, (phys_w, phys_h), scale);
    harness.app().set_design(design);
    harness
        .app()
        .follow_palette(lipos::Value::constant(palette));
    let frame = harness.frame();
    Ok(lipos::testing::png(&frame, phys_w, phys_h))
}

/// Run `cargo lipos preview` (headless PNG export or interactive desktop hot-reload window).
pub fn run_preview(opts: &PreviewOptions) -> Result<(), String> {
    if let Some(png_path) = &opts.png {
        let bytes = render_preview_png(opts)?;
        if let Some(parent) = png_path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("failed to create {}: {e}", parent.display()))?;
            }
        }
        fs::write(png_path, bytes)
            .map_err(|e| format!("failed to write {}: {e}", png_path.display()))?;
        return Ok(());
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        run_desktop_preview(opts)
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        Err(String::from(
            "interactive `cargo lipos preview` requires a desktop host (pass `--png <out.png>` for headless output)",
        ))
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn snapshot_project_mtimes(root: &Path, entry: &Path) -> BTreeMap<PathBuf, SystemTime> {
    fn walk(dir: &Path, out: &mut BTreeMap<PathBuf, SystemTime>, budget: &mut usize) {
        if *budget == 0 {
            return;
        }
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for ent in entries.flatten() {
            if *budget == 0 {
                return;
            }
            let Ok(ft) = ent.file_type() else {
                continue;
            };
            if ft.is_symlink() {
                continue;
            }
            let p = ent.path();
            if ft.is_dir() {
                let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
                if matches!(name, "target" | ".git" | "node_modules" | "build") {
                    continue;
                }
                walk(&p, out, budget);
            } else if ft.is_file() {
                let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("");
                if matches!(
                    ext,
                    "lipos" | "png" | "jpg" | "jpeg" | "svg" | "webp" | "gif"
                ) {
                    *budget -= 1;
                    if let Ok(t) = fs::metadata(&p).and_then(|m| m.modified()) {
                        out.insert(p, t);
                    }
                }
            }
        }
    }
    let mut map = BTreeMap::new();
    if let Ok(t) = fs::metadata(entry).and_then(|m| m.modified()) {
        map.insert(entry.to_path_buf(), t);
    }
    let mut budget = 1024usize;
    walk(root, &mut map, &mut budget);
    map
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn run_desktop_preview(opts: &PreviewOptions) -> Result<(), String> {
    use std::cell::RefCell;
    use std::rc::Rc;

    use lipos::prelude::widget::*;
    use lipos::{App, Node};

    let entry = fs::canonicalize(&opts.file).unwrap_or_else(|_| opts.file.clone());
    if !entry.is_file() {
        return Err(format!("file `{}` not found", opts.file.display()));
    }
    let root_dir = find_project_root(&entry);
    let initial_design = opts.design.to_ascii_lowercase();
    let _ = design_by_name(&initial_design)?;
    let initial_dark = opts.dark;
    let initial_comp = opts.component.clone();
    let title = format!("Lipos Preview — {}", opts.file.display());
    let size = opts.size;

    struct PreviewSlot {
        child: Box<dyn Node>,
        pending: Rc<RefCell<Option<Box<dyn Node>>>>,
        reload_bump: Signal<u64>,
        bounds: lipos::layout::Rect,
    }

    impl PreviewSlot {
        fn swap_pending(&mut self) {
            if let Some(next) = self.pending.borrow_mut().take() {
                self.child = next;
            }
        }
    }

    impl Node for PreviewSlot {
        fn layout(
            &mut self,
            constraints: lipos::layout::Constraints,
            cx: &mut lipos::layout::LayoutCx<'_>,
        ) -> lipos::layout::Size {
            self.swap_pending();
            let sz = self.child.layout(constraints, cx);
            self.bounds = lipos::layout::Rect::from_origin_size(constraints.origin, sz);
            sz
        }

        fn measure(
            &mut self,
            constraints: lipos::layout::Constraints,
            cx: &mut lipos::layout::LayoutCx<'_>,
        ) -> lipos::layout::Size {
            self.swap_pending();
            self.child.measure(constraints, cx)
        }

        fn bounds(&self) -> lipos::layout::Rect {
            self.bounds
        }

        fn paint(&self, cx: &mut RenderCtx<'_>) {
            self.child.paint(cx);
        }

        fn event(&mut self, event: &lipos::event::Event, cx: &lipos::event::EventCx<'_>) -> bool {
            self.child.event(event, cx)
        }

        fn collect_dirty_handles(
            &mut self,
            region: DirtyRegion,
        ) -> Vec<lipos::signal::SubscriptionHandle> {
            struct AlwaysRelayout;
            impl lipos::node::Measure for AlwaysRelayout {
                fn changed(&self, _font: &mut lipos::render::FontContext) -> bool {
                    true
                }
            }

            let b = self.bounds;
            vec![self.reload_bump.subscribe(move || {
                region.borrow_mut().mark_measure(b, Rc::new(AlwaysRelayout));
            })]
        }

        fn child_count(&self) -> usize {
            1
        }

        fn child(&self, index: usize) -> Option<&dyn Node> {
            (index == 0).then_some(&*self.child)
        }

        fn child_mut(&mut self, index: usize) -> Option<&mut dyn Node> {
            (index == 0).then_some(&mut *self.child)
        }
    }

    lipos_winit::Window::new(&title, size)
        .run_app(move |renderer| {
            let design_sig = Signal::new(initial_design.clone());
            let dark_sig = Signal::new(initial_dark);
            let error_sig = Signal::new(String::new());
            let has_error = error_sig.map(|s| !s.is_empty());
            let status_sig = Signal::new(String::from("Watching for changes..."));
            let reload_bump = Signal::new(0u64);

            let project0 = PreviewProject::from_file(&root_dir, &entry);
            let comp_names = Signal::new(project0.component_names().to_vec());
            let default_comp = initial_comp
                .clone()
                .or_else(|| {
                    if project0.component_names().iter().any(|c| c == "App") {
                        Some(String::from("App"))
                    } else {
                        project0.component_names().last().cloned()
                    }
                })
                .unwrap_or_default();
            let selected_comp = Signal::new(default_comp);
            let initial_diags = project0.diagnostics();
            if !initial_diags.is_empty() {
                error_sig.set(format!("{}", initial_diags[0]));
                status_sig.set(format!("{} error(s)", initial_diags.len()));
            }
            let selected_name = selected_comp.get().clone();
            let initial_node = match project0
                .build((!selected_name.is_empty()).then_some(selected_name.as_str()))
            {
                Ok(n) => n,
                Err(e) => {
                    let msg = if let Some(d) = initial_diags.first() {
                        format!("{d}")
                    } else {
                        e
                    };
                    error_sig.set(msg.clone());
                    Alert::new(msg).kind(AlertKind::Error).into_node()
                }
            };

            let pending: Rc<RefCell<Option<Box<dyn Node>>>> = Rc::new(RefCell::new(None));
            let last_mtimes = Rc::new(RefCell::new(snapshot_project_mtimes(&root_dir, &entry)));

            let do_reload: Rc<dyn Fn()> = {
                let root_dir = root_dir.clone();
                let entry = entry.clone();
                let pending = Rc::clone(&pending);
                let comp_names = comp_names.clone();
                let selected_comp = selected_comp.clone();
                let error_sig = error_sig.clone();
                let status_sig = status_sig.clone();
                let reload_bump = reload_bump.clone();
                Rc::new(move || {
                    let proj = PreviewProject::from_file(&root_dir, &entry);
                    let names = proj.component_names().to_vec();
                    if *comp_names.get() != names {
                        comp_names.set(names.clone());
                    }
                    let diags = proj.diagnostics();
                    if !diags.is_empty() {
                        error_sig.set(format!("{}", diags[0]));
                        status_sig.set(format!("{} error(s)", diags.len()));
                    } else {
                        error_sig.set(String::new());
                    }
                    let want = selected_comp.get().clone();
                    let opt = if !want.is_empty() && names.iter().any(|n| n == &want) {
                        Some(want.as_str())
                    } else {
                        None
                    };
                    if let Ok(node) = proj.build(opt) {
                        *pending.borrow_mut() = Some(node);
                        reload_bump.update(|n| *n = n.wrapping_add(1));
                        if diags.is_empty() {
                            status_sig.set(String::from("Reloaded"));
                        }
                    }
                })
            };

            let design_items: Vec<String> = DESIGN_NAMES.iter().map(|s| (*s).to_string()).collect();
            let reload_on_comp = Rc::clone(&do_reload);
            let toolbar = lipos::row![
                Text::new("Component:"),
                Dropdown::new(&selected_comp, design_items_or(&comp_names)).on_selected(
                    move |_| {
                        reload_on_comp();
                    }
                ),
                Text::new("Design:"),
                Dropdown::new(&design_sig, design_items),
                Switch::new(&dark_sig).label("Dark"),
                Text::new(&status_sig),
            ]
            .padding(8.0)
            .gap(8.0);

            let watch_timer = {
                let root_dir = root_dir.clone();
                let entry = entry.clone();
                let last_mtimes = Rc::clone(&last_mtimes);
                let reload = Rc::clone(&do_reload);
                Timer::new(250).on_triggered(move || {
                    let cur = snapshot_project_mtimes(&root_dir, &entry);
                    if cur != *last_mtimes.borrow() {
                        *last_mtimes.borrow_mut() = cur;
                        reload();
                    }
                })
            };

            let slot = PreviewSlot {
                child: initial_node,
                pending,
                reload_bump,
                bounds: lipos::layout::Rect::ZERO,
            };

            let root = lipos::column![
                toolbar,
                Divider::horizontal(),
                When::new(has_error, Alert::new(&error_sig).kind(AlertKind::Error)),
                ScrollArea::new(Decoration::new(slot).padding(12.0)),
                watch_timer,
            ]
            .into_node();

            let mut app = App::with_fonts(root, renderer, lipos_winit::system_fonts());
            app.set_font_size(16.0);
            app.follow_design(
                design_sig.map(|name| design_by_name(name).unwrap_or(&lipos_designs::FLUENT)),
            );
            app.follow_palette(dark_sig.map(|&dark| {
                if dark {
                    SystemPalette::Dark
                } else {
                    SystemPalette::Light
                }
            }));
            app
        })
        .map_err(|e| format!("preview window failed: {e}"))
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn design_items_or(sig: &lipos::Signal<Vec<String>>) -> lipos::Signal<Vec<String>> {
    sig.clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_counter_lipos_to_png_in_paper_dark_design() {
        let out =
            std::env::temp_dir().join(format!("cargo-lipos-preview-{}.png", std::process::id()));
        let _ = fs::remove_file(&out);
        let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        let counter = manifest_dir.join("../../examples/ui/counter.lipos");
        let opts = PreviewOptions {
            file: counter,
            component: None,
            design: String::from("paper"),
            dark: true,
            scale: 1.0,
            size: (320, 120),
            png: Some(out.clone()),
        };
        run_preview(&opts).expect("headless preview PNG succeeds");
        let bytes = fs::read(&out).expect("PNG file written");
        // Verify PNG magic signature.
        assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert!(bytes.len() > 100);
        let _ = fs::remove_file(&out);
    }
}
