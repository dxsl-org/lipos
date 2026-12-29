// SPDX-License-Identifier: MIT OR Apache-2.0
//! NumberInput — floating-point / decimal stepper input (complementing integer
//! [`SpinBox`](super::SpinBox)).

extern crate alloc;
use alloc::{boxed::Box, format, rc::Rc, string::String, vec::Vec};
use core::cell::{Cell, RefCell};

use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx, KeyCode};
use crate::layout::{Constraints, Length, Rect, Size};
use crate::node::{IntoNode, Node};
use crate::render_ctx::RenderCtx;
use crate::signal::{Signal, SubscriptionHandle};
use crate::value::Value;
use crate::widgets::{Button, Decoration, FlexBox, FlexItem, TextEdit};

type OnChange = RefCell<Option<Box<dyn Fn(f32)>>>;

const FIELD_MIN: f32 = 80.0;

fn format_fixed(v: f32, decimals: usize) -> String {
    let decimals = decimals.min(6);
    if decimals == 0 {
        return format!("{}", libm::roundf(v) as i64);
    }
    let scale = match decimals {
        1 => 10.0f64,
        2 => 100.0,
        3 => 1_000.0,
        4 => 10_000.0,
        5 => 100_000.0,
        _ => 1_000_000.0,
    };
    let scaled = libm::round(f64::from(v) * scale) as i64;
    let neg = scaled < 0;
    let abs = scaled.unsigned_abs();
    let div = scale as u64;
    let whole = abs / div;
    let frac = abs % div;
    let sign = if neg { "-" } else { "" };
    format!("{sign}{whole}.{frac:0decimals$}")
}

struct Shared {
    value: Signal<f32>,
    text: Signal<String>,
    minimum: Cell<f32>,
    maximum: Cell<f32>,
    step: Cell<f32>,
    decimals: Cell<usize>,
    editing: Cell<bool>,
    on_change: OnChange,
}

impl Shared {
    fn range(&self) -> (f32, f32) {
        let a = if self.minimum.get().is_finite() {
            self.minimum.get()
        } else {
            f32::MIN
        };
        let b = if self.maximum.get().is_finite() {
            self.maximum.get()
        } else {
            f32::MAX
        };
        if a <= b {
            (a, b)
        } else {
            (b, a)
        }
    }

    fn clamp(&self, v: f32) -> f32 {
        let (lo, hi) = self.range();
        let v = if v.is_finite() {
            v
        } else {
            lo.max(0.0).min(hi)
        };
        let c = v.clamp(lo, hi);
        let scale = match self.decimals.get().min(6) {
            0 => 1.0f64,
            1 => 10.0,
            2 => 100.0,
            3 => 1_000.0,
            4 => 10_000.0,
            5 => 100_000.0,
            _ => 1_000_000.0,
        };
        (libm::round(f64::from(c) * scale) / scale) as f32
    }

    fn choose(&self, v: f32) {
        let v = self.clamp(v);
        let cur = *self.value.get();
        if !cur.is_finite() || (v - cur).abs() > 1e-6 {
            self.value.set(v);
            if let Some(cb) = &*self.on_change.borrow() {
                cb(v);
            }
        }
        self.show();
    }

    fn by(&self, steps: f32) {
        let cur = *self.value.get();
        let base = if cur.is_finite() { cur } else { 0.0 };
        let v = base + steps * self.step.get();
        self.choose(v);
    }

    fn show(&self) {
        if self.editing.get() {
            return;
        }
        let v = *self.value.get();
        let formatted = format_fixed(v, self.decimals.get());
        if *self.text.get() != formatted {
            self.text.set(formatted);
        }
    }

    fn typed(&self, text: &str) -> Option<f32> {
        text.trim().parse::<f32>().ok().filter(|v| v.is_finite())
    }
}

/// Floating-point numeric input with `−` / `+` stepper buttons, precision
/// formatting, arrow keys, and mouse wheel support.
pub struct NumberInput {
    value: Value<f32>,
    shared: Rc<Shared>,
    inner: Box<dyn Node>,
    width: Option<Length>,
    focus: Option<crate::FocusHandle>,
}

impl NumberInput {
    fn build_inner(shared: &Rc<Shared>, focus: Option<&crate::FocusHandle>) -> Box<dyn Node> {
        let (edited, submitted) = (shared.clone(), shared.clone());
        let mut field = TextEdit::new(shared.text.clone())
            .width(Length::Fixed(FIELD_MIN))
            .input_type(crate::platform::TextInputKind::Decimal)
            .on_edited(move |t| {
                if let Some(v) = edited.typed(t) {
                    let (lo, hi) = edited.range();
                    let cur = *edited.value.get();
                    if v >= lo && v <= hi && (!cur.is_finite() || (v - cur).abs() > 1e-6) {
                        edited.editing.set(true);
                        edited.value.set(v);
                        edited.editing.set(false);
                        if let Some(cb) = &*edited.on_change.borrow() {
                            cb(v);
                        }
                    }
                }
            })
            .on_submitted(move |t| match submitted.typed(t) {
                Some(v) => submitted.choose(v),
                None => submitted.show(),
            });
        if let Some(handle) = focus {
            field = field.focus_handle(handle);
        }
        let button = |label: &str, steps: f32| {
            let s = shared.clone();
            Decoration::new(Button::new(label).on_clicked(move || s.by(steps))).focusable(false)
        };
        FlexBox::row()
            .gap(2.0)
            .item(FlexItem::grow(field, 1.0).min_size(FIELD_MIN))
            .child(button("\u{2212}", -1.0))
            .child(button("+", 1.0))
            .into_node()
    }

    /// A numeric input bound to `value` (default range `[0.0, 100.0]`, step `1.0`, 2 decimals).
    pub fn new(value: impl Into<Value<f32>>) -> Self {
        let value: Value<f32> = value.into();
        let initial = *value.get();
        let shared = Rc::new(Shared {
            value: Signal::clone(&value),
            text: Signal::new(format_fixed(initial, 2)),
            minimum: Cell::new(0.0),
            maximum: Cell::new(100.0),
            step: Cell::new(1.0),
            decimals: Cell::new(2),
            editing: Cell::new(false),
            on_change: RefCell::new(None),
        });
        let inner = Self::build_inner(&shared, None);
        Self {
            value,
            shared,
            inner,
            width: None,
            focus: None,
        }
    }

    /// Smallest allowed value (default `0.0`).
    pub fn minimum(self, min: f32) -> Self {
        self.shared.minimum.set(min);
        self
    }

    /// Largest allowed value (default `100.0`).
    pub fn maximum(self, max: f32) -> Self {
        self.shared.maximum.set(max);
        self
    }

    /// Increment/decrement delta per step (default `1.0`).
    pub fn step(self, step: f32) -> Self {
        self.shared.step.set(step.max(0.000_001));
        self
    }

    /// Number of decimal places shown (0..=6, default `2`).
    pub fn decimals(self, decimals: usize) -> Self {
        self.shared.decimals.set(decimals.min(6));
        self.shared.show();
        self
    }

    /// Total width of the input and stepper buttons.
    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = Some(width.into());
        self
    }

    /// Callback fired whenever the value changes.
    pub fn on_changed(self, f: impl Fn(f32) + 'static) -> Self {
        *self.shared.on_change.borrow_mut() = Some(Box::new(f));
        self
    }

    /// Let `handle.focus()` give this control's text field the keyboard focus.
    pub fn focus_handle(mut self, handle: &crate::FocusHandle) -> Self {
        self.focus = Some(handle.clone());
        self.inner = Self::build_inner(&self.shared, self.focus.as_ref());
        self
    }
}

impl NumberInput {
    fn resolved_constraints(
        &mut self,
        constraints: Constraints,
        cx: &mut crate::layout::LayoutCx<'_>,
    ) -> Constraints {
        let mut c = constraints;
        let mut natural = || {
            let mut loose = constraints;
            (loose.min.w, loose.max.w) = (0.0, f32::INFINITY);
            self.inner.measure(loose, cx).w
        };
        let w = match self.width {
            Some(width) => width.resolve(constraints.max.w, natural()),
            None => natural(),
        };
        c.max.w = w.min(constraints.max.w);
        c.min.w = c.min.w.min(c.max.w);
        c
    }
}

impl Node for NumberInput {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let c = self.resolved_constraints(constraints, cx);
        self.inner.layout(c, cx)
    }

    fn measure(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let c = self.resolved_constraints(constraints, cx);
        self.inner.measure(c, cx)
    }

    fn bounds(&self) -> Rect {
        self.inner.bounds()
    }

    fn translate(&mut self, d: crate::layout::Point) -> bool {
        self.inner.translate(d)
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        self.inner.paint(cx);
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        if let Event::Scroll { pos, delta_y, .. } = event {
            if self.bounds().contains(*pos) && *delta_y != 0.0 {
                self.shared.by(if *delta_y > 0.0 { 1.0 } else { -1.0 });
                return true;
            }
        }
        if matches!(event, Event::Blur) {
            self.shared.editing.set(false);
            self.shared.show();
        }
        self.inner.event(event, cx)
    }

    fn unhandled_key(&mut self, event: &Event, _cx: &EventCx<'_>) -> bool {
        let Event::KeyPress { key, .. } = event else {
            return false;
        };
        let steps = match key {
            KeyCode::Up => 1.0,
            KeyCode::Down => -1.0,
            KeyCode::PageUp => 10.0,
            KeyCode::PageDown => -10.0,
            _ => return false,
        };
        self.shared.by(steps);
        true
    }

    fn collect_dirty_handles(&mut self, _region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let s = self.shared.clone();
        alloc::vec![self.value.subscribe(move || s.show())]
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
    fn number_input_steps_and_formats_decimals() {
        assert_eq!(format_fixed(3.5, 2), "3.50");
        assert_eq!(format_fixed(-0.25, 2), "-0.25");
        assert_eq!(format_fixed(12.6, 0), "13");

        let val = Signal::new(10.0f32);
        let mut h = Harness::new(
            NumberInput::new(&val)
                .minimum(0.0)
                .maximum(20.0)
                .step(0.5)
                .decimals(1),
            (200, 48),
        );
        h.frame();
        h.click(20.0, 16.0);
        h.press(KeyCode::Up);
        assert!((*val.get() - 10.5).abs() < 1e-4);
        h.press(KeyCode::Down);
        h.press(KeyCode::Down);
        assert!((*val.get() - 9.5).abs() < 1e-4);
    }

    #[test]
    fn number_input_focus_handle_focuses_inner_text_field() {
        let val = Signal::new(5.0f32);
        let fh = crate::FocusHandle::new();
        let mut h = Harness::new(
            NumberInput::new(&val).step(1.0).focus_handle(&fh),
            (220, 48),
        );
        h.frame();
        fh.focus();
        h.frame();
        h.press(KeyCode::Up);
        assert!((*val.get() - 6.0).abs() < 1e-4);
    }
}
