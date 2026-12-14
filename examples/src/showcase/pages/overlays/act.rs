// SPDX-License-Identifier: MIT OR Apache-2.0
//! A button whose action gets the [`EventCx`]: what modals, toasts, popups at a
//! [`Placement`], the clipboard and `open_url` need, and `Button::on_clicked`
//! does not give.

use std::cell::Cell;
use std::rc::Rc;

use lipos::event::EventCx;
use lipos::node::Node;
use lipos::prelude::widget::*;

type Action = Box<dyn Fn(&EventCx<'_>, Rect)>;

/// A [`Button`] labelled `label`; `action` runs with the event context and the
/// button's bounds right after a click, Enter or its access key.
pub struct Act {
    child: Box<dyn Node>,
    fired: Rc<Cell<bool>>,
    action: Action,
}

/// See [`Act`].
pub fn act(label: &str, action: impl Fn(&EventCx<'_>, Rect) + 'static) -> Act {
    let fired = Rc::new(Cell::new(false));
    let button = Button::new(String::from(label)).on_clicked({
        let fired = Rc::clone(&fired);
        move || fired.set(true)
    });
    Act {
        child: button.into_node(),
        fired,
        action: Box::new(action),
    }
}

impl Node for Act {
    fn layout(&mut self, c: Constraints, cx: &mut LayoutCx<'_>) -> Size {
        self.child.layout(c, cx)
    }

    fn measure(&mut self, c: Constraints, cx: &mut LayoutCx<'_>) -> Size {
        self.child.measure(c, cx)
    }

    fn bounds(&self) -> Rect {
        self.child.bounds()
    }

    fn translate(&mut self, d: Point) -> bool {
        self.child.translate(d)
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        self.child.paint(cx);
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        let handled = self.child.event(event, cx);
        if self.fired.replace(false) {
            (self.action)(cx, self.child.bounds());
        }
        handled
    }

    /// Enter on the focused button: run the action here, where the event
    /// context is (the app offers ancestors the key before activating the
    /// button, whose click alone would leave the action pending).
    fn unhandled_key(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        if matches!(
            event,
            Event::KeyPress {
                key: KeyCode::Enter,
                ..
            }
        ) {
            self.fired.set(false);
            (self.action)(cx, self.child.bounds());
            return true;
        }
        false
    }

    /// The button's access key (Alt+letter) runs the action too.
    fn activate_mnemonic(&mut self, key: char, cx: &EventCx<'_>) -> bool {
        let used = self.child.activate_mnemonic(key, cx);
        if self.fired.replace(false) {
            (self.action)(cx, self.child.bounds());
        }
        used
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
mod tests {
    use super::*;
    use lipos::testing::Harness;

    #[test]
    fn the_action_runs_on_a_click_and_on_enter() {
        let runs = Rc::new(Cell::new(0));
        let seen = Rc::clone(&runs);
        let mut h = Harness::new(act("Go", move |_, _| seen.set(seen.get() + 1)), (120, 40));
        h.frame();
        h.click(20.0, 15.0);
        assert_eq!(runs.get(), 1, "click");
        h.press(KeyCode::Enter);
        assert_eq!(runs.get(), 2, "Enter on the focused button");
    }
}
