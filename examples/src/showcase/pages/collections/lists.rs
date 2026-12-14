// SPDX-License-Identifier: MIT OR Apache-2.0
//! ListView, VirtualListView with providers, and model-driven rows.

use lipos::node::Node;
use lipos::prelude::*;

use crate::showcase::kit::{sample, section};

fn fruits() -> Vec<String> {
    [
        "Xoài",
        "Mango",
        "Sầu riêng",
        "Durian",
        "Chôm chôm",
        "Rambutan",
        "Thanh long",
        "Dragon fruit",
    ]
    .map(String::from)
    .to_vec()
}

pub fn list_view() -> impl IntoNode {
    let items = Signal::new(fruits());
    let selected = Signal::new(Some(1));
    let label = Signal::new(String::from("on_selected: —"));
    let log = label.clone();
    let picked = selected.map(|s| format!("selected signal: {s:?}"));
    let heights = Signal::new(
        (0..8)
            .map(|i| if i % 2 == 0 { 40.0 } else { 24.0 })
            .collect(),
    );
    let pick = selected.clone();
    let rows = items.clone();
    section(
        "ListView",
        "A list of strings; selection is a signal both ways.",
        lipos::column![
            sample(
                "ListView::new(&items).selected(sig).on_selected(f).height(160.0)",
                ListView::new(&items)
                    .selected(selected)
                    .on_selected(move |i| log.set(format!("on_selected: {i}")))
                    .height(160.0),
            ),
            sample(
                "live",
                lipos::column![Text::new(&label), Text::new(picked)].gap(4.0)
            ),
            sample(
                "select from code",
                Button::new("Select last")
                    .on_clicked(move || pick.set(rows.get().len().checked_sub(1))),
            ),
            sample(
                ".item_height(40.0).width(240.0)",
                ListView::new(fruits()).item_height(40.0).width(240.0)
            ),
            sample(
                ".item_heights(sig) (variable rows)",
                ListView::new(fruits()).item_heights(heights)
            ),
            sample(
                "items follow the signal",
                Button::new("Add a row").on_clicked(move || {
                    items.update(|v| {
                        let n = v.len() + 1;
                        v.push(format!("Hàng mới {n}"));
                    })
                }),
            ),
        ]
        .gap(8.0),
    )
}

/// One million rows computed on demand: nothing is stored.
struct Squares;

impl ListDataProvider for Squares {
    fn item_count(&self) -> usize {
        1_000_000
    }
    fn item_height(&self) -> f32 {
        24.0
    }
    fn build_item(&self, index: usize) -> Box<dyn Node> {
        Text::new(format!("{index}² = {}", (index as u64) * (index as u64))).into_node()
    }
}

pub fn virtual_list() -> impl IntoNode {
    let rows: Signal<Vec<u32>> = Signal::new((0..100_000).collect());
    let provider = VecProvider::new(rows, 28.0, |n, i| {
        Text::new(format!("Hàng {i} · row #{n:06}")).into_node()
    });
    let list = VirtualListView::new(provider).height(200.0);
    let chosen = list.selected_signal().map(|s| format!("selected: {s:?}"));
    let said = Signal::new(String::from("on_selected: —"));
    let log = said.clone();
    let last = Signal::new(None);
    let jump = last.clone();
    section(
        "VirtualListView",
        "Builds only the rows in view, so 100 000 or a million rows cost the same.",
        lipos::column![
            sample(
                "VirtualListView::new(VecProvider::new(sig, 28.0, build)) — 100 000 rows",
                list.on_selected(move |i| log.set(format!("on_selected: {i}"))),
            ),
            sample(".selected_signal() / on_selected", lipos::column![Text::new(chosen), Text::new(&said)].gap(4.0)),
            sample(
                "custom ListDataProvider (1 000 000 rows), .selected(sig).item_height(24.0).width(260.0)",
                VirtualListView::new(Squares).selected(last).item_height(24.0).width(260.0).height(160.0),
            ),
            sample("select from code", Button::new("Select row 500 000").on_clicked(move || jump.set(Some(500_000)))),
        ]
        .gap(8.0),
    )
}

pub fn models() -> impl IntoNode {
    let tasks: Signal<ModelRc<String>> = Signal::new(ModelRc::from(vec![
        String::from("Mua rau / buy vegetables"),
        String::from("Gọi mẹ / call mum"),
    ]));
    let count = ModelRc::length_of(&tasks).map(|n| format!("{n} rows"));
    let (add, remove, reset) = (tasks.clone(), tasks.clone(), tasks.clone());
    section(
        "Models: VecModel / ModelRc",
        "A Signal<ModelRc<T>> drives rows; edits to the model update only what changed.",
        lipos::column![
            sample(
                "ListView::rows(&models, |data, index| …) (virtualised)",
                ListView::rows(&tasks, |data, index| {
                    Text::new(index.zip(&data).map(|(i, t)| format!("{}. {t}", i + 1)))
                })
                .height(120.0),
            ),
            sample(
                "FlexBox::column().repeat(&models, …)",
                FlexBox::column()
                    .gap(2.0)
                    .repeat(&tasks, |data, _| Text::new(&data)),
            ),
            sample(
                ".push / .remove(0) / replace the model",
                lipos::row![
                    Button::new("Add").on_clicked(move || {
                        let m = add.value();
                        m.push(format!("Việc {} / task", m.len() + 1));
                    }),
                    Button::new("Remove first").on_clicked(move || {
                        let m = remove.value();
                        if !m.is_empty() {
                            m.remove(0);
                        }
                    }),
                    Button::new("Reset").on_clicked(move || {
                        reset.set(ModelRc::from(VecModel::from(vec![String::from(
                            "Mới / fresh",
                        )])))
                    }),
                    Text::new(count),
                ]
                .gap(8.0)
                .align_items(AlignItems::Center),
            ),
        ]
        .gap(8.0),
    )
}
