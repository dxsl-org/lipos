// SPDX-License-Identifier: MIT OR Apache-2.0
//! The state of the app's window (minimised, maximised, restored) as a signal
//! UI code binds to, e.g. a title bar's maximise/restore button.

use super::App;
use crate::insets::EdgeInsets;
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
    use crate::platform::WindowState;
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
}
