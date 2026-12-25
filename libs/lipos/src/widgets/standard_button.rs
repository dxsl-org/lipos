// SPDX-License-Identifier: MIT OR Apache-2.0
//! StandardButton — a dialog/action button whose label and semantic style
//! follow a [`StandardButtonKind`] (matching Slint's `StandardButton`).

extern crate alloc;
use alloc::vec::Vec;

use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx};
use crate::layout::{Constraints, Point, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;
use crate::widgets::{Button, ButtonVariant};

/// Semantic role of a [`StandardButton`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum StandardButtonKind {
    /// Accept / confirm ("OK").
    #[default]
    Ok,
    /// Dismiss without applying ("Cancel").
    Cancel,
    /// Apply changes without closing ("Apply").
    Apply,
    /// Close a panel or dialog ("Close").
    Close,
    /// Restore default values ("Reset").
    Reset,
    /// Open contextual help ("Help").
    Help,
    /// Affirmative confirmation ("Yes").
    Yes,
    /// Negative confirmation ("No").
    No,
    /// Abort an operation ("Abort").
    Abort,
    /// Retry a failed operation ("Retry").
    Retry,
    /// Ignore a warning or failure ("Ignore").
    Ignore,
}

impl StandardButtonKind {
    /// Standard display label for this kind.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Ok => "OK",
            Self::Cancel => "Cancel",
            Self::Apply => "Apply",
            Self::Close => "Close",
            Self::Reset => "Reset",
            Self::Help => "Help",
            Self::Yes => "Yes",
            Self::No => "No",
            Self::Abort => "Abort",
            Self::Retry => "Retry",
            Self::Ignore => "Ignore",
        }
    }

    /// Default [`ButtonVariant`] matching the semantic prominence of this kind.
    pub const fn default_variant(self) -> ButtonVariant {
        match self {
            Self::Ok | Self::Yes | Self::Apply | Self::Retry => ButtonVariant::Primary,
            Self::Abort => ButtonVariant::Danger,
            Self::Cancel | Self::Close | Self::Reset | Self::Help | Self::No | Self::Ignore => {
                ButtonVariant::Default
            }
        }
    }
}

/// Pre-configured button whose label and prominence come from a
/// [`StandardButtonKind`].
pub struct StandardButton {
    inner: Button,
}

impl StandardButton {
    /// A standard button of `kind`.
    pub fn new(kind: StandardButtonKind) -> Self {
        Self {
            inner: Button::new(kind.label()).variant(kind.default_variant()),
        }
    }

    /// What a completed click does, replacing any earlier action.
    pub fn on_clicked(mut self, f: impl Fn() + 'static) -> Self {
        self.inner = self.inner.on_clicked(f);
        self
    }

    /// Like [`on_clicked`](Self::on_clicked), also receiving the event context
    /// and bounds.
    pub fn on_clicked_cx(mut self, f: impl Fn(&EventCx<'_>, Rect) + 'static) -> Self {
        self.inner = self.inner.on_clicked_cx(f);
        self
    }

    /// Let `handle.focus()` give this button the keyboard focus.
    pub fn focus_handle(mut self, handle: &crate::FocusHandle) -> Self {
        self.inner = self.inner.focus_handle(handle);
        self
    }
}

impl Node for StandardButton {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        self.inner.layout(constraints, cx)
    }

    fn bounds(&self) -> Rect {
        self.inner.bounds()
    }

    fn translate(&mut self, d: Point) -> bool {
        self.inner.translate(d)
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        self.inner.paint(cx);
    }

    fn control_kind(&self) -> crate::theme::ControlKind {
        self.inner.control_kind()
    }

    fn is_focusable(&self) -> bool {
        self.inner.is_focusable()
    }

    fn take_focus_request(&mut self) -> bool {
        self.inner.take_focus_request()
    }

    fn accessibility(&self, node: &mut crate::access::AccessNode) {
        self.inner.accessibility(node);
    }

    fn activate(&mut self, cx: &EventCx<'_>) -> bool {
        self.inner.activate(cx)
    }

    fn activate_mnemonic(&mut self, key: char, cx: &EventCx<'_>) -> bool {
        self.inner.activate_mnemonic(key, cx)
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        self.inner.event(event, cx)
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        self.inner.collect_dirty_handles(region)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{Theme, LIGHT_THEME};
    use crate::widgets::style::test_support::{fills, paint_node, text_color};

    #[test]
    fn standard_button_uses_kind_label_and_variant() {
        let mut ok = StandardButton::new(StandardButtonKind::Ok);
        let buf = paint_node(&mut ok, &LIGHT_THEME);
        assert_eq!(fills(&buf)[0].1, LIGHT_THEME.accent());
        assert!(text_color(&buf, "OK").is_some());

        let mut cancel = StandardButton::new(StandardButtonKind::Cancel);
        let buf = paint_node(&mut cancel, &LIGHT_THEME);
        assert_eq!(fills(&buf)[0].1, LIGHT_THEME.button_normal());
        assert!(text_color(&buf, "Cancel").is_some());
    }
}
