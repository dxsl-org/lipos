// SPDX-License-Identifier: MIT OR Apache-2.0
//! Paper: Cellos's calm reading design (usable on any desktop, mobile, or
//! `no_std` platform). Like `CELLOS`, it uses crisp linear-style
//! icons, while its colours, ruled borders, and card-stock framing follow
//! printed pages and books — warm cream paper (`#F6F3EB`) with terracotta ink
//! in light mode and low-blue-light walnut paper (`#1C1916`) in dark mode —
//! for a relaxed reading experience.

use lipos::render::Color;
use lipos::theme::{Design, SystemPalette, Theme};

mod look;
mod look_panels;
mod palette;
#[cfg(test)]
mod tests;

pub use palette::{PAPER_DARK, PAPER_LIGHT};

/// The Paper design crafted for Cellos (usable on any platform): [`PAPER_LIGHT`]
/// and [`PAPER_DARK`], sharing `CELLOS`'s linear iconography with book-page
/// colours and ruled framing for calm reading.
#[derive(Clone, Copy, Debug)]
pub struct Paper;

/// The Paper design, for an app's `set_design`.
pub static PAPER: Paper = Paper;

impl Design for Paper {
    fn name(&self) -> &'static str {
        "Paper"
    }

    fn theme(&self, palette: SystemPalette) -> &'static dyn Theme {
        match palette {
            SystemPalette::Dark => &PAPER_DARK,
            _ => &PAPER_LIGHT,
        }
    }

    fn follows_system_accent(&self) -> bool {
        false
    }
}

/// The Paper look: warm editorial colours its controls need beyond the theme's.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct PaperLook {
    /// Ink drawn on filled terracotta accent controls.
    pub on_accent: Color,
    /// Recessed paper well fill for empty checkboxes, radios, and popups.
    pub well: Color,
    /// Border colour under the pointer.
    pub border_hovered: Color,
    /// Subtle 1 px bottom edge on unpressed card-stock buttons.
    pub rule_bottom: Color,
    /// Border of an empty check box or radio (at least 3:1 against bg,
    /// surface, and well — WCAG 1.4.11).
    pub mark_border: Color,
    /// Hovered popup row fill.
    pub row_hovered: Color,
    /// Slider and switch knob fill.
    pub knob: Color,
    /// Scroll bar thumb colour.
    pub thumb: Color,
}
