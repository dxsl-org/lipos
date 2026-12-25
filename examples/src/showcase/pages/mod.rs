// SPDX-License-Identifier: MIT OR Apache-2.0
//! One module per showcase page; each exports `page(&Env) -> Box<dyn Node>`.

pub mod collections;
pub mod controls;
pub mod display;
pub mod graphics;
pub mod inputs;
pub mod interaction;
pub mod layout;
pub mod markdown;
pub mod motion;
pub mod navigation_ext;
pub mod overlays;
pub mod pickers_ext;
pub mod text;
pub mod theme;
pub mod windows;
