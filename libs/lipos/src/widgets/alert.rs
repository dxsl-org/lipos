// SPDX-License-Identifier: MIT OR Apache-2.0
//! Alert — inline status callout / banner box with optional title and close button.

extern crate alloc;
use alloc::{boxed::Box, string::String, vec::Vec};
use core::cell::Cell;

use crate::canvas::{Color, Paint, Radii};
use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx, MouseButton};
use crate::layout::{Constraints, Length, Point, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;
use crate::text::{FontWeight, TextStyle};
use crate::theme::Theme;
use crate::value::Value;
use crate::widgets::icon_draw::paint_close_x;

/// Semantic severity of an [`Alert`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum AlertKind {
    /// Informational notice (`badge_attention`).
    #[default]
    Info,
    /// Success confirmation (`badge_success`).
    Success,
    /// Warning / caution (`badge_dirty`).
    Warning,
    /// Error / failure (`badge_error`).
    Error,
}

impl AlertKind {
    fn color(self, theme: &dyn Theme) -> Color {
        match self {
            Self::Info => theme.badge_attention(),
            Self::Success => theme.badge_success(),
            Self::Warning => theme.badge_dirty(),
            Self::Error => theme.badge_error(),
        }
    }

    fn glyph(self) -> &'static str {
        match self {
            Self::Info => "i",
            Self::Success => "✓",
            Self::Warning => "!",
            Self::Error => "×",
        }
    }
}

const PAD: f32 = 12.0;
const STRIPE_W: f32 = 4.0;
const ICON_D: f32 = 18.0;
const CLOSE_D: f32 = 20.0;

/// Inline callout banner displaying a status message, optional title, and
/// optional close button.
pub struct Alert {
    title: Value<String>,
    message: Value<String>,
    kind: AlertKind,
    closable: bool,
    dismissed: Cell<bool>,
    on_dismiss: Option<Box<dyn Fn()>>,
    width: Length,
    close_hovered: bool,
    bounds: Cell<Rect>,
}

impl Alert {
    /// An info alert displaying `message`.
    pub fn new(message: impl Into<Value<String>>) -> Self {
        Self {
            title: Value::constant(String::new()),
            message: message.into(),
            kind: AlertKind::Info,
            closable: false,
            dismissed: Cell::new(false),
            on_dismiss: None,
            width: Length::Fill,
            close_hovered: false,
            bounds: Cell::new(Rect::ZERO),
        }
    }

    /// Optional heading displayed above the message.
    pub fn title(mut self, title: impl Into<Value<String>>) -> Self {
        self.title = title.into();
        self
    }

    /// Severity tone (default: [`AlertKind::Info`]).
    pub fn kind(mut self, kind: AlertKind) -> Self {
        self.kind = kind;
        self
    }

    /// Show a close button that collapses the alert and fires [`on_dismissed`](Self::on_dismissed).
    pub fn closable(mut self) -> Self {
        self.closable = true;
        self
    }

    /// Callback fired when the user dismisses the alert.
    pub fn on_dismissed(mut self, f: impl Fn() + 'static) -> Self {
        self.on_dismiss = Some(Box::new(f));
        self
    }

    /// Width of the alert box (default: [`Length::Fill`]).
    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    fn close_rect(&self) -> Option<Rect> {
        if !self.closable || self.dismissed.get() {
            return None;
        }
        let b = self.bounds.get();
        Some(Rect::new(
            b.x + b.w - PAD - CLOSE_D,
            b.y + PAD * 0.75,
            CLOSE_D,
            CLOSE_D,
        ))
    }

    fn title_style() -> TextStyle {
        TextStyle {
            weight: FontWeight::SemiBold,
            ..TextStyle::default()
        }
    }

    fn body_style() -> TextStyle {
        TextStyle {
            size: Some(13.0),
            ..TextStyle::default()
        }
    }
}

impl Node for Alert {
    fn is_collapsed(&self) -> bool {
        self.dismissed.get()
    }

    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        if self.dismissed.get() {
            self.bounds
                .set(Rect::from_origin_size(constraints.origin, Size::ZERO));
            return Size::ZERO;
        }
        let max_w = if constraints.max.w.is_finite() {
            constraints.max.w
        } else {
            360.0
        };
        let w = self.width.resolve(max_w, max_w.min(360.0));
        let left_inset = STRIPE_W + PAD + ICON_D + 10.0;
        let right_inset = PAD + if self.closable { CLOSE_D + 6.0 } else { 0.0 };
        let text_w = (w - left_inset - right_inset).max(40.0);

        let title = self.title.get();
        let message = self.message.get();
        let mut content_h = 0.0f32;
        if !title.is_empty() {
            let ts = Self::title_style();
            let o = cx.font.options(&ts);
            content_h += cx.font.fonts().line_height(o.font, o.px);
            if !message.is_empty() {
                content_h += 4.0;
            }
        }
        if !message.is_empty() {
            let bs = Self::body_style();
            let mut o = cx.font.options(&bs);
            o.max_width = text_w;
            o.wrap = true;
            let layout = cx.font.fonts().layout(&message, &o);
            content_h += layout.height.max(layout.line_height);
        }
        let h = (content_h.max(ICON_D) + PAD * 2.0).max(42.0);
        let size = constraints.constrain(Size::new(w, h));
        self.bounds
            .set(Rect::from_origin_size(constraints.origin, size));
        size
    }

    fn bounds(&self) -> Rect {
        self.bounds.get()
    }

    fn translate(&mut self, d: Point) -> bool {
        self.bounds.set(self.bounds.get().offset(d.x, d.y));
        true
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        if self.dismissed.get() {
            return;
        }
        let b = self.bounds.get();
        let theme = cx.theme;
        let tone = self.kind.color(theme);
        let radii = theme.shape().panel();
        let bg = Color::blend_over(tone.with_alpha(26), theme.surface());
        cx.canvas.fill_round_rect(b, radii, &Paint::from(bg));
        cx.canvas
            .stroke_round_rect(b, radii, 1.0, &Paint::from(tone.with_alpha(120)));

        let stripe = Rect::new(b.x + 2.0, b.y + 4.0, STRIPE_W, (b.h - 8.0).max(0.0));
        cx.canvas
            .fill_round_rect(stripe, Radii::all(2.0), &Paint::from(tone));

        // Status icon badge
        let icon_rect = Rect::new(b.x + STRIPE_W + PAD, b.y + PAD, ICON_D, ICON_D);
        cx.canvas
            .fill_round_rect(icon_rect, Radii::all(ICON_D * 0.5), &Paint::from(tone));
        let glyph_style = TextStyle {
            size: Some(12.0),
            weight: FontWeight::Bold,
            ..TextStyle::default()
        };
        let go = cx.font.options(&glyph_style);
        let grun = cx.font.fonts().shape(self.kind.glyph(), go.font, go.px);
        cx.draw_run(
            Point::new(
                icon_rect.x + (icon_rect.w - grun.width) * 0.5,
                icon_rect.y + (icon_rect.h - grun.line_height) * 0.5,
            ),
            &grun,
            crate::widgets::style::text_on(theme, tone),
        );

        let left_inset = STRIPE_W + PAD + ICON_D + 10.0;
        let right_inset = PAD + if self.closable { CLOSE_D + 6.0 } else { 0.0 };
        let text_x = b.x + left_inset;
        let text_w = (b.w - left_inset - right_inset).max(40.0);
        let mut y = b.y + PAD;

        let title = self.title.get();
        if !title.is_empty() {
            let ts = Self::title_style();
            let o = cx.font.options(&ts);
            let run = cx.font.fonts().shape(&title, o.font, o.px);
            cx.draw_run(Point::new(text_x, y), &run, theme.text_primary());
            y += run.line_height + 4.0;
        }
        let message = self.message.get();
        if !message.is_empty() {
            let bs = Self::body_style();
            let mut o = cx.font.options(&bs);
            o.max_width = text_w;
            o.wrap = true;
            let layout = cx.font.fonts().layout(&message, &o);
            let fg = if title.is_empty() {
                theme.text_primary()
            } else {
                theme.text_secondary()
            };
            for line in &layout.lines {
                cx.draw_run(Point::new(text_x, y), &line.run, fg);
                y += layout.line_height;
            }
        }

        if let Some(cr) = self.close_rect() {
            if self.close_hovered {
                cx.canvas.fill_round_rect(
                    cr,
                    Radii::all(4.0),
                    &Paint::from(theme.text_primary().with_alpha(28)),
                );
            }
            paint_close_x(cx.canvas, cr, theme.text_secondary());
        }
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        let Some(cr) = self.close_rect() else {
            return false;
        };
        match event {
            Event::MouseMove { pos } => {
                let h = cr.contains(*pos);
                if h != self.close_hovered {
                    self.close_hovered = h;
                    cx.repaint(cr);
                }
                false
            }
            Event::MousePress {
                pos,
                button: MouseButton::Left,
            }
            | Event::TouchBegin { pos, .. }
                if cr.contains(*pos) =>
            {
                self.dismissed.set(true);
                cx.relayout();
                if let Some(cb) = &self.on_dismiss {
                    cb();
                }
                true
            }
            Event::Blur => {
                self.close_hovered = false;
                false
            }
            _ => false,
        }
    }

    fn accessibility(&self, node: &mut crate::access::AccessNode) {
        if self.dismissed.get() {
            return;
        }
        node.role = Some(crate::access::AccessRole::Group);
        let title = self.title.get();
        let message = self.message.get();
        if title.is_empty() {
            node.label.clone_from(&message);
        } else {
            node.label.clone_from(&title);
            node.description.clone_from(&message);
        }
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let r2 = region.clone();
        alloc::vec![
            self.title
                .subscribe(move || region.borrow_mut().request_layout()),
            self.message
                .subscribe(move || r2.borrow_mut().request_layout()),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::node::send;
    use crate::theme::{Theme, LIGHT_THEME};
    use crate::widgets::style::test_support::{paint_node, text_color};
    use alloc::rc::Rc;

    #[test]
    fn alert_paints_and_dismisses_when_closable() {
        let dismissed = Rc::new(Cell::new(false));
        let d = dismissed.clone();
        let mut alert = Alert::new("Disk almost full")
            .title("Storage")
            .kind(AlertKind::Warning)
            .closable()
            .on_dismissed(move || d.set(true));
        let buf = paint_node(&mut alert, &LIGHT_THEME);
        assert_eq!(
            text_color(&buf, "Storage"),
            Some(LIGHT_THEME.text_primary())
        );
        assert!(!alert.is_collapsed());
        let cr = alert.close_rect().unwrap();
        assert!(send(
            &mut alert,
            &Event::MousePress {
                pos: Point::new(cr.x + 4.0, cr.y + 4.0),
                button: MouseButton::Left,
            }
        ));
        assert!(dismissed.get());
        assert!(alert.is_collapsed());
    }
}
