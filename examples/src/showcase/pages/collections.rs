// SPDX-License-Identifier: MIT OR Apache-2.0
//! Lists & tables: ListView, VirtualListView, models, TableView, MessageList.

mod chat;
mod lists;
mod table;

use lipos::node::Node;
use lipos::prelude::*;

use crate::showcase::Env;

/// The page.
pub fn page(_env: &Env) -> Box<dyn Node> {
    lipos::column![
        lists::list_view(),
        lists::virtual_list(),
        lists::models(),
        table::table(),
        chat::chat(),
    ]
    .gap(24.0)
    .into_node()
}
