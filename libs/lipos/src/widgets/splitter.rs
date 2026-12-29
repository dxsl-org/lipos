// SPDX-License-Identifier: MIT OR Apache-2.0
//! Splitter — two panes side by side (or one above the other) with a handle
//! between them that the user drags to share the room.

extern crate alloc;
use alloc::{boxed::Box, vec::Vec};
use core::cell::Cell;

use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx, KeyCode, MouseButton};
use crate::layout::{Constraints, Point, Rect, Size};
use crate::node::{IntoNode, Node};
use crate::platform::CursorIcon;
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;
use crate::value::Value;

/// The handle's thickness.
const HANDLE: f32 = 6.0;
/// How far an arrow key moves the handle.
const KEY_STEP: f32 = 8.0;
/// Fine step when Alt is held with an arrow key.
const FINE_KEY_STEP: f32 = 1.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum SplitMode {
    Ratio,
    FixedFirst,
    FixedSecond,
}

/// `first` and `second` sharing the splitter's room: either proportionally via
/// `ratio` (0 to 1, default 0.5) or with one pixel-sized workbench pane via
/// [`fixed_first`](Self::fixed_first) / [`fixed_second`](Self::fixed_second).
/// Dragging the handle, arrow keys (`Alt+Arrow` for 1 px steps), or `Home` /
/// double-clicking the handle to reset change the split; each pane keeps at
/// least its minimum.
pub struct Splitter {
    first: Box<dyn Node>,
    second: Box<dyn Node>,
    mode: SplitMode,
    ratio: Value<f32>,
    fixed_px: Option<Value<f32>>,
    max_fixed: Option<f32>,
    default_size: Option<f32>,
    vertical: bool,
    min_first: f32,
    min_second: f32,
    bounds: Rect,
    handle: Rect,
    dragging: Cell<bool>,
}

impl Splitter {
    /// `first` left of `second`, half each.
    pub fn new(first: impl IntoNode, second: impl IntoNode) -> Self {
        Self {
            first: first.into_node(),
            second: second.into_node(),
            mode: SplitMode::Ratio,
            ratio: Value::constant(0.5),
            fixed_px: None,
            max_fixed: None,
            default_size: None,
            vertical: false,
            min_first: 40.0,
            min_second: 40.0,
            bounds: Rect::ZERO,
            handle: Rect::ZERO,
            dragging: Cell::new(false),
        }
    }

    /// `first` holds a pixel size (`size_px`, e.g. a 256 px sidebar) that stays
    /// stable when the outer window resizes, compressing only when needed to
    /// preserve `second`'s minimum floor.
    pub fn fixed_first(
        size_px: impl Into<Value<f32>>,
        first: impl IntoNode,
        second: impl IntoNode,
    ) -> Self {
        let size_px = size_px.into();
        let default = *size_px.get();
        Self {
            mode: SplitMode::FixedFirst,
            fixed_px: Some(size_px),
            default_size: Some(default),
            ..Self::new(first, second)
        }
    }

    /// `second` holds a pixel size (`size_px`, e.g. a 560 px viewer/inspector)
    /// that stays stable when the outer window resizes, compressing only when
    /// needed to preserve `first`'s minimum floor.
    pub fn fixed_second(
        size_px: impl Into<Value<f32>>,
        first: impl IntoNode,
        second: impl IntoNode,
    ) -> Self {
        let size_px = size_px.into();
        let default = *size_px.get();
        Self {
            mode: SplitMode::FixedSecond,
            fixed_px: Some(size_px),
            default_size: Some(default),
            ..Self::new(first, second)
        }
    }

    /// `first`'s share of the room, 0 to 1; a bound signal follows the user.
    pub fn ratio(mut self, ratio: impl Into<Value<f32>>) -> Self {
        self.ratio = ratio.into();
        self
    }

    /// `first` above `second`.
    pub fn vertical(mut self) -> Self {
        self.vertical = true;
        self
    }

    /// The smallest size of each pane along the split (default 40 px).
    pub fn minimum(mut self, first: f32, second: f32) -> Self {
        self.min_first = first.max(0.0);
        self.min_second = second.max(0.0);
        self
    }

    /// Maximum pixel size of the fixed pane in [`fixed_first`](Self::fixed_first)
    /// or [`fixed_second`](Self::fixed_second) mode.
    pub fn maximum_fixed(mut self, px: f32) -> Self {
        self.max_fixed = Some(px.max(0.0));
        self
    }

    /// Default size restored by pressing `Home` or double-clicking the handle
    /// (pixels in fixed mode, ratio 0..1 in ratio mode).
    pub fn default_size(mut self, value: f32) -> Self {
        self.default_size = Some(value);
        self
    }

    /// (start, length) of the room the panes share.
    fn axis(&self) -> (f32, f32) {
        let b = self.bounds;
        let len = if self.vertical { b.h } else { b.w };
        let start = if self.vertical { b.y } else { b.x };
        (start, (len - HANDLE).max(0.0))
    }

    /// The first pane's laid-out size along the split axis.
    fn current_first_size(&self) -> f32 {
        let (_, room) = self.axis();
        match self.mode {
            SplitMode::Ratio => {
                let hi = (room - self.min_second).max(0.0);
                let lo = self.min_first.min(hi).max(0.0);
                let raw = *self.ratio.get();
                let ratio = if raw.is_finite() { raw } else { 0.5 };
                (room * ratio).clamp(lo, hi)
            }
            SplitMode::FixedFirst => {
                let raw = self.fixed_px.as_ref().map_or(self.min_first, |v| *v.get());
                let desired = if raw.is_finite() { raw } else { self.min_first };
                let max_allowed = (room - self.min_second).max(0.0);
                let hi = self.max_fixed.map_or(max_allowed, |m| m.min(max_allowed));
                desired.clamp(self.min_first.min(hi).max(0.0), hi)
            }
            SplitMode::FixedSecond => {
                let raw = self.fixed_px.as_ref().map_or(self.min_second, |v| *v.get());
                let desired_second = if raw.is_finite() {
                    raw
                } else {
                    self.min_second
                };
                let max_second = (room - self.min_first).max(0.0);
                let hi_second = self.max_fixed.map_or(max_second, |m| m.min(max_second));
                let second =
                    desired_second.clamp(self.min_second.min(hi_second).max(0.0), hi_second);
                (room - second).max(0.0)
            }
        }
    }

    /// Set the first pane's size (in pixels) into the bound signal.
    fn set_first(&self, size: f32) {
        let (_, room) = self.axis();
        if room <= 0.0 || !size.is_finite() {
            return;
        }
        match self.mode {
            SplitMode::Ratio => {
                let hi = (room - self.min_second).max(0.0);
                let clamped = size.clamp(self.min_first.min(hi).max(0.0), hi);
                let ratio = clamped / room;
                let cur = *self.ratio.get();
                if !cur.is_finite() || (ratio - cur).abs() > f32::EPSILON {
                    self.ratio.set(ratio);
                }
            }
            SplitMode::FixedFirst => {
                let max_allowed = (room - self.min_second).max(0.0);
                let hi = self.max_fixed.map_or(max_allowed, |m| m.min(max_allowed));
                let clamped = size.clamp(self.min_first.min(hi).max(0.0), hi);
                if let Some(fixed) = &self.fixed_px {
                    let cur = *fixed.get();
                    if !cur.is_finite() || (clamped - cur).abs() > f32::EPSILON {
                        fixed.set(clamped);
                    }
                }
            }
            SplitMode::FixedSecond => {
                let second = room - size;
                let max_second = (room - self.min_first).max(0.0);
                let hi_second = self.max_fixed.map_or(max_second, |m| m.min(max_second));
                let clamped = second.clamp(self.min_second.min(hi_second).max(0.0), hi_second);
                if let Some(fixed) = &self.fixed_px {
                    let cur = *fixed.get();
                    if !cur.is_finite() || (clamped - cur).abs() > f32::EPSILON {
                        fixed.set(clamped);
                    }
                }
            }
        }
    }

    /// Reset the split to its default size.
    fn reset_default(&self) {
        match self.mode {
            SplitMode::Ratio => {
                let target = self.default_size.unwrap_or(0.5).clamp(0.0, 1.0);
                self.ratio.set(target);
            }
            SplitMode::FixedFirst | SplitMode::FixedSecond => {
                if let (Some(fixed), Some(default)) = (&self.fixed_px, self.default_size) {
                    fixed.set(default);
                }
            }
        }
    }
}

impl Node for Splitter {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let size = Size::new(
            if constraints.max.w.is_finite() {
                constraints.max.w
            } else {
                400.0
            },
            if constraints.max.h.is_finite() {
                constraints.max.h
            } else {
                300.0
            },
        );
        let o = constraints.origin;
        self.bounds = Rect::from_origin_size(o, size);
        let a = self.current_first_size();
        let tight = |at: Point, s: Size| {
            let mut c = Constraints::new(at, s);
            c.min = s;
            c
        };
        if self.vertical {
            let b = size.h - a - HANDLE;
            self.first.layout(tight(o, Size::new(size.w, a)), cx);
            self.handle = Rect::new(o.x, o.y + a, size.w, HANDLE);
            let at = Point::new(o.x, o.y + a + HANDLE);
            self.second
                .layout(tight(at, Size::new(size.w, b.max(0.0))), cx);
        } else {
            let b = size.w - a - HANDLE;
            self.first.layout(tight(o, Size::new(a, size.h)), cx);
            self.handle = Rect::new(o.x + a, o.y, HANDLE, size.h);
            let at = Point::new(o.x + a + HANDLE, o.y);
            self.second
                .layout(tight(at, Size::new(b.max(0.0), size.h)), cx);
        }
        size
    }

    fn bounds(&self) -> Rect {
        self.bounds
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        self.first.paint(cx);
        self.second.paint(cx);
        let h = self.handle;
        let line = if self.vertical {
            Rect::new(h.x, h.y + h.h * 0.5 - 0.5, h.w, 1.0)
        } else {
            Rect::new(h.x + h.w * 0.5 - 0.5, h.y, 1.0, h.h)
        };
        let color = if self.dragging.get() {
            cx.theme.accent()
        } else {
            cx.theme.divider()
        };
        cx.canvas.fill_rect(line, color);
    }

    fn is_focusable(&self) -> bool {
        true
    }

    fn children_focusable(&self) -> bool {
        true
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        let along = |p: Point| if self.vertical { p.y } else { p.x };
        let (start, _) = self.axis();
        let cursor = if self.vertical {
            CursorIcon::ResizeVertical
        } else {
            CursorIcon::ResizeHorizontal
        };
        match event {
            Event::MousePress {
                pos,
                button: MouseButton::Left,
            } if self.handle.contains(*pos) => {
                self.dragging.set(true);
                cx.repaint(self.handle);
                return true;
            }
            Event::MouseMove { pos } if self.dragging.get() => {
                cx.set_cursor(cursor);
                self.set_first(along(*pos) - start - HANDLE * 0.5);
                return true;
            }
            Event::MouseMove { pos } if self.handle.contains(*pos) => cx.set_cursor(cursor),
            Event::DoubleClick { pos } if self.handle.contains(*pos) => {
                self.reset_default();
                cx.relayout();
                return true;
            }
            Event::MouseRelease { .. } if self.dragging.replace(false) => {
                cx.repaint(self.handle);
                return true;
            }
            Event::KeyPress { key, modifiers } => {
                if *key == KeyCode::Home {
                    self.reset_default();
                    cx.relayout();
                    return true;
                }
                let step = if modifiers.alt || cx.modifiers().alt {
                    FINE_KEY_STEP
                } else {
                    KEY_STEP
                };
                let now = self.current_first_size();
                let by = match (key, self.vertical) {
                    (KeyCode::Left, false) | (KeyCode::Up, true) => -step,
                    (KeyCode::Right, false) | (KeyCode::Down, true) => step,
                    _ => return false,
                };
                self.set_first(now + by);
                return true;
            }
            _ => {}
        }
        // Children last-to-first, as containers do.
        let target = event.press_pos();
        for child in [&mut self.second, &mut self.first] {
            if let Some(p) = target {
                let b = child.bounds();
                let reach = crate::tree::paint_overflow(&**child);
                let hit = if reach > 0.0 {
                    Rect::new(
                        b.x - reach,
                        b.y - reach,
                        b.w + reach * 2.0,
                        b.h + reach * 2.0,
                    )
                } else {
                    b
                };
                if !hit.contains(p) {
                    continue;
                }
            }
            if child.event(event, cx) {
                return true;
            }
        }
        false
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let r1 = region.clone();
        let mut handles = alloc::vec![self
            .ratio
            .subscribe(move || r1.borrow_mut().request_layout())];
        if let Some(fixed) = &self.fixed_px {
            handles.push(fixed.subscribe(move || region.borrow_mut().request_layout()));
        }
        handles
    }

    fn child_count(&self) -> usize {
        2
    }

    fn child(&self, index: usize) -> Option<&dyn Node> {
        match index {
            0 => Some(&*self.first),
            1 => Some(&*self.second),
            _ => None,
        }
    }

    fn child_mut(&mut self, index: usize) -> Option<&mut dyn Node> {
        match index {
            0 => Some(&mut *self.first),
            1 => Some(&mut *self.second),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::Modifiers;
    use crate::font_context::FontContext;
    use crate::layout::{Constraints, LayoutCx};
    use crate::signal::Signal;
    use crate::testing::Harness;
    use crate::theme::LIGHT_THEME;
    use crate::widgets::Space;

    #[test]
    fn fixed_first_preserves_sidebar_px_and_compresses_at_center_floor() {
        let sidebar = Signal::new(256.0);
        let mut s = Splitter::fixed_first(&sidebar, Space::new(10.0, 10.0), Space::new(10.0, 10.0))
            .minimum(180.0, 480.0)
            .maximum_fixed(360.0);
        let mut font = FontContext::from_fonts(crate::text::Fonts::new());
        let mut lcx = LayoutCx::with_theme(&mut font, &LIGHT_THEME);

        // Wide window (1200px): sidebar stays exactly 256px.
        s.layout(Constraints::root(Size::new(1200.0, 600.0)), &mut lcx);
        assert!((s.first.bounds().w - 256.0).abs() < 0.5);

        // Narrow window (680px): 680 - 6 handle - 480 center floor = 194px sidebar.
        s.layout(Constraints::root(Size::new(680.0, 600.0)), &mut lcx);
        assert!((s.first.bounds().w - 194.0).abs() < 0.5);
        assert!((s.second.bounds().w - 480.0).abs() < 0.5);
    }

    #[test]
    fn alt_arrow_steps_1px_and_home_resets_to_default() {
        let sidebar = Signal::new(256.0);
        let s = Splitter::fixed_first(&sidebar, Space::new(10.0, 10.0), Space::new(10.0, 10.0))
            .minimum(180.0, 200.0)
            .default_size(256.0);
        let mut h = Harness::new(s, (800, 400));
        h.frame();
        h.press(KeyCode::Tab);
        h.press_with(KeyCode::Right, Modifiers::new(false, false, true, false));
        assert!((*sidebar.get() - 257.0).abs() < 0.1);
        h.press(KeyCode::Home);
        assert!((*sidebar.get() - 256.0).abs() < 0.1);
    }
}
