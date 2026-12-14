// SPDX-License-Identifier: MIT OR Apache-2.0
//! Layout: FlexBox, Grid, Stack/Align, Space, Divider, Card, GroupBox,
//! Decoration, Splitter, ScrollArea and TabWidget.

mod containers;
mod flex;
mod panes;

use lipos::node::Node;
use lipos::prelude::*;

use crate::showcase::Env;

/// The page.
pub fn page(_env: &Env) -> Box<dyn Node> {
    lipos::column![
        flex::direction(),
        flex::justify(),
        flex::align(),
        flex::wrap(),
        flex::items(),
        containers::grid(),
        panes::stack(),
        containers::spacing(),
        containers::boxes(),
        containers::decoration(),
        panes::splitter(),
        panes::scroll(),
        panes::tabs(),
    ]
    .gap(24.0)
    .into_node()
}

/// A small labelled block to lay out.
fn tile(text: &str) -> Card {
    Card::new(Text::new(String::from(text))).padding(6.0)
}
