// SPDX-License-Identifier: MIT OR Apache-2.0
//! RadioGroup.

use lipos::prelude::*;

use super::live;
use crate::showcase::kit::{sample, section};

pub fn radios() -> impl IntoNode {
    let size = Signal::new(1);
    let picked = Signal::new(String::from("—"));
    let p = picked.clone();
    let opts = vec![
        String::from("Nhỏ / Small"),
        String::from("Vừa / Medium"),
        String::from("Lớn / Large"),
    ];
    let names = opts.clone();
    let focus = FocusHandle::new();
    let f = focus.clone();
    section(
        "RadioGroup",
        "One choice among several; selected is the index.",
        lipos::column![
            sample(
                "RadioGroup::new(&sel, options)",
                lipos::row![
                    RadioGroup::new(&size, opts.clone()),
                    live(size.map(|i| format!("selected: {i}"))),
                ]
                .gap(24.0)
                .align_items(AlignItems::Center),
            ),
            sample(
                ".horizontal().on_selected(..)",
                lipos::column![
                    RadioGroup::new(&size, opts.clone())
                        .horizontal()
                        .on_selected(move |i| p.set(names[i as usize].clone())),
                    live(picked.map(|s| format!("on_selected: {s}"))),
                ]
                .gap(4.0),
            ),
            sample(
                ".focus_handle(&h); arrows move",
                lipos::row![
                    RadioGroup::new(&size, opts)
                        .horizontal()
                        .focus_handle(&focus),
                    Button::new("Focus group").on_clicked(move || f.focus()),
                ]
                .gap(12.0)
                .align_items(AlignItems::Center),
            ),
        ]
        .gap(8.0),
    )
}
