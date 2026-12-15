// SPDX-License-Identifier: MIT OR Apache-2.0
//! The system message box: every level and button set, the answer shown
//! when it arrives.

use lipos::prelude::*;
use lipos_winit::dialog::{MessageAnswer, MessageButtons, MessageDialog, MessageLevel};

use super::apps::{closable, close_button};

/// What each button asks: its label, level, buttons, title and text.
const ASKS: [(&str, MessageLevel, MessageButtons, &str, &str); 4] = [
    (
        "Info · Ok",
        MessageLevel::Info,
        MessageButtons::Ok,
        "Đã lưu",
        "Tệp đã được lưu. — The file was saved.",
    ),
    (
        "Warning · OkCancel",
        MessageLevel::Warning,
        MessageButtons::OkCancel,
        "Ghi đè?",
        "Overwrite bao-cao.txt?",
    ),
    (
        "Warning · YesNo",
        MessageLevel::Warning,
        MessageButtons::YesNo,
        "Xoá cuộc trò chuyện?",
        "Delete the chat? It cannot be undone.",
    ),
    (
        "Error · YesNoCancel",
        MessageLevel::Error,
        MessageButtons::YesNoCancel,
        "Chưa lưu",
        "Save the changes before closing?",
    ),
];

/// A window with one button per [`ASKS`] entry and the last answer.
pub fn messages(renderer: Box<dyn lipos::render::Renderer>) -> App {
    let result = Signal::new(String::from("No answer yet."));
    let asked: Callback<usize> = Callback::new();
    let ui = {
        let (result, asked) = (result.clone(), asked.clone());
        move |close| {
            let mut col = FlexBox::column().gap(8.0).padding(16.0);
            for (i, (label, ..)) in ASKS.iter().enumerate() {
                let asked = asked.clone();
                col = col.child(Button::new(*label).on_clicked(move || asked.call(i)));
            }
            col.child(Text::new(result).wrap(TextWrap::WordWrap))
                .child(close_button(close))
        }
    };
    closable(renderer, ui, move |app| {
        let to = app.channel(move |a: MessageAnswer| result.set(format!("Answer: {a:?}")));
        asked.set(move |i| {
            let (_, level, buttons, title, text) = ASKS[i];
            MessageDialog::new()
                .level(level)
                .buttons(buttons)
                .title(title)
                .message(text)
                .show(to.clone());
        });
    })
}
