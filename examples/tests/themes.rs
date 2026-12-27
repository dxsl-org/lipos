// SPDX-License-Identifier: MIT OR Apache-2.0
//! Every widget that draws a theme token, under every built-in theme: their
//! frames are recorded so a token refactor that changes a pixel is caught,
//! and a theme that changes on purpose is looked at before re-recording.

use std::collections::BTreeMap;
use std::path::Path;

use lipos::prelude::*;
use lipos::testing::Harness;
use lipos::theme::{DarkTheme, KioskTheme, LightTheme, PaperTheme, RobotTheme};
use lipos::widgets::{
    Button, Card, Checkbox, Dialog, Dropdown, GroupBox, ListView, Markdown, ProgressBar,
    RadioGroup, Slider, Switch, TextEdit, ToastConfig,
};

const SIZE: (u32, u32) = (480, 640);

/// A theme by name, and how to set it on an app.
type NamedTheme = (&'static str, fn(&mut App));

fn gallery() -> impl IntoNode {
    let picked = Signal::new(String::from("Two"));
    let names = |items: &[&str]| items.iter().map(|s| String::from(*s)).collect::<Vec<_>>();
    lipos::column![
        Dropdown::new(picked, names(&["One", "Two", "Three"])),
        Button::new("Button"),
        Checkbox::new(true),
        Switch::new(true),
        RadioGroup::new(1, names(&["A", "B"])),
        Slider::new(0.4),
        ProgressBar::new(0.6),
        TextEdit::new(String::from("Text")),
        Card::new(Text::new("Card")),
        GroupBox::new(String::from("Group"), Text::new("Inside")),
        ListView::new(names(&["Row 1", "Row 2", "Row 3"])),
        Markdown::new(String::from("`code` and\n\n```\nblock\n```")),
    ]
    .gap(6.0)
}

/// The frames of one theme: first frame, focus ring, hover, open dropdown,
/// then a dialog with a toast.
fn frames(set: fn(&mut App)) -> Vec<Vec<u8>> {
    let mut ui = Harness::new(gallery(), SIZE);
    set(ui.app());
    let mut out = vec![ui.frame()];
    // Dropdown is first in focus order; two Tabs reach Button as recorded.
    ui.press(KeyCode::Tab);
    ui.press(KeyCode::Tab);
    out.push(ui.frame());
    ui.hover(30.0, 50.0);
    out.push(ui.frame());
    ui.click(40.0, 12.0);
    out.push(ui.frame());
    ui.press(KeyCode::Escape);
    ui.app().push_modal(
        Dialog::new("Dialog")
            .message("Message")
            .button("Cancel", || {})
            .primary_button("OK", || {}),
    );
    ui.app()
        .show_toast(ToastConfig::success("Toast").duration_ms(0));
    out.push(ui.frame());
    out
}

fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
    })
}

#[test]
fn every_theme_draws_its_recorded_widget_frames() {
    let themes: [NamedTheme; 5] = [
        ("dark", |a| a.set_theme(DarkTheme)),
        ("kiosk", |a| a.set_theme(KioskTheme)),
        ("light", |a| a.set_theme(LightTheme)),
        ("paper", |a| a.set_theme(PaperTheme)),
        ("robot", |a| a.set_theme(RobotTheme)),
    ];
    let mut seen = BTreeMap::new();
    for (name, set) in themes {
        let shots = frames(set);
        assert!(shots[3] != shots[2], "{name}: the dropdown did not open");
        assert!(shots[4] != shots[3], "{name}: no dialog");
        for (step, frame) in shots.iter().enumerate() {
            seen.insert(format!("{name}.{step}"), format!("{:016x}", fnv(frame)));
        }
    }
    let text: String = seen.iter().map(|(n, h)| format!("{n} {h}\n")).collect();
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/themes.frames");
    if std::env::var_os("UPDATE_FRAMES").is_some() {
        std::fs::write(&path, &text).unwrap();
        return;
    }
    let expected = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        text == expected,
        "theme frames changed; look at them, then rerun with UPDATE_FRAMES=1:\n{text}"
    );
}
