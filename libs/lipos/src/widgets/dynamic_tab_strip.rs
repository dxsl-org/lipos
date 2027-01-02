// SPDX-License-Identifier: MIT OR Apache-2.0
//! `DynamicTabStrip` — signal/model-driven closable tab bar with horizontal
//! overflow scrolling, auto-reveal of the active tab, badge pills, middle-click
//! & `×` close, per-tab context menu, and a right-pinned trailing actions slot.

extern crate alloc;
use alloc::{boxed::Box, rc::Rc, string::String, vec::Vec};
use core::cell::Cell;

use super::icon_draw::paint_close_x;
use super::menu::{Menu, MenuPopup};
use crate::canvas::{Paint, Radii};
use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx, KeyCode, MouseButton, ScrollUnit};
use crate::layout::{Constraints, LayoutCx, Length, Point, Rect, Size};
use crate::node::{IntoNode, Node};
use crate::popup::Placement;
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;
use crate::text::TextStyle;
use crate::value::Value;

const STRIP_H: f32 = 34.0;
const TAB_PAD_X: f32 = 10.0;
const CLOSE_SIZE: f32 = 16.0;
const MIN_TAB_W: f32 = 72.0;

type TabCallback = Rc<dyn Fn(&str)>;
type TabContextBuilder = Rc<dyn Fn(&str, Point) -> Option<Menu>>;

/// Metadata describing one tab in a [`DynamicTabStrip`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabEntry {
    /// Stable identifier passed to `active`, `on_selected`, and `on_closed`.
    pub id: String,
    /// Display title (elided cleanly when exceeding `max_tab_width`).
    pub title: String,
    /// Optional short badge/type pill rendered before the title (e.g. `"PDF"`, `"RS"`).
    pub badge: Option<String>,
    /// Whether the tab shows a `×` close button and allows middle-click / `Delete` close.
    pub closable: bool,
    /// Pinned tabs stay visually compact and cannot be closed unless `closable` is set.
    pub pinned: bool,
    /// Optional tooltip description (e.g. full file path).
    pub tooltip: Option<String>,
}

impl TabEntry {
    /// Create a closable tab with `id` and `title`.
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            badge: None,
            closable: true,
            pinned: false,
            tooltip: None,
        }
    }

    /// Add a leading badge pill.
    pub fn badge(mut self, text: impl Into<String>) -> Self {
        self.badge = Some(text.into());
        self
    }

    /// Set whether the tab can be closed.
    pub fn closable(mut self, closable: bool) -> Self {
        self.closable = closable;
        self
    }

    /// Mark this tab as pinned.
    pub fn pinned(mut self, pinned: bool) -> Self {
        self.pinned = pinned;
        self
    }

    /// Attach a tooltip string (e.g. full path).
    pub fn tooltip(mut self, text: impl Into<String>) -> Self {
        self.tooltip = Some(text.into());
        self
    }
}

struct TabLayout {
    rect: Rect,
    close_rect: Rect,
}

/// Signal-driven horizontal tab bar for dynamic document/viewer tabs.
pub struct DynamicTabStrip {
    focus: Option<crate::FocusHandle>,
    tabs: Value<Vec<TabEntry>>,
    active: Value<String>,
    max_tab_width: Value<f32>,
    width: Length,
    trailing: Option<Box<dyn Node>>,
    on_selected: Option<TabCallback>,
    on_closed: Option<TabCallback>,
    on_context_menu: Option<TabContextBuilder>,
    scroll_x: Cell<f32>,
    last_active: String,
    hovered_tab: Option<usize>,
    hovered_close: Option<usize>,
    tab_rects: Vec<TabLayout>,
    tabs_area: Rect,
    content_w: f32,
    bounds: Rect,
}

impl DynamicTabStrip {
    /// Create a dynamic tab strip bound to `tabs` and `active` tab id.
    pub fn new(tabs: impl Into<Value<Vec<TabEntry>>>, active: impl Into<Value<String>>) -> Self {
        let active: Value<String> = active.into();
        let last_active = active.get().clone();
        Self {
            focus: None,
            tabs: tabs.into(),
            active,
            max_tab_width: Value::constant(200.0),
            width: Length::Fill,
            trailing: None,
            on_selected: None,
            on_closed: None,
            on_context_menu: None,
            scroll_x: Cell::new(0.0),
            last_active,
            hovered_tab: None,
            hovered_close: None,
            tab_rects: Vec::new(),
            tabs_area: Rect::ZERO,
            content_w: 0.0,
            bounds: Rect::ZERO,
        }
    }

    /// Maximum pixel width of each tab before its title is elided (default `200.0`).
    pub fn max_tab_width(mut self, px: impl Into<Value<f32>>) -> Self {
        self.max_tab_width = px.into();
        self
    }

    /// Width of the tab strip (default: [`Length::Fill`]).
    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    /// Right-pinned trailing action widget (e.g. "Open externally" / overflow buttons)
    /// that stays visible while tabs scroll horizontally.
    pub fn trailing(mut self, widget: impl IntoNode) -> Self {
        self.trailing = Some(widget.into_node());
        self
    }

    /// Called with the tab `id` when a tab is clicked or selected via keyboard.
    pub fn on_selected(mut self, f: impl Fn(&str) + 'static) -> Self {
        self.on_selected = Some(Rc::new(f));
        self
    }

    /// Called with the tab `id` when closed via `×`, middle-click, or `Delete`/`Ctrl+W`.
    pub fn on_closed(mut self, f: impl Fn(&str) + 'static) -> Self {
        self.on_closed = Some(Rc::new(f));
        self
    }

    /// Called lazily on right-clicking a tab (`(tab_id, window_pos) -> Option<Menu>`).
    pub fn on_tab_context_menu(
        mut self,
        f: impl Fn(&str, Point) -> Option<Menu> + 'static,
    ) -> Self {
        self.on_context_menu = Some(Rc::new(f));
        self
    }

    /// Let `handle.focus()` give this tab strip the keyboard focus.
    pub fn focus_handle(mut self, handle: &crate::FocusHandle) -> Self {
        self.focus = Some(handle.clone());
        self
    }

    fn max_scroll_x(&self) -> f32 {
        (self.content_w - self.tabs_area.w).max(0.0)
    }

    fn select_id(&self, id: &str, cx: &EventCx<'_>) {
        if *self.active.get() != id {
            self.active.set(String::from(id));
            if let Some(cb) = &self.on_selected {
                cb(id);
            }
            cx.relayout();
        }
    }

    fn close_id(&self, id: &str, cx: &EventCx<'_>) {
        if let Some(cb) = &self.on_closed {
            cb(id);
            cx.relayout();
        }
    }

    fn reveal_active(&self, active_idx: usize) {
        let Some(tl) = self.tab_rects.get(active_idx) else {
            return;
        };
        let mut sx = self.scroll_x.get();
        let tab_left = tl.rect.x - self.tabs_area.x;
        let tab_right = tab_left + tl.rect.w;
        if tab_left < sx {
            sx = tab_left;
        } else if tab_right > sx + self.tabs_area.w {
            sx = tab_right - self.tabs_area.w;
        }
        self.scroll_x.set(sx.clamp(0.0, self.max_scroll_x()));
    }

    fn tab_index_at(&self, pos: Point) -> Option<usize> {
        if !self.tabs_area.contains(pos) {
            return None;
        }
        let sx = self.scroll_x.get();
        let shifted = Point::new(pos.x + sx, pos.y);
        self.tab_rects.iter().position(|t| t.rect.contains(shifted))
    }
}

fn elide_text(text: &str, max_w: f32, measure: impl Fn(&str) -> f32) -> String {
    if measure(text) <= max_w {
        return String::from(text);
    }
    let ellipsis = "…";
    let ell_w = measure(ellipsis);
    if ell_w >= max_w {
        return String::from(ellipsis);
    }
    let mut out = String::new();
    for ch in text.chars() {
        out.push(ch);
        if measure(&out) + ell_w > max_w {
            out.pop();
            break;
        }
    }
    out.push_str(ellipsis);
    out
}

impl Node for DynamicTabStrip {
    fn layout(&mut self, constraints: Constraints, cx: &mut LayoutCx<'_>) -> Size {
        let w = self.width.resolve(constraints.max.w, 400.0);
        let size = constraints.constrain(Size::new(w, STRIP_H));
        let b = Rect::from_origin_size(constraints.origin, size);
        self.bounds = b;

        let trailing_w = if let Some(trailing) = &mut self.trailing {
            let max_t = Size::new((b.w * 0.4).max(0.0), b.h);
            let measured = trailing.measure(Constraints::new(Point::ZERO, max_t), cx);
            let tw = measured.w.min(max_t.w);
            let ty = b.y + (b.h - measured.h.min(b.h)) * 0.5;
            trailing.layout(
                Constraints::new(
                    Point::new(b.x + b.w - tw, ty),
                    Size::new(tw, measured.h.min(b.h)),
                ),
                cx,
            );
            tw
        } else {
            0.0
        };

        self.tabs_area = Rect::new(b.x, b.y, (b.w - trailing_w).max(0.0), b.h);
        let max_tw = (*self.max_tab_width.get()).max(MIN_TAB_W);
        let tabs = self.tabs.get();
        self.tab_rects.clear();
        let mut x = self.tabs_area.x;
        let badge_style = TextStyle {
            size: Some(10.0),
            ..TextStyle::default()
        };
        let badge_opts = cx.font.options(&badge_style);

        for tab in tabs.iter() {
            let badge_w = tab.badge.as_ref().map_or(0.0, |text| {
                cx.font
                    .fonts()
                    .shape(text, badge_opts.font, badge_opts.px)
                    .width
                    + 12.0
            });
            let title_w = cx.font.measure(&tab.title);
            let close_w = if tab.closable { CLOSE_SIZE + 6.0 } else { 0.0 };
            let raw_w = TAB_PAD_X * 2.0 + badge_w + title_w + close_w;
            let tw = raw_w.clamp(MIN_TAB_W, max_tw);
            let rect = Rect::new(x, b.y, tw, b.h);
            let close_rect = if tab.closable {
                Rect::new(
                    rect.x + rect.w - TAB_PAD_X * 0.5 - CLOSE_SIZE,
                    rect.y + (rect.h - CLOSE_SIZE) * 0.5,
                    CLOSE_SIZE,
                    CLOSE_SIZE,
                )
            } else {
                Rect::ZERO
            };
            self.tab_rects.push(TabLayout { rect, close_rect });
            x += tw;
        }
        self.content_w = (x - self.tabs_area.x).max(0.0);
        self.scroll_x
            .set(self.scroll_x.get().clamp(0.0, self.max_scroll_x()));

        let cur_active = self.active.get().clone();
        if cur_active != self.last_active {
            self.last_active = cur_active.clone();
            if let Some(idx) = tabs.iter().position(|t| t.id == cur_active) {
                self.reveal_active(idx);
            }
        }
        size
    }

    fn bounds(&self) -> Rect {
        self.bounds
    }

    fn translate(&mut self, d: Point) -> bool {
        self.bounds = self.bounds.offset(d.x, d.y);
        self.tabs_area = self.tabs_area.offset(d.x, d.y);
        for tl in &mut self.tab_rects {
            tl.rect = tl.rect.offset(d.x, d.y);
            tl.close_rect = tl.close_rect.offset(d.x, d.y);
        }
        self.trailing.as_mut().is_none_or(|t| t.translate(d))
    }

    fn is_focusable(&self) -> bool {
        true
    }

    fn take_focus_request(&mut self) -> bool {
        self.focus.as_ref().is_some_and(crate::FocusHandle::take)
    }

    fn accessibility(&self, node: &mut crate::access::AccessNode) {
        use crate::access::{AccessNode, AccessRole};
        node.role = Some(AccessRole::Group);
        let sx = self.scroll_x.get();
        let active_id = self.active.get();
        node.parts = self
            .tabs
            .get()
            .iter()
            .zip(&self.tab_rects)
            .map(|(tab, tl)| {
                let mut part = AccessNode::new(AccessRole::Button, tab.title.clone());
                part.bounds = tl.rect.offset(-sx, 0.0);
                part.clickable = true;
                part.selected = Some(tab.id == *active_id);
                part
            })
            .collect();
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let b = self.bounds;
        let theme = cx.theme;
        cx.canvas.fill_rect(b, theme.surface());
        cx.canvas.draw_line(
            Point::new(b.x, b.y + b.h - 1.0),
            Point::new(b.x + b.w, b.y + b.h - 1.0),
            theme.divider(),
        );

        let sx = self.scroll_x.get();
        let active_id = self.active.get();
        let tabs = self.tabs.get();
        let badge_style = TextStyle {
            size: Some(10.0),
            ..TextStyle::default()
        };
        let badge_opts = cx.font.options(&badge_style);

        cx.canvas.push_clip(self.tabs_area, Radii::ZERO);
        for (i, (tab, tl)) in tabs.iter().zip(&self.tab_rects).enumerate() {
            let r = tl.rect.offset(-sx, 0.0);
            if r.x + r.w < self.tabs_area.x || r.x > self.tabs_area.x + self.tabs_area.w {
                continue;
            }
            let is_active = tab.id == *active_id;
            let is_hovered = self.hovered_tab == Some(i);
            if is_active {
                cx.canvas.fill_rect(r, crate::theme::window_fill(theme));
                cx.canvas
                    .fill_rect(Rect::new(r.x, r.y + r.h - 2.0, r.w, 2.0), theme.accent());
            } else if is_hovered {
                cx.canvas.fill_rect(r, theme.button_hovered());
            }
            cx.canvas.draw_line(
                Point::new(r.x + r.w - 1.0, r.y + 6.0),
                Point::new(r.x + r.w - 1.0, r.y + r.h - 6.0),
                theme.divider(),
            );

            let mut tx = r.x + TAB_PAD_X;
            if let Some(badge) = &tab.badge {
                let run = cx.font.fonts().shape(badge, badge_opts.font, badge_opts.px);
                let bw = run.width + 8.0;
                let bh = (run.line_height + 4.0).min(r.h - 8.0);
                let by = r.y + (r.h - bh) * 0.5;
                cx.canvas.fill_round_rect(
                    Rect::new(tx, by, bw, bh),
                    Radii::all(4.0),
                    &Paint::from(theme.accent().with_alpha(32)),
                );
                cx.draw_run(
                    Point::new(tx + 4.0, by + (bh - run.line_height) * 0.5),
                    &run,
                    theme.accent(),
                );
                tx += bw + 6.0;
            }

            let right_limit = if tab.closable {
                tl.close_rect.x - sx - 4.0
            } else {
                r.x + r.w - TAB_PAD_X
            };
            let avail_w = (right_limit - tx).max(0.0);
            let title = elide_text(&tab.title, avail_w, |s| cx.font.measure(s));
            let fg = if is_active {
                theme.text_primary()
            } else {
                theme.text_secondary()
            };
            cx.draw_text(
                Point::new(tx, r.y + (r.h - cx.line_height()) * 0.5),
                &title,
                fg,
            );

            if tab.closable {
                let cr = tl.close_rect.offset(-sx, 0.0);
                if self.hovered_close == Some(i) {
                    cx.canvas.fill_round_rect(
                        cr,
                        Radii::all(4.0),
                        &Paint::from(theme.button_hovered()),
                    );
                }
                paint_close_x(cx.canvas, cr, theme.text_secondary());
            }
        }
        cx.canvas.pop_clip();

        if let Some(trailing) = &self.trailing {
            trailing.paint(cx);
        }
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        if let Event::Access(crate::access::AccessRequest {
            action: crate::access::AccessAction::Click,
            part: Some(i),
        }) = event
        {
            let id = self.tabs.get().get(*i).map(|t| t.id.clone());
            if let Some(id) = id {
                self.select_id(&id, cx);
                self.reveal_active(*i);
            }
            return true;
        }
        if let Some(trailing) = &mut self.trailing {
            if trailing.event(event, cx) {
                return true;
            }
        }
        let sx = self.scroll_x.get();
        match event {
            Event::MouseMove { pos } => {
                let prev = (self.hovered_tab, self.hovered_close);
                self.hovered_tab = self.tab_index_at(*pos);
                self.hovered_close = self
                    .hovered_tab
                    .filter(|&i| self.tab_rects[i].close_rect.offset(-sx, 0.0).contains(*pos));
                if self.hovered_tab.is_some() {
                    cx.set_cursor(crate::platform::CursorIcon::Pointer);
                }
                if prev != (self.hovered_tab, self.hovered_close) {
                    cx.repaint(self.bounds);
                }
                false
            }
            Event::Blur => {
                let had_hover =
                    self.hovered_tab.take().is_some() | self.hovered_close.take().is_some();
                if had_hover {
                    cx.repaint(self.bounds);
                }
                false
            }
            Event::Scroll {
                pos,
                delta_x,
                delta_y,
                unit,
            } if self.tabs_area.contains(*pos) && self.max_scroll_x() > 0.0 => {
                let raw = if delta_x.abs() > 0.01 {
                    *delta_x
                } else {
                    *delta_y
                };
                let dx = match unit {
                    ScrollUnit::Lines => raw * 48.0,
                    ScrollUnit::Pixels => raw,
                };
                let next = (sx - dx).clamp(0.0, self.max_scroll_x());
                if (next - sx).abs() > 0.01 {
                    self.scroll_x.set(next);
                    cx.repaint(self.bounds);
                    return true;
                }
                false
            }
            Event::MousePress {
                pos,
                button: MouseButton::Left,
            }
            | Event::TouchBegin { pos, .. }
                if self.tabs_area.contains(*pos) =>
            {
                if let Some(idx) = self.tab_index_at(*pos) {
                    let tab = self.tabs.get()[idx].clone();
                    if tab.closable
                        && self.tab_rects[idx]
                            .close_rect
                            .offset(-sx, 0.0)
                            .contains(*pos)
                    {
                        self.close_id(&tab.id, cx);
                    } else {
                        self.select_id(&tab.id, cx);
                        self.reveal_active(idx);
                    }
                    return true;
                }
                false
            }
            Event::MousePress {
                pos,
                button: MouseButton::Middle,
            } if self.tabs_area.contains(*pos) => {
                if let Some(idx) = self.tab_index_at(*pos) {
                    let tab = self.tabs.get()[idx].clone();
                    if tab.closable {
                        self.close_id(&tab.id, cx);
                        return true;
                    }
                }
                false
            }
            Event::MousePress {
                pos,
                button: MouseButton::Right,
            } if self.tabs_area.contains(*pos) => {
                if let (Some(idx), Some(build)) = (self.tab_index_at(*pos), &self.on_context_menu) {
                    let id = self.tabs.get()[idx].id.clone();
                    if let Some(menu) = build(&id, *pos) {
                        let popup = MenuPopup::new(Rc::new(menu), 0, None);
                        cx.push_menu_at(Rect::ZERO, Placement::At(*pos), popup);
                        return true;
                    }
                }
                false
            }
            Event::KeyPress { key, modifiers } => {
                let tabs = self.tabs.get().clone();
                if tabs.is_empty() {
                    return false;
                }
                let cur_id = self.active.get().clone();
                let cur_idx = tabs.iter().position(|t| t.id == cur_id).unwrap_or(0);
                match key {
                    KeyCode::Right => {
                        let next = (cur_idx + 1) % tabs.len();
                        self.select_id(&tabs[next].id, cx);
                        self.reveal_active(next);
                        true
                    }
                    KeyCode::Left => {
                        let prev = (cur_idx + tabs.len() - 1) % tabs.len();
                        self.select_id(&tabs[prev].id, cx);
                        self.reveal_active(prev);
                        true
                    }
                    KeyCode::Home => {
                        self.select_id(&tabs[0].id, cx);
                        self.reveal_active(0);
                        true
                    }
                    KeyCode::End => {
                        let last = tabs.len() - 1;
                        self.select_id(&tabs[last].id, cx);
                        self.reveal_active(last);
                        true
                    }
                    KeyCode::Delete => {
                        if tabs[cur_idx].closable {
                            self.close_id(&tabs[cur_idx].id, cx);
                            return true;
                        }
                        false
                    }
                    KeyCode::Char('w') if modifiers.ctrl || modifiers.logo => {
                        if tabs[cur_idx].closable {
                            self.close_id(&tabs[cur_idx].id, cx);
                            return true;
                        }
                        false
                    }
                    _ => false,
                }
            }
            _ => false,
        }
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let mut handles = self
            .focus
            .as_ref()
            .map_or_else(Vec::new, |f| f.watch(&region));
        let r1 = region.clone();
        let r2 = region.clone();
        handles.extend([
            self.tabs
                .subscribe(move || r1.borrow_mut().request_layout()),
            self.active
                .subscribe(move || r2.borrow_mut().request_layout()),
            self.max_tab_width
                .subscribe(move || region.borrow_mut().request_layout()),
        ]);
        handles
    }

    fn child_count(&self) -> usize {
        usize::from(self.trailing.is_some())
    }

    fn child(&self, index: usize) -> Option<&dyn Node> {
        (index == 0).then_some(self.trailing.as_deref()).flatten()
    }

    fn child_mut(&mut self, index: usize) -> Option<&mut dyn Node> {
        (index == 0)
            .then_some(self.trailing.as_deref_mut())
            .flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signal::Signal;
    use crate::testing::Harness;
    use crate::widgets::{Button, MenuItem};
    use alloc::format;
    use core::cell::RefCell;

    #[test]
    fn dynamic_tab_strip_scrolls_closes_and_opens_per_tab_context_menu() {
        let entries: Vec<TabEntry> = (1..=10)
            .map(|i| TabEntry::new(format!("t{i}"), format!("Document {i}.rs")).badge("RS"))
            .collect();
        let tabs = Signal::new(entries);
        let active = Signal::new(String::from("t1"));
        let closed: Rc<RefCell<Vec<String>>> = Rc::default();
        let cl = closed.clone();
        let ctx_hits: Rc<RefCell<Vec<String>>> = Rc::default();
        let ch = ctx_hits.clone();
        let trail_hits = Rc::new(Cell::new(0u32));
        let th = trail_hits.clone();

        let strip = DynamicTabStrip::new(&tabs, &active)
            .max_tab_width(140.0)
            .on_closed(move |id| cl.borrow_mut().push(String::from(id)))
            .on_tab_context_menu(move |id, _pos| {
                let id_owned = String::from(id);
                let sink = ch.clone();
                Some(
                    Menu::new("Tab").item(MenuItem::new("Copy path").on_activated(move || {
                        sink.borrow_mut().push(id_owned.clone());
                    })),
                )
            })
            .trailing(Button::new("Ext").on_clicked(move || th.set(th.get() + 1)));

        let mut h = Harness::new(strip, (360, 120));
        h.frame();

        // Middle-click first tab closes it.
        h.app().tick(&[Event::MousePress {
            pos: Point::new(40.0, 16.0),
            button: MouseButton::Middle,
        }]);
        assert_eq!(*closed.borrow(), alloc::vec![String::from("t1")]);

        // Right-click first tab opens per-tab context menu and fires item.
        h.app().tick(&[Event::MousePress {
            pos: Point::new(40.0, 16.0),
            button: MouseButton::Right,
        }]);
        h.frame();
        h.press(KeyCode::Down);
        h.press(KeyCode::Enter);
        assert_eq!(*ctx_hits.borrow(), alloc::vec![String::from("t1")]);

        // Switching active to offscreen tab t10 succeeds cleanly and keyboard Delete closes it.
        active.set(String::from("t10"));
        h.frame();
        h.press(KeyCode::Tab);
        h.press(KeyCode::Delete);
        assert_eq!(closed.borrow().last().map(String::as_str), Some("t10"));

        // Pinned trailing button remains clickable on the far right.
        h.click(345.0, 16.0);
        assert_eq!(trail_hits.get(), 1);
    }

    #[test]
    fn dynamic_tab_strip_handles_touch_blur_focus_handle_and_nested_context_menu() {
        use crate::widgets::ContextMenuArea;

        let entries = alloc::vec![
            TabEntry::new("t1", "Tab One"),
            TabEntry::new("t2", "Tab Two"),
        ];
        let tabs = Signal::new(entries);
        let active = Signal::new(String::from("t1"));
        let closed: Rc<RefCell<Vec<String>>> = Rc::default();
        let cl = closed.clone();
        let tab_ctx = Rc::new(Cell::new(0u32));
        let tc = tab_ctx.clone();
        let outer_ctx = Rc::new(Cell::new(0u32));
        let oc = outer_ctx.clone();
        let focus = crate::FocusHandle::default();

        let strip = DynamicTabStrip::new(&tabs, &active)
            .focus_handle(&focus)
            .on_closed(move |id| cl.borrow_mut().push(String::from(id)))
            .on_tab_context_menu(move |_id, _pos| {
                let tc = tc.clone();
                Some(
                    Menu::new("Tab")
                        .item(MenuItem::new("Pin").on_activated(move || tc.set(tc.get() + 1))),
                )
            });
        let wrapped = ContextMenuArea::new(
            strip,
            Menu::new("Outer")
                .item(MenuItem::new("OuterAction").on_activated(move || oc.set(oc.get() + 1))),
        );

        let mut h = Harness::new(wrapped, (360, 80));
        h.frame();

        // Touch tap on second tab selects it.
        h.app().tick(&[
            Event::TouchBegin {
                pos: Point::new(135.0, 16.0),
                finger_id: 1,
            },
            Event::TouchEnd {
                pos: Point::new(135.0, 16.0),
                finger_id: 1,
            },
        ]);
        assert_eq!(*active.get(), "t2");

        // Hover then blur clears hover cleanly without panic.
        h.hover(40.0, 16.0);
        h.app().tick(&[Event::Blur]);

        // FocusHandle focuses strip so Delete closes active tab t2.
        focus.focus();
        h.frame();
        h.press(KeyCode::Delete);
        assert_eq!(*closed.borrow(), alloc::vec![String::from("t2")]);

        // Right-clicking a tab inside an outer ContextMenuArea opens the tab's own menu, not the outer menu.
        h.app().tick(&[
            Event::MousePress {
                pos: Point::new(40.0, 16.0),
                button: MouseButton::Right,
            },
            Event::MouseRelease {
                pos: Point::new(40.0, 16.0),
                button: MouseButton::Right,
            },
        ]);
        h.frame();
        h.press(KeyCode::Down);
        h.press(KeyCode::Enter);
        assert_eq!(tab_ctx.get(), 1);
        assert_eq!(outer_ctx.get(), 0);
    }
}
