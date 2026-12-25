// SPDX-License-Identifier: MIT OR Apache-2.0
//! Navigation & panels: Collapsible, Accordion, TreeView, Breadcrumb,
//! Pagination, Sidebar, Toolbar, StatusBar, Carousel, Drawer, HoverCard,
//! and CommandPalette.

use lipos::node::Node;
use lipos::prelude::*;

use crate::showcase::{sample, section, Env};

/// The page.
pub fn page(_env: &Env) -> Box<dyn Node> {
    lipos::column![
        disclosures(),
        tree_and_navigation(),
        chrome_and_sidebar(),
        carousel_drawer_and_command(),
    ]
    .gap(24.0)
    .into_node()
}

fn disclosures() -> impl IntoNode {
    let open = Signal::new(true);
    let acc = Signal::new(0);
    section(
        "Collapsible & Accordion",
        "Single disclosure sections and stacked multi-section accordions.",
        lipos::column![
            Collapsible::new(
                "Advanced build settings",
                Text::new("Target: riscv64gc-unknown-none-elf, MSRV 1.89"),
            )
            .open(&open),
            Accordion::new(&acc)
                .section("General", Text::new("Theme follows system appearance."))
                .section(
                    "Accessibility",
                    Text::new("AccessKit / UIA / AT-SPI active.")
                )
                .section("Shortcuts", Kbd::new("Ctrl+Shift+P")),
        ]
        .gap(12.0),
    )
}

fn tree_and_navigation() -> impl IntoNode {
    let tree_sel = Signal::new(0);
    let page = Signal::new(3);
    let trail = Signal::new(String::from("Click a breadcrumb segment"));
    let t = trail.clone();
    section(
        "TreeView, Breadcrumb & Pagination",
        "Hierarchical virtualized tree, clickable path trail, and page bar.",
        lipos::column![
            sample(
                "Breadcrumb",
                lipos::column![
                    Breadcrumb::new(vec![
                        String::from("Workspace"),
                        String::from("libs"),
                        String::from("lipos"),
                        String::from("widgets"),
                    ])
                    .separator("›")
                    .on_activated(move |i| t.set(format!("Activated segment #{i}"))),
                    Text::new(trail).font_size(12.0),
                ]
                .gap(4.0),
            ),
            sample(
                "Pagination",
                lipos::row![
                    Pagination::new(&page, 12),
                    Text::new(page.map(|p| format!("Page {p}"))).font_size(13.0),
                ]
                .gap(12.0)
                .align_items(AlignItems::Center),
            ),
            sample(
                "TreeView",
                TreeView::new()
                    .selected(&tree_sel)
                    .width(260.0)
                    .height(150.0)
                    .item(
                        TreeNode::new("libs")
                            .icon(LineIcon::Folder)
                            .expanded(true)
                            .child(
                                TreeNode::new("lipos")
                                    .icon(LineIcon::Folder)
                                    .expanded(true)
                                    .child(TreeNode::new("widgets.rs").icon(LineIcon::Code))
                                    .child(TreeNode::new("node.rs").icon(LineIcon::Code)),
                            ),
                    )
                    .item(TreeNode::new("README.md").icon(LineIcon::Document)),
            ),
        ]
        .gap(10.0),
    )
}

fn chrome_and_sidebar() -> impl IntoNode {
    let nav = Signal::new(0);
    let collapsed = Signal::new(false);
    section(
        "Toolbar, Sidebar & StatusBar",
        "Application chrome containers: action toolbar, collapsible sidebar rail, and status strip.",
        lipos::column![
            Toolbar::new()
                .child(
                    Button::new("Run")
                        .variant(ButtonVariant::Primary)
                        .icon(LineIcon::Terminal),
                )
                .child(Button::new("Search").variant(ButtonVariant::Ghost).icon(LineIcon::Search))
                .item(FlexItem::grow(Space::w(0.0), 1.0))
                .child(Kbd::new("F5")),
            lipos::row![
                Sidebar::new(&nav)
                    .collapsed(&collapsed)
                    .title("Explorer")
                    .height(180.0)
                    .item(SidebarItem::new("Overview").icon(LineIcon::Dashboard).badge("4"))
                    .item(SidebarItem::new("Files").icon(LineIcon::Folder))
                    .item(SidebarItem::new("Console").icon(LineIcon::Terminal)),
                Card::new(Text::new(
                    nav.map(|i| format!("Active sidebar page index: {i}")),
                ))
                .padding(16.0),
            ]
            .gap(12.0),
            StatusBar::new()
                .left("main")
                .center("UTF-8")
                .right("Ln 42, Col 8"),
        ]
        .gap(8.0),
    )
}

fn carousel_drawer_and_command() -> impl IntoNode {
    let slide = Signal::new(0);
    let drawer_open = Signal::new(false);
    let open_btn = drawer_open.clone();
    let palette_status = Signal::new(String::from("Pick a command below"));
    let ps = palette_status.clone();
    section(
        "Carousel, Drawer, HoverCard & CommandPalette",
        "Swipeable slides, edge-anchored sheet drawer, hover popover card, and fuzzy command palette.",
        lipos::column![
            sample(
                "Carousel",
                Carousel::new(&slide)
                    .width(280.0)
                    .height(110.0)
                    .loop_around()
                    .child(Align::new(Text::new("Slide 1 — Desktop & Mobile")))
                    .child(Align::new(Text::new("Slide 2 — Bare-metal no_std")))
                    .child(Align::new(Text::new("Slide 3 — .lipos DSL + Rust"))),
            ),
            sample(
                "HoverCard",
                HoverCard::new(
                    Badge::new("Hover @lipos").kind(BadgeKind::Info),
                    || {
                        lipos::column![
                            Text::new("Lipos UI Toolkit").font_weight(FontWeight::SemiBold),
                            Text::new("Retained no_std pixel renderer + compiled DSL.")
                                .font_size(12.0),
                        ]
                        .gap(4.0)
                    },
                ),
            ),
            Drawer::new(
                Card::new(
                    lipos::column![
                        Text::new("Drawer host area"),
                        Button::new("Open side sheet")
                            .variant(ButtonVariant::Outline)
                            .on_clicked(move || open_btn.set(true)),
                    ]
                    .gap(8.0),
                )
                .padding(16.0),
                lipos::column![
                    Text::new("Sheet inspector content"),
                    Badge::new("Anchored right").kind(BadgeKind::Accent),
                ]
                .gap(8.0),
            )
            .open(&drawer_open)
            .side(DrawerSide::Right)
            .size(220.0)
            .title("Inspector"),
            lipos::column![
                CommandPalette::new(Vec::<String>::new())
                    .commands(vec![
                        CommandItem::new("Open File")
                            .category("File")
                            .shortcut("Ctrl+O")
                            .icon(LineIcon::Folder),
                        CommandItem::new("Save All")
                            .category("File")
                            .shortcut("Ctrl+S")
                            .icon(LineIcon::Document),
                        CommandItem::new("Toggle Dark Theme")
                            .category("View")
                            .shortcut("Ctrl+K")
                            .icon(LineIcon::Appearance),
                    ])
                    .width(380.0)
                    .height(180.0)
                    .on_activated(move |idx| ps.set(format!("Ran command #{idx}"))),
                Text::new(palette_status).font_size(12.0),
            ]
            .gap(4.0),
        ]
        .gap(12.0),
    )
}
