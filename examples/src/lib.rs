// SPDX-License-Identifier: MIT OR Apache-2.0
//! Small `.lipos` programs, one feature each (`ui/*.lipos`), and demo apps. Each
//! component here is built by `cargo build`, and its first frame is checked
//! in `tests/`. Desktop runners are in `src/bin/`.
//!
//! The Rust functions the `.lipos` files name live in the modules below.

mod apps;
mod chat_bench;
mod features;
mod features2;
mod gui7;
mod markdown_demo;
pub mod showcase;

#[allow(unused_imports)]
pub use apps::*;
pub use chat_bench::{chat_message, chat_scene, CHAT_MESSAGES};
#[allow(unused_imports)]
pub use features::*;
#[allow(unused_imports)]
pub use features2::*;
#[allow(unused_imports)]
pub use gui7::*;
pub use markdown_demo::{chat_transcript, gradient, highlight_rust, markdown_stream, TRANSCRIPT};

include!(concat!(env!("OUT_DIR"), "/lipos.rs"));
