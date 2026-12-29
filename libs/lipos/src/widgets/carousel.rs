// SPDX-License-Identifier: MIT OR Apache-2.0
//! Carousel — multi-slide container with prev/next buttons, indicator dots,
//! keyboard arrows, and swipe drag.

extern crate alloc;
use alloc::{boxed::Box, vec::Vec};
use core::cell::Cell;

use crate::canvas::{Paint, Radii};
use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx, KeyCode, MouseButton};
use crate::layout::{Constraints, Length, Point, Rect, Size};
use crate::node::{translate_children, IntoNode, MeasureOrLayout, Node};
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;
use crate::value::Value;

const ARROW_D: f32 = 28.0;
const ARROW_INSET: f32 = 8.0;
const DOT_D: f32 = 8.0;
const DOT_GAP: f32 = 6.0;
const SWIPE_THRESHOLD: f32 = 32.0;

/// Slide carousel displaying one child at a time with arrow buttons, indicator
/// dots, swipe gestures, and keyboard navigation.
pub struct Carousel {
    focus: Option<crate::FocusHandle>,
    current: Value<i32>,
    slides: Vec<Box<dyn Node>>,
    width: Length,
    height: Length,
    show_arrows: bool,
    show_dots: bool,
    loop_around: bool,
    on_change: Option<Box<dyn Fn(i32)>>,
    drag_start: Option<f32>,
    active_finger: Option<u64>,
    bounds: Cell<Rect>,
}

impl Carousel {
    /// A carousel starting on slide `current` (`0..slides.len()`).
    pub fn new(current: impl Into<Value<i32>>) -> Self {
        Self {
            focus: None,
            current: current.into(),
            slides: Vec::new(),
            width: Length::Fill,
            height: Length::Fixed(180.0),
            show_arrows: true,
            show_dots: true,
            loop_around: false,
            on_change: None,
            drag_start: None,
            active_finger: None,
            bounds: Cell::new(Rect::ZERO),
        }
    }

    /// Add one slide.
    pub fn child(mut self, slide: impl IntoNode) -> Self {
        self.slides.push(slide.into_node());
        self
    }

    /// Width of the carousel viewport (default: [`Length::Fill`]).
    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    /// Height of the carousel viewport (default: `180.0` px).
    pub fn height(mut self, height: impl Into<Length>) -> Self {
        self.height = height.into();
        self
    }

    /// Show previous/next arrow buttons (default: `true`).
    pub fn show_arrows(mut self, show: bool) -> Self {
        self.show_arrows = show;
        self
    }

    /// Show bottom indicator dots (default: `true`).
    pub fn show_dots(mut self, show: bool) -> Self {
        self.show_dots = show;
        self
    }

    /// Wrap around from last slide to first and vice versa.
    pub fn loop_around(mut self) -> Self {
        self.loop_around = true;
        self
    }

    /// Callback fired with the newly active slide index.
    pub fn on_changed(mut self, f: impl Fn(i32) + 'static) -> Self {
        self.on_change = Some(Box::new(f));
        self
    }

    /// Let `handle.focus()` give this carousel the keyboard focus.
    pub fn focus_handle(mut self, handle: &crate::FocusHandle) -> Self {
        self.focus = Some(handle.clone());
        self
    }

    fn active_index(&self) -> Option<usize> {
        if self.slides.is_empty() {
            return None;
        }
        let max = (self.slides.len() - 1) as i32;
        Some((*self.current.get()).clamp(0, max) as usize)
    }

    fn go_to(&self, next: i32, cx: &EventCx<'_>) {
        let len = self.slides.len() as i32;
        if len == 0 {
            return;
        }
        let target = if self.loop_around {
            next.rem_euclid(len)
        } else {
            next.clamp(0, len - 1)
        };
        if target != *self.current.get() {
            self.current.set(target);
            cx.relayout();
            if let Some(cb) = &self.on_change {
                cb(target);
            }
        }
    }

    fn prev_rect(&self) -> Rect {
        let b = self.bounds.get();
        Rect::new(
            b.x + ARROW_INSET,
            b.y + (b.h - ARROW_D) * 0.5,
            ARROW_D,
            ARROW_D,
        )
    }

    fn next_rect(&self) -> Rect {
        let b = self.bounds.get();
        Rect::new(
            b.x + b.w - ARROW_INSET - ARROW_D,
            b.y + (b.h - ARROW_D) * 0.5,
            ARROW_D,
            ARROW_D,
        )
    }

    fn dot_rect(&self, index: usize) -> Rect {
        let b = self.bounds.get();
        let n = self.slides.len();
        let total_w = n as f32 * DOT_D + n.saturating_sub(1) as f32 * DOT_GAP;
        let x0 = b.x + (b.w - total_w) * 0.5;
        let y = b.y + b.h - DOT_D - 10.0;
        Rect::new(x0 + index as f32 * (DOT_D + DOT_GAP), y, DOT_D, DOT_D)
    }
}

impl Node for Carousel {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let w = self.width.resolve(constraints.max.w, 300.0);
        let h = self.height.resolve(constraints.max.h, 180.0);
        let size = constraints.constrain(Size::new(w, h));
        let b = Rect::from_origin_size(constraints.origin, size);
        self.bounds.set(b);
        if let Some(idx) = self.active_index() {
            let inner = Constraints::new(b.origin(), size);
            self.slides[idx].measure_or_layout(true, inner, cx);
        }
        size
    }

    fn bounds(&self) -> Rect {
        self.bounds.get()
    }

    fn translate(&mut self, d: Point) -> bool {
        self.bounds.set(self.bounds.get().offset(d.x, d.y));
        translate_children(self, d)
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let b = self.bounds.get();
        let theme = cx.theme;
        let radii = theme.shape().panel();
        cx.canvas
            .fill_round_rect(b, radii, &Paint::from(theme.surface()));
        cx.canvas.push_clip(b, radii);

        if let Some(idx) = self.active_index() {
            self.slides[idx].paint(cx);
        }

        if self.slides.len() > 1 {
            if self.show_arrows {
                let bg = theme.surface().with_alpha(210);
                for (r, glyph) in [(self.prev_rect(), "‹"), (self.next_rect(), "›")] {
                    let circle = Radii::all(ARROW_D * 0.5);
                    cx.canvas.fill_round_rect(r, circle, &Paint::from(bg));
                    cx.canvas
                        .stroke_round_rect(r, circle, 1.0, &Paint::from(theme.border()));
                    let w = cx.measure(glyph);
                    let lh = cx.line_height();
                    cx.draw_text(
                        Point::new(r.x + (r.w - w) * 0.5, r.y + (r.h - lh) * 0.5),
                        glyph,
                        theme.text_primary(),
                    );
                }
            }
            if self.show_dots {
                let cur = self.active_index().unwrap_or(0);
                for i in 0..self.slides.len() {
                    let dr = self.dot_rect(i);
                    let color = if i == cur {
                        theme.accent()
                    } else {
                        theme.border()
                    };
                    cx.canvas
                        .fill_round_rect(dr, Radii::all(DOT_D * 0.5), &Paint::from(color));
                }
            }
        }

        cx.canvas.pop_clip();
        cx.canvas
            .stroke_round_rect(b, radii, 1.0, &Paint::from(theme.border()));
    }

    fn is_focusable(&self) -> bool {
        true
    }

    fn take_focus_request(&mut self) -> bool {
        self.focus.as_ref().is_some_and(crate::FocusHandle::take)
    }

    fn accessibility(&self, node: &mut crate::access::AccessNode) {
        node.role = Some(crate::access::AccessRole::Group);
        if let Some(idx) = self.active_index() {
            node.value = Some(alloc::format!("Slide {} of {}", idx + 1, self.slides.len()));
        }
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        let b = self.bounds.get();
        let cur = self.active_index().unwrap_or(0) as i32;
        match event {
            Event::MousePress {
                pos,
                button: MouseButton::Left,
            } if b.contains(*pos) => {
                if self.slides.len() > 1 {
                    if self.show_arrows && self.prev_rect().contains(*pos) {
                        self.go_to(cur - 1, cx);
                        return true;
                    }
                    if self.show_arrows && self.next_rect().contains(*pos) {
                        self.go_to(cur + 1, cx);
                        return true;
                    }
                    if self.show_dots {
                        for i in 0..self.slides.len() {
                            if self.dot_rect(i).inset(-3.0).contains(*pos) {
                                self.go_to(i as i32, cx);
                                return true;
                            }
                        }
                    }
                }
                if let Some(idx) = self.active_index() {
                    if self.slides[idx].event(event, cx) {
                        return true;
                    }
                }
                self.drag_start = Some(pos.x);
                true
            }
            Event::MouseRelease {
                pos,
                button: MouseButton::Left,
            } => {
                if let Some(start_x) = self.drag_start.take() {
                    let dx = pos.x - start_x;
                    if dx <= -SWIPE_THRESHOLD {
                        self.go_to(cur + 1, cx);
                        return true;
                    } else if dx >= SWIPE_THRESHOLD {
                        self.go_to(cur - 1, cx);
                        return true;
                    }
                }
                if let Some(idx) = self.active_index() {
                    return self.slides[idx].event(event, cx);
                }
                false
            }
            Event::TouchBegin { finger_id, pos } if b.contains(*pos) => {
                if self.slides.len() > 1 {
                    if self.show_arrows && self.prev_rect().contains(*pos) {
                        self.go_to(cur - 1, cx);
                        return true;
                    }
                    if self.show_arrows && self.next_rect().contains(*pos) {
                        self.go_to(cur + 1, cx);
                        return true;
                    }
                }
                self.active_finger = Some(*finger_id);
                self.drag_start = Some(pos.x);
                if let Some(idx) = self.active_index() {
                    self.slides[idx].event(event, cx);
                }
                true
            }
            Event::TouchEnd { finger_id, pos } if self.active_finger == Some(*finger_id) => {
                self.active_finger = None;
                if let Some(start_x) = self.drag_start.take() {
                    let dx = pos.x - start_x;
                    if dx <= -SWIPE_THRESHOLD {
                        self.go_to(cur + 1, cx);
                        return true;
                    } else if dx >= SWIPE_THRESHOLD {
                        self.go_to(cur - 1, cx);
                        return true;
                    }
                }
                if let Some(idx) = self.active_index() {
                    return self.slides[idx].event(event, cx);
                }
                false
            }
            Event::TouchCancel { finger_id } if self.active_finger == Some(*finger_id) => {
                self.active_finger = None;
                self.drag_start = None;
                if let Some(idx) = self.active_index() {
                    return self.slides[idx].event(event, cx);
                }
                false
            }
            Event::Blur => {
                self.active_finger = None;
                self.drag_start = None;
                false
            }
            Event::KeyPress { key, .. } => {
                let len = self.slides.len() as i32;
                if len <= 1 {
                    return false;
                }
                match key {
                    KeyCode::Left => self.go_to(cur - 1, cx),
                    KeyCode::Right => self.go_to(cur + 1, cx),
                    KeyCode::Home => self.go_to(0, cx),
                    KeyCode::End => self.go_to(len - 1, cx),
                    _ => return false,
                }
                true
            }
            _ => {
                if let Some(idx) = self.active_index() {
                    self.slides[idx].event(event, cx)
                } else {
                    false
                }
            }
        }
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let mut handles = self
            .focus
            .as_ref()
            .map_or_else(Vec::new, |f| f.watch(&region));
        handles.push(
            self.current
                .subscribe(move || region.borrow_mut().request_layout()),
        );
        handles
    }

    fn child_count(&self) -> usize {
        self.slides.len()
    }

    fn child(&self, index: usize) -> Option<&dyn Node> {
        (self.active_index() == Some(index))
            .then(|| self.slides.get(index).map(|s| &**s))
            .flatten()
    }

    fn child_mut(&mut self, index: usize) -> Option<&mut dyn Node> {
        if self.active_index() != Some(index) {
            return None;
        }
        self.slides.get_mut(index).map(|s| &mut **s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signal::Signal;
    use crate::testing::Harness;
    use crate::widgets::Text;

    #[test]
    fn carousel_switches_slides_with_arrows_and_loop() {
        let cur = Signal::new(0);
        let mut h = Harness::new(
            Carousel::new(&cur)
                .width(240.0)
                .height(120.0)
                .loop_around()
                .child(Text::new("One"))
                .child(Text::new("Two")),
            (260, 140),
        );
        let s0 = h.frame();
        // Click next arrow (right edge of 240px carousel)
        h.click(220.0, 60.0);
        assert_eq!(*cur.get(), 1);
        assert_ne!(h.frame(), s0);
        // Click next arrow again -> wraps to 0
        h.click(220.0, 60.0);
        assert_eq!(*cur.get(), 0);
    }
}
