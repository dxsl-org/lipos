// SPDX-License-Identifier: MIT OR Apache-2.0
//! Grid, Space, Divider, Card, GroupBox and Decoration.

use lipos::prelude::*;

use super::tile;
use crate::showcase::kit::{sample, section};

pub fn grid() -> impl IntoNode {
    section(
        "Grid",
        "Cells by row and column; columns size to their widest cell.",
        lipos::column![
            sample(
                ".cell(r, c, n) + .gap(8.0)",
                Grid::new()
                    .gap(8.0)
                    .cell(0, 0, Text::new("Họ tên"))
                    .cell(0, 1, tile("Nguyễn Văn An"))
                    .cell(1, 0, Text::new("Email"))
                    .cell(1, 1, tile("an@example.vn")),
            ),
            sample(
                ".cell_spanning(0, 0, 2, 1, n), .stretch_column(1), .width(Fill)",
                Grid::new()
                    .gap(8.0)
                    .width(Length::Fill)
                    .stretch_column(1)
                    .cell_spanning(0, 0, 2, 1, tile("2 rows"))
                    .cell(0, 1, tile("stretched column"))
                    .cell(1, 1, tile("stretched too"))
                    .cell_spanning(2, 0, 1, 2, tile("spans 2 columns")),
            ),
        ]
        .gap(8.0),
    )
}

pub fn spacing() -> impl IntoNode {
    section(
        "Space and Divider",
        "Fixed gaps and separator lines.",
        lipos::column![
            sample(
                "Space::w(40.0) / Space::new(w, h)",
                lipos::row![
                    tile("a"),
                    Space::w(40.0),
                    tile("b"),
                    Space::new(10.0, 10.0),
                    tile("c")
                ],
            ),
            sample(
                "Space::h(24.0)",
                lipos::column![tile("above"), Space::h(24.0), tile("below")],
            ),
            sample(
                "Divider::horizontal()",
                lipos::column![Text::new("Trên"), Divider::horizontal(), Text::new("Dưới")]
                    .gap(4.0),
            ),
            sample(
                "Divider::vertical()",
                FlexBox::row()
                    .height(24.0)
                    .gap(8.0)
                    .child(Text::new("Left"))
                    .child(Divider::vertical())
                    .child(Text::new("Right")),
            ),
            sample(
                ".color(Color::rgb(220, 40, 40))",
                Divider::horizontal().color(Color::rgb(220, 40, 40)),
            ),
        ]
        .gap(8.0),
    )
}

pub fn boxes() -> impl IntoNode {
    section(
        "Card and GroupBox",
        "A surface around content; a titled frame grouping related controls.",
        lipos::column![
            sample(
                "Card::new(n)",
                Card::new(Text::new("Thẻ mặc định / default card"))
            ),
            sample(
                ".padding(24.0)",
                Card::new(Text::new("Roomy")).padding(24.0)
            ),
            sample(
                ".background(Color) / .border(Color)",
                Card::new(Text::new("Custom surface"))
                    .background(Color::rgb(255, 244, 214))
                    .border(Color::rgb(214, 160, 40)),
            ),
            sample(
                "GroupBox::new(title, n)",
                GroupBox::new(
                    "Tùy chọn / Options",
                    lipos::column![Text::new("☑ Lưu mật khẩu"), Text::new("☐ Auto update")]
                        .gap(6.0),
                ),
            ),
        ]
        .gap(8.0),
    )
}

pub fn decoration() -> impl IntoNode {
    let deco = |t: &str| Decoration::new(Text::new(String::from(t))).padding(10.0);
    let blue = Color::rgb(60, 120, 220);
    section(
        "Decoration",
        "Paint behind and around any child; every option can follow a signal.",
        lipos::column![
            sample(".padding(10.0)", deco("padding only")),
            sample(
                ".background(Paint)",
                deco("background").background(Color::rgb(210, 230, 255))
            ),
            sample(
                ".border_width(2.0).border_color(c)",
                deco("border").border_width(2.0).border_color(blue),
            ),
            sample(
                ".border_radius(12.0)",
                deco("rounded")
                    .border_radius(12.0)
                    .border_width(1.0)
                    .border_color(blue),
            ),
            sample(
                ".drop_shadow_color/blur/offset_x/offset_y",
                deco("shadow")
                    .background(Color::rgb(255, 255, 255))
                    .border_radius(8.0)
                    .drop_shadow_color(Color::rgba(0, 0, 0, 90))
                    .drop_shadow_blur(12.0)
                    .drop_shadow_offset_x(2.0)
                    .drop_shadow_offset_y(4.0),
            ),
            sample(".opacity(0.4)", deco("faded").opacity(0.4).background(blue)),
            sample(
                ".clip(true)",
                Decoration::new(
                    FlexBox::row()
                        .width(80.0)
                        .child(Text::new("clipped long text that overflows"))
                )
                .clip(true)
                .border_width(1.0)
                .border_color(blue),
            ),
            sample(
                ".focusable(true) (Tab to it)",
                deco("focusable")
                    .focusable(true)
                    .border_width(1.0)
                    .border_color(blue),
            ),
            sample(
                ".enabled(false)",
                deco("disabled").enabled(false).focusable(true)
            ),
            sample(
                ".tooltip(text)",
                deco("hover me")
                    .border_width(1.0)
                    .tooltip("Chú thích / tooltip")
            ),
        ]
        .gap(8.0),
    )
}
