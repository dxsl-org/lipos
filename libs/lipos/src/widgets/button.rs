// SPDX-License-Identifier: MIT OR Apache-2.0
//! Button: a clickable label whose action runs on a click, Enter, its access
//! key or an assistive technology's click.

extern crate alloc;
use alloc::{boxed::Box, string::String};

use lipos_raster::icons::LineIcon;

use crate::canvas::Paint;
use crate::event::{Event, EventCx, MouseButton};
use crate::layout::{Constraints, Point, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::text::{FontWeight, TextStyle};
use crate::value::Value;
use crate::widgets::icon_draw::paint_line_icon;
use crate::widgets::{mnemonic, style};

/// Visual prominence of a [`Button`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum ButtonVariant {
    /// Standard themed button chrome drawn by the active [`Look`](crate::theme::Look).
    #[default]
    Default,
    /// Accent-filled primary call to action.
    Primary,
    /// Bordered button with a transparent fill at rest.
    Outline,
    /// Borderless / flat button showing a subtle state layer on hover and press.
    Ghost,
    /// Destructive action filled with the theme's error token.
    Danger,
}

/// Icon side length inside a button.
const ICON_SIDE: f32 = 16.0;
/// Space between a button's icon and its label text.
const ICON_GAP: f32 = 6.0;

/// What a button does: given the event context and the button's bounds.
type Action = Box<dyn Fn(&EventCx<'_>, Rect)>;

/// Clickable button.
///
/// Its action runs synchronously, while the input is handled: on a completed
/// left click or tap (press and release on the button), Enter while it has
/// the focus, its access key, or an assistive technology's click.
pub struct Button {
    focus: Option<crate::FocusHandle>,
    pub(crate) label: Value<String>,
    action: Action,
    style: TextStyle,
    variant: ButtonVariant,
    icon: Option<LineIcon>,
    hovered: bool,
    pressed: bool,
    bounds: Rect,
}

impl Button {
    /// A button showing `label` (a constant or a signal to follow); [`on_clicked`](Self::on_clicked) sets what a
    /// click does.
    pub fn new(label: impl Into<Value<String>>) -> Self {
        Self {
            focus: None,
            label: label.into(),
            action: Box::new(|_, _| {}),
            style: TextStyle::default(),
            variant: ButtonVariant::Default,
            icon: None,
            hovered: false,
            pressed: false,
            bounds: Rect::ZERO,
        }
    }

    /// What a completed click does, replacing any earlier action.
    pub fn on_clicked(mut self, f: impl Fn() + 'static) -> Self {
        self.action = Box::new(move |_, _| f());
        self
    }

    /// [`on_clicked`](Self::on_clicked) with the event context and the
    /// button's bounds: for an action that opens a modal
    /// ([`EventCx::push_modal`]), a popup beside the button
    /// ([`EventCx::push_popup_at`]), a toast, or uses the clipboard
    /// ([`EventCx::platform`]). The bounds are where the button is laid
    /// out: window coordinates, except inside a
    /// [`Transform`](crate::widgets::Transform), which moves only the
    /// drawing. Replaces any earlier action.
    pub fn on_clicked_cx(mut self, f: impl Fn(&EventCx<'_>, Rect) + 'static) -> Self {
        self.action = Box::new(f);
        self
    }

    /// Label size in pixels.
    pub fn font_size(mut self, px: f32) -> Self {
        self.style.size = Some(px);
        self
    }

    /// Label weight (the nearest face).
    pub fn font_weight(mut self, weight: FontWeight) -> Self {
        self.style.weight = weight;
        self
    }

    /// Visual style variant (default: [`ButtonVariant::Default`]).
    pub fn variant(mut self, variant: ButtonVariant) -> Self {
        self.variant = variant;
        self
    }

    /// Built-in [`LineIcon`] drawn before the button's label.
    pub fn icon(mut self, icon: LineIcon) -> Self {
        self.icon = Some(icon);
        self
    }
}

impl Button {
    /// Let `handle.focus()` give this widget the keyboard focus.
    pub fn focus_handle(mut self, handle: &crate::FocusHandle) -> Self {
        self.focus = Some(handle.clone());
        self
    }
}

impl Node for Button {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let o = cx.font.options(&self.style);
        let m = cx.theme.metrics();
        let fonts = cx.font.fonts();
        let text = mnemonic::parse(&self.label.get()).text;
        let text_w = fonts
            .shape_spaced(&text, o.font, o.px, o.letter_spacing)
            .width;
        let icon_w = match self.icon {
            Some(_) if text.is_empty() => ICON_SIDE,
            Some(_) => ICON_SIDE + ICON_GAP,
            None => 0.0,
        };
        let content_h =
            fonts
                .line_height(o.font, o.px)
                .max(if self.icon.is_some() { ICON_SIDE } else { 0.0 });
        let desired = Size {
            w: icon_w + text_w + m.control_pad_x * 2.0,
            h: (content_h + m.control_pad_y * 2.0).max(m.control_min_height),
        };
        let size = constraints.constrain(desired);
        self.bounds = Rect::from_origin_size(constraints.origin, size);
        size
    }

    fn bounds(&self) -> Rect {
        self.bounds
    }

    fn translate(&mut self, d: crate::layout::Point) -> bool {
        self.bounds = self.bounds.offset(d.x, d.y);
        true
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let b = self.bounds;
        let theme = cx.theme;
        let text = match self.variant {
            ButtonVariant::Default => theme.look().button(cx, b, self.hovered, self.pressed),
            ButtonVariant::Primary => {
                let shape = theme.shape();
                let layer = theme.state_layer();
                let accent = theme.accent();
                let bg = if self.pressed {
                    style::tint(theme, accent, layer.pressed)
                } else if self.hovered {
                    style::tint(theme, accent, layer.hover)
                } else {
                    accent
                };
                cx.canvas
                    .fill_round_rect(b, shape.control(), &Paint::from(bg));
                style::text_on(theme, accent)
            }
            ButtonVariant::Outline => {
                let shape = theme.shape();
                let layer = theme.state_layer();
                if self.pressed {
                    let bg = style::tint(theme, theme.surface(), layer.pressed);
                    cx.canvas
                        .fill_round_rect(b, shape.control(), &Paint::from(bg));
                } else if self.hovered {
                    let bg = style::tint(theme, theme.surface(), layer.hover);
                    cx.canvas
                        .fill_round_rect(b, shape.control(), &Paint::from(bg));
                }
                cx.canvas.stroke_round_rect(
                    b,
                    shape.control(),
                    shape.border_width.max(1.0),
                    &Paint::from(theme.border()),
                );
                theme.text_primary()
            }
            ButtonVariant::Ghost => {
                let shape = theme.shape();
                let layer = theme.state_layer();
                if self.pressed {
                    let bg = style::tint(theme, theme.surface(), layer.pressed);
                    cx.canvas
                        .fill_round_rect(b, shape.control(), &Paint::from(bg));
                } else if self.hovered {
                    let bg = style::tint(theme, theme.surface(), layer.hover);
                    cx.canvas
                        .fill_round_rect(b, shape.control(), &Paint::from(bg));
                }
                theme.text_primary()
            }
            ButtonVariant::Danger => {
                let shape = theme.shape();
                let layer = theme.state_layer();
                let base = theme.badge_error();
                let bg = if self.pressed {
                    style::tint(theme, base, layer.pressed)
                } else if self.hovered {
                    style::tint(theme, base, layer.hover)
                } else {
                    base
                };
                cx.canvas
                    .fill_round_rect(b, shape.control(), &Paint::from(bg));
                style::text_on(theme, base)
            }
        };

        let o = cx.font.options(&self.style);
        let label = mnemonic::parse(&self.label.get());
        let fonts = cx.font.fonts();
        let run = fonts.shape_spaced(&label.text, o.font, o.px, o.letter_spacing);
        let has_text = !label.text.is_empty();
        let total_w = match self.icon {
            Some(_) if has_text => ICON_SIDE + ICON_GAP + run.width,
            Some(_) => ICON_SIDE,
            None => run.width,
        };
        let start_x = b.x + (b.w - total_w) * 0.5;
        let text_x = if let Some(icon) = self.icon {
            let icon_rect = Rect::new(start_x, b.y + (b.h - ICON_SIDE) * 0.5, ICON_SIDE, ICON_SIDE);
            paint_line_icon(cx.canvas, icon, icon_rect, text);
            start_x + ICON_SIDE + ICON_GAP
        } else {
            start_x
        };
        if has_text {
            let y = b.y + (b.h - run.line_height) * 0.5;
            let span = label
                .underline(|s| fonts.shape_spaced(s, o.font, o.px, o.letter_spacing).width)
                .filter(|_| cx.mnemonics_visible());
            cx.draw_run(Point::new(text_x, y), &run, text);
            if let Some(span) = span {
                let (a, b) = mnemonic::underline_at(Point::new(text_x, y), run.line_height, span);
                cx.canvas.draw_line(a, b, text);
            }
        }
    }

    fn control_kind(&self) -> crate::theme::ControlKind {
        crate::theme::ControlKind::Button
    }

    fn paint_overflow(&self) -> f32 {
        4.0
    }

    fn is_focusable(&self) -> bool {
        true
    }

    fn take_focus_request(&mut self) -> bool {
        self.focus.as_ref().is_some_and(crate::FocusHandle::take)
    }

    fn collect_dirty_handles(
        &mut self,
        region: crate::dirty::DirtyRegion,
    ) -> alloc::vec::Vec<crate::signal::SubscriptionHandle> {
        let mut handles = self
            .focus
            .as_ref()
            .map_or_else(alloc::vec::Vec::new, |f| f.watch(&region));
        // A new label may change the button's width: lay out again.
        let bounds = self.bounds.inflate(4.0);
        handles.push(self.label.subscribe(move || {
            let mut region = region.borrow_mut();
            region.mark(bounds);
            region.request_layout();
        }));
        handles
    }

    fn accessibility(&self, node: &mut crate::access::AccessNode) {
        node.role = Some(crate::access::AccessRole::Button);
        node.label = mnemonic::parse(&self.label.get()).text;
        node.clickable = true;
    }

    fn activate(&mut self, cx: &EventCx<'_>) -> bool {
        (self.action)(cx, self.bounds);
        true
    }

    /// `&Save` as a label: Alt+S clicks it.
    fn activate_mnemonic(&mut self, key: char, cx: &EventCx<'_>) -> bool {
        mnemonic::parse(&self.label.get()).key == Some(key) && self.activate(cx)
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        let before = (self.hovered, self.pressed);
        let consumed = match event {
            // Hover never consumes: the button the pointer left must see the move too.
            Event::MouseMove { pos } => {
                self.hovered = self.bounds.contains(*pos);
                false
            }
            Event::MousePress {
                pos,
                button: MouseButton::Left,
            } if self.bounds.contains(*pos) => {
                self.pressed = true;
                true
            }
            Event::MouseRelease {
                pos,
                button: MouseButton::Left,
            } => {
                let was_pressed = self.pressed;
                self.pressed = false;
                if was_pressed && self.bounds.contains(*pos) {
                    (self.action)(cx, self.bounds);
                    true
                } else {
                    false
                }
            }
            Event::TouchBegin { pos, .. } if self.bounds.contains(*pos) => {
                self.pressed = true;
                true
            }
            Event::TouchEnd { pos, .. } => {
                let was_pressed = self.pressed;
                self.pressed = false;
                if was_pressed && self.bounds.contains(*pos) {
                    (self.action)(cx, self.bounds);
                    true
                } else {
                    false
                }
            }
            Event::TouchCancel { .. } | Event::Blur => {
                self.pressed = false;
                false
            }
            _ => false,
        };
        if before != (self.hovered, self.pressed) {
            cx.repaint(self.bounds.inflate(4.0));
        }
        consumed
    }
}

#[cfg(test)]
#[path = "button_tests.rs"]
mod tests;
