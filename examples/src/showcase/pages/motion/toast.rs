// SPDX-License-Identifier: MIT OR Apache-2.0
//! Toasts: `EventCx::show_toast` from a button.

use lipos::prelude::widget::*;

use super::super::overlays::act::act;

use crate::showcase::{note, sample, section};

/// A button that shows `config` as a toast when clicked or pressed with
/// Enter (a toast needs the `EventCx` a click callback has not).
fn toast_button(label: &str, config: ToastConfig) -> impl IntoNode {
    act(label, move |cx, _| cx.show_toast(config.clone()))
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
            note("Toast::new(&config) is the widget the app draws; apps call show_toast instead of placing it."),
        ]
        .gap(12.0),
    )
}
