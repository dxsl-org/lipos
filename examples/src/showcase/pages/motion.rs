// SPDX-License-Identifier: MIT OR Apache-2.0
//! Motion: animations, transforms, timers, spinners and toasts.

mod anim;
mod toast;

use lipos::navigation::{Navigator, Router, StackNavigator};
use lipos::node::Node;
use lipos::prelude::*;

use crate::showcase::{note, sample, section, Env};

/// The page.
pub fn page(_env: &Env) -> Box<dyn Node> {
    lipos::column![
        anim::animate(),
        anim::transform(),
        timers(),
        spinners(),
        toast::section_toast(),
        navigation(),
    ]
    .gap(24.0)
    .into_node()
}

fn timers() -> impl IntoNode {
    let running = Signal::new(false);
    let tenths = Signal::new(0u32);
    let stopwatch = Timer::new(100).running(&running).on_triggered({
        let tenths = tenths.clone();
        move || tenths.update(|t| *t += 1)
    });
    let shown = tenths.map(|t| format!("{:02}:{:02}.{}", t / 600, t / 10 % 60, t % 10));

    let speed = Signal::new(500.0f32);
    let ticks = Signal::new(0u32);
    let metronome = Timer::new(speed.map(|s| *s as i32)).on_triggered({
        let ticks = ticks.clone();
        move || ticks.update(|t| *t += 1)
    });
    let ticking = metronome.running_signal();

    let armed = Signal::new(false);
    let fired = Signal::new(0u32);
    let once = Timer::new(1500)
        .repeat(false)
        .running(&armed)
        .on_triggered({
            let fired = fired.clone();
            move || fired.update(|f| *f += 1)
        });
    let fired_text = Text::new(fired.map(|f| format!("fired {f} time(s)")));

    section(
        "Timer",
        "Calls on_triggered every interval while running; it takes no space and draws nothing.",
        lipos::column![
            stopwatch,
            metronome,
            once,
            sample(
                "Timer::new(100).running(&signal) — stopwatch",
                lipos::row![
                    Text::new(shown).font_size(22.0),
                    Switch::new(&running).label("Run / Chạy"),
                    Button::new("Reset").on_clicked({
                        let tenths = tenths.clone();
                        move || tenths.set(0)
                    }),
                ]
                .align_items(AlignItems::Center)
                .gap(16.0),
            ),
            sample(
                "Timer::new(signal) — interval in ms",
                lipos::row![
                    Slider::new(&speed)
                        .minimum(100.0)
                        .maximum(1500.0)
                        .step(100.0)
                        .width(160.0),
                    Text::new(speed.map(|s| format!("{s:.0} ms"))),
                    Text::new(ticks.map(|t| format!("tick #{t}"))),
                ]
                .align_items(AlignItems::Center)
                .gap(16.0),
            ),
            sample(
                ".running_signal() — start/stop from elsewhere",
                Switch::new(&ticking).label("Metronome running"),
            ),
            sample(
                ".repeat(false) — one shot after 1.5 s",
                lipos::row![
                    Button::new("Arm / Hẹn giờ").on_clicked(move || armed.set(true)),
                    fired_text,
                ]
                .align_items(AlignItems::Center)
                .gap(16.0),
            ),
            note("Stopping a timer restarts its count; a long gap fires at most 100 times."),
        ]
        .gap(12.0),
    )
}

fn spinners() -> impl IntoNode {
    let progress = Signal::new(0.4f32);
    section(
        "Spinner",
        "A busy indicator one line of text tall; it only asks for frames while shown and turning.",
        lipos::column![
            sample("Spinner::new()", Spinner::new()),
            sample(
                "lipos::row![Spinner, Text].align_items(AlignItems::Center)",
                lipos::row![
                    Spinner::new(),
                    Text::new(String::from("Đang tải… / Loading…"))
                ]
                .align_items(AlignItems::Center)
                .gap(8.0),
            ),
            sample(
                ".progress(signal) — dots lit, 0 to 1",
                lipos::row![
                    Spinner::new().progress(&progress),
                    Slider::new(&progress)
                        .minimum(0.0)
                        .maximum(1.0)
                        .width(200.0),
                    Text::new(progress.map(|p| format!("{:.0} %", p * 100.0))),
                ]
                .align_items(AlignItems::Center)
                .gap(16.0),
            ),
        ]
        .gap(12.0),
    )
}

/// One page of the navigator demo: its name and the buttons that move on.
fn stack_page(
    nav: &Navigator<&'static str>,
    title: &str,
    next: Option<&'static str>,
) -> Box<dyn Node> {
    let go = |label: &str, to: Option<&'static str>| {
        let nav = nav.clone();
        Button::new(String::from(label)).on_clicked(move || {
            match to {
                Some(key) => nav.push(key),
                None => nav.pop(),
            };
        })
    };
    let mut row = lipos::row![go("‹ Back", None)].gap(8.0);
    if let Some(key) = next {
        row = row.child(go("Next ›", Some(key)));
    }
    lipos::column![Text::new(String::from(title)).font_size(18.0), row]
        .gap(8.0)
        .padding(12.0)
        .into_node()
}

fn navigation() -> impl IntoNode {
    let mut router = Router::new("one");
    for (key, title, next) in [
        ("one", "Trang một / Page one", Some("two")),
        ("two", "Trang hai / Page two", Some("three")),
        ("three", "Trang ba / Page three", None),
    ] {
        router.register(key, move |nav| stack_page(nav, title, next));
    }
    let stack = StackNavigator::new(router);
    let current = stack.navigator().current();
    section(
        "StackNavigator",
        "A history of pages inside this page: register(key, |nav| page) gets the Navigator for the page's buttons; nav.push(key) slides the next page in from the right, pop() back from the left; replace(key) swaps without a slide.",
        lipos::column![
            sample(
                "StackNavigator::new(router)",
                lipos::column![stack].width(360.0).height(110.0),
            ),
            sample(
                "navigator.current()",
                Text::new(current.map(|k| format!("current: {k}"))),
            ),
            note("Input waits while pages slide; under reduced motion they swap at once."),
        ]
        .gap(8.0),
    )
}
