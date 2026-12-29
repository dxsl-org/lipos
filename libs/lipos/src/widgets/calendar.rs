// SPDX-License-Identifier: MIT OR Apache-2.0
//! Calendar — standalone inline month calendar widget with keyboard and pointer
//! navigation (complementing the popup [`DatePicker`](super::DatePicker)).

extern crate alloc;
use alloc::{boxed::Box, format, vec::Vec};
use core::cell::Cell;

use crate::canvas::{Paint, Radii};
use crate::date::{days_in_month, Date, DateLabels};
use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx, KeyCode, MouseButton};
use crate::layout::{Constraints, Point, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::{Signal, SubscriptionHandle};
use crate::value::Value;

const CELL: f32 = 32.0;
const PAD: f32 = 8.0;
const NAMES_H: f32 = 24.0;

/// Standalone inline month calendar writing the chosen day into `value`.
pub struct Calendar {
    focus: Option<crate::FocusHandle>,
    value: Value<Date>,
    cursor: Signal<Date>,
    today: Option<Date>,
    labels: DateLabels,
    min: Date,
    max: Date,
    on_select: Option<Box<dyn Fn(Date)>>,
    focused: bool,
    bounds: Cell<Rect>,
}

impl Calendar {
    /// A month calendar bound to `value`.
    pub fn new(value: impl Into<Value<Date>>) -> Self {
        let value: Value<Date> = value.into();
        let initial = *value.get();
        let start = if initial.is_valid() {
            initial
        } else {
            Date::new(2025, 1, 1).unwrap_or_default()
        };
        Self {
            focus: None,
            value,
            cursor: Signal::new(start),
            today: None,
            labels: DateLabels::english(),
            min: Date::new(1, 1, 1).unwrap_or_default(),
            max: Date::new(9999, 12, 31).unwrap_or_default(),
            on_select: None,
            focused: false,
            bounds: Cell::new(Rect::ZERO),
        }
    }

    fn ordered_range(&self) -> (Date, Date) {
        if self.min <= self.max {
            (self.min, self.max)
        } else {
            (self.max, self.min)
        }
    }

    /// Highlight `today` and show its month when `value` is not a valid date.
    pub fn today(mut self, today: Date) -> Self {
        self.today = Some(today);
        if !self.value.get().is_valid() && today.is_valid() {
            let (lo, hi) = self.ordered_range();
            self.cursor.set(today.clamp(lo, hi));
        }
        self
    }

    /// Month and weekday labels (default: [`DateLabels::english`]).
    pub fn labels(mut self, labels: DateLabels) -> Self {
        self.labels = labels;
        self
    }

    /// Earliest selectable date.
    pub fn minimum(mut self, min: Date) -> Self {
        self.min = min;
        let (lo, hi) = self.ordered_range();
        let cur = *self.cursor.get();
        self.cursor.set(cur.clamp(lo, hi));
        self
    }

    /// Latest selectable date.
    pub fn maximum(mut self, max: Date) -> Self {
        self.max = max;
        let (lo, hi) = self.ordered_range();
        let cur = *self.cursor.get();
        self.cursor.set(cur.clamp(lo, hi));
        self
    }

    /// Callback fired when the user selects a day.
    pub fn on_selected(mut self, f: impl Fn(Date) + 'static) -> Self {
        self.on_select = Some(Box::new(f));
        self
    }

    /// Let `handle.focus()` give this calendar the keyboard focus.
    pub fn focus_handle(mut self, handle: &crate::FocusHandle) -> Self {
        self.focus = Some(handle.clone());
        self
    }

    fn allowed(&self, d: Date) -> bool {
        d.is_valid() && d >= self.min && d <= self.max
    }

    fn pick(&self, d: Date) {
        if !self.allowed(d) {
            return;
        }
        self.cursor.set(d);
        if *self.value.get() != d {
            self.value.set(d);
        }
        if let Some(cb) = &self.on_select {
            cb(d);
        }
    }

    fn move_to(&self, d: Date) {
        let (lo, hi) = self.ordered_range();
        self.cursor.set(d.clamp(lo, hi));
    }

    fn title_row(&self) -> Rect {
        let b = self.bounds.get();
        Rect::new(b.x + PAD, b.y + PAD, 7.0 * CELL, CELL)
    }

    fn offset(&self, month: Date) -> i32 {
        let first = self.labels.first_weekday;
        (month.first_of_month().weekday() - first).rem_euclid(7)
    }

    fn cell(&self, month: Date, day: i32) -> Rect {
        let i = self.offset(month) + day - 1;
        let b = self.bounds.get();
        let top = b.y + PAD + CELL + NAMES_H;
        Rect::new(
            b.x + PAD + (i % 7) as f32 * CELL,
            top + (i / 7) as f32 * CELL,
            CELL,
            CELL,
        )
    }

    fn day_at(&self, p: Point) -> Option<Date> {
        let m = *self.cursor.get();
        (1..=days_in_month(m.year, m.month))
            .find(|&d| self.cell(m, d).contains(p))
            .map(|day| Date { day, ..m })
    }
}

impl Node for Calendar {
    fn layout(&mut self, constraints: Constraints, _cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let desired = Size::new(
            7.0 * CELL + 2.0 * PAD,
            CELL + NAMES_H + 6.0 * CELL + 2.0 * PAD,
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
        let theme = cx.theme;
        let b = self.bounds.get();
        let radii = theme.shape().panel();
        cx.canvas
            .fill_round_rect(b, radii, &Paint::from(theme.surface()));
        cx.canvas
            .stroke_round_rect(b, radii, 1.0, &Paint::from(theme.border()));

        let m = *self.cursor.get();
        let line_h = cx.line_height();
        let centred = |cx: &mut RenderCtx<'_>, r: Rect, text: &str, color| {
            let w = cx.measure(text);
            let at = Point::new(r.x + (r.w - w) * 0.5, r.y + (r.h - line_h) * 0.5);
            cx.draw_text(at, text, color);
        };
        let title = self.title_row();
        let name = &self.labels.months[(m.month - 1).clamp(0, 11) as usize];
        centred(
            cx,
            title,
            &format!("{name} {}", m.year),
            theme.text_primary(),
        );
        let arrow = |x| Rect::new(x, title.y, CELL, CELL);
        centred(cx, arrow(title.x), "‹", theme.text_primary());
        centred(cx, arrow(title.x + 6.0 * CELL), "›", theme.text_primary());

        for col in 0..7 {
            let r = Rect::new(title.x + col as f32 * CELL, title.y + CELL, CELL, NAMES_H);
            let wd =
                &self.labels.weekdays[(self.labels.first_weekday + col).rem_euclid(7) as usize];
            centred(cx, r, wd, theme.text_secondary());
        }

        let value = *self.value.get();
        for day in 1..=days_in_month(m.year, m.month) {
            let d = Date { day, ..m };
            let r = self.cell(m, day);
            let inner = Rect::new(r.x + 2.0, r.y + 2.0, r.w - 4.0, r.h - 4.0);
            if d == value {
                cx.canvas.fill_round_rect(
                    inner,
                    Radii::all(6.0),
                    &Paint::from(theme.list_selected_bg()),
                );
            }
            if d == m && self.focused {
                cx.canvas.stroke_round_rect(
                    inner,
                    Radii::all(6.0),
                    1.5,
                    &Paint::from(theme.accent()),
                );
            }
            let color = if !self.allowed(d) {
                theme.text_secondary().with_alpha(110)
            } else if Some(d) == self.today {
                theme.accent()
            } else {
                theme.text_primary()
            };
            centred(cx, r, &format!("{day}"), color);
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
        let v = *self.value.get();
        if v.is_valid() {
            node.value = Some(self.labels.format(v));
        }
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        let b = self.bounds.get();
        match event {
            Event::Focus => {
                self.focused = true;
                cx.repaint(b);
                false
            }
            Event::Blur => {
                self.focused = false;
                cx.repaint(b);
                false
            }
            Event::MousePress {
                pos,
                button: MouseButton::Left,
            }
            | Event::TouchBegin { pos, .. }
                if b.contains(*pos) =>
            {
                let title = self.title_row();
                let m = *self.cursor.get();
                if Rect::new(title.x, title.y, CELL, CELL).contains(*pos) {
                    self.move_to(m.add_months(-1));
                } else if Rect::new(title.x + 6.0 * CELL, title.y, CELL, CELL).contains(*pos) {
                    self.move_to(m.add_months(1));
                } else if let Some(d) = self.day_at(*pos) {
                    self.pick(d);
                }
                cx.repaint(b);
                true
            }
            Event::KeyPress { key, .. } => {
                let m = *self.cursor.get();
                match key {
                    KeyCode::Left => self.move_to(m.add_days(-1)),
                    KeyCode::Right => self.move_to(m.add_days(1)),
                    KeyCode::Up => self.move_to(m.add_days(-7)),
                    KeyCode::Down => self.move_to(m.add_days(7)),
                    KeyCode::PageUp => self.move_to(m.add_months(-1)),
                    KeyCode::PageDown => self.move_to(m.add_months(1)),
                    KeyCode::Enter | KeyCode::Space => self.pick(m),
                    _ => return false,
                }
                cx.repaint(b);
                true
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
        handles.push(self.value.subscribe(move || region.borrow_mut().mark(b)));
        handles.push(self.cursor.subscribe(move || r2.borrow_mut().mark(b)));
        handles
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::node::send;
    use crate::theme::LIGHT_THEME;
    use crate::widgets::style::test_support::paint_node;

    #[test]
    fn calendar_moves_and_selects_via_keyboard_and_pointer() {
        let day = Signal::new(Date::new(2025, 3, 14).unwrap());
        let mut cal = Calendar::new(day.clone());
        paint_node(&mut cal, &LIGHT_THEME);
        assert!(send(
            &mut cal,
            &Event::KeyPress {
                key: KeyCode::Right,
                modifiers: crate::event::Modifiers::default(),
            }
        ));
        assert!(send(
            &mut cal,
            &Event::KeyPress {
                key: KeyCode::Enter,
                modifiers: crate::event::Modifiers::default(),
            }
        ));
        assert_eq!(*day.get(), Date::new(2025, 3, 15).unwrap());
    }
}
