// SPDX-License-Identifier: MIT OR Apache-2.0
//! Frame checks: each example's first frame is hashed and compared with the
//! hash recorded in a golden file; `UPDATE_FRAMES=1` rewrites the file. The
//! interaction script drives every example past its first frame, for backends
//! compared against the CPU.

use std::collections::BTreeMap;
use std::path::Path;

use lipos::prelude::*;
use lipos::render::{BufferTarget, TargetRenderer};
use lipos::testing::Harness;
use lipos::{IntoNode, Node};

/// One example: its name, a builder for its tree, and the window size.
pub type Example = (&'static str, fn() -> Box<dyn Node>, (u32, u32));

/// Box any widget tree for the table.
pub fn tree(node: impl IntoNode) -> Box<dyn Node> {
    node.into_node()
}

fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
    })
}

/// Render every example, check that it draws something and the same thing
/// twice, and compare with `tests/<golden>`.
pub fn check_frames(golden: &str, examples: &[Example]) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join(golden);
    let mut seen = BTreeMap::new();
    let mut frames = BTreeMap::new();
    for (name, build, size) in examples {
        let frame = lipos::testing::render(build(), *size);
        let blank = lipos::testing::render(lipos::widgets::Space::new(1.0, 1.0), *size);
        assert!(frame != blank, "{name} draws nothing");
        assert!(
            frame == lipos::testing::render(build(), *size),
            "{name} is not deterministic"
        );
        seen.insert(name.to_string(), format!("{:016x}", fnv(&frame)));
        frames.insert(*name, (frame, *size));
    }
    let text: String = seen.iter().map(|(n, h)| format!("{n} {h}\n")).collect();
    if std::env::var_os("UPDATE_FRAMES").is_some() {
        std::fs::write(&path, &text).unwrap();
        return;
    }
    let expected = std::fs::read_to_string(&path).unwrap_or_default();
    if text == expected {
        return;
    }
    // Write the frames that changed (or are new) as PNGs to look at.
    let recorded: BTreeMap<&str, &str> =
        expected.lines().filter_map(|l| l.split_once(' ')).collect();
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("lipos-goldens")
        .join(golden);
    std::fs::create_dir_all(&dir).unwrap();
    let mut changed = String::new();
    for (name, (frame, (w, h))) in &frames {
        if recorded.get(name).copied() != seen.get(*name).map(String::as_str) {
            let file = dir.join(format!("{name}.png"));
            std::fs::write(&file, lipos::testing::png(frame, *w, *h)).unwrap();
            changed.push_str(&format!("  {}\n", file.display()));
        }
    }
    panic!(
        "frames of {golden} changed; look at them, then rerun with UPDATE_FRAMES=1:\n{changed}{text}"
    );
}

/// Starts a harness for a tree on a physical size at a scale factor.
pub type MakeHarness = fn(Box<dyn Node>, (u32, u32), f32) -> Harness;

/// Frames of the interaction script, in order: the first frame, after Tab
/// (focus ring), after a hover at the centre (a damage-only repaint), and with
/// a modal on top (the blocking overlay's scrim).
pub fn script_frames(
    make: MakeHarness,
    build: fn() -> Box<dyn Node>,
    (w, h): (u32, u32),
    scale: f32,
) -> Vec<Vec<u8>> {
    let size = ((w as f32 * scale) as u32, (h as f32 * scale) as u32);
    let mut ui = make(build(), size, scale);
    let mut frames = vec![ui.frame()];
    ui.press(KeyCode::Tab);
    frames.push(ui.frame());
    ui.hover(size.0 as f32 / 2.0, size.1 as f32 / 2.0);
    frames.push(ui.frame());
    ui.app().push_modal(Text::new("modal"));
    frames.push(ui.frame());
    frames
}

/// A harness on a caller-supplied renderer: the CPU one, through
/// `Harness::with_renderer`, the path a GPU backend takes.
fn on_renderer(root: Box<dyn Node>, (w, h): (u32, u32), scale: f32) -> Harness {
    let renderer = TargetRenderer::new(BufferTarget::new(w, h));
    Harness::with_renderer(root, renderer, scale, |r| r.target().pixels().to_vec())
}

/// Run the script at scale 1 and 2 on the built-in buffer and through
/// `with_renderer`: every frame must match, and the modal must show.
pub fn check_script(examples: &[Example]) {
    for scale in [1.0, 2.0] {
        for (name, build, size) in examples {
            let buffer = script_frames(Harness::with_scale, *build, *size, scale);
            let other = script_frames(on_renderer, *build, *size, scale);
            for (step, (a, b)) in buffer.iter().zip(&other).enumerate() {
                assert!(a == b, "{name} at scale {scale}: step {step} differs");
            }
            assert!(buffer[3] != buffer[2], "{name} at scale {scale}: no modal");
        }
    }
}
