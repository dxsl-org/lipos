// SPDX-License-Identifier: MIT OR Apache-2.0
//! Text input: TextEdit; the choosers live in [`choice`].

mod choice;

use lipos::node::Node;
use lipos::prelude::*;

use crate::showcase::kit::{sample, section};
use crate::showcase::Env;

/// The page.
pub fn page(_env: &Env) -> Box<dyn Node> {
    lipos::column![
        fields(),
        events(),
        styles(),
        choice::combos(),
        choice::dropdowns(),
        choice::dates(),
        choice::times(),
    ]
    .gap(24.0)
    .into_node()
}

fn live(text: impl Into<Value<String>>) -> Text {
    Text::new(text).font_size(13.0)
}

fn fields() -> impl IntoNode {
    let name = Signal::new(String::new());
    section(
        "TextEdit",
        "An editable field: one line by default, bound to a Signal<String>.",
        lipos::column![
            sample(
                "TextEdit::new(&text)",
                lipos::column![
                    TextEdit::new(&name),
                    live(name.map(|s| format!("text: \"{s}\""))),
                ]
                .gap(4.0),
            ),
            sample(
                ".placeholder(\"Họ và tên\")",
                TextEdit::new(String::new()).placeholder("Họ và tên / Full name"),
            ),
            sample(
                ".password(true)",
                TextEdit::new("bí mật")
                    .password(true)
                    .placeholder("Mật khẩu"),
            ),
            sample(
                ".read_only(true)",
                TextEdit::new("Chỉ đọc — select and copy only").read_only(true),
            ),
            sample(
                ".max_length(5)",
                TextEdit::new(String::new())
                    .max_length(5)
                    .placeholder("≤ 5 chars"),
            ),
            sample(".width(160.0)", TextEdit::new("160 px").width(160.0)),
            sample(
                ".multiline(true).height(100.0)",
                TextEdit::new(
                    "Dòng một.\nDòng hai — Enter starts a line, long lines wrap at words, \
                     and a field taller than its text scrolls inside.",
                )
                .multiline(true)
                .height(100.0),
            ),
            sample(
                ".multiline(true) — grows with its lines",
                TextEdit::new("Line 1\nLine 2").multiline(true),
            ),
        ]
        .gap(8.0),
    )
}

fn events() -> impl IntoNode {
    let edited = Signal::new(String::from("—"));
    let edits = Signal::new(0);
    let submitted = Signal::new(String::from("—"));
    let (e, n, s) = (edited.clone(), edits.clone(), submitted.clone());
    let s2 = submitted.clone();
    let focus = FocusHandle::new();
    let f = focus.clone();
    section(
        "TextEdit callbacks & focus",
        "Callbacks report the user's edits; a FocusHandle moves the keyboard focus to a field.",
        lipos::column![
            sample(
                ".on_edited(|s| ..)",
                lipos::column![
                    TextEdit::new(String::new())
                        .placeholder("Type here / Gõ vào đây")
                        .on_edited(move |t| {
                            e.set(String::from(t));
                            n.update(|k| *k += 1);
                        }),
                    live(
                        edited
                            .zip(&edits)
                            .map(|(t, k)| format!("edit #{k}: \"{t}\""))
                    ),
                ]
                .gap(4.0),
            ),
            sample(
                ".on_submitted(|s| ..) — Enter",
                lipos::column![
                    TextEdit::new(String::new())
                        .placeholder("Press Enter to submit")
                        .on_submitted(move |t| s.set(String::from(t))),
                    live(submitted.map(|t| format!("submitted: \"{t}\""))),
                ]
                .gap(4.0),
            ),
            sample(
                "multiline: Ctrl+Enter submits",
                TextEdit::new(String::new())
                    .multiline(true)
                    .height(60.0)
                    .placeholder("Ghi chú…")
                    .on_submitted(move |t| s2.set(String::from(t))),
            ),
            sample(
                ".focus_handle(&h); h.focus()",
                lipos::row![
                    TextEdit::new(String::new())
                        .placeholder("Focus lands here")
                        .width(220.0)
                        .focus_handle(&focus),
                    Button::new("Focus the field").on_clicked(move || f.focus()),
                ]
                .gap(12.0)
                .align_items(AlignItems::Center),
            ),
        ]
        .gap(8.0),
    )
}

fn styles() -> impl IntoNode {
    section(
        "TextEdit styles",
        "Size and family of the text; the design draws the rest.",
        lipos::column![
            sample(
                ".font_size(20.0)",
                TextEdit::new("Xin chào, thế giới").font_size(20.0)
            ),
            sample(
                ".font_family(\"mono\")",
                TextEdit::new("let x = 42; // mono").font_family("mono"),
            ),
            sample(
                ".font_family(\"ui\").font_size(12.0)",
                TextEdit::new("Small UI text")
                    .font_family("ui")
                    .font_size(12.0),
            ),
        ]
        .gap(8.0),
    )
}
