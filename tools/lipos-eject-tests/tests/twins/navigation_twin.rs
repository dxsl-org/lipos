// SPDX-License-Identifier: MIT OR Apache-2.0
//! `navigation.lipos` written by hand with the public Rust builder API.

use lipos::prelude::widget::*;

use super::{assert_twins, Step};
use crate::navigation;

pub(crate) struct State {
    pub open_sec: Signal<bool>,
    pub acc_idx: Signal<i32>,
    pub tree_sel: Signal<i32>,
    pub page: Signal<i32>,
    pub nav_idx: Signal<i32>,
    pub rail: Signal<bool>,
    pub slide: Signal<i32>,
    pub sheet: Signal<bool>,
    pub query: Signal<String>,
    pub events: Signal<i32>,
}

fn inc(events: &Signal<i32>) -> impl Fn() + Clone + 'static {
    let events = events.clone();
    move || events.update(|n| *n += 1)
}

pub(crate) fn app() -> (impl IntoNode, State) {
    let s = State {
        open_sec: Signal::new(true),
        acc_idx: Signal::new(0),
        tree_sel: Signal::new(0),
        page: Signal::new(2),
        nav_idx: Signal::new(0),
        rail: Signal::new(false),
        slide: Signal::new(0),
        sheet: Signal::new(false),
        query: Signal::new(String::new()),
        events: Signal::new(0),
    };
    let e = inc(&s.events);
    let sheet_open = s.sheet.clone();

    let body = lipos::column![
        Toolbar::new()
            .child(Button::new("Sheet").on_clicked(move || sheet_open.set(true)))
            .item(FlexItem::grow(Space::new(0.0, 0.0), 1.0))
            .child(Kbd::new("Ctrl+P"))
            .padding(6.0)
            .gap(6.0)
            .width(Length::Fill)
            .height(38.0),
        Breadcrumb::new(vec![
            String::from("Home"),
            String::from("Libs"),
            String::from("Lipos"),
        ])
        .separator("›")
        .on_activated({
            let e = e.clone();
            move |_| e()
        }),
        Pagination::new(&s.page, 8).on_changed({
            let e = e.clone();
            move |_| e()
        }),
        Collapsible::new("Details", Text::new("Collapsible content"))
            .open(&s.open_sec)
            .on_toggled({
                let e = e.clone();
                move |_| e()
            }),
        Accordion::new(&s.acc_idx)
            .section("One", Text::new("Body 1"))
            .section("Two", Text::new("Body 2"))
            .width(280.0)
            .on_changed({
                let e = e.clone();
                move |_| e()
            }),
        lipos::row![
            Sidebar::new(&s.nav_idx)
                .item(
                    SidebarItem::new("Home")
                        .icon(LineIcon::Dashboard)
                        .badge("2"),
                )
                .item(SidebarItem::new("Files").icon(LineIcon::Folder))
                .collapsed(&s.rail)
                .title("App")
                .expanded_width(160.0)
                .collapsed_width(48.0)
                .height(130.0)
                .on_changed({
                    let e = e.clone();
                    move |_| e()
                })
                .on_toggled({
                    let e = e.clone();
                    move |_| e()
                }),
            TreeView::new()
                .item(
                    TreeNode::new("src")
                        .icon(LineIcon::Folder)
                        .expanded(true)
                        .child(TreeNode::new("lib.rs").icon(LineIcon::Code)),
                )
                .selected(&s.tree_sel)
                .item_height(24.0)
                .width(160.0)
                .height(130.0)
                .on_selected({
                    let e = e.clone();
                    move |_| e()
                })
                .on_activated({
                    let e = e.clone();
                    move |_| e()
                }),
        ]
        .gap(6.0),
        DescriptionList::new()
            .row("Core", Text::new("no_std"))
            .row("UI", Badge::new("OK").kind(BadgeKind::Success))
            .label_width(90.0)
            .striped()
            .bordered()
            .width(280.0),
        Carousel::new(&s.slide)
            .child(Text::new("Slide A"))
            .child(Text::new("Slide B"))
            .width(240.0)
            .height(80.0)
            .show_arrows(true)
            .show_dots(true)
            .loop_around()
            .on_changed({
                let e = e.clone();
                move |_| e()
            }),
        HoverCard::new(Text::new("@lipos"), move || Text::new("UI toolkit"))
            .delay_ms(200)
            .close_delay_ms(100),
        CommandPalette::new(vec![
            String::from("Open File"),
            String::from("Save All"),
            String::from("Toggle Theme"),
        ])
        .query(&s.query)
        .placeholder("Run command...")
        .width(280.0)
        .height(130.0)
        .on_activated({
            let e = e.clone();
            move |_| e()
        })
        .on_dismissed(e.clone()),
        StatusBar::new()
            .left("main")
            .center("UTF8")
            .right("Ln 1")
            .height(24.0)
            .width(Length::Fill),
    ]
    .gap(6.0);

    let root = Drawer::new(body, Text::new("Drawer body"))
        .open(&s.sheet)
        .side(DrawerSide::Right)
        .size(180.0)
        .title("Inspector")
        .on_closed(e);
    (root, s)
}

fn snapshot(s: &State) -> (bool, i32, i32, i32, i32, bool, i32, bool, i32) {
    (
        s.open_sec.value(),
        s.acc_idx.value(),
        s.tree_sel.value(),
        s.page.value(),
        s.nav_idx.value(),
        s.rail.value(),
        s.slide.value(),
        s.sheet.value(),
        s.events.value(),
    )
}

#[test]
fn navigation_matches_its_rust_twin() {
    let ejected = navigation::Navigation::new();
    let e = State {
        open_sec: ejected.open_sec.clone(),
        acc_idx: ejected.acc_idx.clone(),
        tree_sel: ejected.tree_sel.clone(),
        page: ejected.page.clone(),
        nav_idx: ejected.nav_idx.clone(),
        rail: ejected.rail.clone(),
        slide: ejected.slide.clone(),
        sheet: ejected.sheet.clone(),
        query: ejected.query.clone(),
        events: ejected.events.clone(),
    };
    let (twin, t) = app();
    let steps = vec![
        Step::Click(24.0, 18.0),  // Open Drawer sheet
        Step::Click(20.0, 400.0), // Click scrim to close sheet
        Step::Click(12.0, 50.0),  // Breadcrumb "Home"
        Step::Press(KeyCode::Tab),
        Step::Press(KeyCode::Right),
    ];
    assert_twins(
        (360, 1000),
        (ejected.into_node(), || snapshot(&e)),
        (twin.into_node(), || snapshot(&t)),
        &steps,
    );
    assert!(t.events.value() >= 2, "{}", t.events.value());
}
