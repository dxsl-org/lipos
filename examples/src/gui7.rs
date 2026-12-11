// SPDX-License-Identifier: MIT OR Apache-2.0
//! Rust functions the 7GUIs examples (`ui/gui7_*.lipos`) name: what `.lipos`
//! cannot say itself (parsing numbers and dates, deriving one list from
//! another, painting and pointer input).

use std::cell::RefCell;
use std::rc::Rc;

use lipos::prelude::widget::*;

use crate::{Gui7Circle, Gui7Match, Gui7Person};

// ─── Temperature Converter ──────────────────────────────────────────────────

/// `text` as a number, times `scale` plus `offset`, written back as text; the
/// other field's current text when `text` is not a number.
pub fn gui7_convert(text: &str, scale: f64, offset: f64, other: &Signal<String>) -> String {
    match text.trim().parse::<f64>() {
        Ok(value) if value.is_finite() => {
            let converted = (value * scale + offset) * 10.0;
            // One decimal at most, and no `-0`.
            let tenths = converted.round() + 0.0;
            if tenths % 10.0 == 0.0 {
                format!("{}", tenths / 10.0)
            } else {
                format!("{:.1}", tenths / 10.0)
            }
        }
        _ => other.value(),
    }
}

// ─── Flight Booker ──────────────────────────────────────────────────────────

/// The days since 1970-01-01 of a `DD.MM.YYYY` date, or -1 when `date` is not one.
pub fn gui7_day(date: &str) -> i32 {
    let mut parts = date.split('.');
    let (Some(d), Some(m), Some(y), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return -1;
    };
    let digits = |s: &str, n: usize| s.len() == n && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(d, 2) || !digits(m, 2) || !digits(y, 4) {
        return -1;
    }
    let (d, m, y): (i32, i32, i32) = (d.parse().unwrap(), m.parse().unwrap(), y.parse().unwrap());
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let days_in_month = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    if !(1..=12).contains(&m) || d < 1 || d > days_in_month[m as usize - 1] || y < 1970 {
        return -1;
    }
    // Days from civil (Howard Hinnant's algorithm).
    let (y, m) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let era = y / 400;
    let yoe = y - era * 400;
    let doy = (153 * m + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

// ─── CRUD ───────────────────────────────────────────────────────────────────

/// The rows of `people` whose surname starts with `prefix`, as a model that
/// follows edits of `people` (and a replaced model) and of `prefix`.
pub fn gui7_matches(
    people: &Signal<ModelRc<Gui7Person>>,
    prefix: &Signal<String>,
) -> ModelRc<Gui7Match> {
    let rows = Rc::new(VecModel::default());
    let refilter = {
        let (rows, people, prefix) = (Rc::downgrade(&rows), people.downgrade(), prefix.downgrade());
        Rc::new(move || {
            let (Some(rows), Some(people), Some(prefix)) =
                (rows.upgrade(), people.upgrade(), prefix.upgrade())
            else {
                return;
            };
            let people = people.value();
            let prefix = prefix.value();
            let matches = (0..people.len())
                .map(|i| people.row(i))
                .enumerate()
                .filter(|(_, p)| p.surname.starts_with(prefix.as_str()))
                .map(|(i, person)| Gui7Match {
                    index: i as i32,
                    person,
                })
                .collect();
            rows.set_vec(matches);
        })
    };
    refilter();
    // The current model's row edits; resubscribed when `people` gets a new model.
    let watch_model = {
        let refilter = Rc::clone(&refilter);
        move |model: &ModelRc<Gui7Person>| {
            let refilter = Rc::clone(&refilter);
            model.model().notify().subscribe(move |_| refilter())
        }
    };
    let model_watch = Rc::new(RefCell::new(watch_model(&people.value())));
    let subscriptions = vec![
        prefix.subscribe({
            let refilter = Rc::clone(&refilter);
            move || refilter()
        }),
        people.subscribe({
            let (people, refilter, model_watch) =
                (people.downgrade(), refilter, Rc::clone(&model_watch));
            move || {
                if let Some(people) = people.upgrade() {
                    *model_watch.borrow_mut() = watch_model(&people.value());
                }
                refilter();
            }
        }),
    ];
    ModelRc::new(Matches {
        rows,
        _watch: (subscriptions, model_watch),
    })
}

/// A read-only model showing `rows`, alive as long as its subscriptions.
struct Matches {
    rows: Rc<VecModel<Gui7Match>>,
    _watch: (Vec<SubscriptionHandle>, Rc<RefCell<SubscriptionHandle>>),
}

impl Model for Matches {
    type Data = Gui7Match;

    fn row_count(&self) -> usize {
        self.rows.row_count()
    }

    fn row_data(&self, row: usize) -> Option<Gui7Match> {
        self.rows.row_data(row)
    }

    fn notify(&self) -> &ModelNotify {
        self.rows.notify()
    }
}

// ─── Circle Drawer ──────────────────────────────────────────────────────────

/// Paints `circles` (in canvas coordinates) on a white canvas, the
/// `selected` one filled.
pub fn gui7_circle_paint(
    circles: Signal<ModelRc<Gui7Circle>>,
    selected: Signal<i32>,
) -> impl Fn(&mut RenderCtx<'_>, Rect) {
    move |cx, bounds| {
        cx.canvas.fill_rect(bounds, Color::WHITE);
        cx.canvas
            .stroke_round_rect(bounds, Radii::ZERO, 1.0, &Color::GRAY.into());
        let circles = circles.value();
        let selected = *selected.get();
        for i in 0..circles.len() {
            let c = circles.row(i);
            let r = c.d / 2.0;
            let rect = Rect::new(bounds.x + c.x - r, bounds.y + c.y - r, c.d, c.d);
            if i as i32 == selected {
                cx.canvas
                    .fill_round_rect(rect, Radii::all(r), &Color::rgb(170, 170, 170).into());
            }
            cx.canvas
                .stroke_round_rect(rect, Radii::all(r), 1.5, &Color::BLACK.into());
        }
    }
}

/// The circle nearest to `(x, y)` that contains it, or -1.
fn circle_at(circles: &ModelRc<Gui7Circle>, x: f32, y: f32) -> i32 {
    (0..circles.len())
        .map(|i| (i, circles.row(i)))
        .map(|(i, c)| (i, (c.x - x).hypot(c.y - y), c.d / 2.0))
        .filter(|&(_, dist, r)| dist < r)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map_or(-1, |(i, _, _)| i as i32)
}

/// The canvas's pointer input, turned into the component's actions: `hover`
/// with the circle under the pointer, `add` on a left click on empty space,
/// `adjust` on a right click on a circle.
pub fn gui7_circle_input(
    circles: Signal<ModelRc<Gui7Circle>>,
    hover: Rc<dyn Fn(i32)>,
    add: Rc<dyn Fn(f32, f32)>,
    adjust: Rc<dyn Fn()>,
) -> impl FnMut(&Event, Rect, &EventCx<'_>) -> bool {
    let mut hovered = -1;
    move |event, bounds, _cx| {
        let (pos, button) = match *event {
            Event::MouseMove { pos } => (pos, None),
            Event::MousePress { pos, button } => (pos, Some(button)),
            _ => return false,
        };
        if !bounds.contains(pos) {
            return false;
        }
        let (x, y) = (pos.x - bounds.x, pos.y - bounds.y);
        let mut under = circle_at(&circles.value(), x, y);
        if button == Some(MouseButton::Left) && under < 0 {
            add(x, y);
            under = circle_at(&circles.value(), x, y);
        }
        if under != hovered {
            hovered = under;
            hover(under);
        }
        if button == Some(MouseButton::Right) && under >= 0 {
            adjust();
        }
        button.is_some()
    }
}

// ─── Cells ──────────────────────────────────────────────────────────────────

const COLS: usize = 26;
const ROWS: usize = 100;

/// `0, 1, …, n - 1`, the rows or columns of the sheet.
pub fn gui7_numbers(n: i32) -> ModelRc<i32> {
    ModelRc::from((0..n).collect::<Vec<_>>())
}

/// The letter of column `c`.
pub fn gui7_column_name(c: &Signal<i32>) -> String {
    char::from(b'A' + *c.get() as u8).to_string()
}

/// A cell's name, `A0` to `Z99`.
pub fn gui7_cell_name(c: i32, r: i32) -> String {
    format!("{}{r}", char::from(b'A' + c as u8))
}

/// A spreadsheet of `COLS` × `ROWS` cells: each holds the text typed into it
/// and shows its value, a signal that changes when the cells it reads do.
#[derive(Clone)]
pub struct Gui7Sheet(Rc<Sheet>);

struct Sheet {
    formulas: RefCell<Vec<String>>,
    values: Vec<Signal<String>>,
}

impl Default for Gui7Sheet {
    fn default() -> Self {
        Self(Rc::new(Sheet {
            formulas: RefCell::new(vec![String::new(); COLS * ROWS]),
            values: (0..COLS * ROWS)
                .map(|_| Signal::new(String::new()))
                .collect(),
        }))
    }
}

fn cell(c: i32, r: i32) -> usize {
    r as usize * COLS + c as usize
}

impl Gui7Sheet {
    /// What cell (`c`, `r`) shows.
    pub fn value(&self, c: i32, r: i32) -> Signal<String> {
        self.0.values[cell(c, r)].clone()
    }

    /// What was typed into cell (`c`, `r`).
    pub fn formula(&self, c: i32, r: i32) -> String {
        self.0.formulas.borrow()[cell(c, r)].clone()
    }

    /// Types `text` into cell (`c`, `r`); every value that changes updates.
    pub fn set(&self, c: i32, r: i32, text: &str) {
        self.0.formulas.borrow_mut()[cell(c, r)] = text.trim().to_string();
        let formulas = self.0.formulas.borrow();
        let mut eval = Eval {
            formulas: &formulas,
            memo: vec![None; COLS * ROWS],
        };
        for (i, shown) in self.0.values.iter().enumerate() {
            let text = match eval.cell(i) {
                Ok(Val::Empty) => String::new(),
                Ok(Val::Num(n)) => number(n),
                Ok(Val::Text(t)) => t,
                Err(e) => e.to_string(),
            };
            if *shown.get() != text {
                shown.set(text);
            }
        }
    }
}

/// A number with at most 4 decimals, and no trailing zeros.
fn number(n: f64) -> String {
    let s = format!("{n:.4}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" {
        "0".into()
    } else {
        s.into()
    }
}

#[derive(Clone)]
enum Val {
    Empty,
    Num(f64),
    Text(String),
}

type Res<T> = Result<T, &'static str>;

/// Evaluates cells once each per change; `None` not yet, `Some(Err("#CYCLE"))`
/// while being evaluated, so a cell that reads itself is an error.
struct Eval<'a> {
    formulas: &'a [String],
    memo: Vec<Option<Res<Val>>>,
}

impl Eval<'_> {
    fn cell(&mut self, i: usize) -> Res<Val> {
        if let Some(done) = &self.memo[i] {
            return done.clone();
        }
        self.memo[i] = Some(Err("#CYCLE"));
        let f = &self.formulas[i];
        let val = if f.is_empty() {
            Ok(Val::Empty)
        } else if let Some(expr) = f.strip_prefix('=') {
            let mut p = Parser {
                s: expr.as_bytes(),
                at: 0,
            };
            p.expr(self).and_then(|v| match (v.as_slice(), p.end()) {
                ([n], true) => Ok(Val::Num(*n)),
                _ => Err("#ERROR"),
            })
        } else if let Ok(n) = f.parse::<f64>() {
            Ok(Val::Num(n))
        } else {
            Ok(Val::Text(f.clone()))
        };
        self.memo[i] = Some(val.clone());
        val
    }

    fn number(&mut self, c: i32, r: i32) -> Res<f64> {
        match self.cell(cell(c, r))? {
            Val::Empty => Ok(0.0),
            Val::Num(n) => Ok(n),
            Val::Text(_) => Err("#VALUE"),
        }
    }
}

/// `expr = number | cell | cell ':' cell | name '(' [expr {',' expr}] ')'`,
/// evaluated as it is read; a range gives all its cells' values.
struct Parser<'a> {
    s: &'a [u8],
    at: usize,
}

impl Parser<'_> {
    fn skip_spaces(&mut self) {
        while self.s.get(self.at) == Some(&b' ') {
            self.at += 1;
        }
    }

    fn end(&mut self) -> bool {
        self.skip_spaces();
        self.at == self.s.len()
    }

    fn eat(&mut self, b: u8) -> bool {
        self.skip_spaces();
        let found = self.s.get(self.at) == Some(&b);
        self.at += usize::from(found);
        found
    }

    fn take(&mut self, f: impl Fn(u8) -> bool) -> &str {
        let start = self.at;
        while self.s.get(self.at).is_some_and(|&b| f(b)) {
            self.at += 1;
        }
        std::str::from_utf8(&self.s[start..self.at]).unwrap_or_default()
    }

    fn cell_ref(&mut self) -> Res<(i32, i32)> {
        self.skip_spaces();
        let col = self.take(|b| b.is_ascii_alphabetic()).to_ascii_uppercase();
        let row = self.take(|b| b.is_ascii_digit());
        match (col.as_bytes(), row.parse::<i32>()) {
            ([c], Ok(r)) if (r as usize) < ROWS => Ok((i32::from(c - b'A'), r)),
            _ => Err("#REF"),
        }
    }

    fn expr(&mut self, eval: &mut Eval) -> Res<Vec<f64>> {
        self.skip_spaces();
        let rest = &self.s[self.at..];
        if rest
            .first()
            .is_some_and(|b| b.is_ascii_digit() || *b == b'-' || *b == b'.')
        {
            let n = self.take(|b| b.is_ascii_digit() || b == b'-' || b == b'.');
            return n.parse().map(|n| vec![n]).map_err(|_| "#NUM");
        }
        let word_len = rest.iter().take_while(|b| b.is_ascii_alphabetic()).count();
        if word_len > 1 {
            let name = self.take(|b| b.is_ascii_alphabetic()).to_ascii_lowercase();
            if !self.eat(b'(') {
                return Err("#ERROR");
            }
            let mut args = Vec::new();
            if !self.eat(b')') {
                loop {
                    args.extend(self.expr(eval)?);
                    if self.eat(b')') {
                        break;
                    }
                    if !self.eat(b',') {
                        return Err("#ERROR");
                    }
                }
            }
            return apply(&name, &args).map(|n| vec![n]);
        }
        let (c, r) = self.cell_ref()?;
        if !self.eat(b':') {
            return eval.number(c, r).map(|n| vec![n]);
        }
        let (c2, r2) = self.cell_ref()?;
        let mut values = Vec::new();
        for c in c.min(c2)..=c.max(c2) {
            for r in r.min(r2)..=r.max(r2) {
                values.push(eval.number(c, r)?);
            }
        }
        Ok(values)
    }
}

/// The spreadsheet functions: two arguments, or any number for `sum` and `prod`.
fn apply(name: &str, args: &[f64]) -> Res<f64> {
    match (name, args) {
        ("sum", _) => Ok(args.iter().sum()),
        ("prod", _) => Ok(args.iter().product()),
        ("add", [a, b]) => Ok(a + b),
        ("sub", [a, b]) => Ok(a - b),
        ("mul", [a, b]) => Ok(a * b),
        ("div", [_, b]) | ("mod", [_, b]) if *b == 0.0 => Err("#DIV/0"),
        ("div", [a, b]) => Ok(a / b),
        ("mod", [a, b]) => Ok(a % b),
        _ => Err("#ERROR"),
    }
}
