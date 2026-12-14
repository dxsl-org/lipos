// SPDX-License-Identifier: MIT OR Apache-2.0
//! Charts & graphics: charts, free drawing, images, SVG and QR codes.

mod drawing;
mod media;

use lipos::node::Node;
use lipos::prelude::*;

use crate::showcase::{sample, section, Env};

/// The page.
pub fn page(_env: &Env) -> Box<dyn Node> {
    lipos::column![
        bar_charts(),
        line_charts(),
        drawing::section(),
        media::images(),
        media::svgs(),
        media::qr_codes(),
    ]
    .gap(24.0)
    .into_node()
}

/// A chart given a fixed size: charts fill what they are offered.
fn sized(chart: impl IntoNode) -> impl IntoNode {
    FlexBox::row()
        .height(160.0)
        .width(420.0)
        .flex_child(chart, 1.0)
}

const MONTHS: [&str; 6] = ["T1", "T2", "T3", "T4", "T5", "T6"];

fn bar_charts() -> impl IntoNode {
    let sales = Signal::new(vec![12.0, 19.0, 7.0, 15.0, 22.0, 9.0]);
    let shuffle = {
        let sales = sales.clone();
        move || {
            sales.update(|v| {
                v.rotate_left(1);
                v[5] = (v[0] * 7.0 + 3.0) % 25.0;
            })
        }
    };
    section(
        "BarChart",
        "Bars for a Signal<Vec<f32>>; changing the signal redraws the chart.",
        lipos::column![
            sample("BarChart::new(data)", sized(BarChart::new(sales.clone()))),
            sample(
                ".labels(vec![\"T1\", …])",
                sized(BarChart::new(sales.clone()).labels(MONTHS.to_vec())),
            ),
            sample(
                ".show_values(true)",
                sized(
                    BarChart::new(sales.clone())
                        .labels(MONTHS.to_vec())
                        .show_values(true)
                ),
            ),
            sample(
                ".y_max(40.0) — fixed scale instead of the data's maximum",
                sized(BarChart::new(sales.clone()).y_max(40.0)),
            ),
            sample(
                ".color(Color::rgb(0x2e, 0x9e, 0x6a))",
                sized(BarChart::new(sales).color(Color::rgb(0x2e, 0x9e, 0x6a))),
            ),
            sample(
                "data.update(…) — live",
                Button::new("Shift data / Đổi dữ liệu").on_clicked(shuffle),
            ),
        ]
        .gap(12.0),
    )
}

fn line_charts() -> impl IntoNode {
    let temp = Signal::new(vec![24.0, 26.5, 29.0, 31.0, 30.5, 27.0, 25.0]);
    let rain = Signal::new(vec![5.0, 12.0, 20.0, 8.0, 15.0, 28.0, 18.0]);
    let wind = Signal::new(vec![10.0, 9.0, 14.0, 18.0, 11.0, 7.0, 12.0]);
    let add = {
        let temp = temp.clone();
        move || {
            temp.update(|v| {
                let last = v.last().copied().unwrap_or(25.0);
                v.push(20.0 + (last * 3.7) % 14.0);
                if v.len() > 14 {
                    v.remove(0);
                }
            })
        }
    };
    section(
        "LineChart & Series",
        "Any number of series on one shared vertical scale.",
        lipos::column![
            sample(
                ".series(Series::themed(data))",
                sized(LineChart::new().series(Series::themed(temp.clone()))),
            ),
            sample(
                "Series::new(data, color) ×3",
                sized(
                    LineChart::new()
                        .series(Series::new(temp.clone(), Color::rgb(0xe0, 0x5a, 0x2b)))
                        .series(Series::new(rain.clone(), Color::rgb(0x2b, 0x7b, 0xe0)))
                        .series(Series::new(wind.clone(), Color::rgb(0x3c, 0xa5, 0x5c)))
                ),
            ),
            sample(
                ".y_range(0.0, 40.0)",
                sized(
                    LineChart::new()
                        .series(Series::themed(temp.clone()))
                        .series(Series::new(rain, Color::rgb(0x2b, 0x7b, 0xe0)))
                        .y_range(0.0, 40.0)
                ),
            ),
            sample(
                ".grid(false)",
                sized(LineChart::new().series(Series::themed(wind)).grid(false)),
            ),
            sample(
                "data.update(push) — live",
                Button::new("Add a point / Thêm điểm").on_clicked(add),
            ),
        ]
        .gap(12.0),
    )
}
