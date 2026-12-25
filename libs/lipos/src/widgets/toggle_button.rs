// SPDX-License-Identifier: MIT OR Apache-2.0
//! ToggleButton — checkable push button (Slint checkable button / GPUI Toggle).

extern crate alloc;
use alloc::{boxed::Box, string::String, vec::Vec};
use core::cell::Cell;

use lipos_raster::icons::LineIcon;

use crate::canvas::Paint;
use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx, KeyCode, MouseButton};
use crate::layout::{Constraints, Point, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;
use crate::value::Value;
use crate::widgets::icon_draw::paint_line_icon;
use crate::widgets::style;

const ICON_SIDE: f32 = 16.0;
const ICON_GAP: f32 = 6.0;

/// A button that stays toggled on or off when clicked or activated.
pub struct ToggleButton {
    focus: Option<crate::FocusHandle>,
    checked: Value<bool>,
    label: Value<String>,
    icon: Option<LineIcon>,
    on_toggle: Option<Box<dyn Fn(bool)>>,
    hovered: bool,
    pressed: bool,
    bounds: Cell<Rect>,
}

impl ToggleButton {
    /// A toggle button bound to `checked` and showing `label`.
    pub fn new(checked: impl Into<Value<bool>>, label: impl Into<Value<String>>) -> Self {
        Self {
            focus: None,
            checked: checked.into(),
            label: label.into(),
            icon: None,
            on_toggle: None,
            hovered: false,
            pressed: false,
            bounds: Cell::new(Rect::ZERO),
        }
    }

    /// Optional [`LineIcon`] drawn before the label.
    pub fn icon(mut self, icon: LineIcon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Callback fired with the new checked state after every toggle.
    pub fn on_toggled(mut self, f: impl Fn(bool) + 'static) -> Self {
        self.on_toggle = Some(Box::new(f));
        self
    }

    /// Let `handle.focus()` give this button the keyboard focus.
    pub fn focus_handle(mut self, handle: &crate::FocusHandle) -> Self {
        self.focus = Some(handle.clone());
        self
    }

    fn toggle(&self) {
        let next = !*self.checked.get();
        self.checked.set(next);
        if let Some(cb) = &self.on_toggle {
            cb(next);
        }
    }
}

impl Node for ToggleButton {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let m = cx.theme.metrics();
        let label = self.label.get();
        let text_w = cx.font.measure(&label);
        let icon_w = match self.icon {
            Some(_) if label.is_empty() => ICON_SIDE,
            Some(_) => ICON_SIDE + ICON_GAP,
            None => 0.0,
        };
        let content_h =
            cx.font
                .line_height()
                .max(if self.icon.is_some() { ICON_SIDE } else { 0.0 });
        let desired = Size::new(
            icon_w + text_w + m.control_pad_x * 2.0,
            (content_h + m.control_pad_y * 2.0).max(m.control_min_height),
        );
        let size = constraints.constrain(desired);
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
        let b = self.bounds.get();
        let theme = cx.theme;
        let checked = *self.checked.get();
        let fg = if checked {
            let accent = theme.accent();
            let layer = theme.state_layer();
            let fill = if self.pressed {
                style::tint(theme, accent, layer.pressed)
            } else if self.hovered {
                style::tint(theme, accent, layer.hover)
            } else {
                accent
            };
            cx.canvas
                .fill_round_rect(b, theme.shape().control(), &Paint::from(fill));
            style::text_on(theme, accent)
        } else {
            theme.look().button(cx, b, self.hovered, self.pressed)
        };

        let label = self.label.get();
        let has_text = !label.is_empty();
        let text_w = cx.measure(&label);
        let total_w = match self.icon {
            Some(_) if has_text => ICON_SIDE + ICON_GAP + text_w,
            Some(_) => ICON_SIDE,
            None => text_w,
        };
        let start_x = b.x + (b.w - total_w) * 0.5;
        let text_x = if let Some(icon) = self.icon {
            let ir = Rect::new(start_x, b.y + (b.h - ICON_SIDE) * 0.5, ICON_SIDE, ICON_SIDE);
            paint_line_icon(cx.canvas, icon, ir, fg);
            start_x + ICON_SIDE + ICON_GAP
        } else {
            start_x
        };
        if has_text {
            let y = b.y + (b.h - cx.line_height()) * 0.5;
            cx.draw_text(Point::new(text_x, y), &label, fg);
        }
    }

    fn control_kind(&self) -> crate::theme::ControlKind {
        crate::theme::ControlKind::Button
    }

    fn is_focusable(&self) -> bool {
        true
    }

    fn take_focus_request(&mut self) -> bool {
        self.focus.as_ref().is_some_and(crate::FocusHandle::take)
    }

    fn accessibility(&self, node: &mut crate::access::AccessNode) {
        node.role = Some(crate::access::AccessRole::Button);
        node.label.clone_from(&self.label.get());
        node.checked = Some(*self.checked.get());
        node.clickable = true;
    }

    fn activate(&mut self, _cx: &EventCx<'_>) -> bool {
        self.toggle();
        true
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        let b = self.bounds.get();
        let before = (self.hovered, self.pressed);
        let consumed = match event {
            Event::MouseMove { pos } => {
                self.hovered = b.contains(*pos);
                false
            }
            Event::MousePress {
                pos,
                button: MouseButton::Left,
            } if b.contains(*pos) => {
                self.pressed = true;
                true
            }
            Event::MouseRelease {
                pos,
                button: MouseButton::Left,
            } => {
                let was = self.pressed;
                self.pressed = false;
                if was && b.contains(*pos) {
                    self.toggle();
                    true
                } else {
                    false
                }
            }
            Event::TouchBegin { pos, .. } if b.contains(*pos) => {
                self.pressed = true;
                true
            }
            Event::TouchEnd { pos, .. } => {
                let was = self.pressed;
                self.pressed = false;
                if was && b.contains(*pos) {
                    self.toggle();
                    true
                } else {
                    false
                }
            }
            Event::TouchCancel { .. } | Event::Blur => {
                self.pressed = false;
                false
            }
            Event::KeyPress {
                key: KeyCode::Space,
                ..
            } => {
                self.toggle();
                true
            }
            _ => false,
        };
        if before != (self.hovered, self.pressed) {
            cx.repaint(b);
        }
        consumed
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let mut handles = self
            .focus
            .as_ref()
            .map_or_else(Vec::new, |f| f.watch(&region));
        let b = self.bounds.get();
        let r2 = region.clone();
        handles.push(self.checked.subscribe(move || region.borrow_mut().mark(b)));
        handles.push(
            self.label
                .subscribe(move || r2.borrow_mut().request_layout()),
        );
        handles
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::node::send;
    use crate::signal::Signal;
    use crate::theme::{Theme, LIGHT_THEME};
    use crate::widgets::style::test_support::{fills, paint_node};

    #[test]
    fn toggle_button_flips_signal_and_paints_accent_when_checked() {
        let on = Signal::new(false);
        let mut btn = ToggleButton::new(&on, "Bold").icon(LineIcon::Code);
        paint_node(&mut btn, &LIGHT_THEME);
        let b = btn.bounds();
        let pos = Point::new(b.x + 4.0, b.y + 4.0);
        assert!(send(
            &mut btn,
            &Event::MousePress {
                pos,
                button: MouseButton::Left,
            }
        ));
        assert!(send(
            &mut btn,
            &Event::MouseRelease {
                pos,
                button: MouseButton::Left,
            }
        ));
        assert!(*on.get());
        let buf = paint_node(&mut btn, &LIGHT_THEME);
        assert_eq!(fills(&buf)[0].1, LIGHT_THEME.accent());
    }
}
