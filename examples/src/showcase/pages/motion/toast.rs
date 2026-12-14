// SPDX-License-Identifier: MIT OR Apache-2.0
//! Toasts: `EventCx::show_toast` from a button.

use std::cell::Cell;
use std::rc::Rc;

use lipos::prelude::widget::*;

use crate::showcase::{note, sample, section};

/// A button that shows `config` as a toast when clicked or pressed with
/// Enter (`on_clicked_cx` hands the action the event context).
fn toast_button(label: &str, config: ToastConfig) -> impl IntoNode {
    Button::new(label).on_clicked_cx(move |cx, _| {
        cx.show_toast(config.clone());
    })
}

/// A toast that stays (`duration_ms: 0`) until the second button dismisses
/// it by the id `show_toast` returned.
fn sticky() -> impl IntoNode {
    let shown: Rc<Cell<Option<ToastId>>> = Rc::default();
    let show = Button::new("Show sticky").on_clicked_cx({
        let shown = Rc::clone(&shown);
        move |cx, _| {
            if shown.get().is_none() {
                let note = config("Stays until dismissed.", ToastKind::Info, 0);
                shown.set(Some(cx.show_toast(note)));
            }
        }
    });
    let dismiss = Button::new("Dismiss").on_clicked_cx(move |cx, _| {
        if let Some(id) = shown.take() {
            cx.dismiss_toast(id);
        }
    });
    lipos::row![show, dismiss].gap(8.0)
}

fn config(message: &str, kind: ToastKind, duration_ms: u32) -> ToastConfig {
    ToastConfig {
        message: String::from(message),
        kind,
        duration_ms,
    }
}

pub fn section_toast() -> impl IntoNode {
    section(
        "Toast",
        "A transient message at the bottom of the window; cx.show_toast(ToastConfig { message, kind, duration_ms }).",
        lipos::column![
            sample(
                "kind: ToastKind::Info",
                toast_button("Info", config("Đã có bản cập nhật mới.", ToastKind::Info, 3000)),
            ),
            sample(
                "kind: ToastKind::Success",
                toast_button("Success", config("Saved / Đã lưu.", ToastKind::Success, 3000)),
            ),
            sample(
                "kind: ToastKind::Warning",
                toast_button("Warning", config("Pin yếu: còn 10 %.", ToastKind::Warning, 3000)),
            ),
            sample(
                "kind: ToastKind::Error",
                toast_button("Error", config("Could not connect.", ToastKind::Error, 3000)),
            ),
            sample(
                "duration_ms: 800 (short)",
                toast_button("Short toast", config("Nhanh!", ToastKind::Info, 800)),
            ),
            sample(
                "duration_ms: 8000 (long)",
                toast_button("Long toast", config("Eight seconds.", ToastKind::Info, 8000)),
            ),
            sample("duration_ms: 0 + dismiss_toast(id)", sticky()),
            note("Toast::new(&config) is the widget the app draws; apps call show_toast instead of placing it."),
        ]
        .gap(12.0),
    )
}
