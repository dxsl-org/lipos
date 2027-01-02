// SPDX-License-Identifier: MIT OR Apache-2.0
extern crate alloc;
use alloc::{boxed::Box, rc::Rc, string::String};
use core::cell::Cell;

use super::super::App;
use crate::event::{Event, KeyCode, Modifiers, MouseButton};
use crate::layout::{Point, Rect};
use crate::renderer::TargetRenderer;
use crate::signal::Signal;
use crate::target::BufferTarget;
use crate::widgets::{Button, Card, ScrollArea, TextEdit};
use crate::IntoNode;

fn app(root: impl IntoNode) -> App {
    let mut app = App::new(
        root.into_node(),
        Box::new(TargetRenderer::new(BufferTarget::new(400, 300))),
    );
    app.tick(&[]);
    app
}

/// Click the `i`th focusable node (tab order).
fn click_nth(app: &mut App, i: usize) {
    let at = app.focus.list[i].1;
    click(app, at);
}

fn click(app: &mut App, at: Rect) {
    let pos = Point::new(at.x + 2.0, at.y + at.h / 2.0);
    let button = MouseButton::Left;
    app.tick(&[
        Event::MousePress { pos, button },
        Event::MouseRelease { pos, button },
    ]);
}

fn key(app: &mut App, key: KeyCode, shift: bool) {
    let modifiers = Modifiers {
        shift,
        ..Modifiers::default()
    };
    app.tick(&[
        Event::KeyPress { key, modifiers },
        Event::KeyRelease { key },
    ]);
}

fn counter() -> (Rc<Cell<u32>>, impl Fn() + 'static) {
    let n = Rc::new(Cell::new(0));
    let m = n.clone();
    (n, move || m.set(m.get() + 1))
}

#[test]
fn typing_reaches_only_the_field_that_was_clicked_last() {
    let (a, b) = (Signal::new(String::new()), Signal::new(String::new()));
    let mut app = app(crate::column![
        TextEdit::new(a.clone()),
        TextEdit::new(b.clone())
    ]);
    click_nth(&mut app, 0);
    app.tick(&[Event::Char('1')]);
    click_nth(&mut app, 1);
    app.tick(&[Event::Char('2')]);
    key(&mut app, KeyCode::Tab, true); // back to the first field
    app.tick(&[Event::Char('3')]);
    assert_eq!((a.get().as_str(), b.get().as_str()), ("13", "2"));
}

#[test]
fn keys_reach_no_field_while_nothing_is_focused() {
    let text = Signal::new(String::new());
    let mut app = app(crate::column![TextEdit::new(text.clone())]);
    app.tick(&[Event::Char('x')]);
    click(&mut app, Rect::new(390.0, 290.0, 4.0, 4.0)); // empty space
    app.tick(&[Event::Char('y')]);
    assert_eq!(&*text.get(), "");
}

#[test]
fn tab_and_enter_reach_buttons_inside_cards_and_scroll_areas() {
    let (in_card, on_card) = counter();
    let (in_scroll, on_scroll) = counter();
    let mut app = app(crate::column![
        Card::new(Button::new("A").on_clicked(on_card)),
        ScrollArea::new(crate::column![Button::new("B").on_clicked(on_scroll)])
    ]);
    key(&mut app, KeyCode::Tab, false);
    key(&mut app, KeyCode::Enter, false);
    key(&mut app, KeyCode::Tab, false);
    key(&mut app, KeyCode::Enter, false);
    assert_eq!((in_card.get(), in_scroll.get()), (1, 1));
}

#[test]
fn enter_in_a_field_submits_it() {
    let submitted = Rc::new(core::cell::RefCell::new(String::new()));
    let sink = submitted.clone();
    let mut app = app(crate::column![TextEdit::new(Signal::new(String::from(
        "hi"
    )))
    .on_submitted(move |s| sink.borrow_mut().push_str(s))]);
    key(&mut app, KeyCode::Tab, false);
    key(&mut app, KeyCode::Enter, false);
    assert_eq!(&*submitted.borrow(), "hi");
}

#[test]
fn a_modal_traps_focus_and_escape_restores_the_field_behind_it() {
    let (behind, inside) = (Signal::new(String::new()), Signal::new(String::new()));
    let mut app = app(crate::column![TextEdit::new(behind.clone())]);
    click_nth(&mut app, 0);
    app.push_modal(crate::column![TextEdit::new(inside.clone())]);
    app.tick(&[]);
    app.tick(&[Event::Char('x')]); // nothing in the modal is focused yet
    key(&mut app, KeyCode::Tab, false);
    key(&mut app, KeyCode::Tab, false); // wraps inside the modal
    app.tick(&[Event::Char('m')]);
    key(&mut app, KeyCode::Escape, false);
    app.tick(&[]);
    app.tick(&[Event::Char('r')]);
    assert_eq!((behind.get().as_str(), inside.get().as_str()), ("r", "m"));
}

#[test]
fn tab_and_enter_reach_rows_of_a_virtual_list() {
    use crate::widgets::list_view::{VecProvider, VirtualListView};
    let (clicked, on_click) = counter();
    let on_click = Rc::new(on_click);
    let rows = Signal::new(alloc::vec![0u8, 1]);
    let list = VirtualListView::new(VecProvider::new(rows, 30.0, move |_, _| {
        let on_click = on_click.clone();
        Box::new(Button::new("row").on_clicked(move || on_click()))
    }));
    let mut app = app(list);
    key(&mut app, KeyCode::Tab, false);
    key(&mut app, KeyCode::Tab, false);
    key(&mut app, KeyCode::Enter, false);
    assert_eq!(clicked.get(), 1);
    assert_eq!(app.focus.list.len(), 2, "one stop per bound row");
}

#[test]
fn focused_key_area_and_text_edit_on_key_down_can_consume_tab() {
    use crate::widgets::KeyArea;

    let tab_hits = Rc::new(Cell::new(0u32));
    let th = tab_hits.clone();
    let consume = Rc::new(Cell::new(true));
    let c = consume.clone();
    let btn_hits = Rc::new(Cell::new(0u32));
    let bh = btn_hits.clone();

    let mut a = app(crate::column![
        KeyArea::new(crate::widgets::Space::new(80.0, 24.0)).on_key_pressed(move |k| {
            if k.key == "Tab" {
                th.set(th.get() + 1);
                return c.get();
            }
            false
        }),
        Button::new("Next").on_clicked(move || bh.set(bh.get() + 1)),
    ]);

    click_nth(&mut a, 0);
    key(&mut a, KeyCode::Tab, false);
    key(&mut a, KeyCode::Tab, true);
    assert_eq!(tab_hits.get(), 2, "KeyArea receives Tab and Shift+Tab");
    // Focus remained on KeyArea because handler returned true.
    key(&mut a, KeyCode::Enter, false);
    assert_eq!(btn_hits.get(), 0);

    // Returning false falls through to normal focus traversal.
    consume.set(false);
    key(&mut a, KeyCode::Tab, false);
    key(&mut a, KeyCode::Enter, false);
    assert_eq!(btn_hits.get(), 1);

    // TextEdit::on_key_down can also intercept Tab (e.g. autocomplete).
    let draft = Signal::new(String::from("/he"));
    let completed = Rc::new(Cell::new(0u32));
    let comp = completed.clone();
    let other_hits = Rc::new(Cell::new(0u32));
    let oh = other_hits.clone();
    let mut b = app(crate::column![
        TextEdit::new(&draft).on_key_down(move |k| {
            if k.key == "Tab" && !k.shift {
                comp.set(comp.get() + 1);
                return true;
            }
            false
        }),
        Button::new("Send").on_clicked(move || oh.set(oh.get() + 1)),
    ]);
    click_nth(&mut b, 0);
    key(&mut b, KeyCode::Tab, false);
    assert_eq!(completed.get(), 1);
    key(&mut b, KeyCode::Enter, false);
    assert_eq!(other_hits.get(), 0, "focus stayed in TextEdit");
    // Shift+Tab returned false, so focus moves to Send.
    key(&mut b, KeyCode::Tab, true);
    key(&mut b, KeyCode::Enter, false);
    assert_eq!(other_hits.get(), 1);
}

#[test]
fn ctrl_tab_switches_tab_widget_even_when_nothing_is_focused() {
    use crate::widgets::{TabWidget, Text};

    let tab = Signal::new(0);
    let mut app = app(TabWidget::new(&tab)
        .tab("One", Text::new("First page"))
        .tab("Two", Text::new("Second page"))
        .tab("Three", Text::new("Third page")));

    let ctrl_tab = Modifiers::new(false, true, false, false);
    app.tick(&[Event::KeyPress {
        key: KeyCode::Tab,
        modifiers: ctrl_tab,
    }]);
    assert_eq!(*tab.get(), 1);

    // Click non-focusable page text to clear focus, then press Ctrl+Shift+Tab.
    click(&mut app, Rect::new(10.0, 60.0, 4.0, 4.0));
    let ctrl_shift_tab = Modifiers::new(true, true, false, false);
    app.tick(&[Event::KeyPress {
        key: KeyCode::Tab,
        modifiers: ctrl_shift_tab,
    }]);
    assert_eq!(*tab.get(), 0);
}
