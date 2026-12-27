// SPDX-License-Identifier: MIT OR Apache-2.0
//! Sidebar — collapsible application navigation rail with icons, labels, and badges.

extern crate alloc;
use alloc::{boxed::Box, string::String, vec::Vec};
use core::cell::Cell;

use lipos_raster::icons::LineIcon;

use crate::canvas::{Paint, Radii};
use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx, KeyCode, MouseButton};
use crate::layout::{Constraints, Length, Point, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;
use crate::text::{FontWeight, TextStyle};
use crate::value::Value;
use crate::widgets::icon_draw::paint_line_icon;
use crate::widgets::style;

const HEADER_H: f32 = 40.0;
const ITEM_H: f32 = 36.0;
const PAD_X: f32 = 10.0;
const ICON_D: f32 = 16.0;

/// One navigation entry in a [`Sidebar`].
pub struct SidebarItem {
    label: String,
    icon: Option<LineIcon>,
    badge: Option<Value<String>>,
}

impl SidebarItem {
    /// A navigation item labelled `label`.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            icon: None,
            badge: None,
        }
    }

    /// Leading [`LineIcon`].
    pub fn icon(mut self, icon: LineIcon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Trailing badge count or short text shown when the sidebar is expanded.
    pub fn badge(mut self, badge: impl Into<Value<String>>) -> Self {
        self.badge = Some(badge.into());
        self
    }
}

/// Collapsible navigation sidebar / rail.
pub struct Sidebar {
    focus: Option<crate::FocusHandle>,
    selected: Value<i32>,
    collapsed: Value<bool>,
    title: Value<String>,
    expanded_width: f32,
    collapsed_width: f32,
    height: Length,
    items: Vec<SidebarItem>,
    on_change: Option<Box<dyn Fn(i32)>>,
    on_toggle: Option<Box<dyn Fn(bool)>>,
    hovered_item: Option<usize>,
    toggle_hovered: bool,
    bounds: Cell<Rect>,
    toggle_rect: Cell<Rect>,
    item_rects: Vec<Rect>,
}

impl Sidebar {
    /// A sidebar with `selected` active item (`0..items.len()`).
    pub fn new(selected: impl Into<Value<i32>>) -> Self {
        Self {
            focus: None,
            selected: selected.into(),
            collapsed: Value::constant(false),
            title: Value::constant(String::new()),
            expanded_width: 200.0,
            collapsed_width: 52.0,
            height: Length::Fill,
            items: Vec::new(),
            on_change: None,
            on_toggle: None,
            hovered_item: None,
            toggle_hovered: false,
            bounds: Cell::new(Rect::ZERO),
            toggle_rect: Cell::new(Rect::ZERO),
            item_rects: Vec::new(),
        }
    }

    /// Whether the sidebar is collapsed into a compact icon rail.
    pub fn collapsed(mut self, collapsed: impl Into<Value<bool>>) -> Self {
        self.collapsed = collapsed.into();
        self
    }

    /// Header title displayed while expanded.
    pub fn title(mut self, title: impl Into<Value<String>>) -> Self {
        self.title = title.into();
        self
    }

    /// Width when expanded (default `200.0`).
    pub fn expanded_width(mut self, w: f32) -> Self {
        self.expanded_width = w.max(80.0);
        self
    }

    /// Width when collapsed (default `52.0`).
    pub fn collapsed_width(mut self, w: f32) -> Self {
        self.collapsed_width = w.max(36.0);
        self
    }

    /// Height of the sidebar panel (default: [`Length::Fill`]).
    pub fn height(mut self, height: impl Into<Length>) -> Self {
        self.height = height.into();
        self
    }

    /// Append a [`SidebarItem`].
    pub fn item(mut self, item: SidebarItem) -> Self {
        self.items.push(item);
        self
    }

    /// Callback fired with the selected item index.
    pub fn on_changed(mut self, f: impl Fn(i32) + 'static) -> Self {
        self.on_change = Some(Box::new(f));
        self
    }

    /// Callback fired when the collapse toggle flips.
    pub fn on_toggled(mut self, f: impl Fn(bool) + 'static) -> Self {
        self.on_toggle = Some(Box::new(f));
        self
    }

    /// Let `handle.focus()` give this sidebar the keyboard focus.
    pub fn focus_handle(mut self, handle: &crate::FocusHandle) -> Self {
        self.focus = Some(handle.clone());
        self
    }

    fn pick(&self, idx: i32) {
        let len = self.items.len() as i32;
        if len == 0 {
            return;
        }
        let clamped = idx.clamp(0, len - 1);
        if clamped != *self.selected.get() {
            self.selected.set(clamped);
            if let Some(cb) = &self.on_change {
                cb(clamped);
            }
        }
    }

    fn toggle_collapse(&self, cx: &EventCx<'_>) {
        let next = !*self.collapsed.get();
        self.collapsed.set(next);
        cx.relayout();
        if let Some(cb) = &self.on_toggle {
            cb(next);
        }
    }
}

impl Node for Sidebar {
    fn layout(&mut self, constraints: Constraints, _cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let collapsed = *self.collapsed.get();
        let w = if collapsed {
            self.collapsed_width
        } else {
            self.expanded_width
        };
        let natural_h = HEADER_H + self.items.len() as f32 * ITEM_H + 12.0;
        let h = self.height.resolve(constraints.max.h, natural_h);
        let size = constraints.constrain(Size::new(w, h));
        let b = Rect::from_origin_size(constraints.origin, size);
        self.bounds.set(b);

        let toggle_side = 26.0;
        let toggle_x = if collapsed {
            b.x + (b.w - toggle_side) * 0.5
        } else {
            b.x + b.w - PAD_X - toggle_side
        };
        self.toggle_rect.set(Rect::new(
            toggle_x,
            b.y + (HEADER_H - toggle_side) * 0.5,
            toggle_side,
            toggle_side,
        ));

        self.item_rects.clear();
        for i in 0..self.items.len() {
            self.item_rects.push(Rect::new(
                b.x + 6.0,
                b.y + HEADER_H + 4.0 + i as f32 * ITEM_H,
                (b.w - 12.0).max(0.0),
                ITEM_H - 4.0,
            ));
        }
        size
    }

    fn bounds(&self) -> Rect {
        self.bounds.get()
    }

    fn translate(&mut self, d: Point) -> bool {
        self.bounds.set(self.bounds.get().offset(d.x, d.y));
        self.toggle_rect
            .set(self.toggle_rect.get().offset(d.x, d.y));
        for r in &mut self.item_rects {
            *r = r.offset(d.x, d.y);
        }
        true
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let b = self.bounds.get();
        let theme = cx.theme;
        let collapsed = *self.collapsed.get();
        cx.canvas.fill_rect(b, theme.surface());
        cx.canvas.draw_line(
            Point::new(b.x + b.w - 1.0, b.y),
            Point::new(b.x + b.w - 1.0, b.y + b.h),
            theme.border(),
        );
        cx.canvas.draw_line(
            Point::new(b.x, b.y + HEADER_H),
            Point::new(b.x + b.w, b.y + HEADER_H),
            theme.divider(),
        );

        if !collapsed {
            let title = self.title.get();
            if !title.is_empty() {
                let ts = TextStyle {
                    weight: FontWeight::SemiBold,
                    ..TextStyle::default()
                };
                let o = cx.font.options(&ts);
                let run = cx.font.fonts().shape(&title, o.font, o.px);
                cx.draw_run(
                    Point::new(b.x + PAD_X, b.y + (HEADER_H - run.line_height) * 0.5),
                    &run,
                    theme.text_primary(),
                );
            }
        }

        let tr = self.toggle_rect.get();
        if self.toggle_hovered {
            cx.canvas
                .fill_round_rect(tr, Radii::all(4.0), &Paint::from(theme.button_hovered()));
        }
        let glyph = if collapsed { "»" } else { "«" };
        let gw = cx.measure(glyph);
        let lh = cx.line_height();
        cx.draw_text(
            Point::new(tr.x + (tr.w - gw) * 0.5, tr.y + (tr.h - lh) * 0.5),
            glyph,
            theme.text_secondary(),
        );

        let selected = *self.selected.get();
        let radii = theme.shape().control();
        for (i, (item, &r)) in self.items.iter().zip(self.item_rects.iter()).enumerate() {
            let is_sel = selected == i as i32;
            if is_sel {
                cx.canvas
                    .fill_round_rect(r, radii, &Paint::from(theme.list_selected_bg()));
            } else if self.hovered_item == Some(i) {
                cx.canvas
                    .fill_round_rect(r, radii, &Paint::from(theme.button_hovered()));
            }
            let fg = if is_sel {
                theme.accent()
            } else {
                theme.text_primary()
            };

            if collapsed {
                if let Some(icon) = item.icon {
                    let ir = Rect::new(
                        r.x + (r.w - ICON_D) * 0.5,
                        r.y + (r.h - ICON_D) * 0.5,
                        ICON_D,
                        ICON_D,
                    );
                    paint_line_icon(cx.canvas, icon, ir, fg);
                } else {
                    let mut buf = [0u8; 4];
                    let ch = item
                        .label
                        .chars()
                        .next()
                        .map_or("?", |c| c.encode_utf8(&mut buf));
                    let cw = cx.measure(ch);
                    let clh = cx.line_height();
                    cx.draw_text(
                        Point::new(r.x + (r.w - cw) * 0.5, r.y + (r.h - clh) * 0.5),
                        ch,
                        fg,
                    );
                }
            } else {
                let mut x = r.x + 8.0;
                if let Some(icon) = item.icon {
                    let ir = Rect::new(x, r.y + (r.h - ICON_D) * 0.5, ICON_D, ICON_D);
                    paint_line_icon(cx.canvas, icon, ir, fg);
                    x += ICON_D + 8.0;
                }
                cx.draw_text(
                    Point::new(x, r.y + (r.h - cx.line_height()) * 0.5),
                    &item.label,
                    if is_sel {
                        theme.list_selected_fg()
                    } else {
                        theme.text_primary()
                    },
                );
                if let Some(badge) = &item.badge {
                    let txt = badge.get();
                    if !txt.is_empty() {
                        let ts = TextStyle {
                            size: Some(11.0),
                            weight: FontWeight::SemiBold,
                            ..TextStyle::default()
                        };
                        let o = cx.font.options(&ts);
                        let run = cx.font.fonts().shape(&txt, o.font, o.px);
                        let bw = (run.width + 10.0).max(18.0);
                        let bh = 18.0;
                        let br = Rect::new(r.x + r.w - bw - 6.0, r.y + (r.h - bh) * 0.5, bw, bh);
                        cx.canvas.fill_round_rect(
                            br,
                            Radii::all(bh * 0.5),
                            &Paint::from(theme.accent()),
                        );
                        cx.draw_run(
                            Point::new(
                                br.x + (br.w - run.width) * 0.5,
                                br.y + (br.h - run.line_height) * 0.5,
                            ),
                            &run,
                            style::text_on(theme, theme.accent()),
                        );
                    }
                }
            }
        }
    }

    fn is_focusable(&self) -> bool {
        true
    }

    fn take_focus_request(&mut self) -> bool {
        self.focus.as_ref().is_some_and(crate::FocusHandle::take)
    }

    fn accessibility(&self, node: &mut crate::access::AccessNode) {
        use crate::access::{AccessNode, AccessRole};
        node.role = Some(AccessRole::List);
        node.label.clone_from(&self.title.get());
        let sel = *self.selected.get();
        node.parts = self
            .items
            .iter()
            .zip(self.item_rects.iter())
            .enumerate()
            .map(|(i, (item, &r))| {
                let mut part = AccessNode::new(AccessRole::ListItem, item.label.clone());
                part.bounds = r;
                part.selected = Some(sel == i as i32);
                part.clickable = true;
                part
            })
            .collect();
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        let b = self.bounds.get();
        if let Event::Access(crate::access::AccessRequest {
            action: crate::access::AccessAction::Click,
            part: Some(i),
        }) = event
        {
            self.pick(*i as i32);
            cx.repaint(b);
            return true;
        }
        match event {
            Event::MouseMove { pos } => {
                let next_item = self.item_rects.iter().position(|r| r.contains(*pos));
                let next_toggle = self.toggle_rect.get().contains(*pos);
                if next_item != self.hovered_item || next_toggle != self.toggle_hovered {
                    self.hovered_item = next_item;
                    self.toggle_hovered = next_toggle;
                    cx.repaint(b);
                }
                false
            }
            Event::MousePress {
                pos,
                button: MouseButton::Left,
            }
            | Event::TouchBegin { pos, .. } => {
                if self.toggle_rect.get().contains(*pos) {
                    self.toggle_collapse(cx);
                    return true;
                }
                if let Some(i) = self.item_rects.iter().position(|r| r.contains(*pos)) {
                    self.pick(i as i32);
                    cx.repaint(b);
                    return true;
                }
                false
            }
            Event::KeyPress { key, .. } => {
                let len = self.items.len() as i32;
                if len == 0 {
                    return false;
                }
                let cur = *self.selected.get();
                let next = match key {
                    KeyCode::Down => Some((cur + 1).rem_euclid(len)),
                    KeyCode::Up => Some((cur - 1).rem_euclid(len)),
                    KeyCode::Home => Some(0),
                    KeyCode::End => Some(len - 1),
                    _ => None,
                };
                if let Some(idx) = next {
                    self.pick(idx);
                    cx.repaint(b);
                    true
                } else {
                    false
                }
            }
            Event::Blur => {
                if self.hovered_item.take().is_some() || self.toggle_hovered {
                    self.toggle_hovered = false;
                    cx.repaint(b);
                }
                false
            }
            _ => false,
        }
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let mut handles = self
            .focus
            .as_ref()
            .map_or_else(Vec::new, |f| f.watch(&region));
        let b = self.bounds.get();
        let r1 = region.clone();
        let r2 = region.clone();
        let r3 = region.clone();
        handles.push(self.selected.subscribe(move || r1.borrow_mut().mark(b)));
        handles.push(
            self.collapsed
                .subscribe(move || r2.borrow_mut().request_layout()),
        );
        handles.push(self.title.subscribe(move || r3.borrow_mut().mark(b)));
        for item in &self.items {
            if let Some(badge) = &item.badge {
                let r = region.clone();
                handles.push(badge.subscribe(move || r.borrow_mut().mark(b)));
            }
        }
        handles
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signal::Signal;
    use crate::testing::Harness;

    #[test]
    fn sidebar_toggles_collapsed_and_selects_items() {
        let sel = Signal::new(0);
        let collapsed = Signal::new(false);
        let mut h = Harness::new(
            Sidebar::new(&sel)
                .collapsed(&collapsed)
                .title("App")
                .height(200.0)
                .item(
                    SidebarItem::new("Home")
                        .icon(LineIcon::Dashboard)
                        .badge("3"),
                )
                .item(SidebarItem::new("Files").icon(LineIcon::Folder)),
            (240, 220),
        );
        let expanded_frame = h.frame();
        // Click second item (around y = 40 + 4 + 36 + 14 = 94)
        h.click(40.0, 94.0);
        assert_eq!(*sel.get(), 1);
        // Click collapse toggle (top right of 200px sidebar: x ~ 176, y ~ 20)
        h.click(176.0, 20.0);
        assert!(*collapsed.get());
        assert_ne!(h.frame(), expanded_frame);
    }
}
