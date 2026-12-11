// SPDX-License-Identifier: MIT OR Apache-2.0
//! Opens one feature example in a window: `cargo run -p lipos-examples --bin
//! feature -- <name>`, where `<name>` is a file stem of `lps/` (hello, counter,
//! two_way, element_names, callbacks, structs_enums, slots, imports, lists,
//! list_view, conditionals, styled_text, boxes, text_fields, keys, focus, timer,
//! animation, flex, drawing, rich_text).

use lipos::{IntoNode, Node};
use lipos_examples::*;

fn main() -> Result<(), lipos_winit::Error> {
    let name = std::env::args().nth(1).unwrap_or_else(|| "counter".into());
    let root: fn() -> Box<dyn Node> = match name.as_str() {
        "hello" => || Hello::new().into_node(),
        "counter" => || Counter::new().into_node(),
        "two_way" => || TwoWay::new().into_node(),
        "element_names" => || ElementNames::new().into_node(),
        "callbacks" => || Callbacks::new().into_node(),
        "structs_enums" => || StructsEnums::new().into_node(),
        "slots" => || Slots::new().into_node(),
        "imports" => || Imports::new().into_node(),
        "lists" => || Lists::new().into_node(),
        "list_view" => || ListViewExample::new().into_node(),
        "conditionals" => || Conditionals::new().into_node(),
        "styled_text" => || StyledText::new().into_node(),
        "boxes" => || Boxes::new().into_node(),
        "text_fields" => || TextFields::new().into_node(),
        "keys" => || Keys::new().into_node(),
        "focus" => || Focus::new().into_node(),
        "timer" => || TimerExample::new().into_node(),
        "animation" => || AnimationExample::new().into_node(),
        "flex" => || FlexExample::new().into_node(),
        "drawing" => || DrawingExample::new().into_node(),
        "rich_text" => || RichTextExample::new().into_node(),
        other => {
            eprintln!("unknown example `{other}`");
            std::process::exit(2);
        }
    };
    lipos_winit::run(&format!("Lipos: {name}"), (720, 480), root)
}
