// SPDX-License-Identifier: MIT OR Apache-2.0
//! Cellos: the house style of Cellos and Lipos apps. Quiet, precise and
//! dark-first, inspired by Linear: hairline borders, tight spacing, an indigo
//! accent.

use lipos::render::Color;
use lipos::theme::{Design, SystemPalette, Theme};

mod look;
mod look_panels;
mod palette;
#[cfg(test)]
mod tests;

pub use palette::{CELLOS_DARK, CELLOS_LIGHT};

/// The Cellos design: [`CELLOS_LIGHT`] and [`CELLOS_DARK`].
#[derive(Clone, Copy, Debug)]
pub struct Cellos;

/// The Cellos design, for an app's `set_design`.
pub static CELLOS: Cellos = Cellos;

impl Design for Cellos {
    fn name(&self) -> &'static str {
        "Cellos"
    }

    fn theme(&self, palette: SystemPalette) -> &'static dyn Theme {
        match palette {
            SystemPalette::Dark => &CELLOS_DARK,
            _ => &CELLOS_LIGHT,
        }
    }

    fn follows_system_accent(&self) -> bool {
        false
    }
}

/// The Cellos look: colours its controls need beyond the theme's.
#[derive(Clone, Copy, Debug)]
pub struct CellosLook {
    /// Text and marks on an accent fill.
    pub on_accent: Color,
    /// Raised fill of indicators and popups.
    pub raised: Color,
    /// Raised fill under the pointer (and the selected tab pill).
    pub raised_hovered: Color,
    /// Border under the pointer.
    pub border_hovered: Color,
    /// Border of an empty check box or radio: at least 3:1 against the
    /// window and the box's fill, so it reads as a control (WCAG 1.4.11).
    pub mark_border: Color,
    /// Inner top highlight of raised controls (transparent: none).
    pub highlight: Color,
    /// Hovered popup row fill.
    pub row_hovered: Color,
    /// Slider knob.
    pub knob: Color,
    /// Scroll thumb.
    pub thumb: Color,
}
