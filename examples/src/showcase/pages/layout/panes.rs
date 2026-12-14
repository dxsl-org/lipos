// SPDX-License-Identifier: MIT OR Apache-2.0
//! Splitter, ScrollArea, TabWidget, Stack and Align.

use lipos::prelude::*;

use super::tile;
use crate::showcase::kit::{note, sample, section};

pub fn splitter() -> impl IntoNode {
    let pane = |t: &str| Card::new(Text::new(String::from(t)));
    section(
        "Splitter",
        "Two panes with a draggable divider between them.",
        lipos::column![
            sample(
                "Splitter::new(a, b) + .ratio(0.3) + .minimum(80.0, 80.0)",
                FlexBox::row().height(120.0).child(
                    Splitter::new(pane("Danh mục"), pane("Nội dung"))
                        .ratio(0.3)
                        .minimum(80.0, 80.0),
                ),
            ),
            sample(
                ".vertical() (stacked panes)",
                FlexBox::row()
                    .height(160.0)
                    .child(Splitter::new(pane("Editor"), pane("Terminal")).vertical()),
            ),
        ]
        .gap(8.0),
    )
}

pub fn scroll() -> impl IntoNode {
    let mut lines = FlexBox::column().gap(4.0);
    for i in 1..=30 {
        lines = lines.child(Text::new(format!("Dòng {i} / line {i}")));
    }
    let mut wide = FlexBox::row().gap(8.0);
    for i in 1..=20 {
        wide = wide.child(tile(&format!("Cột {i}")));
    }
    section(
        "ScrollArea",
        "Scrolls content larger than its room (wheel, touch, bar).",
        lipos::column![
            sample(
                "ScrollArea::new(n) (vertical)",
                FlexBox::row().height(140.0).child(ScrollArea::new(lines))
            ),
            sample(
                ".horizontal()",
                FlexBox::row()
                    .height(70.0)
                    .child(ScrollArea::new(wide).horizontal())
            ),
        ]
        .gap(8.0),
    )
}

pub fn tabs() -> impl IntoNode {
    let current = Signal::new(0);
    let shown = Signal::new(String::from("on_changed: —"));
    let log = shown.clone();
    section(
        "TabWidget",
        "Pages behind a tab bar; current follows a signal both ways.",
        lipos::column![
            sample(
                "TabWidget::new(&sig).tab(title, page).on_changed(f)",
                FlexBox::row().height(120.0).child(
                    TabWidget::new(&current)
                        .tab("Chung", note("Thiết lập chung / general settings."))
                        .tab("Mạng", note("Proxy, DNS, VPN."))
                        .tab("About", note("Lipos showcase."))
                        .on_changed(move |i| log.set(format!("on_changed: {i}"))),
                ),
            ),
            sample("live value", Text::new(&shown)),
            sample(
                "set from code",
                Button::new("Go to tab 3").on_clicked(move || current.set(2)),
            ),
        ]
        .gap(8.0),
    )
}
pub fn stack() -> impl IntoNode {
    let at = |h: AlignItems, v: AlignItems, t: &str| Align::new(tile(t)).horizontal(h).vertical(v);
    section(
        "Stack and Align",
        "Stack layers children on top of each other; Align places one child in its room.",
        sample(
            "Stack::new().width(300.0).height(120.0) + Align::new(n).horizontal(..).vertical(..)",
            Card::new(
                Stack::new()
                    .width(300.0)
                    .height(120.0)
                    .child(at(AlignItems::Start, AlignItems::Start, "top-left"))
                    .child(at(AlignItems::Center, AlignItems::Center, "center"))
                    .child(at(AlignItems::End, AlignItems::End, "bottom-right")),
            )
            .padding(0.0),
        ),
    )
}
