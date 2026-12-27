// SPDX-License-Identifier: MIT OR Apache-2.0
//! Text page: `Text` and every builder, `RichText` with `TextSpan`s,
//! selection with `SelectableArea`, scripts the font fallback covers and
//! bidirectional (right-to-left) text.

mod rich;

use lipos::node::Node;
use lipos::prelude::*;

use crate::showcase::kit::{sample, section};
use crate::showcase::Env;

fn t(s: &str) -> Text {
    Text::new(String::from(s))
}

/// The page.
pub fn page(_env: &Env) -> Box<dyn Node> {
    lipos::column![
        style(),
        layout(),
        live(),
        rich::rich(),
        rich::selection(),
        rich::scripts(),
        rich::bidi(),
    ]
    .gap(24.0)
    .into_node()
}

fn style() -> impl IntoNode {
    section(
        "Text style",
        "Size, weight, slant, family and spacing; the design picks the defaults.",
        lipos::column![
            sample("Text::new(..)", t("Xin chào — the default text")),
            sample(".font_size(24.0)", t("Tiêu đề lớn").font_size(24.0)),
            sample(
                ".font_weight(SemiBold)",
                t("Semi-bold weight").font_weight(FontWeight::SemiBold)
            ),
            sample(
                ".font_weight(Bold)",
                t("Bold weight").font_weight(FontWeight::Bold)
            ),
            sample(
                ".font_italic(true)",
                t("Chữ nghiêng, italic").font_italic(true)
            ),
            sample(
                ".font_family(\"mono\")",
                t("let x = 42; // monospace").font_family("mono")
            ),
            sample(".font_family(\"ui\")", t("The UI family").font_family("ui")),
            sample(".letter_spacing(4.0)", t("SPACED OUT").letter_spacing(4.0)),
            sample(
                ".color(Color::rgb(..))",
                t("Explicit colour").color(Color::rgb(200, 60, 60))
            ),
            sample(
                ".style(TextStyle::new()..)",
                t("Whole TextStyle at once").style(
                    TextStyle::new()
                        .with_size(16.0)
                        .with_weight(FontWeight::SemiBold)
                        .with_italic(true)
                        .with_family(FontFamily::Mono)
                        .with_letter_spacing(1.0)
                        .with_direction(TextDirection::Auto),
                )
            ),
        ]
        .gap(8.0),
    )
}

const LONG: &str = "Lipos vẽ văn bản bằng phông chữ của thiết kế; a long line wraps at spaces or is elided when it does not fit its box.";

fn boxed(text: Text) -> impl IntoNode {
    FlexBox::row().child(text)
}

fn layout() -> impl IntoNode {
    let ha = |a, s| t(s).horizontal_alignment(a).width(260.0);
    let va = |a, s| t(s).vertical_alignment(a).width(160.0).height(48.0);
    section(
        "Layout in the box",
        "Alignment, wrapping, overflow and a fixed size.",
        lipos::column![
            sample(
                ".horizontal_alignment(Left)",
                ha(HorizontalAlignment::Left, "Left")
            ),
            sample(
                ".horizontal_alignment(Center)",
                ha(HorizontalAlignment::Center, "Center")
            ),
            sample(
                ".horizontal_alignment(Right)",
                ha(HorizontalAlignment::Right, "Right")
            ),
            sample(
                ".vertical_alignment(..) in .height(48)",
                lipos::row![
                    va(VerticalAlignment::Top, "Top"),
                    va(VerticalAlignment::Center, "Center"),
                    va(VerticalAlignment::Bottom, "Bottom"),
                ]
                .gap(8.0)
            ),
            sample(
                ".wrap(TextWrap::NoWrap) (default)",
                boxed(t(LONG).wrap(TextWrap::NoWrap).width(320.0))
            ),
            sample(
                ".wrap(TextWrap::WordWrap)",
                boxed(t(LONG).wrap(TextWrap::WordWrap).width(320.0))
            ),
            sample(
                ".overflow(TextOverflow::Clip)",
                boxed(t(LONG).overflow(TextOverflow::Clip).width(320.0))
            ),
            sample(
                ".overflow(TextOverflow::Elide)",
                boxed(t(LONG).overflow(TextOverflow::Elide).width(320.0))
            ),
            sample(
                ".width(..) .height(..)",
                t("Fixed 200 × 40 box")
                    .width(200.0)
                    .height(40.0)
                    .vertical_alignment(VerticalAlignment::Center)
            ),
            sample("\\n always breaks", t("Dòng một\nLine two\nDòng ba")),
        ]
        .gap(8.0),
    )
}

fn live() -> impl IntoNode {
    let count = Signal::new(0u32);
    let label = count.map(|n| format!("Clicked {n} times — đã bấm {n} lần"));
    let c = count.clone();
    section(
        "Live text",
        "Text::new takes a constant, a Signal<String> or a Computed.",
        sample(
            "Text::new(signal.map(..))",
            lipos::row![
                Button::new(String::from("Bấm / Click")).on_clicked(move || c.update(|n| *n += 1)),
                Text::new(label),
            ]
            .gap(12.0)
            .align_items(AlignItems::Center),
        ),
    )
}
