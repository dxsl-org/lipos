// SPDX-License-Identifier: MIT OR Apache-2.0
//! Buttons & toggles: Button, Checkbox, Switch, RadioGroup; the value
//! controls live in [`values`].

mod radio;
mod values;

use lipos::node::Node;
use lipos::prelude::*;

use crate::showcase::kit::{sample, section};
use crate::showcase::Env;

/// The page.
pub fn page(_env: &Env) -> Box<dyn Node> {
    lipos::column![
        buttons(),
        checkboxes(),
        switches(),
        radio::radios(),
        values::sliders(),
        values::spin_boxes(),
        values::progress(),
        values::spinners(),
    ]
    .gap(24.0)
    .into_node()
}

fn live(text: impl Into<Value<String>>) -> Text {
    Text::new(text).font_size(13.0)
}

fn buttons() -> impl IntoNode {
    let clicks = Signal::new(0);
    let saved = Signal::new(String::from("—"));
    let focus = FocusHandle::new();
    let c = clicks.clone();
    let s = saved.clone();
    let s2 = saved.clone();
    let f = focus.clone();
    section(
        "Button",
        "A push button; the design draws it. A click or Enter activates it.",
        lipos::column![
            sample(
                "Button::new(\"OK\").on_clicked(..)",
                lipos::row![
                    Button::new("Bấm tôi / Click me").on_clicked(move || c.update(|n| *n += 1)),
                    live(clicks.map(|n| format!("clicked {n} times"))),
                ]
                .gap(12.0)
                .align_items(AlignItems::Center),
            ),
            sample(
                "\"&Save\" / \"&Open\": Alt+S, Alt+O",
                lipos::row![
                    Button::new("&Save").on_clicked(move || s.set(String::from("Save"))),
                    Button::new("&Open").on_clicked(move || s2.set(String::from("Open"))),
                    live(saved.map(|w| format!("last: {w}"))),
                ]
                .gap(12.0)
                .align_items(AlignItems::Center),
            ),
            sample("Button::new(\"Mở\") — no handler", Button::new("Mở")),
            sample(
                "label bound to a Signal",
                Button::new(clicks.map(|n| format!("Count = {n}"))),
            ),
            sample(
                ".font_size(20.0).font_weight(Bold)",
                Button::new("Lớn / Large")
                    .font_size(20.0)
                    .font_weight(FontWeight::Bold),
            ),
            sample(
                ".focus_handle(&h); h.focus()",
                lipos::row![
                    Button::new("Target").focus_handle(&focus),
                    Button::new("Focus the target").on_clicked(move || f.focus()),
                ]
                .gap(12.0)
                .align_items(AlignItems::Center),
            ),
        ]
        .gap(8.0),
    )
}

fn checkboxes() -> impl IntoNode {
    let agree = Signal::new(true);
    let toggles = Signal::new(0);
    let t = toggles.clone();
    let focus = FocusHandle::new();
    let f = focus.clone();
    section(
        "Checkbox",
        "A box that ticks on and off: bound to a Signal<bool> or showing a constant.",
        lipos::column![
            sample(
                "Checkbox::new(&signal).label(..)",
                lipos::row![
                    Checkbox::new(&agree).label("Tôi đồng ý / I agree"),
                    live(agree.map(|v| format!("value: {v}"))),
                ]
                .gap(12.0)
                .align_items(AlignItems::Center),
            ),
            sample("Checkbox::new(false) — unlabelled", Checkbox::new(false)),
            sample(
                ".focus_handle(&h)",
                lipos::row![
                    Checkbox::new(&agree).focus_handle(&focus),
                    Button::new("Focus checkbox").on_clicked(move || f.focus()),
                ]
                .gap(12.0)
                .align_items(AlignItems::Center),
            ),
            sample(
                "Checkbox::new(true) — constant",
                Checkbox::new(true).label("Checked")
            ),
            sample(
                ".on_toggled(|b| ..)",
                lipos::row![
                    Checkbox::new(false)
                        .label("Count toggles")
                        .on_toggled(move |_| t.update(|n| *n += 1)),
                    live(toggles.map(|n| format!("{n} toggles"))),
                ]
                .gap(12.0)
                .align_items(AlignItems::Center),
            ),
            sample(
                "label bound to a Signal",
                Checkbox::new(&agree).label(agree.map(|v| String::from(if *v {
                    "On"
                } else {
                    "Off"
                }))),
            ),
        ]
        .gap(8.0),
    )
}

fn switches() -> impl IntoNode {
    let wifi = Signal::new(false);
    let log = Signal::new(String::from("—"));
    let l = log.clone();
    let focus = FocusHandle::new();
    let f = focus.clone();
    section(
        "Switch",
        "An on/off toggle for settings that take effect at once.",
        lipos::column![
            sample(
                "Switch::new(&signal).label(..)",
                lipos::row![
                    Switch::new(&wifi).label("Wi-Fi"),
                    live(wifi.map(|v| format!("value: {v}"))),
                ]
                .gap(12.0)
                .align_items(AlignItems::Center),
            ),
            sample("Switch::new(true) — unlabelled", Switch::new(true)),
            sample(
                ".on_toggled(|b| ..)",
                lipos::row![
                    Switch::new(false)
                        .label("Chế độ tối giản")
                        .on_toggled(move |b| l.set(format!("flipped to {b}"))),
                    live(log),
                ]
                .gap(12.0)
                .align_items(AlignItems::Center),
            ),
            sample(
                ".focus_handle(&h)",
                lipos::row![
                    Switch::new(&wifi).focus_handle(&focus),
                    Button::new("Focus switch").on_clicked(move || f.focus()),
                ]
                .gap(12.0)
                .align_items(AlignItems::Center),
            ),
        ]
        .gap(8.0),
    )
}
