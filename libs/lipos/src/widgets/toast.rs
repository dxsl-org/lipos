// SPDX-License-Identifier: MIT OR Apache-2.0
//! Toast notification widget — transient, auto-dismiss, non-blocking overlay.
//!
//! Toasts are positioned at the bottom-center of the screen. Auto-dismiss is
//! driven by `ToastEntry::elapsed_ms`, which is incremented by `App::tick_with_dt`.
//! Set `duration_ms = 0` for a toast that stays until the [`ToastId`]
//! `show_toast` returned is dismissed.

extern crate alloc;
use crate::canvas::{Paint, Radii};
use alloc::string::String;
use core::cell::Cell;

use crate::canvas::Color;
use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx};
use crate::layout::{Constraints, Point, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;
use crate::theme::Elevation;
use crate::theme::Theme;

/// Severity stripe: a small pill inset from the left edge, clear of the
/// panel's rounded corners.
const STRIPE_W: f32 = 3.0;
const STRIPE_INSET: f32 = 4.0;

// ─── ToastKind ───────────────────────────────────────────────────────────────

/// Semantic category of a toast — controls the severity stripe colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ToastKind {
    /// Neutral information; `badge_attention` stripe.
    Info,
    /// Completed action; `badge_success` stripe.
    Success,
    /// Needs attention; `badge_dirty` stripe.
    Warning,
    /// Failure; `badge_error` stripe.
    Error,
}

// ─── ToastConfig ─────────────────────────────────────────────────────────────

/// Parameters for a transient toast notification.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ToastConfig {
    /// Text shown in the toast.
    pub message: String,
    /// Severity, selecting the stripe colour.
    pub kind: ToastKind,
    /// Auto-dismiss after this many milliseconds. `0` = manual dismiss only.
    pub duration_ms: u32,
}

impl ToastConfig {
    /// A toast showing `message` with the given severity (`duration_ms: 3000`).
    pub fn new(message: impl Into<String>, kind: ToastKind) -> Self {
        Self {
            message: message.into(),
            kind,
            duration_ms: 3000,
        }
    }

    /// An informational toast (`ToastKind::Info`, 3000 ms).
    pub fn info(message: impl Into<String>) -> Self {
        Self::new(message, ToastKind::Info)
    }

    /// A success toast (`ToastKind::Success`, 3000 ms).
    pub fn success(message: impl Into<String>) -> Self {
        Self::new(message, ToastKind::Success)
    }

    /// A warning toast (`ToastKind::Warning`, 3000 ms).
    pub fn warning(message: impl Into<String>) -> Self {
        Self::new(message, ToastKind::Warning)
    }

    /// An error toast (`ToastKind::Error`, 3000 ms).
    pub fn error(message: impl Into<String>) -> Self {
        Self::new(message, ToastKind::Error)
    }

    /// Override auto-dismiss duration in milliseconds (`0` = manual dismiss only).
    pub fn duration_ms(mut self, duration_ms: u32) -> Self {
        self.duration_ms = duration_ms;
        self
    }
}

// ─── ToastId ─────────────────────────────────────────────────────────────────

/// Names one shown toast, to dismiss it early (`App::dismiss_toast`,
/// `EventCx::dismiss_toast`). Ids are unique in the process, so one never
/// names a later toast after its own is gone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ToastId(u64);

impl ToastId {
    pub(crate) fn next() -> Self {
        use core::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

// ─── ToastEntry ──────────────────────────────────────────────────────────────

/// Live toast tracked by `App` — wraps the config with timer state and a
/// pre-built widget so `paint()` does not need to allocate each frame.
pub(crate) struct ToastEntry {
    pub(crate) id: ToastId,
    pub(crate) config: ToastConfig,
    pub(crate) elapsed_ms: u32,
    /// Pre-built widget. Laid out every frame by `App` in Path A.
    pub(crate) widget: Toast,
}

// ─── Toast ───────────────────────────────────────────────────────────────────

/// Rendered toast overlay widget.
///
/// Positioned at the bottom-center of the screen constraints. The widget is
/// non-interactive: all events pass through.
pub struct Toast {
    message: String,
    kind: ToastKind,
    bounds: Cell<Rect>,
}

impl Toast {
    /// Construct from a `ToastConfig`.
    pub fn new(config: &ToastConfig) -> Self {
        Self {
            message: config.message.clone(),
            kind: config.kind,
            bounds: Cell::new(Rect::ZERO),
        }
    }

    /// Severity stripe colour from the theme's status tokens.
    fn severity_color(&self, theme: &dyn Theme) -> Color {
        match self.kind {
            ToastKind::Info => theme.badge_attention(),
            ToastKind::Success => theme.badge_success(),
            ToastKind::Warning => theme.badge_dirty(),
            ToastKind::Error => theme.badge_error(),
        }
    }
}

impl Node for Toast {
    fn layout(&mut self, constraints: Constraints, _cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let w = constraints.max.w.min(400.0);
        let h = 44.0f32;
        // Centre horizontally; sit 16 px above the bottom edge.
        let x = constraints.origin.x + (constraints.max.w - w) / 2.0;
        let y = constraints.origin.y + constraints.max.h - h - 16.0;
        self.bounds.set(Rect { x, y, w, h });
        Size::new(w, h)
    }

    fn bounds(&self) -> Rect {
        self.bounds.get()
    }

    fn paint_overflow(&self) -> f32 {
        36.0
    }

    fn accessibility(&self, node: &mut crate::access::AccessNode) {
        node.role = Some(crate::access::AccessRole::Label);
        node.label.clone_from(&self.message);
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let b = self.bounds.get();
        let theme = cx.theme;
        let shape = theme.shape();
        crate::theme::draw_elevation(cx, Elevation::Popup, b, shape.panel());
        cx.canvas
            .fill_round_rect(b, shape.panel(), &Paint::from(theme.surface()));
        let corner = shape.panel_radius;
        let stripe = Rect {
            x: b.x + STRIPE_INSET,
            y: b.y + corner,
            w: STRIPE_W,
            h: (b.h - corner * 2.0).max(0.0),
        };
        cx.canvas.fill_round_rect(
            stripe,
            Radii::all((STRIPE_W as u32 / 2) as f32),
            &Paint::from(self.severity_color(theme)),
        );
        cx.canvas.stroke_round_rect(
            b,
            shape.panel(),
            shape.border_width,
            &Paint::from(theme.border()),
        );
        let text_clip = Rect::new(b.x + 12.0, b.y, (b.w - 24.0).max(0.0), b.h);
        cx.canvas.push_clip(text_clip, Radii::ZERO);
        let text_y = b.y + (b.h - cx.line_height()) * 0.5;
        cx.draw_text(
            Point::new(b.x + 12.0, text_y),
            &self.message,
            theme.text_primary(),
        );
        cx.canvas.pop_clip();
    }

    /// Toasts are non-interactive — never consume events.
    fn event(&mut self, _event: &Event, _cx: &EventCx<'_>) -> bool {
        false
    }

    fn collect_dirty_handles(
        &mut self,
        _region: DirtyRegion,
    ) -> alloc::vec::Vec<SubscriptionHandle> {
        alloc::vec::Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::{Toast, ToastConfig, ToastKind};

    use crate::theme::{Theme, DARK_THEME, LIGHT_THEME};
    use crate::widgets::style::test_support::{fills, paint_node, strokes, text_color};

    #[test]
    fn panel_text_and_severity_use_theme_tokens() {
        for theme in [&LIGHT_THEME as &dyn Theme, &DARK_THEME] {
            for (kind, severity) in [
                (ToastKind::Info, theme.badge_attention()),
                (ToastKind::Success, theme.badge_success()),
                (ToastKind::Warning, theme.badge_dirty()),
                (ToastKind::Error, theme.badge_error()),
            ] {
                let mut toast = Toast::new(&ToastConfig {
                    message: "Saved".into(),
                    kind,
                    duration_ms: 0,
                });
                let buf = paint_node(&mut toast, theme);
                let painted = fills(&buf);
                assert_eq!(painted[0].1, theme.surface());
                assert_eq!(painted[1].1, severity);
                assert_eq!(strokes(&buf), [theme.border()]);
                assert_eq!(text_color(&buf, "Saved"), Some(theme.text_primary()));
            }
        }
    }
}
