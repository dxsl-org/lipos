// SPDX-License-Identifier: MIT OR Apache-2.0
//! Choosers: ComboBox, Dropdown, DatePicker, TimePicker.

use lipos::prelude::*;

use super::live;
use crate::showcase::kit::{sample, section};

fn cities() -> Vec<String> {
    [
        "Hà Nội",
        "Hồ Chí Minh",
        "Đà Nẵng",
        "Huế",
        "Hải Phòng",
        "Cần Thơ",
        "Paris",
        "Tokyo",
    ]
    .map(String::from)
    .to_vec()
}

pub fn combos() -> impl IntoNode {
    let city = Signal::new(String::from("Huế"));
    let custom = Signal::new(String::from("Hà Nội"));
    let picked = Signal::new(String::from("—"));
    let p = picked.clone();
    section(
        "ComboBox",
        "A field that filters a list as you type; Enter or a click picks an item.",
        lipos::column![
            sample(
                "ComboBox::new(selected, items)",
                lipos::row![
                    ComboBox::new(city.clone(), cities()),
                    live(city.map(|c| format!("selected: {c}"))),
                ]
                .gap(12.0)
                .align_items(AlignItems::Center),
            ),
            sample(
                ".allow_custom() — Enter keeps any text",
                lipos::row![
                    ComboBox::new(custom.clone(), cities()).allow_custom(),
                    live(custom.map(|c| format!("selected: {c}"))),
                ]
                .gap(12.0)
                .align_items(AlignItems::Center),
            ),
            sample(
                ".width(300.0).on_selected(..)",
                lipos::row![
                    ComboBox::new(Signal::new(String::new()), cities())
                        .width(300.0)
                        .on_selected(move |s| p.set(String::from(s))),
                    live(picked.map(|c| format!("on_selected: {c}"))),
                ]
                .gap(12.0)
                .align_items(AlignItems::Center),
            ),
        ]
        .gap(8.0),
    )
}

pub fn dropdowns() -> impl IntoNode {
    let lang = Signal::new(String::from("Tiếng Việt"));
    let langs = ["Tiếng Việt", "English", "Français", "日本語"]
        .map(String::from)
        .to_vec();
    section(
        "Dropdown",
        "A button that opens a list; picking writes the item into selected.",
        lipos::column![
            sample(
                "Dropdown::new(selected, items)",
                lipos::row![
                    Dropdown::new(lang.clone(), langs.clone()),
                    live(lang.map(|l| format!("selected: {l}"))),
                ]
                .gap(12.0)
                .align_items(AlignItems::Center),
            ),
            sample(
                ".width(300.0) — same Signal",
                Dropdown::new(lang, langs).width(300.0)
            ),
        ]
        .gap(8.0),
    )
}

fn day(y: i32, m: i32, d: i32) -> Date {
    Date::new(y, m, d).unwrap_or_default()
}

pub fn dates() -> impl IntoNode {
    let date = Signal::new(day(2026, 12, 14));
    let vn = Signal::new(day(2026, 9, 2));
    let ranged = Signal::new(day(2026, 12, 20));
    let accepted = Signal::new(String::from("—"));
    let a = accepted.clone();
    section(
        "DatePicker",
        "A date field with a calendar popup; the value is a Date (year, month, day).",
        lipos::column![
            sample(
                "DatePicker::new(signal).today(..)",
                lipos::row![
                    DatePicker::new(date.clone()).today(day(2026, 12, 14)),
                    live(date.map(|d| format!("value: {}", d.iso()))),
                ]
                .gap(12.0)
                .align_items(AlignItems::Center),
            ),
            sample(
                ".labels(DateLabels::vietnamese())",
                DatePicker::new(vn).labels(DateLabels::vietnamese()),
            ),
            sample(
                ".labels(DateLabels::english())",
                DatePicker::new(date.clone()).labels(DateLabels::english()),
            ),
            sample(
                ".minimum(..).maximum(..) — Dec 2026",
                DatePicker::new(ranged)
                    .minimum(day(2026, 12, 1))
                    .maximum(day(2026, 12, 31)),
            ),
            sample(
                ".on_accepted(|d| ..)",
                lipos::row![
                    DatePicker::new(date).on_accepted(move |d| a.set(d.iso())),
                    live(accepted.map(|d| format!("accepted: {d}"))),
                ]
                .gap(12.0)
                .align_items(AlignItems::Center),
            ),
        ]
        .gap(8.0),
    )
}

pub fn times() -> impl IntoNode {
    let t = Signal::new(Time::new(9, 30).unwrap_or_default());
    let show = |t: &Time| format!("value: {:02}:{:02}", t.hour, t.minute);
    section(
        "TimePicker",
        "Hours and minutes: click a part, then type digits or use the arrow keys.",
        lipos::column![
            sample(
                "TimePicker::new(signal) — 24 h",
                lipos::row![TimePicker::new(t.clone()), live(t.map(show))]
                    .gap(12.0)
                    .align_items(AlignItems::Center),
            ),
            sample(
                ".twelve_hour() — same Signal",
                TimePicker::new(t).twelve_hour()
            ),
        ]
        .gap(8.0),
    )
}
