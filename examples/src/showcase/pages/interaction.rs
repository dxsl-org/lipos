// SPDX-License-Identifier: MIT OR Apache-2.0
//! Input & system: keys, pointer, dropped files, focus, then the system
//! services (`interaction/system.rs`).

mod system;

use lipos::node::Node;
use lipos::prelude::*;

use crate::showcase::{note, sample, section, Env};

/// The page.
pub fn page(_env: &Env) -> Box<dyn Node> {
    lipos::column![keys(), pointer(), drops(), focus(), system::sections(),]
        .gap(24.0)
        .into_node()
}

fn describe(what: &str, k: &KeyEvent) -> String {
    let mut mods = String::new();
    for (on, name) in [
        (k.ctrl, "Ctrl+"),
        (k.alt, "Alt+"),
        (k.shift, "Shift+"),
        (k.logo, "Logo+"),
    ] {
        if on {
            mods.push_str(name);
        }
    }
    format!("{what}: {mods}{} (text {:?})", k.key, k.text)
}

fn pad(child: impl IntoNode) -> impl IntoNode {
    Card::new(child).padding(16.0)
}

fn keys() -> impl IntoNode {
    let last = Signal::new(String::from("No key yet."));
    let released = Signal::new(String::from("—"));
    let handle = FocusHandle::new();
    let area = KeyArea::new(pad(Text::new("Click here or Tab in, then type")))
        .on_key_pressed({
            let last = last.clone();
            move |k| {
                last.set(describe("Pressed", k));
                // Tab still moves the focus out.
                k.key != "Tab"
            }
        })
        .on_key_released({
            let released = released.clone();
            move |k| {
                released.set(describe("Released", k));
                false
            }
        })
        .focus_handle(&handle);
    section(
        "KeyArea",
        "Takes the keyboard focus (click or Tab) and reports every key with its modifiers; a handler returning true stops the app's defaults.",
        lipos::column![
            sample("KeyArea::new(child)", area),
            sample(".on_key_pressed(|k| …)", Text::new(last)),
            sample(".on_key_released(|k| …)", Text::new(released)),
            sample(
                ".focus_handle(&h) + h.focus()",
                Button::new("Focus the key area").on_clicked(move || handle.focus())
            ),
        ]
        .gap(8.0),
    )
}

fn pointer() -> impl IntoNode {
    let log = Signal::new(String::from(
        "Tap, double-tap, right-click, drag or scroll the box.",
    ));
    let hover = Signal::new(false);
    let say = || {
        let log = log.clone();
        move |s: String| log.set(s)
    };
    let (tap, dbl, sec, drag, scroll) = (say(), say(), say(), say(), say());
    let area = TouchArea::new(pad(Text::new("Vùng chạm · touch area")))
        .on_tapped(move || tap(String::from("on_tapped")))
        .on_double_tapped(move || dbl(String::from("on_double_tapped")))
        .on_secondary_tapped(move |p| {
            sec(format!("on_secondary_tapped at ({:.0}, {:.0})", p.x, p.y))
        })
        .on_dragged(move |p| drag(format!("on_dragged to ({:.0}, {:.0})", p.x, p.y)))
        .on_scrolled(move |dx, dy| scroll(format!("on_scrolled by ({dx:.1}, {dy:.1})")))
        .has_hover(hover.clone())
        .mouse_cursor(CursorIcon::Pointer);
    let hovered = When::new(hover, Text::new("hovered")).otherwise(Text::new("not hovered"));
    section(
        "TouchArea",
        "Turns mouse and touch into taps, drags and scrolls on any child; positions are window coordinates.",
        lipos::column![
            sample("TouchArea::new(child) + handlers", area),
            sample("Last event", Text::new(log)),
            sample(".has_hover(Signal<bool>)", hovered),
            note(".mouse_cursor(CursorIcon::Pointer) shows a hand over it; more cursors below."),
        ]
        .gap(8.0),
    )
}

fn drops() -> impl IntoNode {
    let files = Signal::new(String::from("Nothing dropped yet."));
    let area = DropArea::new(pad(Text::new("Kéo tệp vào đây · drop files here"))).on_drop({
        let files = files.clone();
        move |paths| files.set(paths.join("\n"))
    });
    section(
        "DropArea",
        "Tinted while files are dragged over it; on_drop gets their paths (untrusted strings: the app decides what to read).",
        lipos::column![
            sample("DropArea::new(child).on_drop(|paths| …)", area),
            sample("Dropped", Text::new(files).wrap(TextWrap::WordWrap)),
        ]
        .gap(8.0),
    )
}

fn focus() -> impl IntoNode {
    let handles = [FocusHandle::new(), FocusHandle::new(), FocusHandle::new()];
    let field = |h: &FocusHandle, hint: &str| {
        TextEdit::new(Signal::new(String::new()))
            .placeholder(String::from(hint))
            .focus_handle(h)
    };
    let jump = |h: &FocusHandle, label: &str| {
        let h = h.clone();
        Button::new(String::from(label)).on_clicked(move || h.focus())
    };
    section(
        "Focus",
        "Tab and Shift+Tab move the focus in tree order; the focus ring shows only after keyboard use (a click focuses without it). FocusHandle moves it from code.",
        lipos::column![
            sample("Tab order: 1 → 2 → 3", lipos::row![
                field(&handles[0], "1 · Họ tên"),
                field(&handles[1], "2 · E-mail"),
                field(&handles[2], "3 · Điện thoại"),
            ]
            .gap(8.0)
            .align_items(AlignItems::Center)),
            sample("FocusHandle::focus()", lipos::row![
                jump(&handles[0], "Focus 1"),
                jump(&handles[1], "Focus 2"),
                jump(&handles[2], "Focus 3"),
            ]
            .gap(8.0)
            .align_items(AlignItems::Center)),
        ]
        .gap(8.0),
    )
}
