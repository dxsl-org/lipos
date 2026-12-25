// SPDX-License-Identifier: MIT OR Apache-2.0
//! Data display & status: Icon, Badge, Tag, Avatar, Kbd, Alert, Skeleton,
//! EmptyState, DescriptionList, DiffView, PieChart, and Sparkline.

use lipos::node::Node;
use lipos::prelude::*;

use crate::showcase::{sample, section, Env};

/// The page.
pub fn page(_env: &Env) -> Box<dyn Node> {
    lipos::column![
        badges_and_tags(),
        avatars_kbd_icons(),
        alerts_and_skeletons(),
        empty_and_descriptions(),
        diff_and_charts(),
    ]
    .gap(24.0)
    .into_node()
}

fn badges_and_tags() -> impl IntoNode {
    let selected = Signal::new(true);
    let closed_count = Signal::new(0);
    let sel_toggle = selected.clone();
    let cc = closed_count.clone();
    section(
        "Badge & Tag",
        "Compact semantic status pills, status dots, and interactive closable chips.",
        lipos::column![
            sample(
                "Badge kinds",
                lipos::row![
                    Badge::new("Accent"),
                    Badge::new("Neutral").kind(BadgeKind::Neutral),
                    Badge::new("Info").kind(BadgeKind::Info),
                    Badge::new("Healthy").kind(BadgeKind::Success),
                    Badge::new("Dirty").kind(BadgeKind::Warning),
                    Badge::new("Error").kind(BadgeKind::Error),
                ]
                .gap(8.0)
                .align_items(AlignItems::Center),
            ),
            sample(
                "Badge::dot()",
                lipos::row![
                    Badge::new("Online").kind(BadgeKind::Success).dot(),
                    Badge::new("Syncing").kind(BadgeKind::Info).dot(),
                    Badge::new("").kind(BadgeKind::Error).dot(),
                ]
                .gap(8.0)
                .align_items(AlignItems::Center),
            ),
            sample(
                "Tag (selectable + closable)",
                lipos::row![
                    Tag::new("rust")
                        .kind(BadgeKind::Info)
                        .selected(&selected)
                        .closable()
                        .on_clicked(move || sel_toggle.update(|v| *v = !*v))
                        .on_closed(move || cc.update(|n| *n += 1)),
                    Text::new(closed_count.map(|n| format!("closed: {n}"))).font_size(13.0),
                ]
                .gap(12.0)
                .align_items(AlignItems::Center),
            ),
        ]
        .gap(8.0),
    )
}

fn avatars_kbd_icons() -> impl IntoNode {
    section(
        "Avatar, Kbd & Icon",
        "Initials avatars with presence dots, keyboard shortcut keycaps, and built-in vector line icons.",
        lipos::column![
            sample(
                "Avatar + AvatarStatus",
                lipos::row![
                    Avatar::new("Nguyễn Văn An").size(36.0).status(AvatarStatus::Online),
                    Avatar::new("Minh").size(36.0).status(AvatarStatus::Busy),
                    Avatar::new("Linh Tran").size(36.0).status(AvatarStatus::Away),
                    Avatar::new("Guest").size(36.0).status(AvatarStatus::Offline),
                ]
                .gap(10.0)
                .align_items(AlignItems::Center),
            ),
            sample(
                "Kbd keycaps",
                lipos::row![
                    Kbd::new("Ctrl+Shift+P"),
                    Kbd::new("Alt+Enter"),
                    Kbd::new("Ctrl++"),
                ]
                .gap(12.0)
                .align_items(AlignItems::Center),
            ),
            sample(
                "Icon (built-in LineIcon)",
                lipos::row![
                    Icon::new(LineIcon::Dashboard).size(20.0),
                    Icon::new(LineIcon::Folder).size(20.0),
                    Icon::new(LineIcon::Code).size(20.0),
                    Icon::new(LineIcon::Search).size(20.0),
                    Icon::new(LineIcon::Terminal).size(20.0),
                    Icon::new(LineIcon::Pulse).size(20.0),
                ]
                .gap(12.0)
                .align_items(AlignItems::Center),
            ),
        ]
        .gap(8.0),
    )
}

fn alerts_and_skeletons() -> impl IntoNode {
    section(
        "Alert & Skeleton",
        "Inline status callout banners and loading placeholder skeletons.",
        lipos::column![
            Alert::new("Lipos compiles both Rust builders and .lipos markup to the same tree.")
                .title("Info")
                .kind(AlertKind::Info),
            Alert::new("Build succeeded with zero warnings.")
                .kind(AlertKind::Success)
                .closable(),
            Alert::new("Memory usage exceeded 80% threshold.")
                .title("Warning")
                .kind(AlertKind::Warning),
            sample(
                "Skeleton placeholders",
                lipos::row![
                    Skeleton::new()
                        .width(40.0)
                        .height(40.0)
                        .circle()
                        .animated(false),
                    lipos::column![
                        Skeleton::new().width(180.0).height(14.0).animated(false),
                        Skeleton::new().width(120.0).height(12.0).animated(false),
                    ]
                    .gap(6.0),
                ]
                .gap(12.0)
                .align_items(AlignItems::Center),
            ),
        ]
        .gap(8.0),
    )
}

fn empty_and_descriptions() -> impl IntoNode {
    section(
        "EmptyState & DescriptionList",
        "Empty view placeholders and structured key–value metadata tables.",
        lipos::column![
            EmptyState::new("No workspaces open")
                .description("Open a folder or create a new project to start editing.")
                .icon(LineIcon::Folder)
                .child(Button::new("Create project").variant(ButtonVariant::Primary)),
            DescriptionList::new()
                .label_width(140.0)
                .striped()
                .bordered()
                .row("Framework", Text::new("Lipos"))
                .row(
                    "Core",
                    Badge::new("no_std + alloc").kind(BadgeKind::Success)
                )
                .row("Shortcut", Kbd::new("Ctrl+K")),
        ]
        .gap(12.0),
    )
}

fn diff_and_charts() -> impl IntoNode {
    let patch = concat!(
        "--- a/src/lib.rs\n",
        "+++ b/src/lib.rs\n",
        "@@ -10,3 +10,4 @@\n",
        " pub fn version() -> &'static str {\n",
        "-    \"0.4.0\"\n",
        "+    \"0.5.0\"\n",
        "+    // widgets updated\n",
        " }\n",
    );
    let trend = Signal::new(vec![12.0, 18.0, 15.0, 24.0, 21.0, 32.0, 29.0, 41.0]);
    section(
        "DiffView, PieChart & Sparkline",
        "Unified diff viewer, anti-aliased pie/donut charts, and compact area sparklines.",
        lipos::column![
            DiffView::new(String::from(patch)).height(150.0),
            lipos::row![
                PieChart::new()
                    .hole_ratio(0.55)
                    .width(280.0)
                    .height(140.0)
                    .slice(PieSlice::new("Rust", 68.0))
                    .slice(PieSlice::new("Lipos", 22.0))
                    .slice(PieSlice::new("Docs", 10.0)),
                lipos::column![
                    Text::new("Frame latency trend").font_size(13.0),
                    Sparkline::new(trend).width(180.0).height(44.0),
                ]
                .gap(6.0),
            ]
            .gap(16.0)
            .align_items(AlignItems::Center),
        ]
        .gap(12.0),
    )
}
