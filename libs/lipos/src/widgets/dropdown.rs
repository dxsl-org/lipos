// SPDX-License-Identifier: MIT OR Apache-2.0
//! Drop-down selector widget with scrollable clipped popup, keyboard
//! navigation, optional group headers (`<optgroup>`), and two-line items.
//!
//! # Usage
//!
//! ```rust
//! use lipos::prelude::*;
//!
//! let selected = Signal::new(String::from("Option A"));
//! let dd = Dropdown::new(
//!     selected.clone(),
//!     vec!["Option A".into(), "Option B".into(), "Option C".into()],
//! );
//! ```

extern crate alloc;
use alloc::{rc::Rc, string::String, vec::Vec};
use core::cell::Cell;

use super::scrollbar::{self, ScrollbarAction, ScrollbarBar, ScrollbarDrag};
use crate::canvas::{Paint, Radii};
use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx, KeyCode, MouseButton};
use crate::layout::{Constraints, Length, Point, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::{Signal, SubscriptionHandle};
use crate::text::TextStyle;
use crate::value::Value;

type OnSelect = Rc<dyn Fn(&str)>;

/// Inset of popup row highlights from the panel edge.
const ROW_INSET: f32 = 2.0;
const BAR_W: f32 = 5.0;
const GROUP_H: f32 = 24.0;
const SUBTITLE_EXTRA_H: f32 = 16.0;

/// One structured option for [`Dropdown::from_items`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectItem {
    /// Stored value written into `selected` and passed to `on_selected`.
    pub value: String,
    /// Primary display label shown in the popup and trigger.
    pub label: String,
    /// Optional muted secondary line rendered below `label`.
    pub subtitle: Option<String>,
    /// Optional section group header (`<optgroup>`). Consecutive items sharing
    /// the same `group` are rendered under a single non-selectable header.
    pub group: Option<String>,
    /// Disabled items are dimmed and skipped by pointer and keyboard selection.
    pub disabled: bool,
}

impl SelectItem {
    /// An enabled option with `value` and `label`.
    pub fn new(value: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
            subtitle: None,
            group: None,
            disabled: false,
        }
    }

    /// Add a muted second line under the label.
    pub fn subtitle(mut self, text: impl Into<String>) -> Self {
        self.subtitle = Some(text.into());
        self
    }

    /// Place this option under a section group header.
    pub fn group(mut self, name: impl Into<String>) -> Self {
        self.group = Some(name.into());
        self
    }

    /// Mark this option disabled (non-selectable).
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

enum ItemsSource {
    Plain(Value<Vec<String>>),
    Rich(Value<Vec<SelectItem>>),
}

impl ItemsSource {
    fn snapshot(&self) -> Vec<SelectItem> {
        match self {
            Self::Plain(v) => v
                .get()
                .iter()
                .map(|s| SelectItem::new(s.clone(), s.clone()))
                .collect(),
            Self::Rich(v) => v.get().clone(),
        }
    }

    fn display_label(&self, value: &str) -> String {
        match self {
            Self::Plain(_) => String::from(value),
            Self::Rich(v) => v
                .get()
                .iter()
                .find(|it| it.value == value)
                .map_or_else(|| String::from(value), |it| it.label.clone()),
        }
    }

    fn subscribe(&self, f: impl Fn() + 'static) -> SubscriptionHandle {
        match self {
            Self::Plain(v) => v.subscribe(f),
            Self::Rich(v) => v.subscribe(f),
        }
    }
}

// ─── Dropdown ────────────────────────────────────────────────────────────────

/// Trigger widget for a drop-down selector.
///
/// Lays out as a fixed-height bar showing the selected label and a down-arrow
/// indicator. Clicking or pressing `Enter`/`Space`/`Down` while focused opens
/// a scrollable, keyboard-navigable popup menu.
pub struct Dropdown {
    selected: Value<String>,
    items: ItemsSource,
    on_select: Option<OnSelect>,
    bounds: Cell<Rect>,
    hovered: bool,
    /// Width (natural: 200 px).
    width: Length,
}

impl Dropdown {
    /// Width of the widget (default: Fixed(200.0)).
    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    /// Create a drop-down with plain string items.
    pub fn new(selected: impl Into<Value<String>>, items: impl Into<Value<Vec<String>>>) -> Self {
        Self {
            selected: selected.into(),
            items: ItemsSource::Plain(items.into()),
            on_select: None,
            bounds: Cell::new(Rect::ZERO),
            width: Length::Fixed(200.0),
            hovered: false,
        }
    }

    /// Create a drop-down from structured [`SelectItem`]s supporting group
    /// headers, two-line subtitles, and disabled options.
    pub fn from_items(
        selected: impl Into<Value<String>>,
        items: impl Into<Value<Vec<SelectItem>>>,
    ) -> Self {
        Self {
            selected: selected.into(),
            items: ItemsSource::Rich(items.into()),
            on_select: None,
            bounds: Cell::new(Rect::ZERO),
            width: Length::Fixed(200.0),
            hovered: false,
        }
    }

    /// Called with the selected item's `value` when the user picks an option.
    pub fn on_selected(mut self, f: impl Fn(&str) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }

    /// Open the scrollable, keyboard-navigable popup under (or above) the
    /// trigger's current bounds.
    fn open_popup(&self, cx: &EventCx<'_>) {
        let popup = DropdownPopup::new(
            self.items.snapshot(),
            Signal::clone(&self.selected),
            self.bounds.get(),
            self.on_select.clone(),
        );
        cx.push_menu_at(self.bounds.get(), crate::popup::Placement::Below, popup);
    }
}

impl Node for Dropdown {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let w = self
            .width
            .resolve(constraints.max.w, 200.0)
            .min(constraints.max.w);
        let m = cx.theme.metrics();
        let h = m
            .field_height
            .max(cx.font.line_height() + m.field_pad_y * 2.0)
            .min(constraints.max.h);
        self.bounds.set(Rect {
            x: constraints.origin.x,
            y: constraints.origin.y,
            w,
            h,
        });
        Size::new(w, h)
    }

    fn bounds(&self) -> Rect {
        self.bounds.get()
    }

    fn paint_overflow(&self) -> f32 {
        4.0
    }

    fn is_focusable(&self) -> bool {
        true
    }

    fn activate(&mut self, cx: &EventCx<'_>) -> bool {
        self.open_popup(cx);
        true
    }

    fn accessibility(&self, node: &mut crate::access::AccessNode) {
        node.role = Some(crate::access::AccessRole::Button);
        node.label.clone_from(&self.selected.get());
        node.clickable = true;
        node.focusable = true;
    }
    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let b = self.bounds.get();
        let theme = cx.theme;
        let color = theme.look().dropdown(cx, b, self.hovered);
        let selected = self.selected.get();
        let label = self.items.display_label(&selected);
        let y = b.y + (b.h - cx.line_height()) * 0.5;
        let pad = theme.metrics().field_pad_x.max(8.0);
        cx.draw_text(Point::new(b.x + pad, y), &label, color);
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        match event {
            // Hover never consumes: siblings must see the pointer leave them.
            Event::MouseMove { pos } => {
                let was = self.hovered;
                self.hovered = self.bounds.get().contains(*pos);
                if was != self.hovered {
                    cx.repaint(self.bounds.get().inflate(4.0));
                }
                false
            }
            Event::MousePress {
                pos,
                button: MouseButton::Left,
            }
            | Event::TouchEnd { pos, .. }
                if self.bounds.get().contains(*pos) =>
            {
                self.open_popup(cx);
                true
            }
            Event::TouchBegin { pos, .. } if self.bounds.get().contains(*pos) => true,
            Event::KeyPress {
                key: KeyCode::Enter | KeyCode::Space | KeyCode::Down,
                ..
            } => {
                self.open_popup(cx);
                true
            }
            _ => false,
        }
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let b = self.bounds.get().inflate(4.0);
        let r2 = region.clone();
        alloc::vec![
            self.selected.subscribe(move || {
                region.borrow_mut().mark(b);
            }),
            self.items.subscribe(move || {
                r2.borrow_mut().mark(b);
            }),
        ]
    }
}

// ─── DropdownPopup ───────────────────────────────────────────────────────────

enum PopupRow {
    Group(String),
    Item(usize),
}

struct PlacedRow {
    kind: PopupRow,
    y: f32,
    h: f32,
}

/// Popup list rendered as a clipped, scrollable, keyboard-navigable overlay.
struct DropdownPopup {
    items: Vec<SelectItem>,
    rows: Vec<PlacedRow>,
    content_h: f32,
    scroll_y: f32,
    selected: Signal<String>,
    on_select: Option<OnSelect>,
    anchor: Rect,
    bounds: Cell<Rect>,
    hovered: Option<usize>,
    touch_start_y: Option<f32>,
    touch_moved: bool,
    scrollbar_drag: Cell<Option<ScrollbarDrag>>,
    item_height: f32,
}

impl DropdownPopup {
    fn new(
        items: Vec<SelectItem>,
        selected: Signal<String>,
        anchor: Rect,
        on_select: Option<OnSelect>,
    ) -> Self {
        let mut popup = Self {
            items,
            rows: Vec::new(),
            content_h: 0.0,
            scroll_y: 0.0,
            selected,
            on_select,
            anchor,
            bounds: Cell::new(Rect::ZERO),
            hovered: None,
            touch_start_y: None,
            touch_moved: false,
            scrollbar_drag: Cell::new(None),
            item_height: crate::theme::Metrics::DEFAULT.menu_row_height,
        };
        popup.rebuild_rows();
        popup
    }

    /// Maximum popup height before vertical scrolling kicks in.
    const MAX_H: f32 = 240.0;

    fn rebuild_rows(&mut self) {
        self.rows.clear();
        let mut y = 0.0;
        let mut last_group: Option<&str> = None;
        for (i, item) in self.items.iter().enumerate() {
            if let Some(g) = item.group.as_deref() {
                if last_group != Some(g) {
                    self.rows.push(PlacedRow {
                        kind: PopupRow::Group(String::from(g)),
                        y,
                        h: GROUP_H,
                    });
                    y += GROUP_H;
                    last_group = Some(g);
                }
            } else {
                last_group = None;
            }
            let h = if item.subtitle.is_some() {
                self.item_height + SUBTITLE_EXTRA_H
            } else {
                self.item_height
            };
            self.rows.push(PlacedRow {
                kind: PopupRow::Item(i),
                y,
                h,
            });
            y += h;
        }
        self.content_h = y;
    }

    fn max_scroll(&self) -> f32 {
        (self.content_h - self.bounds.get().h).max(0.0)
    }

    fn v_scrollbar(&self) -> Option<ScrollbarBar> {
        let b = self.bounds.get();
        ScrollbarBar::vertical(
            b.y,
            b.h,
            self.content_h,
            20.0,
            self.scroll_y,
            ScrollbarBar::right_hit(b, b.y, b.h, BAR_W + 2.0),
        )
    }

    fn is_selectable_row(&self, row_idx: usize) -> bool {
        match self.rows.get(row_idx).map(|r| &r.kind) {
            Some(PopupRow::Item(i)) => !self.items[*i].disabled,
            _ => false,
        }
    }

    fn row_at_y(&self, content_y: f32) -> Option<usize> {
        if content_y < 0.0 {
            return None;
        }
        self.rows
            .iter()
            .position(|r| content_y >= r.y && content_y < r.y + r.h)
    }

    fn step(&self, from: Option<usize>, dir: isize) -> Option<usize> {
        let n = self.rows.len() as isize;
        if n == 0 {
            return None;
        }
        let mut i = from.map_or(if dir > 0 { -1 } else { n }, |i| i as isize);
        for _ in 0..n {
            i = (i + dir).rem_euclid(n);
            if self.is_selectable_row(i as usize) {
                return Some(i as usize);
            }
        }
        None
    }

    fn first_selectable(&self) -> Option<usize> {
        (0..self.rows.len()).find(|&i| self.is_selectable_row(i))
    }

    fn last_selectable(&self) -> Option<usize> {
        (0..self.rows.len())
            .rev()
            .find(|&i| self.is_selectable_row(i))
    }

    fn reveal_row(&mut self, row_idx: usize) {
        let Some(row) = self.rows.get(row_idx) else {
            return;
        };
        let vh = self.bounds.get().h;
        if row.y < self.scroll_y {
            self.scroll_y = row.y;
        } else if row.y + row.h > self.scroll_y + vh {
            self.scroll_y = (row.y + row.h - vh).clamp(0.0, self.max_scroll());
        }
    }

    fn commit_row(&mut self, row_idx: usize, cx: &EventCx<'_>) -> bool {
        let Some(PopupRow::Item(item_idx)) = self.rows.get(row_idx).map(|r| &r.kind) else {
            return false;
        };
        let item = &self.items[*item_idx];
        if item.disabled {
            return false;
        }
        let chosen = item.value.clone();
        if *self.selected.get() != chosen {
            self.selected.set(chosen.clone());
            if let Some(cb) = &self.on_select {
                cb(&chosen);
            }
        }
        cx.pop_overlay();
        true
    }
}

impl Node for DropdownPopup {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let m = cx.theme.metrics();
        self.item_height = m
            .menu_row_height
            .max(cx.font.line_height() + m.field_pad_y * 2.0);
        self.rebuild_rows();
        let w = self.anchor.w.min(constraints.max.w);
        let h = self.content_h.min(Self::MAX_H).min(constraints.max.h);
        let size = Size::new(w, h);
        // When wrapped inside `Placed`, `constraints.origin` is already placed.
        let at = if constraints.origin != Point::ZERO
            || (constraints.max.w - w).abs() < 0.5 && (constraints.max.h - h).abs() < 0.5
        {
            constraints.origin
        } else {
            crate::popup::place(
                self.anchor,
                size,
                constraints.max,
                crate::popup::Placement::Below,
            )
        };
        self.bounds.set(Rect::from_origin_size(at, size));
        self.scroll_y = self.scroll_y.clamp(0.0, self.max_scroll());
        size
    }

    fn bounds(&self) -> Rect {
        self.bounds.get()
    }

    fn paint_overflow(&self) -> f32 {
        36.0
    }

    fn is_focusable(&self) -> bool {
        true
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let b = self.bounds.get();
        let current = self.selected.get();
        let theme = cx.theme;
        let look = theme.look();
        look.popup(cx, b);

        cx.canvas.push_clip(b, Radii::ZERO);
        let scroll = self.scroll_y;
        let sub_style = TextStyle {
            size: Some((cx.font.size_px() - 2.0).max(10.0)),
            ..TextStyle::default()
        };
        let sub_opts = cx.font.options(&sub_style);

        for (r_idx, row) in self.rows.iter().enumerate() {
            let iy = b.y + row.y - scroll;
            if iy + row.h < b.y || iy > b.y + b.h {
                continue;
            }
            match &row.kind {
                PopupRow::Group(title) => {
                    let run = cx.font.fonts().shape(title, sub_opts.font, sub_opts.px);
                    cx.draw_run(
                        Point::new(b.x + 8.0, iy + (row.h - run.line_height) * 0.5),
                        &run,
                        theme.text_secondary(),
                    );
                }
                PopupRow::Item(i) => {
                    let item = &self.items[*i];
                    let rect = Rect {
                        x: b.x + ROW_INSET,
                        y: iy + ROW_INSET,
                        w: (b.w - ROW_INSET * 2.0).max(0.0),
                        h: (row.h - ROW_INSET * 2.0).max(0.0),
                    };
                    let selected = item.value.as_str() == current.as_str();
                    let hovered = !item.disabled && self.hovered == Some(r_idx);
                    let fg = if item.disabled {
                        theme.text_secondary()
                    } else {
                        look.popup_row(cx, rect, hovered, selected)
                    };
                    if let Some(sub) = &item.subtitle {
                        let line_h = cx.line_height();
                        cx.draw_text(Point::new(b.x + 8.0, iy + 4.0), &item.label, fg);
                        let run = cx.font.fonts().shape(sub, sub_opts.font, sub_opts.px);
                        cx.draw_run(
                            Point::new(b.x + 8.0, iy + 4.0 + line_h),
                            &run,
                            theme.text_secondary(),
                        );
                    } else {
                        let text_y = iy + (row.h - cx.line_height()) * 0.5;
                        cx.draw_text(Point::new(b.x + 8.0, text_y), &item.label, fg);
                    }
                }
            }
        }

        // Scrollbar thumb when content overflows.
        if let Some(v) = self.v_scrollbar() {
            let alpha = if self.scrollbar_drag.get().is_some() {
                195
            } else {
                120
            };
            cx.canvas.fill_round_rect(
                Rect::new(b.x + b.w - BAR_W - 1.0, v.thumb_start, BAR_W, v.thumb_len),
                Radii::all(BAR_W * 0.5),
                &Paint::from(theme.text_secondary().with_alpha(alpha)),
            );
        }
        cx.canvas.pop_clip();
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        let b = self.bounds.get();
        let v_bar = self.v_scrollbar();
        if matches!(event, Event::Blur) && self.scrollbar_drag.take().is_some() {
            cx.repaint(b);
        }
        match scrollbar::handle_event(&self.scrollbar_drag, v_bar, None, event, cx) {
            ScrollbarAction::ScrollTo {
                offset,
                drag_changed,
                ..
            } => {
                let next = offset.clamp(0.0, self.max_scroll());
                let changed = (next - self.scroll_y).abs() > 0.01 || self.hovered.is_some();
                self.hovered = None;
                self.scroll_y = next;
                if changed || drag_changed {
                    cx.repaint(b);
                }
                return true;
            }
            ScrollbarAction::Consumed { drag_changed } => {
                let had_hover = self.hovered.take().is_some();
                if drag_changed || had_hover {
                    cx.repaint(b);
                }
                return true;
            }
            ScrollbarAction::None => {}
        }

        match event {
            Event::MouseMove { pos } => {
                let was = self.hovered;
                if b.contains(*pos) && !scrollbar::hit_any(v_bar, None, *pos) {
                    let hit = self.row_at_y(pos.y - b.y + self.scroll_y);
                    self.hovered = hit.filter(|&i| self.is_selectable_row(i));
                } else {
                    self.hovered = None;
                }
                if was != self.hovered {
                    cx.repaint(b);
                }
                false
            }
            Event::Scroll {
                pos, delta_y, unit, ..
            } if b.contains(*pos) && self.max_scroll() > 0.0 => {
                let dy = unit.to_pixels(*delta_y, self.item_height * 2.0);
                let next = (self.scroll_y - dy).clamp(0.0, self.max_scroll());
                if (next - self.scroll_y).abs() > 0.01 {
                    self.scroll_y = next;
                    cx.repaint(b);
                }
                true
            }
            Event::MousePress {
                pos,
                button: MouseButton::Left,
            } if b.contains(*pos) => true,
            Event::MouseRelease {
                pos,
                button: MouseButton::Left,
            } if b.contains(*pos) => {
                if let Some(row_idx) = self.row_at_y(pos.y - b.y + self.scroll_y) {
                    if self.is_selectable_row(row_idx) {
                        return self.commit_row(row_idx, cx);
                    }
                    return true;
                }
                cx.pop_overlay();
                true
            }
            Event::TouchBegin { pos, .. } if b.contains(*pos) => {
                self.touch_start_y = Some(pos.y);
                self.touch_moved = false;
                true
            }
            Event::TouchMove { pos, .. } => {
                if let Some(prev_y) = self.touch_start_y {
                    let dy = pos.y - prev_y;
                    if dy.abs() > 4.0 {
                        self.touch_moved = true;
                    }
                    if self.touch_moved {
                        self.touch_start_y = Some(pos.y);
                        let next = (self.scroll_y - dy).clamp(0.0, self.max_scroll());
                        if (next - self.scroll_y).abs() > 0.01 {
                            self.scroll_y = next;
                            cx.repaint(b);
                        }
                    }
                    true
                } else {
                    false
                }
            }
            Event::TouchEnd { pos, .. } => {
                let was_touch = self.touch_start_y.take().is_some();
                let moved = self.touch_moved;
                self.touch_moved = false;
                if was_touch && !moved && b.contains(*pos) {
                    if let Some(row_idx) = self.row_at_y(pos.y - b.y + self.scroll_y) {
                        if self.is_selectable_row(row_idx) {
                            return self.commit_row(row_idx, cx);
                        }
                    }
                }
                was_touch
            }
            Event::TouchCancel { .. } => {
                self.touch_start_y = None;
                self.touch_moved = false;
                false
            }
            Event::KeyPress { key, .. } => match key {
                KeyCode::Down => {
                    if let Some(next) = self.step(self.hovered, 1) {
                        self.hovered = Some(next);
                        self.reveal_row(next);
                        cx.repaint(b);
                    }
                    true
                }
                KeyCode::Up => {
                    if let Some(next) = self.step(self.hovered, -1) {
                        self.hovered = Some(next);
                        self.reveal_row(next);
                        cx.repaint(b);
                    }
                    true
                }
                KeyCode::Home => {
                    if let Some(first) = self.first_selectable() {
                        self.hovered = Some(first);
                        self.reveal_row(first);
                        cx.repaint(b);
                    }
                    true
                }
                KeyCode::End => {
                    if let Some(last) = self.last_selectable() {
                        self.hovered = Some(last);
                        self.reveal_row(last);
                        cx.repaint(b);
                    }
                    true
                }
                KeyCode::PageDown => {
                    let mut cur = self.hovered;
                    for _ in 0..5 {
                        cur = self.step(cur, 1);
                    }
                    if let Some(target) = cur {
                        self.hovered = Some(target);
                        self.reveal_row(target);
                        cx.repaint(b);
                    }
                    true
                }
                KeyCode::PageUp => {
                    let mut cur = self.hovered;
                    for _ in 0..5 {
                        cur = self.step(cur, -1);
                    }
                    if let Some(target) = cur {
                        self.hovered = Some(target);
                        self.reveal_row(target);
                        cx.repaint(b);
                    }
                    true
                }
                KeyCode::Enter | KeyCode::Space => {
                    if let Some(idx) = self.hovered {
                        self.commit_row(idx, cx);
                    } else {
                        cx.pop_overlay();
                    }
                    true
                }
                KeyCode::Escape => {
                    cx.pop_overlay();
                    true
                }
                _ => false,
            },
            _ => false,
        }
    }

    fn collect_dirty_handles(&mut self, _region: DirtyRegion) -> Vec<SubscriptionHandle> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    extern crate alloc;

    use super::{Dropdown, DropdownPopup, SelectItem};
    use alloc::format;
    use alloc::string::String;

    use crate::event::{Event, KeyCode};
    use crate::layout::{Point, Rect};
    use crate::node::send;
    use crate::signal::Signal;
    use crate::theme::{Theme, DARK_THEME, LIGHT_THEME};
    use crate::widgets::style::test_support::{fills, paint_node, strokes, text_color};

    fn items() -> alloc::vec::Vec<String> {
        alloc::vec!["One".into(), "Two".into(), "Three".into()]
    }

    fn select_items() -> alloc::vec::Vec<SelectItem> {
        items()
            .into_iter()
            .map(|s| SelectItem::new(s.clone(), s))
            .collect()
    }

    #[test]
    fn trigger_uses_theme_button_tokens() {
        for theme in [&LIGHT_THEME as &dyn Theme, &DARK_THEME] {
            let mut dd = Dropdown::new(Signal::new("Two".into()), items());
            let buf = paint_node(&mut dd, theme);
            let painted = fills(&buf);
            assert_eq!(painted[0].1, theme.button_normal());
            assert_eq!(strokes(&buf), [theme.border()]);
            assert_eq!(text_color(&buf, "Two"), Some(theme.text_primary()));
            assert_eq!(text_color(&buf, "v"), Some(theme.text_secondary()));
        }
    }

    #[test]
    fn popup_highlights_selection_and_hover_with_theme_tokens() {
        for theme in [&LIGHT_THEME as &dyn Theme, &DARK_THEME] {
            let mut popup = DropdownPopup::new(
                select_items(),
                Signal::new("Two".into()),
                Rect::new(0.0, 0.0, 120.0, 36.0),
                None,
            );
            let buf = paint_node(&mut popup, theme);
            let colors: alloc::vec::Vec<_> = fills(&buf).iter().map(|&(_, c)| c).collect();
            assert_eq!(colors, [theme.surface(), theme.list_selected_bg()]);
            assert_eq!(strokes(&buf), [theme.border()]);
            assert_eq!(text_color(&buf, "Two"), Some(theme.list_selected_fg()));
            assert_eq!(text_color(&buf, "One"), Some(theme.text_primary()));

            let row0 = popup.bounds.get();
            send(
                &mut popup,
                &Event::MouseMove {
                    pos: Point::new(row0.x + 4.0, row0.y + 4.0),
                },
            );
            let buf = paint_node(&mut popup, theme);
            assert_eq!(fills(&buf)[1].1, theme.button_hovered());
        }
    }

    #[test]
    fn on_selected_fires_when_picking_an_item_from_reactive_list() {
        use alloc::rc::Rc;
        use core::cell::RefCell;

        let chosen = Signal::new(String::from("One"));
        let list = Signal::new(items());
        let picked = Rc::new(RefCell::new(alloc::vec::Vec::new()));
        let p = picked.clone();
        let dd = Dropdown::new(&chosen, &list)
            .on_selected(move |v| p.borrow_mut().push(String::from(v)));
        let mut h = crate::testing::Harness::new(dd, (240, 200));
        h.frame();
        // Open popup by clicking trigger
        h.click(40.0, 14.0);
        h.frame();
        // Pick third row ("Three") inside popup below trigger
        let row_h = crate::theme::Metrics::DEFAULT.menu_row_height;
        h.click(40.0, 32.0 + row_h * 2.5);
        h.frame();
        assert_eq!(*chosen.get(), "Three");
        assert_eq!(*picked.borrow(), alloc::vec![String::from("Three")]);
    }

    #[test]
    fn grouped_scrollable_dropdown_supports_keyboard_nav_and_skips_disabled() {
        let mut options = alloc::vec::Vec::new();
        options.push(
            SelectItem::new("m1", "Model 1")
                .subtitle("Fast tier")
                .group("Anthropic"),
        );
        options.push(
            SelectItem::new("m2", "Model 2 (disabled)")
                .group("Anthropic")
                .disabled(true),
        );
        for i in 3..=25 {
            options.push(SelectItem::new(format!("m{i}"), format!("Model {i}")).group("OpenAI"));
        }
        let chosen = Signal::new(String::from("m1"));
        let dd = Dropdown::from_items(&chosen, options);
        let mut h = crate::testing::Harness::new(dd, (260, 320));
        h.frame();
        // Focus trigger via Tab, open via Space, Down (m1) -> Down (skips disabled m2 & OpenAI header -> m3) -> Enter.
        h.press(KeyCode::Tab);
        h.press(KeyCode::Space);
        h.frame();
        h.press(KeyCode::Down);
        h.press(KeyCode::Down);
        h.press(KeyCode::Enter);
        h.frame();
        assert_eq!(chosen.get().as_str(), "m3");
    }
}
