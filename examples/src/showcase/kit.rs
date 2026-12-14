// SPDX-License-Identifier: MIT OR Apache-2.0
//! The few building blocks every page shares, so pages read alike.

use lipos::prelude::*;

/// A titled group on a page: a heading, a line saying what it shows, then
/// `body`.
pub fn section(title: &str, about: &str, body: impl IntoNode) -> impl IntoNode {
    lipos::column![
        Text::new(String::from(title))
            .font_size(18.0)
            .font_weight(FontWeight::SemiBold),
        note(about),
        body,
    ]
    .gap(8.0)
}

/// One usage: a caption on the left (what the call does), the widget beside
/// it at its own width (a widget that fills, like a slider, takes the rest of
/// the row).
pub fn sample(label: &str, widget: impl IntoNode) -> impl IntoNode {
    FlexBox::row()
        .gap(16.0)
        .align_items(AlignItems::Center)
        .item(FlexItem::fixed(caption(label)))
        .item(FlexItem::grow(
            FlexBox::row().align_items(AlignItems::Center).child(widget),
            1.0,
        ))
}

/// Width of a [`sample`]'s caption column.
const CAPTION_W: f32 = 260.0;

/// The caption of a [`sample`]: small text, wrapped in a 260 px column.
pub fn caption(text: &str) -> impl IntoNode {
    FlexBox::row().width(CAPTION_W).child(
        Text::new(String::from(text))
            .font_size(13.0)
            .wrap(TextWrap::WordWrap)
            .width(CAPTION_W),
    )
}

/// A short explanation in secondary text.
pub fn note(text: &str) -> impl IntoNode {
    Text::new(String::from(text))
        .font_size(13.0)
        .wrap(TextWrap::WordWrap)
}
