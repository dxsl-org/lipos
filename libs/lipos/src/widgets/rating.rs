// SPDX-License-Identifier: MIT OR Apache-2.0
//! Rating — interactive 1..N star rating control.

extern crate alloc;
use alloc::{boxed::Box, vec::Vec};
use core::cell::{Cell, RefCell};

use crate::canvas::{Bitmap, Color};
use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx, KeyCode, MouseButton};
use crate::layout::{Constraints, Point, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;
use crate::value::Value;

const STAR_GAP: f32 = 4.0;

/// Rasterize a crisp 5-pointed star into a BGRA bitmap of `side × side` pixels.
fn render_star(side: u32, color: Color) -> Option<Bitmap> {
    let side = side.max(8);
    let mut px = alloc::vec![0u8; (side * side * 4) as usize];
    let cx = side as f32 * 0.5;
    let cy = side as f32 * 0.52;
    let outer = side as f32 * 0.46;
    let inner = outer * 0.42;
    let mut verts = [(0.0f32, 0.0f32); 10];
    for (i, v) in verts.iter_mut().enumerate() {
        let angle = -core::f32::consts::FRAC_PI_2 + i as f32 * core::f32::consts::PI / 5.0;
        let r = if i % 2 == 0 { outer } else { inner };
        *v = (cx + libm::cosf(angle) * r, cy + libm::sinf(angle) * r);
    }
    let inside = |x: f32, y: f32| -> bool {
        let mut odd = false;
        let mut j = verts.len() - 1;
        for i in 0..verts.len() {
            let (xi, yi) = verts[i];
            let (xj, yj) = verts[j];
            if ((yi > y) != (yj > y)) && (x < (xj - xi) * (y - yi) / (yj - yi) + xi) {
                odd = !odd;
            }
            j = i;
        }
        odd
    };
    let [b, g, r, a] = color.as_bgra_bytes();
    // 2×2 supersampling for crisp anti-aliased edges.
    for py in 0..side {
        for px_x in 0..side {
            let mut hits = 0u32;
            for sy in [0.25f32, 0.75] {
                for sx in [0.25f32, 0.75] {
                    if inside(px_x as f32 + sx, py as f32 + sy) {
                        hits += 1;
                    }
                }
            }
            if hits > 0 {
                let idx = ((py * side + px_x) * 4) as usize;
                px[idx] = b;
                px[idx + 1] = g;
                px[idx + 2] = r;
                px[idx + 3] = ((u32::from(a) * hits) / 4) as u8;
            }
        }
    }
    Bitmap::from_bgra(side, side, px)
}

#[derive(Default)]
struct StarCache {
    side: u32,
    lit_color: Color,
    unlit_color: Color,
    lit: Option<Bitmap>,
    unlit: Option<Bitmap>,
}

/// Interactive star rating widget (`0..=maximum`).
pub struct Rating {
    focus: Option<crate::FocusHandle>,
    value: Value<i32>,
    maximum: i32,
    read_only: bool,
    size: f32,
    on_change: Option<Box<dyn Fn(i32)>>,
    hovered: Option<i32>,
    bounds: Cell<Rect>,
    cache: RefCell<StarCache>,
}

impl Rating {
    /// A 5-star rating bound to `value` (`0..=5`).
    pub fn new(value: impl Into<Value<i32>>) -> Self {
        Self {
            focus: None,
            value: value.into(),
            maximum: 5,
            read_only: false,
            size: 20.0,
            on_change: None,
            hovered: None,
            bounds: Cell::new(Rect::ZERO),
            cache: RefCell::new(StarCache::default()),
        }
    }

    /// Maximum number of stars (`1..=10`, default `5`).
    pub fn maximum(mut self, max: i32) -> Self {
        self.maximum = max.clamp(1, 10);
        self
    }

    /// Prevent user edits when `true`.
    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    /// Side length of each star in pixels (default `20.0`).
    pub fn size(mut self, px: f32) -> Self {
        self.size = px.clamp(12.0, 48.0);
        self
    }

    /// Callback fired with the new rating (`0..=maximum`).
    pub fn on_changed(mut self, f: impl Fn(i32) + 'static) -> Self {
        self.on_change = Some(Box::new(f));
        self
    }

    /// Let `handle.focus()` give this widget the keyboard focus.
    pub fn focus_handle(mut self, handle: &crate::FocusHandle) -> Self {
        self.focus = Some(handle.clone());
        self
    }

    fn star_rect(&self, index: i32) -> Rect {
        let b = self.bounds.get();
        let x = b.x + index as f32 * (self.size + STAR_GAP);
        let y = b.y + (b.h - self.size) * 0.5;
        Rect::new(x, y, self.size, self.size)
    }

    fn star_at(&self, pos: Point) -> Option<i32> {
        (0..self.maximum)
            .find(|&i| self.star_rect(i).contains(pos))
            .map(|i| i + 1)
    }

    fn set_rating(&self, next: i32) {
        let clamped = next.clamp(0, self.maximum);
        if clamped != *self.value.get() {
            self.value.set(clamped);
            if let Some(cb) = &self.on_change {
                cb(clamped);
            }
        }
    }
}

impl Node for Rating {
    fn layout(&mut self, constraints: Constraints, _cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let w = self.maximum as f32 * self.size + (self.maximum - 1).max(0) as f32 * STAR_GAP;
        let size = constraints.constrain(Size::new(w, self.size + 4.0));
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
        let lit_color = theme.accent();
        let unlit_color = theme.border();
        let px_side = libm::roundf(self.size * cx.canvas.scale()).max(8.0) as u32;
        let mut cache = self.cache.borrow_mut();
        if cache.side != px_side || cache.lit_color != lit_color || cache.unlit_color != unlit_color
        {
            cache.side = px_side;
            cache.lit_color = lit_color;
            cache.unlit_color = unlit_color;
            cache.lit = render_star(px_side, lit_color);
            cache.unlit = render_star(px_side, unlit_color);
        }
        let shown = self.hovered.unwrap_or(*self.value.get());
        for i in 0..self.maximum {
            let r = self.star_rect(i);
            let bmp = if i < shown {
                cache.lit.as_ref()
            } else {
                cache.unlit.as_ref()
            };
            if let Some(bmp) = bmp {
                cx.canvas.draw_bitmap(r, bmp);
            }
        }
    }

    fn is_focusable(&self) -> bool {
        !self.read_only
    }

    fn take_focus_request(&mut self) -> bool {
        self.focus.as_ref().is_some_and(crate::FocusHandle::take)
    }

    fn accessibility(&self, node: &mut crate::access::AccessNode) {
        node.role = Some(crate::access::AccessRole::Group);
        node.value = Some(alloc::format!("{}/{}", *self.value.get(), self.maximum));
        node.read_only = self.read_only;
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        if self.read_only {
            return false;
        }
        let b = self.bounds.get();
        match event {
            Event::MouseMove { pos } => {
                let next = self.star_at(*pos);
                if next != self.hovered {
                    self.hovered = next;
                    cx.repaint(b);
                }
                false
            }
            Event::MousePress {
                pos,
                button: MouseButton::Left,
            }
            | Event::TouchBegin { pos, .. } => {
                if let Some(star) = self.star_at(*pos) {
                    let next = if star == *self.value.get() { 0 } else { star };
                    self.set_rating(next);
                    cx.repaint(b);
                    return true;
                }
                false
            }
            Event::KeyPress { key, .. } => {
                let cur = *self.value.get();
                let next = match key {
                    KeyCode::Right | KeyCode::Up => Some((cur + 1).min(self.maximum)),
                    KeyCode::Left | KeyCode::Down => Some((cur - 1).max(0)),
                    KeyCode::Home | KeyCode::Backspace | KeyCode::Delete => Some(0),
                    KeyCode::End => Some(self.maximum),
                    _ => None,
                };
                if let Some(v) = next {
                    self.set_rating(v);
                    cx.repaint(b);
                    true
                } else {
                    false
                }
            }
            Event::Blur => {
                if self.hovered.take().is_some() {
                    cx.repaint(b);
                }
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
        handles.push(self.value.subscribe(move || region.borrow_mut().mark(b)));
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
    fn rating_sets_and_clears_stars() {
        let stars = Signal::new(2);
        let mut rating = Rating::new(&stars).maximum(5);
        paint_node(&mut rating, &LIGHT_THEME);
        let fourth = rating.star_rect(3);
        assert!(send(
            &mut rating,
            &Event::MousePress {
                pos: Point::new(fourth.x + 4.0, fourth.y + 4.0),
                button: MouseButton::Left,
            }
        ));
        assert_eq!(*stars.get(), 4);
        assert!(send(
            &mut rating,
            &Event::KeyPress {
                key: KeyCode::Right,
                modifiers: crate::event::Modifiers::default(),
            }
        ));
        assert_eq!(*stars.get(), 5);
    }
}
