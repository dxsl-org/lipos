// SPDX-License-Identifier: MIT OR Apache-2.0
//! TableView — rows of a model under column headers: sortable on request,
//! resizable columns, a current row, scrolling both ways. Only the rows in
//! view are drawn, so long tables cost what a screenful does.

extern crate alloc;
use alloc::{boxed::Box, rc::Rc, string::String, vec::Vec};
use core::cell::Cell;

use super::scrollbar::{ScrollbarBar, ScrollbarDrag};
use crate::canvas::Color;
use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx};
use crate::layout::{Constraints, Length, Point, Rect, Size};
use crate::model::ModelRc;
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::{Signal, SubscriptionHandle};
use crate::value::Value;

#[path = "table_input.rs"]
mod input;
#[path = "table_paint.rs"]
mod paint;

/// The narrowest a column can be dragged.
const MIN_COL: f32 = 24.0;
/// How near a column's right edge a press resizes it.
const EDGE: f32 = 4.0;
const SCROLL_SPEED: f32 = 30.0;
const BAR: f32 = 6.0;

/// Rich cell content for [`TableColumn::rich`].
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum TableCell {
    /// Plain text (optionally tinted).
    Text(String),
    /// Colored badge pill (e.g. status / warning / danger).
    Badge {
        /// Badge label text.
        text: String,
        /// Accent/status color.
        color: Color,
    },
    /// Quota / progress meter bar (`ratio` clamped to `0.0..=1.0`) with label.
    Meter {
        /// Fill fraction in `0.0..=1.0`.
        ratio: f32,
        /// Label shown beside or over the meter.
        label: String,
        /// Fill color of the meter bar.
        color: Color,
    },
    /// Clickable hyperlink cell firing [`TableView::on_link`].
    Link {
        /// Visible link text.
        label: String,
        /// Destination URL passed to `on_link`.
        url: String,
    },
    /// Inline clickable button firing [`TableView::on_cell_action`].
    Action {
        /// Button label.
        label: String,
        /// Action identifier passed to `on_cell_action(row, col, id)`.
        id: String,
    },
}

/// One column of a [`TableView`]: a title, a width, and how each row's cell is
/// produced (plain text via [`new`](Self::new) or rich [`TableCell`] via
/// [`rich`](Self::rich)).
pub struct TableColumn<T> {
    title: String,
    width: Cell<f32>,
    cell: Rc<dyn Fn(&T) -> TableCell>,
}

impl<T> TableColumn<T> {
    /// A 120 px column titled `title` whose cells are plain text `cell(row)`.
    pub fn new(title: impl Into<String>, cell: impl Fn(&T) -> String + 'static) -> Self {
        Self {
            title: title.into(),
            width: Cell::new(120.0),
            cell: Rc::new(move |row| TableCell::Text(cell(row))),
        }
    }

    /// A 120 px column titled `title` whose cells render rich [`TableCell`]s
    /// (badges, quota meters, links, or inline actions).
    pub fn rich(title: impl Into<String>, cell: impl Fn(&T) -> TableCell + 'static) -> Self {
        Self {
            title: title.into(),
            width: Cell::new(120.0),
            cell: Rc::new(cell),
        }
    }

    /// The column's width at first (the user can drag it).
    pub fn width(self, width: f32) -> Self {
        self.width.set(width.max(MIN_COL));
        self
    }
}

type OnSort = Box<dyn Fn(i32, bool)>;
type OnCellAction = Box<dyn Fn(usize, usize, &str)>;
type OnLink = Box<dyn Fn(&str)>;

/// The rows of `rows` (a list property: rows follow its edits) under
/// [`TableColumn`]s. A click on a row makes it current (`current_row`, `-1`
/// for none) and a double click or Enter activates it. A click on a header
/// asks the app to sort by that column (`on_sort_requested(column,
/// ascending)`, alternating); the table never reorders the model itself.
/// Dragging a header's right edge resizes the column. The arrow keys, Page
/// Up/Down and Home/End move the current row and keep it in view; the wheel
/// scrolls (sideways with `delta_x`). Text that does not fit its cell is cut.
pub struct TableView<T: Clone + 'static> {
    rows: Signal<ModelRc<T>>,
    columns: Vec<TableColumn<T>>,
    current: Value<i32>,
    on_sort: Option<OnSort>,
    on_activate: Option<Box<dyn Fn(i32)>>,
    on_cell_action: Option<OnCellAction>,
    on_link: Option<OnLink>,
    sorted: Cell<Option<(usize, bool)>>,
    hovered_cell: Cell<Option<(usize, usize)>>,
    width: Length,
    height: Length,
    bounds: Rect,
    row_h: f32,
    scroll: Cell<Point>,
    /// A column being resized: (column, press x, width then).
    resizing: Cell<Option<(usize, f32, f32)>>,
    /// Active mouse drag on the vertical or horizontal scrollbar.
    scrollbar_drag: Cell<Option<ScrollbarDrag>>,
    /// Bumped by every change of the rows; kept so it keeps following them.
    revision: Option<Signal<u64>>,
    focus: Option<crate::FocusHandle>,
}

impl<T: Clone + 'static> TableView<T> {
    /// A table of `rows`, no columns yet, filling its room.
    pub fn new(rows: &Signal<ModelRc<T>>) -> Self {
        Self {
            rows: rows.clone(),
            columns: Vec::new(),
            current: Value::constant(-1),
            on_sort: None,
            on_activate: None,
            on_cell_action: None,
            on_link: None,
            sorted: Cell::new(None),
            hovered_cell: Cell::new(None),
            width: Length::Fill,
            height: Length::Fill,
            bounds: Rect::ZERO,
            row_h: 24.0,
            scroll: Cell::new(Point::ZERO),
            resizing: Cell::new(None),
            scrollbar_drag: Cell::new(None),
            revision: None,
            focus: None,
        }
    }

    /// Let `handle.focus()` give this table the keyboard focus.
    pub fn focus_handle(mut self, handle: &crate::FocusHandle) -> Self {
        self.focus = Some(handle.clone());
        self
    }

    /// Add `column` on the right.
    pub fn column(mut self, column: TableColumn<T>) -> Self {
        self.columns.push(column);
        self
    }

    /// The current row (`-1` for none); a bound signal follows the user.
    pub fn current_row(mut self, current: impl Into<Value<i32>>) -> Self {
        self.current = current.into();
        self
    }

    /// Called with a column and the order the user asked for.
    pub fn on_sort_requested(mut self, f: impl Fn(i32, bool) + 'static) -> Self {
        self.on_sort = Some(Box::new(f));
        self
    }

    /// Called with a row the user double-clicked or pressed Enter on.
    pub fn on_row_activated(mut self, f: impl Fn(i32) + 'static) -> Self {
        self.on_activate = Some(Box::new(f));
        self
    }

    /// Called with `(row, column, action_id)` when a [`TableCell::Action`] cell
    /// is clicked.
    pub fn on_cell_action(mut self, f: impl Fn(usize, usize, &str) + 'static) -> Self {
        self.on_cell_action = Some(Box::new(f));
        self
    }

    /// Called with `url` when a [`TableCell::Link`] cell is clicked.
    pub fn on_link(mut self, f: impl Fn(&str) + 'static) -> Self {
        self.on_link = Some(Box::new(f));
        self
    }

    /// The table's width (default: fill).
    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    /// The table's height (default: fill).
    pub fn height(mut self, height: impl Into<Length>) -> Self {
        self.height = height.into();
        self
    }

    fn row_count(&self) -> usize {
        self.rows.get().len()
    }

    fn content_w(&self) -> f32 {
        self.columns.iter().map(|c| c.width.get()).sum()
    }

    /// The rows' area, under the header, left of the scroll bar and above
    /// the sideways one when the columns are wider than the table.
    fn body(&self) -> Rect {
        let b = self.bounds;
        let w = (b.w - BAR).max(0.0);
        let bar = if self.content_w() > w { BAR } else { 0.0 };
        Rect::new(b.x, b.y + self.row_h, w, (b.h - self.row_h - bar).max(0.0))
    }

    fn max_scroll(&self) -> Point {
        let body = self.body();
        Point::new(
            (self.content_w() - body.w).max(0.0),
            (self.row_count() as f32 * self.row_h - body.h).max(0.0),
        )
    }

    fn scroll_to(&self, to: Point, cx: &EventCx<'_>) {
        let max = self.max_scroll();
        let to = Point::new(to.x.clamp(0.0, max.x), to.y.clamp(0.0, max.y));
        if to != self.scroll.get() {
            self.scroll.set(to);
            cx.repaint(self.bounds);
        }
    }

    fn v_scrollbar(&self) -> Option<ScrollbarBar> {
        let body = self.body();
        let total_h = self.row_count() as f32 * self.row_h;
        ScrollbarBar::vertical(
            body.y,
            body.h,
            total_h,
            16.0,
            self.scroll.get().y,
            ScrollbarBar::right_hit(self.bounds, body.y, body.h, BAR),
        )
    }

    fn h_scrollbar(&self) -> Option<ScrollbarBar> {
        let body = self.body();
        let total_w = self.content_w();
        ScrollbarBar::horizontal(
            body.x,
            body.w,
            total_w,
            16.0,
            self.scroll.get().x,
            ScrollbarBar::bottom_hit(self.bounds, body.x, body.w, BAR),
        )
    }

    /// Each column's left edge on screen, after horizontal scrolling.
    fn column_xs(&self) -> Vec<f32> {
        let mut x = self.bounds.x - self.scroll.get().x;
        self.columns
            .iter()
            .map(|c| {
                let at = x;
                x += c.width.get();
                at
            })
            .collect()
    }
}

impl<T: Clone + 'static> Node for TableView<T> {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        self.row_h = (cx.font.line_height() + 8.0).max(24.0);
        let natural = Size::new(self.content_w() + BAR, self.row_h * 8.0);
        let size = constraints.constrain(Size::new(
            self.width.resolve(constraints.max.w, natural.w),
            self.height.resolve(constraints.max.h, natural.h),
        ));
        self.bounds = Rect::from_origin_size(constraints.origin, size);
        let max = self.max_scroll();
        let s = self.scroll.get();
        self.scroll
            .set(Point::new(s.x.clamp(0.0, max.x), s.y.clamp(0.0, max.y)));
        size
    }

    fn bounds(&self) -> Rect {
        self.bounds
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        paint::table(self, cx);
    }

    fn is_focusable(&self) -> bool {
        true
    }

    fn take_focus_request(&mut self) -> bool {
        self.focus.as_ref().is_some_and(crate::FocusHandle::take)
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        input::event(self, event, cx)
    }

    fn accessibility(&self, node: &mut crate::access::AccessNode) {
        node.role = Some(crate::access::AccessRole::Table);
        node.focusable = true;
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let bounds = self.bounds;
        let (r1, r2, r3) = (region.clone(), region.clone(), region.clone());
        let revision = ModelRc::revision_of(&self.rows);
        let current_for_swap = Signal::clone(&self.current);
        let rows_for_swap = self.rows.clone();
        let mut handles = alloc::vec![
            self.rows.subscribe(move || {
                let len = rows_for_swap.get().len() as i32;
                let cur = *current_for_swap.get();
                if cur >= len {
                    current_for_swap.set(if len > 0 { len - 1 } else { -1 });
                }
                let mut reg = r3.borrow_mut();
                reg.mark(bounds);
                reg.request_layout();
            }),
            revision.subscribe(move || r1.borrow_mut().mark(bounds)),
            self.current.subscribe(move || r2.borrow_mut().mark(bounds)),
        ];
        // The current row stays on its item when rows come or go above it.
        let current = Signal::clone(&self.current);
        let rows = self.rows.get();
        handles.push(rows.model().notify().subscribe(move |e| {
            let c = *current.get();
            let moved = match *e {
                crate::model::ModelEvent::Inserted(at, n) if c >= 0 && at as i32 <= c => {
                    c + n as i32
                }
                crate::model::ModelEvent::Removed(at, n) if c >= at as i32 => {
                    if c < (at + n) as i32 {
                        -1
                    } else {
                        c - n as i32
                    }
                }
                crate::model::ModelEvent::Reset => -1,
                _ => c,
            };
            if moved != c {
                current.set(moved);
            }
        }));
        self.revision = Some(revision);
        if let Some(f) = &self.focus {
            handles.extend(f.watch(&region));
        }
        handles
    }
}

#[cfg(test)]
#[path = "table_tests.rs"]
mod tests;
