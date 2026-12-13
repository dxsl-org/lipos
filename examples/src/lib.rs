// SPDX-License-Identifier: MIT OR Apache-2.0
//! Small `.lipos` programs, one feature each (`ui/*.lipos`), and demo apps. Each
//! component here is built by `cargo build`, and its first frame is checked
//! in `tests/`. Desktop runners are in `src/bin/`.
//!
//! The Rust functions the `.lipos` files name live in the modules below.

mod apps;
mod features;
mod features2;
mod gui7;
mod markdown_demo;

#[allow(unused_imports)]
pub use apps::*;
#[allow(unused_imports)]
pub use features::*;
#[allow(unused_imports)]
pub use features2::*;
#[allow(unused_imports)]
pub use gui7::*;
pub use markdown_demo::{chat_transcript, gradient, highlight_rust, markdown_stream, TRANSCRIPT};

include!(concat!(env!("OUT_DIR"), "/lipos.rs"));
