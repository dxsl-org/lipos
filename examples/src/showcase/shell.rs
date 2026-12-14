// SPDX-License-Identifier: MIT OR Apache-2.0
//! The window around the pages: a header with the design's name and a dark
//! mode switch, the page list, and the current page scrolling beside it.

use lipos::node::Node;
use lipos::prelude::*;
use lipos::theme::{Design, SystemPalette};

use super::{Env, PAGES};

/// Run the showcase in `design` in a desktop window titled `label`, until it
/// closes. With `--smoke` on the command line it shows every page in turn,
/// then closes.
pub fn run(design: &'static dyn Design, label: &str) -> Result<(), lipos_winit::Error> {
    let smoke = std::env::args().any(|a| a == "--smoke");
    let host = lipos_winit::Host::new();
    let opener = host.opener();
    let title = format!("Lipos showcase — {label}");
    let name = if label == design.name() {
        String::from(label)
    } else {
        format!("{label} ({} design)", design.name())
    };
    host.opener().open_app(
        lipos_winit::Window::new(title, (1180, 800)),
        move |renderer| {
            let dark = Signal::new(false);
            let env = Env {
                opener: Some(opener),
                design: Some(design),
                dark: Some(dark.clone()),
            };
            let close: Callback<()> = Callback::new();
            let root = showcase(&name, &env, &dark, smoke.then(|| close.clone()));
            let mut app = App::with_fonts(root, renderer, lipos_winit::system_fonts());
            app.set_font_size(14.0);
            app.set_design(design);
            app.follow_palette(dark.map(|d| {
                if *d {
                    SystemPalette::Dark
                } else {
                    SystemPalette::Light
                }
            }));
            let handle = app.close_handle();
            close.set(move |()| handle.close());
            app
        },
    );
    host.run()
}

/// The showcase's tree: header, page list and pages. Every page is built once
/// and keeps its state while another shows. `smoke`: step through the pages
/// every 400 ms, then call it.
pub fn showcase(
    name: &str,
    env: &Env,
    dark: &Signal<bool>,
    smoke: Option<Callback<()>>,
) -> Box<dyn Node> {
    let current: Signal<Option<usize>> = Signal::new(Some(0));
    let header = FlexBox::row()
        .gap(16.0)
        .padding(12.0)
        .align_items(AlignItems::Center)
        .child(
            Text::new(format!("Lipos — {name}"))
                .font_size(20.0)
                .font_weight(FontWeight::SemiBold),
        )
        .item(FlexItem::grow(Space::w(0.0), 1.0))
        .child(Switch::new(dark.clone()).label("Dark"));
    let titles: Vec<String> = PAGES.iter().map(|p| String::from(p.title)).collect();
    let list = ListView::new(titles)
        .selected(current.clone())
        .item_height(36.0)
        .width(220.0)
        .height(Length::Fill);
    let mut pages = Stack::new();
    for (i, page) in PAGES.iter().enumerate() {
        let shown = current.map(move |c| *c == Some(i));
        let body = lipos::column![(page.build)(env)].padding(24.0).gap(24.0);
        pages = pages.child(When::new(shown, ScrollArea::new(body)));
    }
    let mut root = lipos::column![
        header,
        Divider::horizontal(),
        FlexBox::row().item(FlexItem::grow(
            FlexBox::row()
                .item(FlexItem::fixed(list))
                .child(Divider::vertical())
                .item(FlexItem::grow(pages, 1.0)),
            1.0
        )),
    ];
    if let Some(done) = smoke {
        root = root.child(stepper(current, done));
    }
    root.into_node()
}

/// Shows each page for 400 ms, printing its title, then calls `done`.
fn stepper(current: Signal<Option<usize>>, done: Callback<()>) -> impl IntoNode {
    Timer::new(400)
        .repeat(true)
        .running(true)
        .on_triggered(move || {
            let next = current.get().map_or(0, |c| c + 1);
            match PAGES.get(next) {
                Some(page) => {
                    println!("showcase: {}", page.title);
                    current.set(Some(next));
                }
                None => {
                    println!("showcase: done");
                    done.call(());
                }
            }
        })
}
