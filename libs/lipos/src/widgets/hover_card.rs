// SPDX-License-Identifier: MIT OR Apache-2.0
//! HoverCard — interactive floating popover card opened after hovering its
//! trigger, staying open while the pointer is over either the trigger or card.

extern crate alloc;
use alloc::{boxed::Box, rc::Rc, vec::Vec};
use core::cell::Cell;

use crate::dirty::{Clock, DirtyRegion};
use crate::event::{Event, EventCx};
use crate::layout::{Constraints, Point, Rect, Size};
use crate::node::{IntoNode, Node};
use crate::popup::PopupHandle;
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;
use crate::widgets::{Card, PopupAnchor};

struct HoverState {
    open_delay: Cell<u32>,
    close_delay: Cell<u32>,
    over_trigger: Cell<bool>,
    over_card: Cell<bool>,
    waited_open: Cell<u32>,
    waited_close: Cell<u32>,
    popup: PopupHandle,
}

impl Clock for HoverState {
    fn advance(&self, dt_ms: u32) {
        let hovered = self.over_trigger.get() || self.over_card.get();
        if self.popup.is_open() {
            if hovered {
                self.waited_close.set(0);
            } else {
                let w = self.waited_close.get().saturating_add(dt_ms);
                self.waited_close.set(w);
                if w >= self.close_delay.get() {
                    self.waited_close.set(0);
                    self.over_card.set(false);
                    self.popup.close();
                }
            }
        } else if self.over_trigger.get() {
            let w = self.waited_open.get().saturating_add(dt_ms);
            self.waited_open.set(w);
            if w >= self.open_delay.get() {
                self.waited_open.set(0);
                self.popup.show();
            }
        }
    }

    fn next_deadline(&self) -> Option<u32> {
        if self.popup.is_open() {
            let hovered = self.over_trigger.get() || self.over_card.get();
            (!hovered).then(|| {
                self.close_delay
                    .get()
                    .saturating_sub(self.waited_close.get())
            })
        } else if self.over_trigger.get() {
            Some(self.open_delay.get().saturating_sub(self.waited_open.get()))
        } else {
            None
        }
    }
}

/// Wrapper inside the popup tracking whether the pointer rests on the card.
struct HoverCardBody {
    inner: Box<dyn Node>,
    state: Rc<HoverState>,
}

impl Node for HoverCardBody {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        self.inner.layout(constraints, cx)
    }

    fn measure(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        self.inner.measure(constraints, cx)
    }

    fn bounds(&self) -> Rect {
        self.inner.bounds()
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        self.inner.paint(cx);
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        match event {
            Event::MouseMove { pos } => {
                let inside = self.inner.bounds().contains(*pos);
                self.state.over_card.set(inside);
                if inside {
                    self.state.waited_close.set(0);
                }
            }
            Event::Blur => self.state.over_card.set(false),
            _ => {}
        }
        self.inner.event(event, cx)
    }

    fn retired(&mut self) {
        self.state.over_card.set(false);
        self.inner.retired();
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

/// Wraps `trigger` and shows an interactive rich popup card when the pointer
/// rests on `trigger` for [`delay_ms`](Self::delay_ms) (default `350` ms),
/// keeping the card open while the pointer moves over it.
pub struct HoverCard {
    inner: Box<dyn Node>,
    state: Rc<HoverState>,
}

impl HoverCard {
    /// A hover card anchored to `trigger`, building its popup body with `card`.
    pub fn new<N: IntoNode>(trigger: impl IntoNode, card: impl Fn() -> N + 'static) -> Self {
        let popup = PopupHandle::new();
        let state = Rc::new(HoverState {
            open_delay: Cell::new(350),
            close_delay: Cell::new(200),
            over_trigger: Cell::new(false),
            over_card: Cell::new(false),
            waited_open: Cell::new(0),
            waited_close: Cell::new(0),
            popup: popup.clone(),
        });
        let st = state.clone();
        let inner = PopupAnchor::new(trigger).popup(&popup, move || HoverCardBody {
            inner: Card::new(card()).padding(10.0).into_node(),
            state: st.clone(),
        });
        Self {
            inner: inner.into_node(),
            state,
        }
    }

    /// Delay in milliseconds before opening on hover (default `350`).
    pub fn delay_ms(self, ms: i32) -> Self {
        self.state.open_delay.set(ms.max(0) as u32);
        self
    }

    /// Grace delay in milliseconds after leaving both trigger and card before
    /// closing (default `200`).
    pub fn close_delay_ms(self, ms: i32) -> Self {
        self.state.close_delay.set(ms.max(0) as u32);
        self
    }
}

impl Node for HoverCard {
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
        let b = self.inner.bounds();
        match event {
            Event::MouseMove { pos } => {
                let inside = b.contains(*pos);
                if inside {
                    if !self.state.over_trigger.get() {
                        self.state.over_trigger.set(true);
                        self.state.waited_open.set(0);
                    }
                    self.state.waited_close.set(0);
                } else {
                    self.state.over_trigger.set(false);
                    self.state.waited_open.set(0);
                }
            }
            Event::TouchBegin { .. } => {
                self.state.over_trigger.set(false);
                self.state.over_card.set(false);
                if self.state.popup.is_open() {
                    self.state.popup.close();
                }
            }
            _ => {}
        }
        self.inner.event(event, cx)
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let clock: Rc<dyn Clock> = self.state.clone();
        region.borrow_mut().add_clock(&clock);
        Vec::new()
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
    use crate::widgets::Text;

    #[test]
    fn hover_card_opens_after_delay_and_closes_after_leave_delay() {
        let mut h = Harness::new(
            HoverCard::new(Text::new("@ann"), || Text::new("Ann — Systems Engineer"))
                .delay_ms(200)
                .close_delay_ms(100),
            (240, 120),
        );
        let closed = h.frame();
        h.hover(10.0, 8.0);
        h.advance(250);
        let open = h.frame();
        assert_ne!(closed, open);
        h.hover(220.0, 110.0);
        h.advance(150);
        assert_eq!(h.frame(), closed);
    }
}
