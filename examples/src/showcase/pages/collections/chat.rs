// SPDX-License-Identifier: MIT OR Apache-2.0
//! MessageList: a keyed chat log over a model, steered by its handle.

use std::rc::Rc;

use lipos::node::Node;
use lipos::prelude::*;

use crate::showcase::kit::{sample, section};

#[derive(Clone)]
struct Message {
    id: u64,
    me: bool,
    text: String,
}

fn bubble(m: &Message) -> Box<dyn Node> {
    let who = if m.me { "Tôi" } else { "Lan" };
    let card = Card::new(
        lipos::column![
            Text::new(String::from(who)).font_weight(FontWeight::SemiBold),
            Text::new(m.text.clone()).wrap(TextWrap::WordWrap),
        ]
        .gap(2.0),
    )
    .padding(8.0);
    let row = FlexBox::row().padding(4.0).width(Length::Fill);
    let row = if m.me {
        row.justify(Justify::End)
    } else {
        row.justify(Justify::Start)
    };
    row.item(FlexItem::fixed(card).max_size(320.0)).into_node()
}

const LINES: [&str; 6] = [
    "Chào bạn! Hôm nay thế nào?",
    "Hi! All good, shipping the showcase today.",
    "Tuyệt vời. Có cần giúp gì không?",
    "Could you review the layout page?",
    "Được, mình xem ngay.",
    "Thanks — cảm ơn nhiều!",
];

pub fn chat() -> impl IntoNode {
    let model: Rc<VecModel<Message>> = Rc::new(VecModel::from(
        (0..40u64)
            .map(|i| Message {
                id: i,
                me: i % 2 == 1,
                text: String::from(LINES[i as usize % LINES.len()]),
            })
            .collect::<Vec<_>>(),
    ));
    let list = MessageList::new(ModelRows::new(model.clone(), |m: &Message| m.id, bubble));
    let handle = list.handle();
    let at_end = handle.is_at_bottom().map(|b| format!("is_at_bottom: {b}"));
    let (h1, h2, h3, h4) = (
        handle.clone(),
        handle.clone(),
        handle.clone(),
        handle.clone(),
    );
    let send = model.clone();
    let edit = model;
    section(
        "MessageList",
        "A virtualised chat log of variable-height rows with stable keys; it follows the end as messages arrive.",
        lipos::column![
            sample(
                "MessageList::new(ModelRows::new(Rc<VecModel>, key, build))",
                FlexBox::row().height(260.0).child(list),
            ),
            sample("handle.is_at_bottom()", Text::new(at_end)),
            sample(
                "VecModel::push + handle.scroll_to_bottom()",
                Button::new("Gửi / Send").on_clicked(move || {
                    let id = send.len() as u64;
                    send.push(Message {
                        id,
                        me: true,
                        text: format!("Tin nhắn mới #{id} — new message"),
                    });
                    h1.scroll_to_bottom();
                }),
            ),
            sample(
                "handle.scroll_to_key(key, ScrollAlign::…)",
                lipos::row![
                    Button::new("First → Start").on_clicked(move || h2.scroll_to_key(0, ScrollAlign::Start)),
                    Button::new("#20 → Center").on_clicked(move || h3.scroll_to_key(20, ScrollAlign::Center)),
                    Button::new("#10 → End").on_clicked(move || h4.scroll_to_key(10, ScrollAlign::End)),
                ]
                .gap(8.0),
            ),
            sample(
                "Model::set_row_data + handle.invalidate(key)",
                Button::new("Lengthen message #0").on_clicked(move || {
                    if let Some(mut m) = edit.row_data(0) {
                        m.text.push_str(" — đã sửa, edited with a much longer text that wraps.");
                        edit.set_row_data(0, m);
                        handle.invalidate(0);
                    }
                }),
            ),
        ]
        .gap(8.0),
    )
}
