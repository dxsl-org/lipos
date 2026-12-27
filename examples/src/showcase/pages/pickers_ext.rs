// SPDX-License-Identifier: MIT OR Apache-2.0
//! Rich inputs & pickers: Button variants/icons, StandardButton, ToggleButton,
//! SegmentedControl, Checkbox indeterminate, NumberInput, RangeSlider, Rating,
//! OtpInput, Calendar, and ColorPicker.

use lipos::node::Node;
use lipos::prelude::*;

use crate::showcase::{sample, section, Env};

/// The page.
pub fn page(_env: &Env) -> Box<dyn Node> {
    lipos::column![
        button_variants(),
        toggles_and_segments(),
        numeric_and_ranges(),
        otp_calendar_and_color(),
    ]
    .gap(24.0)
    .into_node()
}

fn button_variants() -> impl IntoNode {
    section(
        "Button Variants & StandardButton",
        "Semantic button variants with built-in icons and Slint-style standard dialog buttons.",
        lipos::column![
            sample(
                "ButtonVariant + LineIcon",
                lipos::row![
                    Button::new("Primary")
                        .variant(ButtonVariant::Primary)
                        .icon(LineIcon::Document),
                    Button::new("Outline").variant(ButtonVariant::Outline),
                    Button::new("Ghost").variant(ButtonVariant::Ghost),
                    Button::new("Danger").variant(ButtonVariant::Danger),
                ]
                .gap(8.0),
            ),
            sample(
                "StandardButtonKind",
                lipos::row![
                    StandardButton::new(StandardButtonKind::Ok),
                    StandardButton::new(StandardButtonKind::Cancel),
                    StandardButton::new(StandardButtonKind::Apply),
                    StandardButton::new(StandardButtonKind::Reset),
                    StandardButton::new(StandardButtonKind::Abort),
                ]
                .gap(8.0),
            ),
        ]
        .gap(8.0),
    )
}

fn toggles_and_segments() -> impl IntoNode {
    let bold = Signal::new(true);
    let mode = Signal::new(1);
    let all_checked = Signal::new(false);
    let mixed = Signal::new(true);
    section(
        "ToggleButton, SegmentedControl & Tristate Checkbox",
        "Checkable push buttons, pill toggle groups, and indeterminate checkboxes.",
        lipos::column![
            sample(
                "ToggleButton",
                lipos::row![
                    ToggleButton::new(&bold, "Code").icon(LineIcon::Code),
                    Text::new(bold.map(|b| format!("checked: {b}"))).font_size(13.0),
                ]
                .gap(12.0)
                .align_items(AlignItems::Center),
            ),
            sample(
                "SegmentedControl",
                SegmentedControl::new(
                    &mode,
                    vec![
                        String::from("Day"),
                        String::from("Week"),
                        String::from("Month"),
                    ],
                ),
            ),
            sample(
                "Checkbox::indeterminate",
                Checkbox::new(&all_checked)
                    .indeterminate(&mixed)
                    .label("Select all items"),
            ),
        ]
        .gap(8.0),
    )
}

fn numeric_and_ranges() -> impl IntoNode {
    let price = Signal::new(12.50f32);
    let low = Signal::new(20.0f32);
    let high = Signal::new(75.0f32);
    let stars = Signal::new(4);
    section(
        "NumberInput, RangeSlider & Rating",
        "Decimal stepper input, dual-thumb interval slider, and interactive star rating.",
        lipos::column![
            sample(
                "NumberInput (decimals: 2)",
                NumberInput::new(&price)
                    .minimum(0.0)
                    .maximum(100.0)
                    .step(0.5)
                    .decimals(2)
                    .width(150.0),
            ),
            sample(
                "RangeSlider",
                lipos::row![
                    RangeSlider::new(&low, &high)
                        .minimum(0.0)
                        .maximum(100.0)
                        .step(5.0)
                        .width(200.0),
                    Text::new(low.zip(&high).map(|(l, h)| format!("{l:.0} – {h:.0}")))
                        .font_size(13.0),
                ]
                .gap(12.0)
                .align_items(AlignItems::Center),
            ),
            sample(
                "Rating",
                lipos::row![
                    Rating::new(&stars).maximum(5),
                    Text::new(stars.map(|n| format!("{n} / 5"))).font_size(13.0),
                ]
                .gap(12.0)
                .align_items(AlignItems::Center),
            ),
        ]
        .gap(8.0),
    )
}

fn otp_calendar_and_color() -> impl IntoNode {
    let code = Signal::new(String::from("42"));
    let day = Signal::new(Date::new(2026, 12, 25).unwrap_or_default());
    let tint = Signal::new(Color::rgb(59, 130, 246));
    section(
        "OtpInput, Calendar & ColorPicker",
        "Segmented PIN boxes, standalone inline month calendar, and HSV color picker.",
        lipos::column![
            sample("OtpInput (6 cells)", OtpInput::new(&code).length(6)),
            sample(
                "ColorPicker (HSV + alpha)",
                ColorPicker::new(tint).show_hex(true).show_alpha(true),
            ),
            sample(
                "Calendar (inline)",
                Calendar::new(day)
                    .today(Date::new(2026, 12, 25).unwrap_or_default())
                    .labels(DateLabels::vietnamese()),
            ),
        ]
        .gap(10.0),
    )
}
