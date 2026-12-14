// SPDX-License-Identifier: MIT OR Apache-2.0
//! Value controls: Slider, SpinBox, ProgressBar, Spinner.

use lipos::prelude::*;

use super::live;
use crate::showcase::kit::{sample, section};

pub fn sliders() -> impl IntoNode {
    let v = Signal::new(0.4f32);
    let temp = Signal::new(22.0f32);
    let vol = Signal::new(30.0f32);
    let changes = Signal::new(0);
    let c = changes.clone();
    let focus = FocusHandle::new();
    let f = focus.clone();
    section(
        "Slider",
        "Drag, click the track, or use the arrow keys.",
        lipos::column![
            sample(
                "Slider::new(&v) — 0 to 1",
                lipos::row![
                    Slider::new(&v).width(240.0),
                    live(v.map(|x| format!("{x:.2}"))),
                ]
                .gap(12.0)
                .align_items(AlignItems::Center),
            ),
            sample(
                ".minimum(16.0).maximum(30.0).step(0.5)",
                lipos::row![
                    Slider::new(&temp)
                        .minimum(16.0)
                        .maximum(30.0)
                        .step(0.5)
                        .width(240.0),
                    live(temp.map(|x| format!("{x:.1} °C"))),
                ]
                .gap(12.0)
                .align_items(AlignItems::Center),
            ),
            sample(".width(Length) — default fills", Slider::new(&v)),
            sample(
                ".on_changed(|v| ..)",
                lipos::row![
                    Slider::new(&v)
                        .width(240.0)
                        .on_changed(move |_| c.update(|n| *n += 1)),
                    live(changes.map(|n| format!("{n} changes"))),
                ]
                .gap(12.0)
                .align_items(AlignItems::Center),
            ),
            sample(
                ".vertical().height(120.0)",
                lipos::row![
                    Slider::new(&vol)
                        .maximum(100.0)
                        .step(1.0)
                        .vertical()
                        .height(120.0),
                    live(vol.map(|x| format!("Âm lượng {x:.0}"))),
                ]
                .gap(12.0)
                .align_items(AlignItems::Center),
            ),
            sample(
                ".focus_handle(&h)",
                lipos::row![
                    Slider::new(&v).width(160.0).focus_handle(&focus),
                    Button::new("Focus slider").on_clicked(move || f.focus()),
                ]
                .gap(12.0)
                .align_items(AlignItems::Center),
            ),
        ]
        .gap(8.0),
    )
}

pub fn spin_boxes() -> impl IntoNode {
    let qty = Signal::new(3);
    let year = Signal::new(2026);
    let log = Signal::new(String::from("—"));
    let l = log.clone();
    section(
        "SpinBox",
        "An integer field with up/down buttons; arrows and the wheel step it too.",
        lipos::column![
            sample(
                "SpinBox::new(&qty) — 0 to 100",
                lipos::row![
                    SpinBox::new(&qty),
                    live(qty.map(|n| format!("Số lượng: {n}")))
                ]
                .gap(12.0)
                .align_items(AlignItems::Center),
            ),
            sample(
                ".minimum(1900).maximum(2100).step(10)",
                SpinBox::new(&year).minimum(1900).maximum(2100).step(10),
            ),
            sample(".width(200.0)", SpinBox::new(&qty).width(200.0)),
            sample(
                ".on_changed(|n| ..)",
                lipos::row![
                    SpinBox::new(5)
                        .minimum(-10)
                        .maximum(10)
                        .on_changed(move |n| l.set(format!("picked {n}"))),
                    live(log),
                ]
                .gap(12.0)
                .align_items(AlignItems::Center),
            ),
        ]
        .gap(8.0),
    )
}

pub fn progress() -> impl IntoNode {
    let p = Signal::new(0.65f32);
    section(
        "ProgressBar",
        "Shows a fraction 0 to 1; Orientation::Horizontal by default, Orientation::Vertical with .vertical().",
        lipos::column![
            sample("ProgressBar::new(0.0)", ProgressBar::new(0.0)),
            sample("ProgressBar::new(0.3)", ProgressBar::new(0.3)),
            sample("ProgressBar::new(1.0).show_label()", ProgressBar::new(1.0).show_label()),
            sample(
                "bound to a Slider: new(&p).show_label()",
                lipos::column![Slider::new(&p).width(240.0), ProgressBar::new(&p).show_label()]
                    .gap(8.0),
            ),
            sample(
                ".color(..).track(..)",
                ProgressBar::new(&p)
                    .color(Color::rgb(0x2e, 0x9d, 0x4f))
                    .track(Color::rgb(0xd8, 0xee, 0xdd)),
            ),
            sample(
                ".vertical() — Orientation::Vertical",
                FlexBox::row()
                    .gap(16.0)
                    .height(100.0)
                    .child(ProgressBar::new(0.25).vertical())
                    .child(ProgressBar::new(&p).vertical())
                    .child(ProgressBar::new(0.9).vertical().show_label()),
            ),
        ]
        .gap(8.0),
    )
}

pub fn spinners() -> impl IntoNode {
    let p = Signal::new(0.5f32);
    section(
        "Spinner",
        "Busy indicator: turns while work of unknown length runs, or lights dots for known progress.",
        lipos::column![
            sample("Spinner::new() — turning", Spinner::new()),
            sample(
                ".progress(&p) — bound to a Slider",
                lipos::row![Spinner::new().progress(&p), Slider::new(&p).width(200.0)].gap(12.0).align_items(AlignItems::Center),
            ),
            sample(".progress(0.25)", Spinner::new().progress(0.25)),
        ]
        .gap(8.0),
    )
}
