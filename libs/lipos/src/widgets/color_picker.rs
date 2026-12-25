// SPDX-License-Identifier: MIT OR Apache-2.0
//! ColorPicker — color swatch control that opens an interactive 2D HSV + hue +
//! alpha + presets popup.

extern crate alloc;
use alloc::{boxed::Box, format, rc::Rc, string::String, vec::Vec};
use core::cell::{Cell, RefCell};

use crate::canvas::{Color, Paint, Radii};
use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx, KeyCode, MouseButton};
use crate::layout::{Constraints, Point, Rect, Size};
use crate::node::{IntoNode, Node};
use crate::popup::PopupHandle;
use crate::render_ctx::RenderCtx;
use crate::signal::{Signal, SubscriptionHandle};
use crate::value::Value;
use crate::widgets::icon_draw::paint_chevron;
use crate::widgets::PopupAnchor;

#[path = "color_popup.rs"]
mod popup;

type OnChanged = RefCell<Option<Box<dyn Fn(Color)>>>;

pub(super) struct Shared {
    pub(super) value: Value<Color>,
    pub(super) hue: Signal<f32>,
    pub(super) sat: Signal<f32>,
    pub(super) val: Signal<f32>,
    pub(super) show_hex: Cell<bool>,
    pub(super) show_alpha: Cell<bool>,
    pub(super) popup: PopupHandle,
    pub(super) on_changed: OnChanged,
}

impl Shared {
    pub(super) fn set_hsv(&self, h: f32, s: f32, v: f32, a: u8) {
        let h = h.clamp(0.0, 360.0);
        let s = s.clamp(0.0, 1.0);
        let v = v.clamp(0.0, 1.0);
        self.hue.set(h);
        self.sat.set(s);
        self.val.set(v);
        let (r, g, b) = hsv_to_rgb(h, s, v);
        let next = Color::rgba(r, g, b, a);
        if *self.value.get() != next {
            self.value.set(next);
            if let Some(cb) = &*self.on_changed.borrow() {
                cb(next);
            }
        }
    }

    fn sync_from_value(&self) {
        let c = *self.value.get();
        let (h, s, v) = rgb_to_hsv(c.r(), c.g(), c.b());
        self.hue.set(h);
        self.sat.set(s);
        self.val.set(v);
    }
}

pub(super) fn rgb_to_hsv(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let rf = f32::from(r) / 255.0;
    let gf = f32::from(g) / 255.0;
    let bf = f32::from(b) / 255.0;
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let delta = max - min;
    let h = if delta <= 1e-6 {
        0.0
    } else if (max - rf).abs() <= 1e-6 {
        60.0 * libm::fmodf((gf - bf) / delta + 6.0, 6.0)
    } else if (max - gf).abs() <= 1e-6 {
        60.0 * ((bf - rf) / delta + 2.0)
    } else {
        60.0 * ((rf - gf) / delta + 4.0)
    };
    let s = if max <= 1e-6 { 0.0 } else { delta / max };
    (h.clamp(0.0, 360.0), s.clamp(0.0, 1.0), max.clamp(0.0, 1.0))
}

pub(super) fn hsv_to_rgb(h: f32, s: f32, v: f32) -> (u8, u8, u8) {
    let h = libm::fmodf(h, 360.0);
    let h = if h < 0.0 { h + 360.0 } else { h };
    let c = v * s;
    let x = c * (1.0 - (libm::fmodf(h / 60.0, 2.0) - 1.0).abs());
    let m = v - c;
    let (rf, gf, bf) = if h < 60.0 {
        (c, x, 0.0)
    } else if h < 120.0 {
        (x, c, 0.0)
    } else if h < 180.0 {
        (0.0, c, x)
    } else if h < 240.0 {
        (0.0, x, c)
    } else if h < 300.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    (
        libm::roundf((rf + m).clamp(0.0, 1.0) * 255.0) as u8,
        libm::roundf((gf + m).clamp(0.0, 1.0) * 255.0) as u8,
        libm::roundf((bf + m).clamp(0.0, 1.0) * 255.0) as u8,
    )
}

/// The closed swatch trigger button inside [`ColorPicker`].
struct SwatchButton {
    shared: Rc<Shared>,
    focus: Option<crate::FocusHandle>,
    hovered: bool,
    bounds: Cell<Rect>,
}

impl Node for SwatchButton {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let m = cx.theme.metrics();
        let hex_w = if self.shared.show_hex.get() {
            let sample = if self.shared.show_alpha.get() {
                "#FFFFFFFF"
            } else {
                "#FFFFFF"
            };
            cx.font.measure(sample) + 8.0
        } else {
            0.0
        };
        let w = m.control_pad_x * 2.0 + 18.0 + hex_w + 18.0;
        let h = (cx.font.line_height() + m.control_pad_y * 2.0).max(m.control_min_height);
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
        let b = self.bounds.get();
        let theme = cx.theme;
        let m = theme.metrics();
        let fg = theme.look().button(cx, b, self.hovered, false);
        let c = *self.shared.value.get();
        let sw = 18.0;
        let swatch = Rect::new(b.x + m.control_pad_x, b.y + (b.h - sw) * 0.5, sw, sw);
        cx.canvas
            .fill_round_rect(swatch, Radii::all(4.0), &Paint::from(Color::WHITE));
        cx.canvas
            .fill_round_rect(swatch, Radii::all(4.0), &Paint::from(c));
        cx.canvas
            .stroke_round_rect(swatch, Radii::all(4.0), 1.0, &Paint::from(theme.border()));

        if self.shared.show_hex.get() {
            let hex = if self.shared.show_alpha.get() {
                format!("#{:02X}{:02X}{:02X}{:02X}", c.r(), c.g(), c.b(), c.a())
            } else {
                format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b())
            };
            let ty = b.y + (b.h - cx.line_height()) * 0.5;
            cx.draw_text(Point::new(swatch.x + sw + 8.0, ty), &hex, fg);
        }

        let chev = Rect::new(
            b.x + b.w - m.control_pad_x - 12.0,
            b.y + (b.h - 12.0) * 0.5,
            12.0,
            12.0,
        );
        paint_chevron(cx.canvas, chev, self.shared.popup.is_open(), fg);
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
        let c = *self.shared.value.get();
        node.role = Some(crate::access::AccessRole::Button);
        node.label = String::from("Color");
        node.value = Some(format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b()));
        node.expanded = Some(self.shared.popup.is_open());
        node.clickable = true;
    }

    fn activate(&mut self, _cx: &EventCx<'_>) -> bool {
        if self.shared.popup.is_open() {
            self.shared.popup.close();
        } else {
            self.shared.sync_from_value();
            self.shared.popup.show();
        }
        true
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        let b = self.bounds.get();
        match event {
            Event::MouseMove { pos } => {
                let h = b.contains(*pos);
                if h != self.hovered {
                    self.hovered = h;
                    cx.repaint(b);
                }
                false
            }
            Event::MousePress {
                pos,
                button: MouseButton::Left,
            }
            | Event::TouchBegin { pos, .. }
                if b.contains(*pos) =>
            {
                if self.shared.popup.is_open() {
                    self.shared.popup.close();
                } else {
                    self.shared.sync_from_value();
                    self.shared.popup.show();
                }
                true
            }
            Event::KeyPress { key, modifiers } => {
                if !self.shared.popup.is_open() {
                    if matches!(key, KeyCode::Space | KeyCode::Enter | KeyCode::Down) {
                        self.shared.sync_from_value();
                        self.shared.popup.show();
                        return true;
                    }
                    return false;
                }
                let a = self.shared.value.get().a();
                let (h, s, v) = (
                    *self.shared.hue.get(),
                    *self.shared.sat.get(),
                    *self.shared.val.get(),
                );
                match key {
                    KeyCode::Left if modifiers.shift => {
                        let nh = libm::fmodf(h - 10.0 + 360.0, 360.0);
                        self.shared.set_hsv(nh, s, v, a)
                    }
                    KeyCode::Right if modifiers.shift => {
                        let nh = libm::fmodf(h + 10.0, 360.0);
                        self.shared.set_hsv(nh, s, v, a)
                    }
                    KeyCode::Left => self.shared.set_hsv(h, s - 0.05, v, a),
                    KeyCode::Right => self.shared.set_hsv(h, s + 0.05, v, a),
                    KeyCode::Up => self.shared.set_hsv(h, s, v + 0.05, a),
                    KeyCode::Down => self.shared.set_hsv(h, s, v - 0.05, a),
                    KeyCode::Escape => self.shared.popup.close(),
                    _ => return false,
                }
                true
            }
            Event::Blur => {
                self.hovered = false;
                false
            }
            _ => false,
        }
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let mut handles = self
            .focus
            .as_ref()
            .map_or_else(Vec::new, |f| f.watch(&region));
        let b = self.bounds.get();
        handles.push(
            self.shared
                .value
                .subscribe(move || region.borrow_mut().mark(b)),
        );
        handles
    }
}

/// A colour swatch control that opens an interactive HSV + hue + alpha +
/// presets picker popup.
pub struct ColorPicker {
    inner: Box<dyn Node>,
    shared: Rc<Shared>,
}

impl ColorPicker {
    /// A colour picker writing the chosen colour into `value`.
    pub fn new(value: impl Into<Value<Color>>) -> Self {
        let value: Value<Color> = value.into();
        let c = *value.get();
        let (h, s, v) = rgb_to_hsv(c.r(), c.g(), c.b());
        let shared = Rc::new(Shared {
            value,
            hue: Signal::new(h),
            sat: Signal::new(s),
            val: Signal::new(v),
            show_hex: Cell::new(true),
            show_alpha: Cell::new(false),
            popup: PopupHandle::new(),
            on_changed: RefCell::new(None),
        });
        let for_popup = shared.clone();
        let trigger = SwatchButton {
            shared: shared.clone(),
            focus: None,
            hovered: false,
            bounds: Cell::new(Rect::ZERO),
        };
        let inner = PopupAnchor::new(trigger).popup(&shared.popup, move || {
            popup::ColorPopup::new(for_popup.clone())
        });
        Self {
            inner: inner.into_node(),
            shared,
        }
    }

    /// Whether the closed button shows the `#RRGGBB` hex label (default: `true`).
    pub fn show_hex(self, show: bool) -> Self {
        self.shared.show_hex.set(show);
        self
    }

    /// Whether the popup includes an alpha transparency bar (default: `false`).
    pub fn show_alpha(self, show: bool) -> Self {
        self.shared.show_alpha.set(show);
        self
    }

    /// Callback fired whenever the selected colour changes.
    pub fn on_changed(self, f: impl Fn(Color) + 'static) -> Self {
        *self.shared.on_changed.borrow_mut() = Some(Box::new(f));
        self
    }

    /// Let `handle.focus()` give this picker's swatch button the keyboard focus.
    pub fn focus_handle(mut self, handle: &crate::FocusHandle) -> Self {
        let for_popup = self.shared.clone();
        let trigger = SwatchButton {
            shared: self.shared.clone(),
            focus: Some(handle.clone()),
            hovered: false,
            bounds: Cell::new(Rect::ZERO),
        };
        self.inner = PopupAnchor::new(trigger)
            .popup(&self.shared.popup, move || {
                popup::ColorPopup::new(for_popup.clone())
            })
            .into_node();
        self
    }
}

impl Node for ColorPicker {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        self.inner.layout(constraints, cx)
    }

    fn measure(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        self.inner.measure(constraints, cx)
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

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        self.inner.event(event, cx)
    }

    fn child_count(&self) -> usize {
        1
    }

    fn child(&self, index: usize) -> Option<&dyn Node> {
        (index == 0).then_some(&*self.inner)
    }

    fn child_mut(&mut self, index: usize) -> Option<&mut dyn Node> {
        (index == 0).then_some(&mut *self.inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Harness;

    #[test]
    fn rgb_hsv_roundtrip_and_popup_opens() {
        let (h, s, v) = rgb_to_hsv(59, 130, 246);
        let (r, g, b) = hsv_to_rgb(h, s, v);
        assert!((i16::from(r) - 59).abs() <= 1);
        assert!((i16::from(g) - 130).abs() <= 1);
        assert!((i16::from(b) - 246).abs() <= 1);

        let color = Signal::new(Color::rgb(59, 130, 246));
        let mut h = Harness::new(ColorPicker::new(color.clone()).show_alpha(true), (240, 260));
        let closed = h.frame();
        h.click(24.0, 14.0);
        let open = h.frame();
        assert_ne!(closed, open, "clicking swatch opened color picker popup");
    }
}
