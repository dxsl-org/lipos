// SPDX-License-Identifier: MIT OR Apache-2.0
//! Rich text, selection, scripts and bidirectional text sections of the Text
//! page.

use lipos::prelude::*;

use crate::showcase::kit::{note, sample, section};

fn s(text: &str) -> String {
    String::from(text)
}

pub fn rich() -> impl IntoNode {
    let clicked = Signal::new(s("Nhấn một liên kết / click a link"));
    let shown = clicked.clone();
    let spans = vec![
        TextSpan::plain("Plain, "),
        TextSpan::bold("bold"),
        TextSpan::plain(", "),
        TextSpan::italic("nghiêng"),
        TextSpan::plain(", "),
        TextSpan::code("code()"),
        TextSpan::plain(", "),
        TextSpan::strike("gạch ngang"),
        TextSpan::plain(" and "),
        TextSpan::link("a link", "https://example.com/lipos"),
        TextSpan::plain("."),
    ];
    let styled = vec![
        TextSpan::plain("Red ").color(Color::rgb(200, 50, 50)),
        TextSpan::plain("highlighted").background(Color::rgb(255, 230, 120)),
        TextSpan::plain(" big ").size(22.0),
        TextSpan::bold("bold blue").color(Color::rgb(40, 90, 200)),
    ];
    let long = vec![
        TextSpan::plain("RichText always wraps to its width: "),
        TextSpan::italic("một đoạn văn dài gồm nhiều kiểu chữ "),
        TextSpan::bold("keeps every span's style "),
        TextSpan::plain("across line breaks."),
    ];
    section(
        "RichText",
        "A paragraph of TextSpans, each with its own style; links report clicks.",
        lipos::column![
            sample(
                "TextSpan::plain/bold/italic/code/strike/link",
                RichText::new(spans).on_link(move |url| clicked.set(format!("on_link: {url}")))
            ),
            sample(".on_link(|url| ..)", Text::new(shown)),
            sample(".color .background .size on spans", RichText::new(styled)),
            sample(
                "TextSpan::image(alt, src)",
                RichText::new(vec![
                    TextSpan::plain("Inline image span: "),
                    TextSpan::image("[logo]", "logo"),
                ])
            ),
            sample(
                "RichText::color .font_size(15.0)",
                RichText::new(long.clone())
                    .color(Color::rgb(90, 90, 160))
                    .font_size(15.0)
            ),
            sample(".line_spacing(1.8)", RichText::new(long).line_spacing(1.8)),
        ]
        .gap(8.0),
    )
}

pub fn selection() -> impl IntoNode {
    let copied = Signal::new(s("(chưa sao chép / nothing copied yet)"));
    let c = copied.clone();
    let source = Signal::new(s("—"));
    let src = source.clone();
    section(
        "Selection",
        "SelectableArea makes the SelectableText widgets inside it (RichText, Markdown) selectable: drag, double or triple click, Ctrl+C.",
        lipos::column![
            sample(
                "SelectableArea::new(..)",
                SelectableArea::new(lipos::column![
                    RichText::new(vec![
                        TextSpan::plain("Chọn đoạn này rồi bấm "),
                        TextSpan::code("Ctrl+C"),
                        TextSpan::plain(" — select across both paragraphs."),
                    ]),
                    RichText::new(vec![TextSpan::bold("Second paragraph"), TextSpan::plain(" of the same area.")]),
                ])
            ),
            sample(
                ".on_copy(|c: &CopiedText| ..)",
                SelectableArea::new(RichText::new(vec![
                    TextSpan::plain("Copy me: the hook upper-cases "),
                    TextSpan::italic("CopiedText::text"),
                    TextSpan::plain(" before it reaches the clipboard."),
                ]))
                .on_copy(move |copied: &CopiedText| {
                    let up = copied.text.to_uppercase();
                    c.set(up.clone());
                    src.set(copied.source.clone().unwrap_or_else(|| s("None")));
                    Some(up)
                })
            ),
            sample("copied .text", Text::new(copied).wrap(TextWrap::WordWrap)),
            sample("copied .source", Text::new(source).wrap(TextWrap::WordWrap)),
            note("Plain Text is not selectable; use RichText inside a SelectableArea."),
        ]
        .gap(8.0),
    )
}

pub fn scripts() -> impl IntoNode {
    let line = |label: &str, text: &str| sample(label, Text::new(s(text)).wrap(TextWrap::WordWrap));
    section(
        "Scripts and fallback",
        "Glyphs missing from the design's font come from fallback fonts.",
        lipos::column![
            line(
                "Vietnamese",
                "Tiếng Việt có dấu: Ắ Ằ Ẳ Ẵ Ặ ơ ư đ — Người ta thường nói."
            ),
            line("Chinese", "你好，世界。汉字排版测试。"),
            line("Japanese", "こんにちは、カタカナとひらがな。"),
            line("Korean", "안녕하세요, 세계."),
            line("Arabic (RTL)", "مرحبا بالعالم"),
            line("Hebrew (RTL)", "שלום עולם"),
            line("Emoji (colour)", "😀 🎉 🚀 ❤️ 👍🏽 🇻🇳"),
            line(
                "Mixed fallback",
                "Lipos 😀 xin chào 你好 مرحبا שלום Ελληνικά Русский"
            ),
        ]
        .gap(8.0),
    )
}

pub fn bidi() -> impl IntoNode {
    let rtl = |text: &str| Text::new(s(text)).width(320.0);
    let hebrew = Signal::new(s("שלום עולם 123"));
    let mixed = Signal::new(s("abc שלום def"));
    section(
        "Bidirectional text",
        "Hebrew and Arabic read right to left inside left-to-right text and the other way round (Unicode bidi); a paragraph that starts right to left sits at the right.",
        lipos::column![
            sample("Mixed line", Text::new(s("Hello שלום world 123"))),
            sample("Arabic with digits", Text::new(s("مرحبا بالعالم 2024"))),
            sample("Mirrored brackets", Text::new(s("שלום (עולם) [x]"))),
            sample(
                "Right-to-left paragraph",
                rtl("שלום עולם, זו שורה ארוכה שנשברת לכמה שורות ונשארת מיושרת לימין")
                    .wrap(TextWrap::WordWrap)
            ),
            sample(
                ".direction(RightToLeft)",
                rtl("Latin, set right to left").direction(TextDirection::RightToLeft)
            ),
            sample(
                ".horizontal_alignment(Left)",
                rtl("מרחב שמאלי").horizontal_alignment(HorizontalAlignment::Left)
            ),
            sample(
                "RichText, selectable",
                SelectableArea::new(RichText::new(vec![
                    TextSpan::plain("Select across "),
                    TextSpan::bold("שלום עולם"),
                    TextSpan::plain(" and "),
                    TextSpan::italic("مرحبا"),
                    TextSpan::plain(": one box per direction."),
                ]))
            ),
            sample("TextEdit", TextEdit::new(&hebrew).width(320.0)),
            sample("Mixed TextEdit", TextEdit::new(&mixed).width(320.0)),
            sample(
                "TextEdit .direction(RightToLeft)",
                TextEdit::new(String::new())
                    .direction(TextDirection::RightToLeft)
                    .placeholder("הקלד כאן")
                    .width(320.0)
            ),
            note("Text is stored in typing order. In a field, Left and Right move the caret on screen; Home and End go to the line's logical start and end."),
        ]
        .gap(8.0),
    )
}
