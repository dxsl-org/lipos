// SPDX-License-Identifier: MIT OR Apache-2.0
//! FlexBox: direction, spacing, justification, alignment, wrapping, items.

use lipos::prelude::*;

use super::tile;
use crate::showcase::kit::{sample, section};

/// Three tiles in a framed box, so the box's room is visible.
fn framed(flex: FlexBox) -> Card {
    Card::new(flex.child(tile("Một")).child(tile("Two")).child(tile("Ba"))).padding(0.0)
}

pub fn direction() -> impl IntoNode {
    section(
        "FlexBox: direction and spacing",
        "Children laid out along a row or a column; row!/column! build hugging ones.",
        lipos::column![
            sample("FlexBox::row()", framed(FlexBox::row())),
            sample("FlexBox::column()", framed(FlexBox::column())),
            sample(".gap(16.0)", framed(FlexBox::row().gap(16.0))),
            sample(".padding(12.0)", framed(FlexBox::row().padding(12.0))),
            sample(
                ".width(300.0).height(60.0)",
                framed(FlexBox::row().width(300.0).height(60.0)),
            ),
            sample(
                ".width(Length::Fill)",
                framed(FlexBox::row().width(Length::Fill)),
            ),
            sample(".hug()", framed(FlexBox::row().hug())),
            sample(
                "lipos::row![a, b].gap(8.0)",
                lipos::row![tile("a"), tile("b")].gap(8.0),
            ),
        ]
        .gap(8.0),
    )
}

pub fn justify() -> impl IntoNode {
    let row = |j: Justify| framed(FlexBox::row().width(Length::Fill).justify(j));
    section(
        "FlexBox: justify",
        "Where leftover room on the main axis goes.",
        lipos::column![
            sample("Justify::Start", row(Justify::Start)),
            sample("Justify::Center", row(Justify::Center)),
            sample("Justify::End", row(Justify::End)),
            sample("Justify::SpaceBetween", row(Justify::SpaceBetween)),
            sample("Justify::SpaceAround", row(Justify::SpaceAround)),
            sample("Justify::SpaceEvenly", row(Justify::SpaceEvenly)),
        ]
        .gap(8.0),
    )
}

pub fn align() -> impl IntoNode {
    let row = |a: AlignItems| framed(FlexBox::row().height(64.0).gap(8.0).align_items(a));
    section(
        "FlexBox: align_items",
        "Where children sit on the cross axis (here in a 64 px tall row).",
        lipos::column![
            sample("AlignItems::Start", row(AlignItems::Start)),
            sample("AlignItems::Center", row(AlignItems::Center)),
            sample("AlignItems::End", row(AlignItems::End)),
            sample("AlignItems::Stretch", row(AlignItems::Stretch)),
        ]
        .gap(8.0),
    )
}

/// Twelve tiles in a 260 px wide wrapping row.
fn wrapping(mode: FlexWrap, content: AlignContent) -> Card {
    let words = [
        "Hà Nội",
        "Huế",
        "Đà Nẵng",
        "Sài Gòn",
        "Paris",
        "Tokyo",
        "Lima",
        "Oslo",
        "Cairo",
        "Quito",
        "Delhi",
        "Rome",
    ];
    let mut flex = FlexBox::row()
        .width(260.0)
        .height(150.0)
        .gap_axes(6.0, 4.0)
        .wrap(mode)
        .align_content(content);
    for w in words {
        flex = flex.child(tile(w));
    }
    Card::new(flex).padding(0.0)
}

pub fn wrap() -> impl IntoNode {
    let wrapped = |c: AlignContent| wrapping(FlexWrap::Wrap, c);
    section(
        "FlexBox: wrap and align_content",
        "Wrapping onto more lines, line spacing with gap_axes(main, cross), and where the lines sit.",
        lipos::column![
            sample("FlexWrap::NoWrap", wrapping(FlexWrap::NoWrap, AlignContent::Start)),
            sample("FlexWrap::Wrap", wrapped(AlignContent::Start)),
            sample(
                "FlexWrap::WrapReverse",
                wrapping(FlexWrap::WrapReverse, AlignContent::Start),
            ),
            sample("AlignContent::Center", wrapped(AlignContent::Center)),
            sample("AlignContent::End", wrapped(AlignContent::End)),
            sample("AlignContent::Stretch", wrapped(AlignContent::Stretch)),
            sample("AlignContent::SpaceBetween", wrapped(AlignContent::SpaceBetween)),
            sample("AlignContent::SpaceAround", wrapped(AlignContent::SpaceAround)),
        ]
        .gap(8.0),
    )
}

pub fn items() -> impl IntoNode {
    let wide = || FlexBox::row().width(Length::Fill).height(56.0).gap(8.0);
    section(
        "FlexItem",
        "Per-child sizing: grow factors, shrinking, size limits, own cross alignment.",
        lipos::column![
            sample(
                "FlexItem::fixed(a) + FlexItem::grow(b, 1.0)",
                Card::new(
                    wide()
                        .item(FlexItem::fixed(tile("fixed")))
                        .item(FlexItem::grow(tile("grow 1"), 1.0)),
                ),
            ),
            sample(
                "grow(…, 1.0) vs grow(…, 2.0)",
                Card::new(
                    wide()
                        .item(FlexItem::grow(tile("1×"), 1.0))
                        .item(FlexItem::grow(tile("2×"), 2.0)),
                ),
            ),
            sample(
                ".shrink(0.0) keeps its size when tight",
                Card::new(
                    FlexBox::row()
                        .width(160.0)
                        .item(FlexItem::fixed(tile("không co lại")).shrink(0.0))
                        .item(FlexItem::fixed(tile("shrinks")).shrink(1.0)),
                ),
            ),
            sample(
                ".min_size(120.0) / .max_size(80.0)",
                Card::new(
                    wide()
                        .item(FlexItem::grow(tile("min 120"), 0.1).min_size(120.0))
                        .item(FlexItem::grow(tile("max 80"), 1.0).max_size(80.0)),
                ),
            ),
            sample(
                ".align_self(AlignItems::End)",
                Card::new(
                    wide()
                        .align_items(AlignItems::Start)
                        .item(FlexItem::fixed(tile("start")))
                        .item(FlexItem::fixed(tile("end")).align_self(AlignItems::End)),
                ),
            ),
            sample(
                ".flex_child(n, 1.0), .min_child(n, 1.0, 90.0)",
                Card::new(wide().flex_child(tile("flex_child"), 1.0).min_child(
                    tile("min_child"),
                    1.0,
                    90.0
                ),),
            ),
            sample(
                ".with_children(nodes)",
                FlexBox::row()
                    .gap(6.0)
                    .with_children(["α", "β", "γ"].map(|s| tile(s).into_node())),
            ),
        ]
        .gap(8.0),
    )
}
