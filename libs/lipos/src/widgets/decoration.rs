// SPDX-License-Identifier: MIT OR Apache-2.0
//! Decoration — background, rounded corners, border, opacity and clipping
//! around any widget. In `.lps` these are properties of every element.

extern crate alloc;
use alloc::{boxed::Box, vec::Vec};
use core::cell::Cell;

use crate::canvas::{Color, Paint, Radii};
use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx};
use crate::layout::{Constraints, Rect, Size};
use crate::node::{IntoNode, Node};
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;
use crate::value::Value;

/// How a decorated box looks. `None` colors come from the theme when
/// `themed` (a [`Card`](super::Card)), else draw nothing.
pub(crate) struct Look {
    pub background: Option<Value<Paint>>,
    pub radius: Value<f32>,
    pub border_width: Value<f32>,
    pub border_color: Option<Value<Color>>,
    pub opacity: Value<f32>,
    pub clip: Value<bool>,
    pub themed: bool,
}

impl Look {
    pub(crate) fn plain() -> Self {
        Self {
            background: None,
            radius: Value::constant(0.0),
            border_width: Value::constant(0.0),
            border_color: None,
            opacity: Value::constant(1.0),
            clip: Value::constant(false),
            themed: false,
        }
    }

    /// Paint the box at `b` around `content`: background, content (clipped
    /// to the rounded box when `clip`), border, all in one opacity group.
    pub(crate) fn paint(
        &self,
        b: Rect,
        cx: &mut RenderCtx<'_>,
        content: impl FnOnce(&mut RenderCtx<'_>),
    ) {
        let alpha = *self.opacity.get();
        if alpha <= 0.0 {
            return;
        }
        let group = alpha < 1.0;
        if group {
            cx.canvas.push_opacity(alpha);
        }
        let radii = Radii::all(*self.radius.get());
        let background = match &self.background {
            Some(paint) => Some(paint.get().clone()),
            None if self.themed => Some(Paint::Solid(cx.theme.surface())),
            None => None,
        };
        if let Some(paint) = background.filter(|p| !p.is_transparent()) {
            cx.canvas.fill_round_rect(b, radii, &paint);
        }
        if *self.clip.get() {
            cx.canvas.push_clip(b, radii);
            content(cx);
            cx.canvas.pop_clip();
        } else {
            content(cx);
        }
        let width = *self.border_width.get();
        let color = match &self.border_color {
            Some(c) => Some(*c.get()),
            None if self.themed => Some(cx.theme.border()),
            None => None,
        };
        if let Some(color) = color.filter(|c| width > 0.0 && c.a() > 0) {
            cx.canvas
                .stroke_round_rect(b, radii, width, &Paint::Solid(color));
        }
        if group {
            cx.canvas.pop_opacity();
        }
    }

    /// Repaint `bounds` when any part of the look changes.
    pub(crate) fn watch(&self, bounds: Rect, region: &DirtyRegion) -> Vec<SubscriptionHandle> {
        let mark = || {
            let region = region.clone();
            move || region.borrow_mut().mark(bounds)
        };
        let mut handles = alloc::vec![
            self.radius.subscribe(mark()),
            self.border_width.subscribe(mark()),
            self.opacity.subscribe(mark()),
            self.clip.subscribe(mark()),
        ];
        if let Some(b) = &self.background {
            handles.push(b.subscribe(mark()));
        }
        if let Some(c) = &self.border_color {
            handles.push(c.subscribe(mark()));
        }
        handles
    }
}

/// Draws a box behind, around and over `child`, which keeps its own layout:
/// a background (a color or a gradient), rounded corners, a border along the
/// inside edge, an opacity for the whole group, and clipping of the child to
/// the rounded box.
///
/// ```
/// use lipos::prelude::*;
///
/// let badge = Decoration::new(Text::new("New"))
///     .background(Paint::linear(90.0, [Color::rgb(255, 80, 0), Color::rgb(255, 0, 120)]))
///     .border_radius(6.0)
///     .opacity(0.9);
/// # let _ = badge;
/// ```
pub struct Decoration {
    child: Box<dyn Node>,
    look: Look,
    bounds_cache: Cell<Rect>,
}

impl Decoration {
    /// `child` with nothing drawn around it yet.
    pub fn new(child: impl IntoNode) -> Self {
        Self {
            child: child.into_node(),
            look: Look::plain(),
            bounds_cache: Cell::new(Rect::ZERO),
        }
    }

    /// Fill behind the child: a [`Color`] or a [`Paint`] (gradient).
    pub fn background(mut self, paint: impl Into<Value<Paint>>) -> Self {
        self.look.background = Some(paint.into());
        self
    }

    /// Radius of every corner, in pixels.
    pub fn border_radius(mut self, radius: impl Into<Value<f32>>) -> Self {
        self.look.radius = radius.into();
        self
    }

    /// Border width in pixels (drawn inside the box); 0 draws none.
    pub fn border_width(mut self, width: impl Into<Value<f32>>) -> Self {
        self.look.border_width = width.into();
        self
    }

    /// Border color.
    pub fn border_color(mut self, color: impl Into<Value<Color>>) -> Self {
        self.look.border_color = Some(color.into());
        self
    }

    /// Opacity of the box and the child together, 0 (invisible) to 1.
    pub fn opacity(mut self, opacity: impl Into<Value<f32>>) -> Self {
        self.look.opacity = opacity.into();
        self
    }

    /// Clip the child to the rounded box.
    pub fn clip(mut self, clip: impl Into<Value<bool>>) -> Self {
        self.look.clip = clip.into();
        self
    }
}

impl Node for Decoration {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let size = self.child.layout(constraints, cx);
        self.bounds_cache
            .set(Rect::from_origin_size(constraints.origin, size));
        size
    }

    fn measure(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        self.child.measure(constraints, cx)
    }

    fn bounds(&self) -> Rect {
        self.bounds_cache.get()
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let child = &self.child;
        self.look
            .paint(self.bounds_cache.get(), cx, |cx| child.paint(cx));
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        self.child.event(event, cx)
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        self.look.watch(self.bounds_cache.get(), &region)
    }

    fn child_count(&self) -> usize {
        1
    }

    fn child(&self, index: usize) -> Option<&dyn Node> {
        (index == 0).then_some(&*self.child)
    }

    fn child_mut(&mut self, index: usize) -> Option<&mut dyn Node> {
        (index == 0).then_some(&mut *self.child)
    }
}

#[cfg(test)]
#[path = "decoration_tests.rs"]
mod tests;
