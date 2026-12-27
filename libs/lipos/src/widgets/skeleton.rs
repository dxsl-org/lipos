// SPDX-License-Identifier: MIT OR Apache-2.0
//! Skeleton — loading placeholder block with optional reduced-motion-aware pulse.

extern crate alloc;
use alloc::{rc::Rc, vec::Vec};
use core::cell::Cell;

use crate::canvas::{Color, Paint, Radii};
use crate::dirty::{Clock, DirtyRegion};
use crate::event::{Event, EventCx};
use crate::layout::{Constraints, Length, Point, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::{Signal, SubscriptionHandle};

const STEP_MS: u32 = 80;
/// 16-step smooth pulse alpha table (0..=255), avoiding runtime trig drift.
const PULSE: [u8; 16] = [
    20, 32, 56, 90, 130, 170, 204, 228, 240, 228, 204, 170, 130, 90, 56, 32,
];

struct PulseClock {
    elapsed: Cell<u32>,
    phase: Signal<usize>,
    active: Cell<bool>,
}

impl Clock for PulseClock {
    fn advance(&self, dt_ms: u32) {
        if !self.active.get() {
            return;
        }
        let elapsed = self.elapsed.get().saturating_add(dt_ms);
        self.elapsed.set(elapsed % STEP_MS);
        let steps = (elapsed / STEP_MS) as usize;
        if steps > 0 {
            self.phase.update(|p| *p = (*p + steps) % PULSE.len());
        }
    }

    fn next_deadline(&self) -> Option<u32> {
        self.active.get().then(|| STEP_MS - self.elapsed.get())
    }
}

/// Loading placeholder rectangle or circle that gently pulses while animated.
pub struct Skeleton {
    width: Length,
    height: Length,
    circle: bool,
    animated: bool,
    clock: Rc<PulseClock>,
    bounds: Cell<Rect>,
}

impl Default for Skeleton {
    fn default() -> Self {
        Self::new()
    }
}

impl Skeleton {
    /// A full-width 16 px tall animated skeleton bar.
    pub fn new() -> Self {
        Self {
            width: Length::Fill,
            height: Length::Fixed(16.0),
            circle: false,
            animated: true,
            clock: Rc::new(PulseClock {
                elapsed: Cell::new(0),
                phase: Signal::new(0),
                active: Cell::new(true),
            }),
            bounds: Cell::new(Rect::ZERO),
        }
    }

    /// Width of the placeholder (default: [`Length::Fill`]).
    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    /// Height of the placeholder (default: `16.0` px).
    pub fn height(mut self, height: impl Into<Length>) -> Self {
        self.height = height.into();
        self
    }

    /// Render as a circle / pill (`radius = min(w, h) / 2`).
    pub fn circle(mut self) -> Self {
        self.circle = true;
        self
    }

    /// Whether the placeholder pulses (default: `true`; respects reduced motion).
    pub fn animated(mut self, animated: bool) -> Self {
        self.animated = animated;
        self
    }
}

impl Node for Skeleton {
    fn layout(&mut self, constraints: Constraints, _cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let natural_w = if self.circle { 40.0 } else { 160.0 };
        let natural_h = if self.circle { 40.0 } else { 16.0 };
        let w = self.width.resolve(constraints.max.w, natural_w);
        let h = self.height.resolve(constraints.max.h, natural_h);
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
        let radii = if self.circle {
            Radii::all(b.w.min(b.h) * 0.5)
        } else {
            theme.shape().control()
        };
        let base = theme.button_normal();
        let fill = if self.animated && !crate::theme::reduced_motion() {
            let alpha = PULSE[*self.clock.phase.get() % PULSE.len()] / 3;
            Color::blend_over(theme.border().with_alpha(alpha), base)
        } else {
            base
        };
        cx.canvas.fill_round_rect(b, radii, &Paint::from(fill));
    }

    fn event(&mut self, _event: &Event, _cx: &EventCx<'_>) -> bool {
        false
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let active = self.animated && !crate::theme::reduced_motion();
        self.clock.active.set(active);
        if !active {
            return Vec::new();
        }
        let clock: Rc<dyn Clock> = self.clock.clone();
        region.borrow_mut().add_clock(&clock);
        let b = self.bounds.get();
        alloc::vec![self
            .clock
            .phase
            .subscribe(move || region.borrow_mut().mark(b))]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Harness;

    #[test]
    fn static_skeleton_schedules_no_clock_and_animated_advances() {
        let mut h = Harness::new(
            Skeleton::new().width(80.0).height(16.0).animated(false),
            (100, 30),
        );
        h.frame();
        assert_eq!(h.app().next_deadline(), None);

        let mut anim = Harness::new(Skeleton::new().width(80.0).height(16.0), (100, 30));
        let first = anim.frame();
        assert_eq!(anim.app().next_deadline(), Some(STEP_MS));
        anim.advance(STEP_MS * 4);
        assert!(anim.frame() != first);
    }
}
