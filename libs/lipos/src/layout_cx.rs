// SPDX-License-Identifier: MIT OR Apache-2.0
//! `LayoutCx` — what `Node::measure` and `Node::layout` may read.

use core::sync::atomic::{AtomicU32, Ordering};

use crate::font_context::FontContext;
use crate::insets::EdgeInsets;
use crate::theme::Theme;

/// Context for one layout pass.
///
/// Each `LayoutCx` is a new pass: results a container caches while measuring
/// its children (see `FlexBox`) are valid only within the pass that made them,
/// so text or theme changes between passes are always seen.
pub struct LayoutCx<'a> {
    /// Default text font and size.
    pub font: &'a mut FontContext,
    /// Design tokens of the app.
    pub theme: &'a dyn Theme,
    safe_area: EdgeInsets,
    keyboard_insets: EdgeInsets,
    pass: u32,
}

static PASS: AtomicU32 = AtomicU32::new(1);

impl<'a> LayoutCx<'a> {
    /// A new pass with the system theme.
    pub fn new(font: &'a mut FontContext) -> Self {
        Self::with_theme(font, crate::theme::system())
    }

    /// A new pass with `theme`.
    pub fn with_theme(font: &'a mut FontContext, theme: &'a dyn Theme) -> Self {
        Self {
            font,
            theme,
            safe_area: EdgeInsets::ZERO,
            keyboard_insets: EdgeInsets::ZERO,
            pass: PASS.fetch_add(1, Ordering::Relaxed),
        }
    }

    /// Attach window safe-area and virtual keyboard insets for this pass.
    pub fn with_insets(mut self, safe_area: EdgeInsets, keyboard_insets: EdgeInsets) -> Self {
        self.safe_area = safe_area.sanitized();
        self.keyboard_insets = keyboard_insets.sanitized();
        self
    }

    /// Safe-area insets (notches, status bars, home indicators), logical px.
    pub fn safe_area(&self) -> EdgeInsets {
        self.safe_area
    }

    /// Virtual keyboard occlusion insets, logical px.
    pub fn keyboard_insets(&self) -> EdgeInsets {
        self.keyboard_insets
    }

    /// Identifies this pass; never 0, unique until it wraps after 2^32 passes.
    pub(crate) fn pass(&self) -> u32 {
        self.pass
    }
}
