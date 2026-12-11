// SPDX-License-Identifier: MIT OR Apache-2.0
//! Frame checks: each example's first frame is hashed and compared with the
//! hash recorded in a golden file; `UPDATE_FRAMES=1` rewrites the file.

use std::collections::BTreeMap;
use std::path::Path;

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
    for (name, build, size) in examples {
        let frame = lipos::testing::render(build(), *size);
        let blank = lipos::testing::render(lipos::widgets::Space::new(1.0, 1.0), *size);
        assert!(frame != blank, "{name} draws nothing");
        assert!(
            frame == lipos::testing::render(build(), *size),
            "{name} is not deterministic"
        );
        seen.insert(name.to_string(), format!("{:016x}", fnv(&frame)));
    }
    let text: String = seen.iter().map(|(n, h)| format!("{n} {h}\n")).collect();
    if std::env::var_os("UPDATE_FRAMES").is_some() {
        std::fs::write(&path, &text).unwrap();
        return;
    }
    let expected = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        text == expected,
        "frames of {golden} changed; look at them, then rerun with UPDATE_FRAMES=1:\n{text}"
    );
}
