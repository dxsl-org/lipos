// SPDX-License-Identifier: MIT OR Apache-2.0
//! The 7GUIs tasks (`ui/gui7_*.lipos`): first frames, and what each one does.

mod common;

use common::{check_frames, check_script, tree, Example};
use lipos::prelude::widget::*;
use lipos::testing::Harness;
use lipos_examples::*;

/// A circle drawer with three circles and its diameter panel open on the second.
fn adjusting_drawer() -> Gui7CircleDrawer {
    let drawer = Gui7CircleDrawer::new();
    for (x, y, d) in [
        (60.0, 60.0, 30.0),
        (160.0, 100.0, 60.0),
        (300.0, 80.0, 90.0),
    ] {
        drawer.circles.value().push(Gui7Circle { x, y, d });
    }
    drawer.selected.set(1);
    drawer.adjust();
    drawer
}

/// A sheet with a few numbers, a text, formulas and an error.
fn sample_cells() -> Gui7Cells {
    let cells = Gui7Cells::new();
    let sheet = cells.sheet.get().clone();
    for (c, r, text) in [
        (0, 0, "5"),
        (0, 1, "7.5"),
        (0, 2, "=sum(A0:A1)"),
        (1, 0, "Total"),
        (1, 2, "=mul(A2, 2)"),
        (3, 3, "=div(A0, 0)"),
    ] {
        sheet.set(c, r, text);
    }
    cells
}

const EXAMPLES: &[Example] = &[
    ("gui7_counter", || tree(Gui7Counter::new()), (220, 60)),
    (
        "gui7_temperature",
        || tree(Gui7Temperature::new()),
        (420, 60),
    ),
    (
        "gui7_flight_booker",
        || tree(Gui7FlightBooker::new()),
        (264, 240),
    ),
    ("gui7_timer", || tree(Gui7Timer::new()), (304, 200)),
    ("gui7_crud", || tree(Gui7Crud::new()), (440, 210)),
    (
        "gui7_circle_drawer",
        || tree(Gui7CircleDrawer::new()),
        (420, 380),
    ),
    (
        "gui7_circle_drawer_adjusting",
        || tree(adjusting_drawer()),
        (420, 380),
    ),
    ("gui7_cells", || tree(sample_cells()), (1270, 400)),
];

#[test]
fn gui7_examples_draw_their_recorded_frames() {
    check_frames("gui7.frames", EXAMPLES);
}

#[test]
fn gui7_script_frames_match_on_a_supplied_renderer() {
    check_script(EXAMPLES);
}

fn ctrl(key: char) -> (KeyCode, Modifiers) {
    (
        KeyCode::Char(key),
        Modifiers::new(false, true, false, false),
    )
}

/// Clicks a field and replaces its text with `text`.
fn retype(ui: &mut Harness, (x, y): (f32, f32), text: &str) {
    ui.click(x, y);
    let (key, mods) = ctrl('a');
    ui.press_with(key, mods);
    ui.type_text(text);
}

#[test]
fn counter_counts_clicks() {
    let counter = Gui7Counter::new();
    let mut ui = Harness::new(counter.clone(), (220, 60));
    let before = ui.frame();
    ui.click(128.0, 28.0);
    ui.click(128.0, 28.0);
    assert_eq!(*counter.count.get(), 2);
    assert_ne!(ui.frame(), before);
}

#[test]
fn temperature_converts_both_ways_and_ignores_non_numbers() {
    let t = Gui7Temperature::new();
    let mut ui = Harness::new(t.clone(), (420, 60));
    retype(&mut ui, (50.0, 26.0), "100");
    assert_eq!(*t.fahrenheit.get(), "212");
    ui.type_text("x");
    assert_eq!(*t.celsius.get(), "100x");
    assert_eq!(
        *t.fahrenheit.get(),
        "212",
        "text that is not a number changes nothing"
    );
    retype(&mut ui, (215.0, 26.0), "-40");
    assert_eq!(*t.celsius.get(), "-40");
    retype(&mut ui, (215.0, 26.0), "100");
    assert_eq!(*t.celsius.get(), "37.8");
}

#[test]
fn flight_booker_books_only_valid_flights() {
    let booker = Gui7FlightBooker::new();
    let mut ui = Harness::new(booker.clone(), (264, 240));
    let book = (36.0, 148.0);

    // A date that is not one disables Book.
    retype(&mut ui, (120.0, 72.0), "31.02.2014");
    ui.click(book.0, book.1);
    assert_eq!(*booker.booked.get(), "");

    retype(&mut ui, (120.0, 72.0), "01.04.2014");
    ui.click(book.0, book.1);
    assert_eq!(
        *booker.booked.get(),
        "You have booked a one-way flight on 01.04.2014."
    );

    // A return flight back before it leaves cannot be booked; the return date
    // field is disabled for one-way flights and enabled for return flights.
    booker.booked.set(String::new());
    retype(&mut ui, (120.0, 108.0), "28.03.2014");
    assert_eq!(
        *booker.back.get(),
        "27.03.2014",
        "the return date is disabled for one-way flights"
    );
    booker.kind.set("return flight".into());
    retype(&mut ui, (120.0, 108.0), "28.03.2014");
    ui.click(book.0, book.1);
    assert_eq!(*booker.booked.get(), "");

    retype(&mut ui, (120.0, 108.0), "02.04.2014");
    ui.click(book.0, book.1);
    assert_eq!(
        *booker.booked.get(),
        "You have booked a return flight on 01.04.2014, back on 02.04.2014."
    );
}

#[test]
fn timer_runs_to_its_duration_and_resets() {
    let timer = Gui7Timer::new();
    timer.duration.set(1.0);
    let mut ui = Harness::new(timer.clone(), (304, 200));
    let start = ui.frame();
    for _ in 0..5 {
        ui.advance(100);
    }
    assert_eq!(*timer.elapsed.get(), 5);
    assert_ne!(ui.frame(), start, "the gauge and the label move");
    for _ in 0..10 {
        ui.advance(100);
    }
    assert_eq!(*timer.elapsed.get(), 10, "it stops at the duration");

    // A longer duration (the slider's right end is 30 s) lets it go on.
    ui.click(258.0, 79.0);
    assert!(
        *timer.duration.get() > 29.0,
        "duration {}",
        timer.duration.get()
    );
    ui.advance(100);
    assert_eq!(*timer.elapsed.get(), 11);

    ui.click(38.0, 142.0);
    assert_eq!(*timer.elapsed.get(), 0);
}

#[test]
fn crud_filters_creates_updates_and_deletes() {
    let crud = Gui7Crud::new();
    let mut ui = Harness::new(crud.clone(), (440, 210));
    let names = |crud: &Gui7Crud| -> Vec<String> {
        let people = crud.people.value();
        (0..people.len()).map(|i| people.row(i).surname).collect()
    };
    let (create, update, delete) = ((42.0, 187.0), (115.0, 187.0), (187.0, 187.0));
    let (name, surname) = ((364.0, 60.0), (364.0, 96.0));

    // Filter to "Mustermann" and select it: it is the first row shown.
    retype(&mut ui, (170.0, 25.0), "M");
    ui.click(60.0, 60.0);
    assert_eq!(*crud.selected.get(), 1);
    assert_eq!(
        (crud.name.value(), crud.surname.value()),
        ("Max".into(), "Mustermann".into())
    );

    retype(&mut ui, name, "Maxi");
    ui.click(update.0, update.1);
    assert_eq!(crud.people.value().row(1).name, "Maxi");

    ui.click(delete.0, delete.1);
    assert_eq!(names(&crud), ["Emil", "Tisch"]);
    assert_eq!(*crud.selected.get(), -1);

    // A new person shows up in the filtered list when the prefix matches.
    retype(&mut ui, name, "Erika");
    retype(&mut ui, surname, "Musterfrau");
    ui.click(create.0, create.1);
    assert_eq!(names(&crud), ["Emil", "Tisch", "Musterfrau"]);
    ui.click(60.0, 60.0);
    assert_eq!(*crud.selected.get(), 2);
}

#[test]
fn circle_drawer_adds_adjusts_undoes_and_redoes() {
    let drawer = Gui7CircleDrawer::new();
    let mut ui = Harness::new(drawer.clone(), (420, 380));
    let (undo, redo) = ((38.0, 28.0), (98.0, 28.0));
    let diameters = |d: &Gui7CircleDrawer| -> Vec<f32> {
        let circles = d.circles.value();
        (0..circles.len()).map(|i| circles.row(i).d).collect()
    };

    // Clicks on the canvas (which starts at (12, 51)) add circles there.
    ui.click(112.0, 151.0);
    ui.click(252.0, 131.0);
    assert_eq!(diameters(&drawer), [30.0, 30.0]);
    let first = drawer.circles.value().row(0);
    assert!(
        (first.x - 100.0).abs() < 1.0 && (first.y - 100.0).abs() < 1.0,
        "{first:?}"
    );
    assert_eq!(
        *drawer.selected.get(),
        1,
        "the new circle is under the pointer"
    );

    // Hovering selects; right-click opens the panel; the slider resizes.
    ui.send(&[Event::MouseMove {
        pos: Point::new(115.0, 148.0),
    }]);
    assert_eq!(*drawer.selected.get(), 0);
    let pos = Point::new(115.0, 148.0);
    ui.send(&[
        Event::MousePress {
            pos,
            button: MouseButton::Right,
        },
        Event::MouseRelease {
            pos,
            button: MouseButton::Right,
        },
    ]);
    assert!(*drawer.adjusting.get());
    let panel = ui.frame();
    // The slider's right end is a 100 px diameter.
    ui.click(392.0, 303.0);
    assert_eq!(diameters(&drawer)[0], 100.0);
    ui.click(45.0, 338.0); // Done
    assert!(!*drawer.adjusting.get());
    assert_ne!(panel, ui.frame());

    // Row edits repaint the canvas: its pixels (rows 60..240) change on undo.
    let canvas = |frame: Vec<u8>| frame[60 * 420 * 4..240 * 420 * 4].to_vec();
    let resized = canvas(ui.frame());
    ui.click(undo.0, undo.1);
    assert_eq!(diameters(&drawer), [30.0, 30.0]);
    assert_ne!(canvas(ui.frame()), resized);
    ui.click(undo.0, undo.1);
    ui.click(undo.0, undo.1);
    assert_eq!(diameters(&drawer), Vec::<f32>::new());

    ui.click(redo.0, redo.1);
    ui.click(redo.0, redo.1);
    ui.click(redo.0, redo.1);
    assert_eq!(diameters(&drawer), [100.0, 30.0]);

    // A new edit drops what could be redone.
    ui.click(undo.0, undo.1);
    ui.click(312.0, 221.0);
    assert_eq!(drawer.redo_stack.value().len(), 0);
    assert_eq!(diameters(&drawer), [30.0, 30.0, 30.0]);
}

#[test]
fn cells_evaluate_formulas_and_follow_the_cells_they_read() {
    let cells = Gui7Cells::new();
    let mut ui = Harness::new(cells.clone(), (1270, 400));
    // Cell (c, r) is at (63 + 46 c, 77 + 22.6 r).
    let enter = |ui: &mut Harness, (c, r): (i32, i32), text: &str| {
        ui.click(63.0 + 46.0 * c as f32, 77.0 + 22.6 * r as f32);
        ui.type_text(&format!("{text}\n"));
    };
    let shown = |c, r| cells.sheet.get().value(c, r).value();

    enter(&mut ui, (0, 0), "4");
    enter(&mut ui, (0, 1), "=mul(A0, 2.5)");
    enter(&mut ui, (1, 1), "=sum(A0:A1)");
    assert_eq!((*cells.col.get(), *cells.row.get()), (1, 1));
    assert_eq!((shown(0, 1), shown(1, 1)), ("10".into(), "14".into()));

    // Selecting a cell puts what was typed into it in the bar.
    ui.click(63.0, 77.0);
    let (key, mods) = ctrl('a');
    ui.press_with(key, mods);
    ui.type_text("6\n");
    assert_eq!((shown(0, 1), shown(1, 1)), ("15".into(), "21".into()));

    enter(&mut ui, (2, 0), "=C0");
    assert_eq!(shown(2, 0), "#CYCLE");
    enter(&mut ui, (2, 1), "=add(A0, B0)");
    enter(&mut ui, (1, 0), "Name");
    assert_eq!(shown(2, 1), "#VALUE");
}
