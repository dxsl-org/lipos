// SPDX-License-Identifier: MIT OR Apache-2.0
//! Tooltips, popups (`lipos::popup`) and toasts.

use lipos::prelude::*;

use crate::showcase::{sample, section};

pub fn page_sections() -> impl IntoNode {
    lipos::column![tooltips(), popups(), placements(), toasts()].gap(24.0)
}

fn tooltips() -> impl IntoNode {
    let clicks = Signal::new(0u32);
    let live = Signal::new(String::from("Clicked 0 times"));
    let counter = Button::new("Click, then hover").on_clicked({
        let (clicks, live) = (clicks.clone(), live.clone());
        move || {
            clicks.update(|n| *n += 1);
            live.set(format!("Clicked {} times", clicks.get()));
        }
    });
    section(
        "Tooltip",
        "A hint that appears below the pointer after it rests on the child; moving off or pressing hides it. Touch never shows it.",
        lipos::column![
            sample(
                "Tooltip::new(child, \"text\")",
                Tooltip::new(Button::new("Lưu"), "Save the document (Ctrl+S)")
            ),
            sample(
                ".delay_ms(0): at once",
                Tooltip::new(Button::new("Instant"), "No waiting").delay_ms(0)
            ),
            sample(
                ".delay_ms(1500): slow",
                Tooltip::new(Button::new("Patient"), "Shown after 1.5 s").delay_ms(1500)
            ),
            sample("Text from a Signal", Tooltip::new(counter, live)),
        ]
        .gap(8.0),
    )
}

fn popups() -> impl IntoNode {
    let handle = PopupHandle::new();
    let picked = Signal::new(String::from("Phở"));
    let menu = {
        let (handle, picked) = (handle.clone(), picked.clone());
        move || {
            let choose = |dish: &'static str| {
                let (handle, picked) = (handle.clone(), picked.clone());
                Button::new(dish).on_clicked(move || {
                    picked.set(String::from(dish));
                    handle.close();
                })
            };
            Card::new(
                lipos::column![
                    Text::new(format!("Now: {}", picked.get())),
                    choose("Phở"),
                    choose("Bún chả"),
                    choose("Bánh mì"),
                ]
                .gap(4.0),
            )
            .padding(8.0)
        }
    };
    let opener = Button::new("Choose a dish").on_clicked({
        let handle = handle.clone();
        move || handle.show()
    });
    let at = Button::new("Open at (40, 40) of it").on_clicked({
        let handle = handle.clone();
        move || handle.show_at(40.0, 40.0)
    });
    let toggle = Button::new("Toggle").on_clicked({
        let handle = handle.clone();
        move || {
            if handle.is_open() {
                handle.close()
            } else {
                handle.show()
            }
        }
    });
    section(
        "PopupAnchor + PopupHandle",
        "PopupAnchor wraps a child and opens popups next to it when their handle asks; content is built anew on each show and follows the child when it moves.",
        lipos::column![
            sample(
                "handle.show(): below the anchor",
                PopupAnchor::new(opener).popup(&handle, menu)
            ),
            sample("handle.show_at(x, y): relative point", at),
            sample("handle.is_open() / handle.close()", toggle),
            sample("Picked", Text::new(picked)),
        ]
        .gap(8.0),
    )
}

fn placed(label: &'static str, placement: Placement) -> impl IntoNode {
    Button::new(label).on_clicked_cx(move |cx, bounds| {
        cx.push_popup_at(
            bounds,
            placement,
            Card::new(Text::new(format!("Placement::{label}"))).padding(8.0),
        )
    })
}

fn placements() -> impl IntoNode {
    section(
        "Placement",
        "EventCx::push_popup_at(anchor, placement, widget): a popup at its own size beside a rectangle, flipped and kept inside the window; a press outside closes it.",
        lipos::column![
            sample("Placement::Below", placed("Below", Placement::Below)),
            sample("Placement::Above", placed("Above", Placement::Above)),
            sample("Placement::Right", placed("Right", Placement::Right)),
            sample("Placement::Left", placed("Left", Placement::Left)),
            sample(
                "Placement::At(point)",
                placed("At", Placement::At(lipos::prelude::widget::Point::new(200.0, 200.0)))
            ),
        ]
        .gap(8.0),
    )
}

fn toast(
    label: &'static str,
    kind: ToastKind,
    message: &'static str,
    duration_ms: u32,
) -> impl IntoNode {
    Button::new(label).on_clicked_cx(move |cx, _| {
        cx.show_toast(ToastConfig {
            message: String::from(message),
            kind: kind.clone(),
            duration_ms,
        });
    })
}

fn toasts() -> impl IntoNode {
    section(
        "Toast",
        "EventCx::show_toast(ToastConfig): a transient note at the bottom centre, striped by its kind; it lets every input through.",
        lipos::column![
            sample("ToastKind::Info, 3000 ms", toast("Info", ToastKind::Info, "Có bản cập nhật mới.", 3000)),
            sample("ToastKind::Success", toast("Success", ToastKind::Success, "Đã gửi tin nhắn.", 3000)),
            sample("ToastKind::Warning", toast("Warning", ToastKind::Warning, "Pin yếu: 10 %.", 3000)),
            sample("ToastKind::Error, 6000 ms", toast("Error", ToastKind::Error, "Mất kết nối mạng.", 6000)),
        ]
        .gap(8.0),
    )
}
