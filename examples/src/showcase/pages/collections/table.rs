// SPDX-License-Identifier: MIT OR Apache-2.0
//! TableView with columns, current row, sorting and activation.

use lipos::prelude::*;

use crate::showcase::kit::{sample, section};

#[derive(Clone)]
struct City {
    name: &'static str,
    country: &'static str,
    people: u32,
}

fn cities() -> Vec<City> {
    [
        ("Hà Nội", "Việt Nam", 8_400_000),
        ("Thành phố Hồ Chí Minh", "Việt Nam", 9_300_000),
        ("Đà Nẵng", "Việt Nam", 1_200_000),
        ("Tokyo", "Japan", 14_000_000),
        ("Paris", "France", 2_100_000),
        ("Lima", "Peru", 10_000_000),
        ("Oslo", "Norway", 700_000),
        ("Nairobi", "Kenya", 4_400_000),
    ]
    .map(|(name, country, people)| City {
        name,
        country,
        people,
    })
    .to_vec()
}

pub fn table() -> impl IntoNode {
    let rows = Signal::new(ModelRc::from(cities()));
    let current = Signal::new(0);
    let shown = current.map(|r| format!("current_row: {r}"));
    let events = Signal::new(String::from("—"));
    let (on_sort, on_open) = (events.clone(), events.clone());
    let model = rows.clone();
    let select = current.clone();
    section(
        "TableView",
        "Rows of a model under columns. Click a header to sort, drag its edge to resize, double-click or Enter to activate.",
        lipos::column![
            sample(
                "TableView::new(&rows).column(TableColumn::new(title, cell).width(w)), .current_row(sig), .height(200.0)",
                TableView::new(&rows)
                    .column(TableColumn::new("Thành phố / City", |c: &City| c.name.into()).width(200.0))
                    .column(TableColumn::new("Country", |c: &City| c.country.into()))
                    .column(TableColumn::new("Dân số", |c: &City| c.people.to_string()).width(110.0))
                    .current_row(&current)
                    .on_sort_requested(move |col, ascending| {
                        let mut v = cities();
                        v.sort_by(|a, b| {
                            let o = match col {
                                0 => a.name.cmp(b.name),
                                1 => a.country.cmp(b.country),
                                _ => a.people.cmp(&b.people),
                            };
                            if ascending { o } else { o.reverse() }
                        });
                        model.set(ModelRc::from(v));
                        on_sort.set(format!("on_sort_requested({col}, {ascending})"));
                    })
                    .on_row_activated(move |r| on_open.set(format!("on_row_activated({r})")))
                    .height(200.0),
            ),
            sample("live", lipos::column![Text::new(shown), Text::new(&events)].gap(4.0)),
            sample("set from code", Button::new("Current row = 3").on_clicked(move || select.set(3))),
            sample(
                ".width(320.0), default column width (120)",
                TableView::new(&rows)
                    .column(TableColumn::new("City", |c: &City| c.name.into()))
                    .column(TableColumn::new("Country", |c: &City| c.country.into()))
                    .width(320.0)
                    .height(120.0),
            ),
        ]
        .gap(8.0),
    )
}
