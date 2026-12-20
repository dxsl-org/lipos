// SPDX-License-Identifier: MIT OR Apache-2.0
//! Shared `no_std` touch-drag and `dt_ms`-driven fling physics for scrollable
//! containers (`ScrollArea`, `ListView`, `VirtualListView`, `MessageList`).

extern crate alloc;
use core::cell::{Cell, RefCell};

use crate::dirty::{Clock, DirtyRegion};
use crate::event::Event;
use crate::layout::{Point, Rect};

/// Movement threshold (logical pixels) before a touch becomes a scroll drag.
pub(crate) const TOUCH_SLOP: f32 = 8.0;

/// Exponential fling decay time constant (milliseconds).
const FRICTION_TAU_MS: f32 = 325.0;

/// Velocity below which a fling settles to rest (logical px / s).
const MIN_VELOCITY: f32 = 15.0;

/// Cap on fling speed (logical px / s).
const MAX_VELOCITY: f32 = 6000.0;

/// Default frame interval (ms) when multiple moves arrive within one tick.
const DEFAULT_SAMPLE_MS: f32 = 16.0;

/// What a container should do with a touch event offered to [`TouchScroller`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum TouchScrollAction {
    /// Not scrolling yet (or unrelated event); pass to children.
    PassToChild,
    /// Drag just crossed [`TOUCH_SLOP`]: cancel `finger_id` in children and
    /// scroll content by `delta` (positive `delta.y` = finger moved down).
    CancelChildAndScroll { finger_id: u64, delta: Point },
    /// Dragging continues; scroll content by `delta`.
    Scroll(Point),
    /// Event was consumed by the scroller (e.g. halted an active fling or
    /// finished a drag).
    Consume,
}

/// Touch-drag and exponential fling state driven by `App`'s `Clock`.
pub(crate) struct TouchScroller {
    finger: Cell<Option<u64>>,
    start: Cell<Point>,
    last: Cell<Point>,
    dragging: Cell<bool>,
    /// Accumulated ms since the last move sample while touching.
    since_move_ms: Cell<u32>,
    /// Smoothed touch velocity (logical px / s, in finger-move direction).
    vel: Cell<Point>,
    /// Fling delta accumulated by [`Clock::advance`] waiting to be applied.
    pending_step: Cell<Point>,
    /// Whether `Clock::advance` should call `request_layout_in_place` (`true`)
    /// or `mark(bounds)` (`false`, for widgets that paint directly from offset).
    in_place: bool,
    bounds: Cell<Rect>,
    region: RefCell<Option<DirtyRegion>>,
}

impl TouchScroller {
    /// A scroller that notifies via `request_layout_in_place` (`ScrollArea`,
    /// `VirtualListView`, `MessageList`).
    pub(crate) fn in_place() -> Self {
        Self::new(true)
    }

    /// A scroller that repaints its bounds directly (`ListView`).
    pub(crate) fn repaint_only() -> Self {
        Self::new(false)
    }

    fn new(in_place: bool) -> Self {
        Self {
            finger: Cell::new(None),
            start: Cell::new(Point::ZERO),
            last: Cell::new(Point::ZERO),
            dragging: Cell::new(false),
            since_move_ms: Cell::new(0),
            vel: Cell::new(Point::ZERO),
            pending_step: Cell::new(Point::ZERO),
            in_place,
            bounds: Cell::new(Rect::ZERO),
            region: RefCell::new(None),
        }
    }

    /// Register the dirty region and bounds for fling clock notifications.
    pub(crate) fn watch(&self, region: DirtyRegion, bounds: Rect) {
        self.bounds.set(bounds);
        *self.region.borrow_mut() = Some(region);
    }

    /// Whether a fling is currently coasting.
    pub(crate) fn is_flinging(&self) -> bool {
        !self.dragging.get() && (self.vel.get().x != 0.0 || self.vel.get().y != 0.0)
    }

    /// Whether a fling step is waiting to be applied.
    pub(crate) fn has_step(&self) -> bool {
        let s = self.pending_step.get();
        s.x != 0.0 || s.y != 0.0
    }

    /// Take and clear the pending fling displacement (finger-move direction).
    pub(crate) fn take_step(&self) -> Point {
        self.pending_step.replace(Point::ZERO)
    }

    /// Halt any running fling (e.g. when hitting scroll bounds or on wheel).
    pub(crate) fn stop_fling(&self) {
        self.vel.set(Point::ZERO);
        self.pending_step.set(Point::ZERO);
    }

    /// Release active touch tracking (e.g. when a child captured a handle drag).
    pub(crate) fn cancel_finger(&self) {
        self.finger.set(None);
        self.dragging.set(false);
    }

    /// Process one input event for a container spanning `bounds`.
    pub(crate) fn on_event(
        &self,
        event: &Event,
        bounds: Rect,
        allow_x: bool,
        allow_y: bool,
    ) -> TouchScrollAction {
        if event
            .pointer_pos()
            .is_some_and(|p| !p.x.is_finite() || !p.y.is_finite())
        {
            return TouchScrollAction::Consume;
        }
        match *event {
            Event::TouchBegin { pos, finger_id } if bounds.contains(pos) => {
                if self.finger.get().is_some() && self.finger.get() != Some(finger_id) {
                    return if self.dragging.get() {
                        TouchScrollAction::Consume
                    } else {
                        TouchScrollAction::PassToChild
                    };
                }
                let was_flinging = self.is_flinging();
                self.stop_fling();
                if self.finger.get().is_none() {
                    self.finger.set(Some(finger_id));
                    self.start.set(pos);
                    self.last.set(pos);
                    self.dragging.set(false);
                    self.since_move_ms.set(0);
                }
                if was_flinging {
                    // Tapping a coasting list halts it without activating a row.
                    self.dragging.set(true);
                    TouchScrollAction::Consume
                } else {
                    TouchScrollAction::PassToChild
                }
            }
            Event::TouchMove { pos, finger_id } if self.finger.get() == Some(finger_id) => {
                let last = self.last.get();
                let step = Point::new(pos.x - last.x, pos.y - last.y);
                if !self.dragging.get() {
                    let start = self.start.get();
                    let dx = if allow_x { pos.x - start.x } else { 0.0 };
                    let dy = if allow_y { pos.y - start.y } else { 0.0 };
                    if dx * dx + dy * dy < TOUCH_SLOP * TOUCH_SLOP {
                        return TouchScrollAction::PassToChild;
                    }
                    self.dragging.set(true);
                    self.last.set(pos);
                    let total = Point::new(
                        if allow_x { pos.x - start.x } else { 0.0 },
                        if allow_y { pos.y - start.y } else { 0.0 },
                    );
                    self.record_velocity(total);
                    return TouchScrollAction::CancelChildAndScroll {
                        finger_id,
                        delta: total,
                    };
                }
                self.last.set(pos);
                let delta = Point::new(
                    if allow_x { step.x } else { 0.0 },
                    if allow_y { step.y } else { 0.0 },
                );
                self.record_velocity(delta);
                TouchScrollAction::Scroll(delta)
            }
            Event::TouchEnd { finger_id, .. } if self.finger.get() == Some(finger_id) => {
                self.finger.set(None);
                let was_dragging = self.dragging.replace(false);
                if was_dragging {
                    // Drop stale velocity if finger paused > 100 ms before lift.
                    if self.since_move_ms.get() > 100 {
                        self.vel.set(Point::ZERO);
                    }
                    TouchScrollAction::Consume
                } else {
                    self.vel.set(Point::ZERO);
                    TouchScrollAction::PassToChild
                }
            }
            Event::TouchCancel { finger_id } if self.finger.get() == Some(finger_id) => {
                self.finger.set(None);
                let was_dragging = self.dragging.replace(false);
                self.stop_fling();
                if was_dragging {
                    TouchScrollAction::Consume
                } else {
                    TouchScrollAction::PassToChild
                }
            }
            Event::TouchMove { pos, finger_id } | Event::TouchEnd { pos, finger_id }
                if self.dragging.get()
                    && self.finger.get().is_some_and(|f| f != finger_id)
                    && bounds.contains(pos) =>
            {
                TouchScrollAction::Consume
            }
            _ => TouchScrollAction::PassToChild,
        }
    }

    fn record_velocity(&self, delta: Point) {
        if !delta.x.is_finite() || !delta.y.is_finite() {
            return;
        }
        let elapsed = self.since_move_ms.replace(0);
        let dt_ms = if elapsed == 0 {
            DEFAULT_SAMPLE_MS
        } else {
            (elapsed as f32).clamp(4.0, 100.0)
        };
        let inst_x = (delta.x * 1000.0 / dt_ms).clamp(-MAX_VELOCITY, MAX_VELOCITY);
        let inst_y = (delta.y * 1000.0 / dt_ms).clamp(-MAX_VELOCITY, MAX_VELOCITY);
        let prev = self.vel.get();
        let smooth = |inst: f32, old: f32| {
            if old == 0.0 {
                inst
            } else {
                (inst * 0.65 + old * 0.35).clamp(-MAX_VELOCITY, MAX_VELOCITY)
            }
        };
        self.vel.set(Point::new(
            if delta.x == 0.0 {
                0.0
            } else {
                smooth(inst_x, prev.x)
            },
            if delta.y == 0.0 {
                0.0
            } else {
                smooth(inst_y, prev.y)
            },
        ));
    }
}

impl Clock for TouchScroller {
    fn advance(&self, dt_ms: u32) {
        if dt_ms == 0 {
            return;
        }
        if self.finger.get().is_some() {
            self.since_move_ms
                .set(self.since_move_ms.get().saturating_add(dt_ms));
            return;
        }
        let vel = self.vel.get();
        if !vel.x.is_finite() || !vel.y.is_finite() {
            self.stop_fling();
            return;
        }
        if vel.x == 0.0 && vel.y == 0.0 {
            return;
        }
        let tau_s = FRICTION_TAU_MS / 1000.0;
        let decay = libm::expf(-(dt_ms as f32) / FRICTION_TAU_MS);
        let factor = tau_s * (1.0 - decay);
        let step_x = vel.x * factor;
        let step_y = vel.y * factor;
        let next_x = vel.x * decay;
        let next_y = vel.y * decay;
        let vx = if next_x.abs() < MIN_VELOCITY {
            0.0
        } else {
            next_x
        };
        let vy = if next_y.abs() < MIN_VELOCITY {
            0.0
        } else {
            next_y
        };
        self.vel.set(Point::new(vx, vy));
        let cur = self.pending_step.get();
        self.pending_step
            .set(Point::new(cur.x + step_x, cur.y + step_y));
        if let Some(region) = &*self.region.borrow() {
            let mut dirty = region.borrow_mut();
            dirty.mark(self.bounds.get());
            if self.in_place {
                dirty.request_layout_in_place();
            }
        }
    }

    fn next_deadline(&self) -> Option<u32> {
        self.is_flinging().then_some(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slop_separates_tap_from_scroll_and_cancels_child() {
        let scroller = TouchScroller::in_place();
        let bounds = Rect::new(0.0, 0.0, 200.0, 400.0);
        let fid = 42_u64;
        assert_eq!(
            scroller.on_event(
                &Event::TouchBegin {
                    pos: Point::new(50.0, 100.0),
                    finger_id: fid
                },
                bounds,
                false,
                true
            ),
            TouchScrollAction::PassToChild
        );
        // Small jitter below slop stays a tap.
        assert_eq!(
            scroller.on_event(
                &Event::TouchMove {
                    pos: Point::new(50.0, 104.0),
                    finger_id: fid
                },
                bounds,
                false,
                true
            ),
            TouchScrollAction::PassToChild
        );
        // Crossing 8px triggers CancelChildAndScroll with non-zero finger_id.
        assert_eq!(
            scroller.on_event(
                &Event::TouchMove {
                    pos: Point::new(50.0, 88.0),
                    finger_id: fid
                },
                bounds,
                false,
                true
            ),
            TouchScrollAction::CancelChildAndScroll {
                finger_id: fid,
                delta: Point::new(0.0, -12.0),
            }
        );
        assert_eq!(
            scroller.on_event(
                &Event::TouchEnd {
                    pos: Point::new(50.0, 88.0),
                    finger_id: fid
                },
                bounds,
                false,
                true
            ),
            TouchScrollAction::Consume
        );
        assert!(scroller.is_flinging());
        // Fling decays to idle in finite time.
        for _ in 0..200 {
            scroller.advance(16);
        }
        assert!(!scroller.is_flinging());
        assert_eq!(scroller.next_deadline(), None);
    }
}
