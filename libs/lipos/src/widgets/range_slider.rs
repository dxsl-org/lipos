// SPDX-License-Identifier: MIT OR Apache-2.0
//! RangeSlider — dual-thumb slider selecting a `[low, high]` interval.

extern crate alloc;
use alloc::{boxed::Box, vec::Vec};
use core::cell::Cell;

use crate::canvas::{Paint, Radii};
use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx, KeyCode, MouseButton};
use crate::layout::{Constraints, Length, Point, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;
use crate::value::Value;
use crate::widgets::style;

const NATURAL_W: f32 = 160.0;

/// Dual-thumb horizontal slider selecting an inclusive `[low, high]` range in
/// `[minimum, maximum]`.
pub struct RangeSlider {
    focus: Option<crate::FocusHandle>,
    low: Value<f32>,
    high: Value<f32>,
    minimum: f32,
    maximum: f32,
    step: f32,
    width: Length,
    on_change: Option<Box<dyn Fn(f32, f32)>>,
    dragging: Cell<Option<u8>>,
    active_thumb: Cell<u8>,
    active_finger: Cell<Option<u64>>,
    focused: bool,
    bounds: Cell<Rect>,
    thumb_r: f32,
}

impl RangeSlider {
    /// A dual-thumb slider bound to `low` and `high` (default range `[0.0, 1.0]`).
    pub fn new(low: impl Into<Value<f32>>, high: impl Into<Value<f32>>) -> Self {
        Self {
            focus: None,
            low: low.into(),
            high: high.into(),
            minimum: 0.0,
            maximum: 1.0,
            step: 0.0,
            width: Length::Fill,
            on_change: None,
            dragging: Cell::new(None),
            active_thumb: Cell::new(0),
            active_finger: Cell::new(None),
            focused: false,
            bounds: Cell::new(Rect::ZERO),
            thumb_r: crate::theme::Metrics::DEFAULT.thumb_radius,
        }
    }

    /// Lower bound of the slider range (default `0.0`).
    pub fn minimum(mut self, min: f32) -> Self {
        self.minimum = min;
        self
    }

    /// Upper bound of the slider range (default `1.0`).
    pub fn maximum(mut self, max: f32) -> Self {
        self.maximum = max;
        self
    }

    /// Snap interval (`0.0` for continuous).
    pub fn step(mut self, step: f32) -> Self {
        self.step = step.max(0.0);
        self
    }

    /// Width of the slider (default: [`Length::Fill`]).
    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    /// Callback fired with `(low, high)` whenever either bound changes.
    pub fn on_changed(mut self, f: impl Fn(f32, f32) + 'static) -> Self {
        self.on_change = Some(Box::new(f));
        self
    }

    /// Let `handle.focus()` give this slider the keyboard focus.
    pub fn focus_handle(mut self, handle: &crate::FocusHandle) -> Self {
        self.focus = Some(handle.clone());
        self
    }

    fn range_bounds(&self) -> (f32, f32) {
        let a = if self.minimum.is_finite() {
            self.minimum
        } else {
            0.0
        };
        let b = if self.maximum.is_finite() {
            self.maximum
        } else {
            a.max(1.0)
        };
        if a <= b {
            (a, b)
        } else {
            (b, a)
        }
    }

    fn span(&self) -> f32 {
        let (lo, hi) = self.range_bounds();
        (hi - lo).max(f32::EPSILON)
    }

    fn snap(&self, v: f32) -> f32 {
        let (lo, hi) = self.range_bounds();
        let v = if v.is_finite() { v } else { lo };
        let clamped = v.clamp(lo, hi);
        if self.step.is_finite() && self.step > 0.0 {
            let k = libm::roundf((clamped - lo) / self.step);
            (lo + k * self.step).clamp(lo, hi)
        } else {
            clamped
        }
    }

    fn track_x(&self) -> (f32, f32) {
        let b = self.bounds.get();
        let pad = self.thumb_r + 2.0;
        let x0 = b.x + pad;
        let w = (b.w - pad * 2.0).max(1.0);
        (x0, w)
    }

    fn x_for(&self, v: f32) -> f32 {
        let (lo, _) = self.range_bounds();
        let (x0, w) = self.track_x();
        let t = ((v - lo) / self.span()).clamp(0.0, 1.0);
        x0 + t * w
    }

    fn value_at(&self, x: f32) -> f32 {
        let (lo, _) = self.range_bounds();
        let (x0, w) = self.track_x();
        let t = ((x - x0) / w).clamp(0.0, 1.0);
        self.snap(lo + t * self.span())
    }

    fn ordered(&self) -> (f32, f32) {
        let (min, max) = self.range_bounds();
        let raw_a = *self.low.get();
        let raw_b = *self.high.get();
        let a = if raw_a.is_finite() {
            raw_a.clamp(min, max)
        } else {
            min
        };
        let b = if raw_b.is_finite() {
            raw_b.clamp(min, max)
        } else {
            max
        };
        if a <= b {
            (a, b)
        } else {
            (b, a)
        }
    }

    fn apply(&self, thumb: u8, val: f32) {
        let (mut lo, mut hi) = self.ordered();
        let v = self.snap(val);
        if thumb == 0 {
            lo = v.min(hi);
        } else {
            hi = v.max(lo);
        }
        let cur_lo = *self.low.get();
        let cur_hi = *self.high.get();
        let changed = !cur_lo.is_finite()
            || !cur_hi.is_finite()
            || (lo - cur_lo).abs() > 1e-6
            || (hi - cur_hi).abs() > 1e-6;
        if changed {
            self.low.set(lo);
            self.high.set(hi);
            if let Some(cb) = &self.on_change {
                cb(lo, hi);
            }
        }
    }

    fn pick_thumb(&self, x: f32) -> u8 {
        let (lo, hi) = self.ordered();
        let d_lo = (x - self.x_for(lo)).abs();
        let d_hi = (x - self.x_for(hi)).abs();
        if d_lo <= d_hi {
            0
        } else {
            1
        }
    }
}

impl Node for RangeSlider {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let m = cx.theme.metrics();
        self.thumb_r = m.thumb_radius;
        let w = self.width.resolve(constraints.max.w, NATURAL_W);
        let h = (self.thumb_r * 2.0 + 8.0).max(m.row_height);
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
        let (x0, track_w) = self.track_x();
        let cy = b.y + b.h * 0.5;
        let th = m.track_thickness.max(4.0);
        let track = Rect::new(x0, cy - th * 0.5, track_w, th);
        let r = Radii::all(th * 0.5);
        cx.canvas
            .fill_round_rect(track, r, &Paint::from(theme.slider_track()));

        let (lo, hi) = self.ordered();
        let lx = self.x_for(lo);
        let hx = self.x_for(hi);
        let filled = Rect::new(lx, track.y, (hx - lx).max(0.0), th);
        cx.canvas
            .fill_round_rect(filled, r, &Paint::from(theme.accent()));

        let tr = self.thumb_r;
        for (idx, tx) in [(0u8, lx), (1u8, hx)] {
            let knob = Rect::new(tx - tr, cy - tr, tr * 2.0, tr * 2.0);
            let active = self.dragging.get() == Some(idx)
                || (self.focused && self.active_thumb.get() == idx);
            let fill = if active {
                style::tint(theme, theme.accent(), theme.state_layer().hover)
            } else {
                theme.surface()
            };
            cx.canvas
                .fill_round_rect(knob, Radii::all(tr), &Paint::from(fill));
            cx.canvas
                .stroke_round_rect(knob, Radii::all(tr), 2.0, &Paint::from(theme.accent()));
        }
    }

    fn is_focusable(&self) -> bool {
        true
    }

    fn take_focus_request(&mut self) -> bool {
        self.focus.as_ref().is_some_and(crate::FocusHandle::take)
    }

    fn accessibility(&self, node: &mut crate::access::AccessNode) {
        node.role = Some(crate::access::AccessRole::Group);
        let (lo, hi) = self.ordered();
        node.value = Some(alloc::format!("{lo:.2}..{hi:.2}"));
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        let b = self.bounds.get();
        match event {
            Event::MousePress {
                pos,
                button: MouseButton::Left,
            } if b.contains(*pos) => {
                let t = self.pick_thumb(pos.x);
                self.active_thumb.set(t);
                self.dragging.set(Some(t));
                self.apply(t, self.value_at(pos.x));
                cx.repaint(b);
                true
            }
            Event::MouseMove { pos } => {
                if let Some(t) = self.dragging.get() {
                    self.apply(t, self.value_at(pos.x));
                    cx.repaint(b);
                    return true;
                }
                false
            }
            Event::MouseRelease {
                button: MouseButton::Left,
                ..
            } => {
                if self.dragging.take().is_some() {
                    cx.repaint(b);
                    return true;
                }
                false
            }
            Event::TouchBegin { finger_id, pos } if b.contains(*pos) => {
                cx.capture_touch();
                let t = self.pick_thumb(pos.x);
                self.active_thumb.set(t);
                self.dragging.set(Some(t));
                self.active_finger.set(Some(*finger_id));
                self.apply(t, self.value_at(pos.x));
                cx.repaint(b);
                true
            }
            Event::TouchMove { finger_id, pos } if self.active_finger.get() == Some(*finger_id) => {
                if let Some(t) = self.dragging.get() {
                    self.apply(t, self.value_at(pos.x));
                    cx.repaint(b);
                    return true;
                }
                false
            }
            Event::TouchEnd { finger_id, .. } | Event::TouchCancel { finger_id }
                if self.active_finger.get() == Some(*finger_id) =>
            {
                self.active_finger.set(None);
                self.dragging.set(None);
                cx.repaint(b);
                true
            }
            Event::Focus => {
                self.focused = true;
                cx.repaint(b);
                false
            }
            Event::Blur => {
                self.focused = false;
                self.active_finger.set(None);
                self.dragging.take();
                cx.repaint(b);
                false
            }
            Event::KeyPress { key, modifiers } => {
                let delta = if self.step > 0.0 {
                    self.step
                } else {
                    self.span() * 0.02
                };
                if matches!(key, KeyCode::Up | KeyCode::Down) {
                    self.active_thumb.set(1 - self.active_thumb.get());
                    cx.repaint(b);
                    return true;
                }
                let thumb = if modifiers.shift {
                    1 - self.active_thumb.get()
                } else {
                    self.active_thumb.get()
                };
                let (lo, hi) = self.ordered();
                let cur = if thumb == 0 { lo } else { hi };
                let next = match key {
                    KeyCode::Left => Some(cur - delta),
                    KeyCode::Right => Some(cur + delta),
                    KeyCode::PageDown => Some(cur - delta * 10.0),
                    KeyCode::PageUp => Some(cur + delta * 10.0),
                    KeyCode::Home => Some(self.minimum),
                    KeyCode::End => Some(self.maximum),
                    _ => None,
                };
                if let Some(v) = next {
                    self.apply(thumb, v);
                    cx.repaint(b);
                    true
                } else {
                    false
                }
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
        let r2 = region.clone();
        handles.push(self.low.subscribe(move || region.borrow_mut().mark(b)));
        handles.push(self.high.subscribe(move || r2.borrow_mut().mark(b)));
        handles
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::node::send;
    use crate::signal::Signal;
    use crate::theme::LIGHT_THEME;
    use crate::widgets::style::test_support::paint_node;

    #[test]
    fn range_slider_clamps_thumbs_and_snaps_to_step() {
        let lo = Signal::new(20.0f32);
        let hi = Signal::new(80.0f32);
        let mut slider = RangeSlider::new(&lo, &hi)
            .minimum(0.0)
            .maximum(100.0)
            .step(10.0)
            .width(200.0);
        paint_node(&mut slider, &LIGHT_THEME);
        assert!(send(
            &mut slider,
            &Event::KeyPress {
                key: KeyCode::Right,
                modifiers: crate::event::Modifiers::default(),
            }
        ));
        assert_eq!(*lo.get(), 30.0);
        assert_eq!(*hi.get(), 80.0);
        // Switch active thumb to high and move left
        assert!(send(
            &mut slider,
            &Event::KeyPress {
                key: KeyCode::Up,
                modifiers: crate::event::Modifiers::default(),
            }
        ));
        assert!(send(
            &mut slider,
            &Event::KeyPress {
                key: KeyCode::Left,
                modifiers: crate::event::Modifiers::default(),
            }
        ));
        assert_eq!(*hi.get(), 70.0);
    }
}
