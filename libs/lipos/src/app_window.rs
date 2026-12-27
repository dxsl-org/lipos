// SPDX-License-Identifier: MIT OR Apache-2.0
//! The state of the app's window (minimised, maximised, restored) as a signal
//! UI code binds to, e.g. a title bar's maximise/restore button.

use super::App;
use crate::event::{Modifiers, MouseButtons};
use crate::insets::EdgeInsets;
use crate::layout::Size;
use crate::platform::WindowState;
use crate::signal::Signal;

impl App {
    /// The window's state as the adapter last reported it; `Restored` until
    /// it reports one (and always, on a system without window states).
    pub fn window_state(&self) -> Signal<WindowState> {
        self.window_state.clone()
    }

    /// Report the window's state; adapters call it when the window was
    /// resized, minimised or uncovered. Subscribers are notified only when
    /// the state changed.
    pub fn set_window_state(&mut self, state: WindowState) {
        if *self.window_state.get() != state {
            self.window_state.set(state);
        }
    }

    /// Whether the OS window currently has keyboard focus (`true` by default
    /// in headless apps until the adapter reports otherwise).
    pub fn window_focused(&self) -> Signal<bool> {
        self.window_focused.clone()
    }

    /// Report whether the OS window has focus; adapters call this on focus
    /// gain/loss. Losing focus also clears held modifiers, mouse buttons,
    /// active touches, and software key-repeat state.
    pub fn set_window_focused(&mut self, focused: bool) {
        if !focused {
            self.active_touches.clear();
            self.touch_hold = None;
            self.key_repeat.held_key = None;
            self.modifiers = Modifiers::NONE;
            self.mouse_buttons = MouseButtons::NONE;
        }
        if *self.window_focused.get() != focused {
            self.window_focused.set(focused);
        }
    }

    /// The current viewport size in logical pixels. Updates automatically
    /// whenever the surface resizes or the DPI scale changes.
    pub fn viewport_size(&self) -> Signal<Size> {
        self.viewport_size.clone()
    }

    /// Sync [`viewport_size`](Self::viewport_size) to the current logical
    /// surface dimensions. Subscribers are notified only when the size changed.
    pub(crate) fn sync_viewport_size(&mut self) {
        let (w, h) = self.logical_size();
        let next = Size::new(w, h);
        if *self.viewport_size.get() != next {
            self.viewport_size.set(next);
        }
    }

    /// Safe-area insets (notches, status bar, home indicator) in logical pixels.
    pub fn safe_area(&self) -> Signal<EdgeInsets> {
        self.safe_area.clone()
    }

    /// Update the window's safe-area insets (sanitized to non-negative finite
    /// logical pixels); triggers layout when changed.
    pub fn set_safe_area(&mut self, insets: EdgeInsets) {
        let insets = insets.sanitized();
        if *self.safe_area.get() != insets {
            self.safe_area.set(insets);
            self.layout_dirty = true;
        }
    }

    /// Virtual keyboard occlusion insets in logical pixels.
    pub fn keyboard_insets(&self) -> Signal<EdgeInsets> {
        self.keyboard_insets.clone()
    }

    /// Update the virtual keyboard occlusion insets (logical pixels); triggers
    /// layout and auto-scrolls any focused text field above the keyboard when
    /// changed.
    pub fn set_keyboard_insets(&mut self, insets: EdgeInsets) {
        let insets = insets.sanitized();
        if *self.keyboard_insets.get() != insets {
            self.keyboard_insets.set(insets);
            self.layout_dirty = true;
            self.reveal_keyboard_pending = insets.bottom > 0.0;
        }
    }

    /// Drop transient caches (glyph bitmaps, shaped runs) in response to a
    /// mobile low-memory warning without losing UI state.
    pub fn on_memory_warning(&mut self) {
        self.font_ctx.clear_caches();
    }
}

#[cfg(test)]
mod tests {
    use crate::event::{Event, EventCx, Modifiers, MouseButton, MouseButtons};
    use crate::layout::{Constraints, Point, Rect, Size};
    use crate::node::Node;
    use crate::platform::WindowState;
    use crate::render_ctx::RenderCtx;
    use crate::testing::Harness;
    use crate::widgets::Text;
    use alloc::rc::Rc;
    use core::cell::Cell;

    #[test]
    fn window_state_signal_updates() {
        let mut app = Harness::new(Text::new("x"), (10, 10));
        let state = app.app().window_state();
        let seen = Rc::new(Cell::new(0));
        let counter = seen.clone();
        let _sub = state.subscribe(move || counter.set(counter.get() + 1));
        app.app().set_window_state(WindowState::Maximized);
        app.app().set_window_state(WindowState::Maximized);
        assert_eq!(*state.get(), WindowState::Maximized);
        assert_eq!(seen.get(), 1, "an unchanged state does not notify");
    }

    #[test]
    fn window_focused_and_viewport_size_signals_update_only_on_change() {
        let mut h = Harness::new(Text::new("x"), (320, 200));
        let focused = h.app().window_focused();
        let viewport = h.app().viewport_size();
        assert!(*focused.get());
        assert_eq!(*viewport.get(), Size::new(320.0, 200.0));

        let focus_hits = Rc::new(Cell::new(0));
        let fh = focus_hits.clone();
        let _sub1 = focused.subscribe(move || fh.set(fh.get() + 1));
        h.app().set_window_focused(false);
        h.app().set_window_focused(false);
        assert!(!*focused.get());
        assert_eq!(focus_hits.get(), 1);

        let vp_hits = Rc::new(Cell::new(0));
        let vh = vp_hits.clone();
        let _sub2 = viewport.subscribe(move || vh.set(vh.get() + 1));
        h.app().set_scale(2.0);
        h.app().tick(&[]);
        assert_eq!(*viewport.get(), Size::new(160.0, 100.0));
        assert_eq!(vp_hits.get(), 1);
    }

    #[test]
    fn event_cx_carries_modifiers_and_mouse_buttons_and_resets_on_blur() {
        struct Probe {
            bounds: Rect,
            last_mods: Rc<Cell<Modifiers>>,
            last_buttons: Rc<Cell<MouseButtons>>,
        }
        impl Node for Probe {
            fn layout(&mut self, c: Constraints, _cx: &mut crate::layout::LayoutCx<'_>) -> Size {
                self.bounds = Rect::from_origin_size(c.origin, c.max);
                c.max
            }
            fn bounds(&self) -> Rect {
                self.bounds
            }
            fn paint(&self, _cx: &mut RenderCtx<'_>) {}
            fn event(&mut self, _event: &Event, cx: &EventCx<'_>) -> bool {
                self.last_mods.set(cx.modifiers());
                self.last_buttons.set(cx.mouse_buttons());
                true
            }
        }

        let last_mods = Rc::new(Cell::new(Modifiers::NONE));
        let last_buttons = Rc::new(Cell::new(MouseButtons::NONE));
        let mut h = Harness::new(
            Probe {
                bounds: Rect::ZERO,
                last_mods: last_mods.clone(),
                last_buttons: last_buttons.clone(),
            },
            (100, 100),
        );
        let shift_ctrl = Modifiers::new(true, true, false, false);
        h.app().tick(&[
            Event::ModifiersChanged(shift_ctrl),
            Event::MousePress {
                pos: Point::new(10.0, 10.0),
                button: MouseButton::Left,
            },
        ]);
        assert_eq!(last_mods.get(), shift_ctrl);
        assert!(last_buttons.get().contains(MouseButton::Left));

        h.app().tick(&[Event::MouseMove {
            pos: Point::new(20.0, 20.0),
        }]);
        assert_eq!(last_mods.get(), shift_ctrl);
        assert!(last_buttons.get().contains(MouseButton::Left));

        // Losing window focus resets held modifiers and mouse buttons.
        h.app().set_window_focused(false);
        h.app().tick(&[Event::MouseMove {
            pos: Point::new(25.0, 25.0),
        }]);
        assert_eq!(last_mods.get(), Modifiers::NONE);
        assert!(last_buttons.get().is_empty());
    }
}
