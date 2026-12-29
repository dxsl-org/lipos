// SPDX-License-Identifier: MIT OR Apache-2.0
//! Integration tests rendering the workspace `examples/` `.lipos` files.
//!
//! Excluded from the published `.crate` tarball (`exclude = ["tests/**"]`)
//! because these tests read files from the parent workspace `examples/` tree.

use std::path::Path;

use lipos::testing::Harness;
use lipos_preview::PreviewProject;

#[test]
fn renders_counter_example_and_handles_live_clicks() {
    let src = include_str!("../../../examples/ui/counter.lipos");
    let project = PreviewProject::from_source(src);
    assert!(
        project.diagnostics().is_empty(),
        "unexpected diagnostics: {:?}",
        project.diagnostics()
    );
    assert_eq!(project.component_names(), ["Counter"]);

    let root = project.build(None).expect("build Counter");
    let mut h = Harness::new(root, (300, 72));
    let before = h.frame();
    // Click "+1" button (same coordinates as examples/tests/features.rs).
    h.click(150.0, 38.0);
    let after = h.frame();
    assert_ne!(before, after, "clicking +1 should update the preview frame");
}

#[test]
fn renders_two_way_conditionals_and_settings_controls_without_panicking() {
    for (name, src) in [
        (
            "two_way",
            include_str!("../../../examples/ui/two_way.lipos"),
        ),
        (
            "conditionals",
            include_str!("../../../examples/ui/conditionals.lipos"),
        ),
        (
            "settings_controls",
            include_str!("../../../examples/ui/settings_controls.lipos"),
        ),
    ] {
        let project = PreviewProject::from_source(src);
        let root = project
            .build(None)
            .unwrap_or_else(|e| panic!("build {name} failed: {e}"));
        let mut h = Harness::new(root, (420, 320));
        let frame = h.frame();
        let (pixels, _) = frame.as_chunks::<4>();
        assert!(
            pixels.iter().any(|px| px != &pixels[0]),
            "{name} preview rendered blank frame"
        );
    }
}

#[test]
fn renders_imports_structs_lists_states_media_and_mobile_showcase() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let examples_root = manifest_dir.join("../../examples");

    // 1. Multi-file imports + enum defaults (`ToneBadge` + `Tone`).
    let imports_path = examples_root.join("ui/imports.lipos");
    let imports_proj = PreviewProject::from_file(&examples_root, &imports_path);
    assert!(
        imports_proj.diagnostics().is_empty(),
        "imports.lipos diagnostics: {:?}",
        imports_proj.diagnostics()
    );
    let imports_node = imports_proj.build(None).expect("build Imports");
    let mut h = Harness::new(imports_node, (360, 120));
    let frame = h.frame();
    let (pixels, _) = frame.as_chunks::<4>();
    assert!(pixels.iter().any(|px| px != &pixels[0]));

    // 2. Structs + enums with omitted field defaulting to Mood.Calm, and live Birthday click.
    let structs_path = examples_root.join("ui/structs_enums.lipos");
    let structs_proj = PreviewProject::from_file(&examples_root, &structs_path);
    let structs_node = structs_proj.build(None).expect("build StructsEnums");
    let mut h = Harness::new(structs_node, (420, 140));
    let before = h.frame();
    h.click(56.0, 62.0);
    let after = h.frame();
    assert_ne!(
        before, after,
        "clicking Birthday should update Pet age/mood"
    );

    // 3. ListView `for` body, states/animation, media_gallery (Image + Svg), flex, and mobile showcase.
    for rel in [
        "ui/list_view.lipos",
        "ui/animation.lipos",
        "ui/media_gallery.lipos",
        "ui/flex.lipos",
        "mobile-showcase/ui/showcase.lipos",
    ] {
        let path = examples_root.join(rel);
        let proj = PreviewProject::from_file(&examples_root, &path);
        let node = proj
            .build(None)
            .unwrap_or_else(|e| panic!("build {rel} failed: {e}"));
        let mut h = Harness::new(node, (480, 360));
        let frame = h.frame();
        let (pixels, _) = frame.as_chunks::<4>();
        assert!(
            pixels.iter().any(|px| px != &pixels[0]),
            "{rel} preview rendered blank frame"
        );
    }
}
