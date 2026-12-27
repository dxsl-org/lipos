// SPDX-License-Identifier: MIT OR Apache-2.0
//! `catalog.lipos` written by hand with the public Rust builder API.

use lipos::prelude::widget::*;

use super::{assert_twins, Step};
use crate::catalog;

pub(crate) struct State {
    pub bold: Signal<bool>,
    pub mixed: Signal<bool>,
    pub mode: Signal<i32>,
    pub price: Signal<f32>,
    pub low: Signal<f32>,
    pub high: Signal<f32>,
    pub stars: Signal<i32>,
    pub otp: Signal<String>,
    pub tint: Signal<Color>,
    pub cal_day: Signal<Date>,
    pub events: Signal<i32>,
}

fn inc(events: &Signal<i32>) -> impl Fn() + Clone + 'static {
    let events = events.clone();
    move || events.update(|n| *n += 1)
}

pub(crate) fn app() -> (impl IntoNode, State) {
    let s = State {
        bold: Signal::new(true),
        mixed: Signal::new(true),
        mode: Signal::new(1),
        price: Signal::new(12.5),
        low: Signal::new(20.0),
        high: Signal::new(80.0),
        stars: Signal::new(4),
        otp: Signal::new(String::from("12")),
        tint: Signal::new(Color::rgb(59, 130, 246)),
        cal_day: Signal::new(Date {
            year: 2025,
            month: 3,
            day: 14,
        }),
        events: Signal::new(0),
    };
    let e = inc(&s.events);
    let mixed_clear = s.mixed.clone();

    let root = lipos::column![
        lipos::row![
            Button::new("Save")
                .variant(ButtonVariant::Primary)
                .icon(LineIcon::Document)
                .on_clicked(e.clone()),
            StandardButton::new(StandardButtonKind::Ok).on_clicked(e.clone()),
            ToggleButton::new(&s.bold, "Code")
                .icon(LineIcon::Code)
                .on_toggled({
                    let e = e.clone();
                    move |_| e()
                }),
            Checkbox::new(false)
                .label("All")
                .indeterminate(&s.mixed)
                .on_toggled(move |_| mixed_clear.set(false)),
        ]
        .gap(6.0),
        lipos::row![
            Icon::new(LineIcon::Search)
                .size(18.0)
                .color(Color::rgb(59, 130, 246)),
            Badge::new("Live").kind(BadgeKind::Success).dot(),
            Tag::new("rust")
                .kind(BadgeKind::Info)
                .selected(&s.bold)
                .closable()
                .on_clicked(e.clone())
                .on_closed(e.clone()),
            Avatar::new("Ann Lee")
                .size(32.0)
                .status(AvatarStatus::Online)
                .color(Color::rgb(59, 130, 246)),
            Kbd::new("Ctrl+K"),
        ]
        .gap(6.0),
        Alert::new("All checks passed.")
            .title("Notice")
            .kind(AlertKind::Info)
            .closable()
            .width(280.0)
            .on_dismissed(e.clone()),
        lipos::row![
            Skeleton::new()
                .width(32.0)
                .height(32.0)
                .circle()
                .animated(false),
            Skeleton::new().width(120.0).height(14.0).animated(false),
        ]
        .gap(6.0),
        EmptyState::new("Nothing here")
            .child(Button::new("Add").on_clicked(e.clone()))
            .description("Create an entry.")
            .icon(LineIcon::Folder)
            .width(260.0),
        SegmentedControl::new(
            &s.mode,
            vec![
                String::from("Day"),
                String::from("Week"),
                String::from("Month"),
            ],
        )
        .width(200.0)
        .on_changed({
            let e = e.clone();
            move |_| e()
        }),
        NumberInput::new(&s.price)
            .minimum(0.0)
            .maximum(100.0)
            .step(0.5)
            .decimals(2)
            .width(150.0)
            .on_changed({
                let e = e.clone();
                move |_| e()
            }),
        RangeSlider::new(&s.low, &s.high)
            .minimum(0.0)
            .maximum(100.0)
            .step(5.0)
            .width(180.0)
            .on_changed({
                let e = e.clone();
                move |_, _| e()
            }),
        Rating::new(&s.stars)
            .maximum(5)
            .read_only(false)
            .size(18.0)
            .on_changed({
                let e = e.clone();
                move |_| e()
            }),
        OtpInput::new(&s.otp)
            .length(4)
            .password(false)
            .on_edited({
                let e = e.clone();
                move |_| e()
            })
            .on_completed({
                let e = e.clone();
                move |_| e()
            }),
        ColorPicker::new(s.tint.clone())
            .show_hex(true)
            .show_alpha(false)
            .on_changed({
                let e = e.clone();
                move |_| e()
            }),
        Calendar::new(s.cal_day.clone())
            .today(Date {
                year: 2025,
                month: 3,
                day: 14,
            })
            .labels(DateLabels::english())
            .minimum(Date {
                year: 2025,
                month: 1,
                day: 1,
            })
            .maximum(Date {
                year: 2025,
                month: 12,
                day: 31,
            })
            .on_selected({
                let e = e.clone();
                move |_| e()
            }),
        DiffView::new("@@ -1,1 +1,1 @@\n-old\n+new")
            .show_line_numbers(true)
            .width(260.0)
            .height(80.0),
        PieChart::new()
            .slice(PieSlice::new("Rust", 70.0).color(Color::rgb(59, 130, 246)))
            .slice(PieSlice::new("Docs", 30.0))
            .hole_ratio(0.5)
            .show_legend(true)
            .width(240.0)
            .height(110.0),
        Sparkline::new(catalog::trend_data())
            .color(Color::rgb(16, 185, 129))
            .fill_area(true)
            .width(160.0)
            .height(32.0),
    ]
    .gap(6.0);
    (root, s)
}

fn snapshot(s: &State) -> (bool, bool, i32, i32, i32, String, i32) {
    (
        s.bold.value(),
        s.mixed.value(),
        s.mode.value(),
        s.stars.value(),
        s.cal_day.value().day,
        s.otp.value(),
        s.events.value(),
    )
}

#[test]
fn catalog_matches_its_rust_twin() {
    let ejected = catalog::Catalog::new();
    let e = State {
        bold: ejected.bold.clone(),
        mixed: ejected.mixed.clone(),
        mode: ejected.mode.clone(),
        price: ejected.price.clone(),
        low: ejected.low.clone(),
        high: ejected.high.clone(),
        stars: ejected.stars.clone(),
        otp: ejected.otp.clone(),
        tint: ejected.tint.clone(),
        cal_day: ejected.cal_day.clone(),
        events: ejected.events.clone(),
    };
    let (twin, t) = app();
    let steps = vec![
        Step::Click(20.0, 12.0),
        Step::Press(KeyCode::Tab),
        Step::Press(KeyCode::Enter),
        Step::Press(KeyCode::Tab),
        Step::Press(KeyCode::Space),
        Step::Press(KeyCode::Tab),
        Step::Press(KeyCode::Space),
    ];
    assert_twins(
        (360, 1200),
        (ejected.into_node(), || snapshot(&e)),
        (twin.into_node(), || snapshot(&t)),
        &steps,
    );
    assert!(t.events.value() >= 3, "{}", t.events.value());
}
