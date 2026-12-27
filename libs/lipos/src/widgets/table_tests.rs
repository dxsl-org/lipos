// SPDX-License-Identifier: MIT OR Apache-2.0
use alloc::format;
use alloc::rc::Rc;
use alloc::vec::Vec;
use core::cell::RefCell;

use super::*;
use crate::event::{Event, KeyCode, MouseButton};
use crate::layout::Point;
use crate::model::VecModel;
use crate::testing::Harness;

#[derive(Clone)]
struct Person {
    name: String,
    age: i32,
}

fn people(n: usize) -> Signal<ModelRc<Person>> {
    let rows: Vec<Person> = (0..n)
        .map(|i| Person {
            name: format!("P{i}"),
            age: i as i32,
        })
        .collect();
    Signal::new(ModelRc::new(VecModel::from(rows)))
}

/// A 300×200 table: header and rows 24 px tall (rows start at y = 24) with
/// 12 px text, columns Name (100 px) and Age (80 px).
fn table(rows: &Signal<ModelRc<Person>>, current: &Signal<i32>) -> TableView<Person> {
    TableView::new(rows)
        .column(TableColumn::new("Name", |p: &Person| p.name.clone()).width(100.0))
        .column(TableColumn::new("Age", |p: &Person| format!("{}", p.age)).width(80.0))
        .current_row(current.clone())
}

#[test]
fn keys_move_the_current_row_and_keep_it_in_view() {
    let (rows, current) = (people(1000), Signal::new(-1));
    let mut h = harness(table(&rows, &current));
    h.click(20.0, 24.0 + 24.0 * 2.0 + 5.0);
    assert_eq!(*current.get(), 2);
    h.press(KeyCode::End);
    assert_eq!(*current.get(), 999);
    let at_end = h.frame();
    h.press(KeyCode::Home);
    assert_eq!(*current.get(), 0);
    assert!(h.frame() != at_end, "scrolled back to the top");
    h.press(KeyCode::Up);
    assert_eq!(*current.get(), 0, "stops at the first row");
    h.press(KeyCode::PageDown);
    assert!(*current.get() > 3);
}

#[test]
fn header_clicks_ask_for_alternating_sorts_and_double_clicks_activate() {
    let (rows, current) = (people(5), Signal::new(-1));
    let sorts = Rc::new(RefCell::new(Vec::new()));
    let opened = Rc::new(RefCell::new(Vec::new()));
    let (s, o) = (sorts.clone(), opened.clone());
    let t = table(&rows, &current)
        .on_sort_requested(move |c, asc| s.borrow_mut().push((c, asc)))
        .on_row_activated(move |r| o.borrow_mut().push(r));
    let mut h = harness(t);
    h.click(130.0, 10.0);
    h.click(130.0, 10.0);
    h.click(30.0, 10.0);
    assert_eq!(*sorts.borrow(), [(1, true), (1, false), (0, true)]);
    h.click(30.0, 24.0 + 30.0);
    h.click(30.0, 24.0 + 30.0);
    h.press(KeyCode::Enter);
    assert_eq!(*opened.borrow(), [1, 1]);
}

#[test]
fn a_dragged_header_edge_resizes_its_column_down_to_24_px() {
    let (rows, current) = (people(5), Signal::new(-1));
    let sorts = Rc::new(RefCell::new(Vec::new()));
    let s = sorts.clone();
    let t = table(&rows, &current).on_sort_requested(move |c, _| s.borrow_mut().push(c));
    let mut h = harness(t);
    let (button, at) = (MouseButton::Left, |x| Point::new(x, 10.0));
    let drag = |h: &mut Harness, from, to| {
        h.send(&[
            Event::MousePress {
                pos: at(from),
                button,
            },
            Event::MouseMove { pos: at(to) },
            Event::MouseRelease {
                pos: at(to),
                button,
            },
        ]);
        h.frame();
    };
    drag(&mut h, 100.0, 160.0);
    h.click(130.0, 10.0);
    drag(&mut h, 160.0, 0.0);
    h.click(50.0, 10.0);
    assert_eq!(
        *sorts.borrow(),
        [0, 1],
        "Name grew to 160, then shrank to 24"
    );
}

#[test]
fn the_current_row_stays_on_its_item_when_rows_come_and_go() {
    let (rows, current) = (people(10), Signal::new(-1));
    let mut h = harness(table(&rows, &current));
    h.click(30.0, 24.0 + 24.0 * 4.0 + 5.0);
    assert_eq!(*current.get(), 4);
    rows.get().insert(
        0,
        Person {
            name: "New".into(),
            age: 0,
        },
    );
    assert_eq!(*current.get(), 5);
    rows.get().remove(1);
    assert_eq!(*current.get(), 4);
    rows.get().remove(4);
    assert_eq!(*current.get(), -1, "its row is gone");
}

#[test]
fn rich_cells_fire_link_and_action_callbacks_and_paint_elided_tooltip() {
    let rows = Signal::new(ModelRc::new(VecModel::from(alloc::vec![Person {
        name: "VeryLongPersonNameThatOverflowsNarrowColumn".into(),
        age: 75,
    }])));
    let links = Rc::new(RefCell::new(Vec::new()));
    let actions = Rc::new(RefCell::new(Vec::new()));
    let (l, a) = (links.clone(), actions.clone());
    let t = TableView::new(&rows)
        .column(TableColumn::new("Name", |p: &Person| p.name.clone()).width(60.0))
        .column(
            TableColumn::rich("Status", |_| TableCell::Badge {
                text: "OK".into(),
                color: Color::rgb(40, 160, 80),
            })
            .width(60.0),
        )
        .column(
            TableColumn::rich("Quota", |p: &Person| TableCell::Meter {
                ratio: p.age as f32 / 100.0,
                label: format!("{}%", p.age),
                color: Color::rgb(60, 130, 220),
            })
            .width(80.0),
        )
        .column(
            TableColumn::rich("Docs", |_| TableCell::Link {
                label: "open".into(),
                url: "https://example.test/doc".into(),
            })
            .width(60.0),
        )
        .column(
            TableColumn::rich("Run", |_| TableCell::Action {
                label: "Go".into(),
                id: "run_now".into(),
            })
            .width(60.0),
        )
        .on_link(move |u| l.borrow_mut().push(String::from(u)))
        .on_cell_action(move |r, c, id| a.borrow_mut().push((r, c, String::from(id))));

    let mut h = Harness::new(t, (340, 160));
    h.app().set_font_size(12.0);
    let before_hover = h.frame();

    // Hover narrow elided Name cell -> tooltip paints a different frame.
    h.send(&[Event::MouseMove {
        pos: Point::new(20.0, 32.0),
    }]);
    let with_tooltip = h.frame();
    assert!(
        before_hover != with_tooltip,
        "elided cell paints tooltip on hover"
    );

    // Click Link column (x = 60 + 60 + 80 + 20 = 220, row 0 at y = 32).
    h.click(220.0, 32.0);
    assert_eq!(*links.borrow(), ["https://example.test/doc"]);

    // Click Action column (x = 60 + 60 + 80 + 60 + 20 = 280, row 0 at y = 32).
    h.click(280.0, 32.0);
    assert_eq!(*actions.borrow(), [(0, 4, String::from("run_now"))]);
}

fn harness(t: TableView<Person>) -> Harness {
    let mut h = Harness::new(t, (300, 200));
    h.app().set_font_size(12.0);
    h.frame();
    h
}
