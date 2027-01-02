// SPDX-License-Identifier: MIT OR Apache-2.0
//! Pointer and keys of a [`TableView`](super::TableView).

use super::super::scrollbar::{self, ScrollAxis, ScrollbarAction};
use super::{TableCell, TableView, EDGE, MIN_COL, SCROLL_SPEED};
use crate::event::{Event, EventCx, KeyCode, MouseButton};
use crate::layout::Point;
use crate::platform::CursorIcon;

/// The column whose right edge is under `x` in the header.
fn edge_at<T: Clone + 'static>(t: &TableView<T>, x: f32) -> Option<usize> {
    let xs = t.column_xs();
    t.columns
        .iter()
        .zip(&xs)
        .position(|(c, left)| (left + c.width.get() - x).abs() <= EDGE)
}

fn column_at<T: Clone + 'static>(t: &TableView<T>, x: f32) -> Option<usize> {
    let xs = t.column_xs();
    t.columns
        .iter()
        .zip(&xs)
        .position(|(c, left)| x >= *left && x < left + c.width.get())
}

fn row_at<T: Clone + 'static>(t: &TableView<T>, y: f32) -> Option<usize> {
    let body = t.body();
    let i = ((y - body.y + t.scroll.get().y) / t.row_h) as usize;
    (y >= body.y && y < body.y + body.h && i < t.row_count()).then_some(i)
}

/// Make row `i` current and scroll it into view.
fn go_to<T: Clone + 'static>(t: &TableView<T>, i: usize, cx: &EventCx<'_>) {
    if *t.current.get() != i as i32 {
        t.current.set(i as i32);
    }
    let (body, s) = (t.body(), t.scroll.get());
    let top = i as f32 * t.row_h;
    let y = if top < s.y {
        top
    } else if top + t.row_h > s.y + body.h {
        top + t.row_h - body.h
    } else {
        s.y
    };
    t.scroll_to(Point::new(s.x, y), cx);
}

fn activate<T: Clone + 'static>(t: &TableView<T>, i: usize) -> bool {
    if let Some(f) = &t.on_activate {
        f(i as i32);
    }
    true
}

pub(super) fn event<T: Clone + 'static>(
    t: &mut TableView<T>,
    event: &Event,
    cx: &EventCx<'_>,
) -> bool {
    let b = t.bounds;
    let in_header = |p: Point| b.contains(p) && p.y < b.y + t.row_h;
    if matches!(event, Event::Blur) && t.scrollbar_drag.take().is_some() {
        cx.repaint(b);
    }
    let (v_bar, h_bar) = (t.v_scrollbar(), t.h_scrollbar());
    if t.resizing.get().is_none() {
        match scrollbar::handle_event(&t.scrollbar_drag, v_bar, h_bar, event, cx) {
            ScrollbarAction::ScrollTo {
                axis,
                offset,
                drag_changed,
            } => {
                if t.hovered_cell.take().is_some() || drag_changed {
                    cx.repaint(b);
                }
                let s = t.scroll.get();
                let to = match axis {
                    ScrollAxis::Vertical => Point::new(s.x, offset),
                    ScrollAxis::Horizontal => Point::new(offset, s.y),
                };
                t.scroll_to(to, cx);
                return true;
            }
            ScrollbarAction::Consumed { drag_changed } => {
                if drag_changed {
                    cx.repaint(b);
                }
                return true;
            }
            ScrollbarAction::None => {}
        }
    }
    match event {
        Event::MouseMove { pos } => {
            if let Some((col, from, w)) = t.resizing.get() {
                t.columns[col].width.set((w + pos.x - from).max(MIN_COL));
                let s = t.scroll.get();
                t.scroll_to(s, cx);
                cx.set_cursor(CursorIcon::ResizeHorizontal);
                cx.repaint(b);
                return true;
            }
            if in_header(*pos) && edge_at(t, pos.x).is_some() {
                cx.set_cursor(CursorIcon::ResizeHorizontal);
            }
            let next_hover = if scrollbar::hit_any(v_bar, h_bar, *pos) {
                None
            } else {
                row_at(t, pos.y).and_then(|r| column_at(t, pos.x).map(|c| (r, c)))
            };
            if next_hover != t.hovered_cell.get() {
                t.hovered_cell.set(next_hover);
                cx.repaint(b);
            }
            if let Some((r, c)) = next_hover {
                if let Some(row) = t.rows.get().get(r) {
                    if matches!(
                        (t.columns[c].cell)(&row),
                        TableCell::Link { .. } | TableCell::Action { .. }
                    ) {
                        cx.set_cursor(CursorIcon::Pointer);
                    }
                }
            }
            false
        }
        Event::MouseRelease { .. } if t.resizing.take().is_some() => true,
        Event::MousePress {
            pos,
            button: MouseButton::Left,
        } if in_header(*pos) => {
            if let Some(col) = edge_at(t, pos.x) {
                t.resizing
                    .set(Some((col, pos.x, t.columns[col].width.get())));
            } else if let Some(col) = column_at(t, pos.x) {
                let ascending = !matches!(t.sorted.get(), Some((c, true)) if c == col);
                t.sorted.set(Some((col, ascending)));
                if let Some(f) = &t.on_sort {
                    f(col as i32, ascending);
                }
                cx.repaint(b);
            }
            true
        }
        Event::MousePress {
            pos,
            button: MouseButton::Left,
        }
        | Event::TouchEnd { pos, .. }
            if b.contains(*pos) && !in_header(*pos) =>
        {
            if let Some(i) = row_at(t, pos.y) {
                go_to(t, i, cx);
                if let Some(col_idx) = column_at(t, pos.x) {
                    if let Some(row) = t.rows.get().get(i) {
                        match (t.columns[col_idx].cell)(&row) {
                            TableCell::Link { url, .. } => {
                                if let Some(cb) = &t.on_link {
                                    cb(&url);
                                }
                            }
                            TableCell::Action { id, .. } => {
                                if let Some(cb) = &t.on_cell_action {
                                    cb(i, col_idx, &id);
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
            true
        }
        Event::TouchBegin { pos, .. } if b.contains(*pos) => true,
        Event::DoubleClick { pos } if b.contains(*pos) && !in_header(*pos) => {
            row_at(t, pos.y).is_some_and(|i| activate(t, i))
        }
        Event::Scroll {
            pos,
            delta_x,
            delta_y,
            unit,
        } if b.contains(*pos) => {
            let s = t.scroll.get();
            let to = Point::new(
                s.x - unit.to_pixels(*delta_x, SCROLL_SPEED),
                s.y - unit.to_pixels(*delta_y, SCROLL_SPEED),
            );
            t.scroll_to(to, cx);
            true
        }
        Event::KeyPress { key, .. } => {
            let n = t.row_count();
            if n == 0 {
                return false;
            }
            let at = *t.current.get();
            let page = ((t.body().h / t.row_h) as i32 - 1).max(1);
            let next = match key {
                KeyCode::Down => at + 1,
                KeyCode::Up => at - 1,
                KeyCode::PageDown => at + page,
                KeyCode::PageUp => at - page,
                KeyCode::Home => 0,
                KeyCode::End => n as i32 - 1,
                KeyCode::Enter if at >= 0 => return activate(t, at as usize),
                _ => return false,
            };
            go_to(t, next.clamp(0, n as i32 - 1) as usize, cx);
            true
        }
        _ => false,
    }
}
