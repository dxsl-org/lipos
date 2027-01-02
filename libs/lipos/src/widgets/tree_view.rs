// SPDX-License-Identifier: MIT OR Apache-2.0
//! TreeView — hierarchical virtualized tree with expand/collapse branches,
//! icons, and keyboard navigation.

extern crate alloc;
use alloc::{boxed::Box, rc::Rc, string::String, vec::Vec};
use core::cell::Cell;

use lipos_raster::icons::LineIcon;

use super::menu::{Menu, MenuPopup};
use super::scrollbar::{self, ScrollbarAction, ScrollbarBar, ScrollbarDrag};
use super::touch_scroll::{TouchScrollAction, TouchScroller};
use crate::canvas::{Color, Paint, Radii};
use crate::dirty::{Clock, DirtyRegion};
use crate::event::{Event, EventCx, KeyCode, MouseButton, ScrollUnit};
use crate::layout::{Constraints, Length, Point, Rect, Size};
use crate::node::Node;
use crate::popup::Placement;
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;
use crate::text::TextStyle;
use crate::value::Value;
use crate::widgets::icon_draw::{paint_chevron, paint_line_icon};

const INDENT: f32 = 16.0;
const PAD_X: f32 = 8.0;
const CHEVRON_W: f32 = 16.0;
const ICON_W: f32 = 16.0;

/// One node of a [`TreeView`].
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct TreeNode {
    /// Display label.
    pub label: String,
    /// Optional leading [`LineIcon`].
    pub icon: Option<LineIcon>,
    /// Whether this branch starts expanded.
    pub expanded: bool,
    /// Explicit flag indicating this node has lazy/unloaded children even when
    /// `children` is currently empty (shows an expand chevron and fires
    /// [`TreeView::on_toggled`]).
    pub has_children: bool,
    /// Optional right-aligned colored badge (e.g. git status `"M"`, `"A"`, `"?"`).
    pub badge: Option<(String, Color)>,
    /// Optional tooltip string (e.g. full path).
    pub tooltip: Option<String>,
    /// Child nodes under this node.
    pub children: Vec<TreeNode>,
}

impl TreeNode {
    /// A leaf node labelled `label`.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            icon: None,
            expanded: false,
            has_children: false,
            badge: None,
            tooltip: None,
            children: Vec::new(),
        }
    }

    /// Attach a leading [`LineIcon`].
    pub fn icon(mut self, icon: LineIcon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Whether this branch starts expanded (default: `false`).
    pub fn expanded(mut self, expanded: bool) -> Self {
        self.expanded = expanded;
        self
    }

    /// Mark this node as expandable even before `children` are loaded.
    pub fn has_children(mut self, has_children: bool) -> Self {
        self.has_children = has_children;
        self
    }

    /// Attach a right-aligned colored badge pill.
    pub fn badge(mut self, text: impl Into<String>, color: Color) -> Self {
        self.badge = Some((text.into(), color));
        self
    }

    /// Attach a tooltip description.
    pub fn tooltip(mut self, text: impl Into<String>) -> Self {
        self.tooltip = Some(text.into());
        self
    }

    /// Append one child node.
    pub fn child(mut self, child: TreeNode) -> Self {
        self.children.push(child);
        self
    }

    /// Replace all child nodes.
    pub fn children(mut self, children: Vec<TreeNode>) -> Self {
        self.children = children;
        self
    }
}

#[derive(Clone)]
struct VisibleRow {
    /// Stable DFS pre-order index across the whole tree.
    index: usize,
    parent: Option<usize>,
    depth: usize,
    label: String,
    icon: Option<LineIcon>,
    badge: Option<(String, Color)>,
    tooltip: Option<String>,
    has_children: bool,
    expanded: bool,
}

type TreeContextMenu = Rc<dyn Fn(i32, Point) -> Option<Menu>>;

/// Hierarchical virtualized tree view with keyboard & pointer navigation.
///
/// Selection indices are stable DFS pre-order indices across all nodes (`-1`
/// for none) so a node's index never shifts when sibling branches collapse.
pub struct TreeView {
    focus: Option<crate::FocusHandle>,
    selected: Value<i32>,
    roots: Value<Vec<TreeNode>>,
    /// Per-node expand overrides indexed by DFS pre-order index.
    overrides: Vec<Option<bool>>,
    item_height: f32,
    show_chevrons: bool,
    width: Length,
    height: Length,
    scroll_y: Cell<f32>,
    bar_w: Cell<f32>,
    thumb_min: Cell<f32>,
    scrollbar_drag: Cell<Option<ScrollbarDrag>>,
    touch: Rc<TouchScroller>,
    tap_finger: Cell<Option<u64>>,
    hovered_row: Option<usize>,
    on_select: Option<Box<dyn Fn(i32)>>,
    on_activate: Option<Box<dyn Fn(i32)>>,
    on_toggle: Option<Box<dyn Fn(i32, bool)>>,
    on_context_menu: Option<TreeContextMenu>,
    bounds: Cell<Rect>,
    visible: Vec<VisibleRow>,
}

impl Default for TreeView {
    fn default() -> Self {
        Self::new()
    }
}

impl TreeView {
    /// An empty tree view; add top-level items with [`item`](Self::item) or
    /// [`nodes`](Self::nodes).
    pub fn new() -> Self {
        Self {
            focus: None,
            selected: Value::constant(-1),
            roots: Value::constant(Vec::new()),
            overrides: Vec::new(),
            item_height: 28.0,
            show_chevrons: true,
            width: Length::Fill,
            height: Length::Fixed(180.0),
            scroll_y: Cell::new(0.0),
            bar_w: Cell::new(crate::theme::Metrics::DEFAULT.scrollbar_width),
            thumb_min: Cell::new(crate::theme::Metrics::DEFAULT.scroll_thumb_min),
            scrollbar_drag: Cell::new(None),
            touch: Rc::new(TouchScroller::repaint_only()),
            tap_finger: Cell::new(None),
            hovered_row: None,
            on_select: None,
            on_activate: None,
            on_toggle: None,
            on_context_menu: None,
            bounds: Cell::new(Rect::ZERO),
            visible: Vec::new(),
        }
    }

    /// Bind the selected node index (`-1` for none; DFS pre-order index).
    pub fn selected(mut self, selected: impl Into<Value<i32>>) -> Self {
        self.selected = selected.into();
        self
    }

    /// Append a top-level [`TreeNode`].
    pub fn item(self, node: TreeNode) -> Self {
        self.roots.update(|v| v.push(node));
        self
    }

    /// Provide the full list of top-level [`TreeNode`]s (constant or signal).
    pub fn nodes(mut self, nodes: impl Into<Value<Vec<TreeNode>>>) -> Self {
        self.roots = nodes.into();
        self
    }

    /// Height of each visible row in pixels (default `28.0`).
    pub fn item_height(mut self, h: f32) -> Self {
        self.item_height = h.max(18.0);
        self
    }

    /// Width of the tree viewport (default: [`Length::Fill`]).
    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    /// Height of the tree viewport (default: `180.0` px).
    pub fn height(mut self, height: impl Into<Length>) -> Self {
        self.height = height.into();
        self
    }

    /// Callback fired with the DFS pre-order index when selection changes.
    pub fn on_selected(mut self, f: impl Fn(i32) + 'static) -> Self {
        self.on_select = Some(Box::new(f));
        self
    }

    /// Callback fired with the DFS pre-order index on Enter or double-click.
    pub fn on_activated(mut self, f: impl Fn(i32) + 'static) -> Self {
        self.on_activate = Some(Box::new(f));
        self
    }

    /// Show or hide expand/collapse chevrons (default: `true`).
    pub fn show_chevrons(mut self, show: bool) -> Self {
        self.show_chevrons = show;
        self
    }

    /// Callback fired with `(dfs_index, expanded)` whenever a branch expands
    /// or collapses (useful for lazy directory loading when `has_children` is
    /// `true` and `children` is initially empty).
    pub fn on_toggled(mut self, f: impl Fn(i32, bool) + 'static) -> Self {
        self.on_toggle = Some(Box::new(f));
        self
    }

    /// Callback invoked lazily on right-clicking a row (`(dfs_index, window_pos) -> Option<Menu>`).
    pub fn on_context_menu(mut self, f: impl Fn(i32, Point) -> Option<Menu> + 'static) -> Self {
        self.on_context_menu = Some(Rc::new(f));
        self
    }

    /// Let `handle.focus()` give this tree the keyboard focus.
    pub fn focus_handle(mut self, handle: &crate::FocusHandle) -> Self {
        self.focus = Some(handle.clone());
        self
    }

    fn rebuild_visible(&mut self) {
        self.visible.clear();
        let roots = self.roots.get().clone();
        let mut next_idx = 0usize;
        fn walk(
            nodes: &[TreeNode],
            parent: Option<usize>,
            depth: usize,
            next_idx: &mut usize,
            overrides: &[Option<bool>],
            out: &mut Vec<VisibleRow>,
        ) {
            for n in nodes {
                let idx = *next_idx;
                *next_idx += 1;
                let has_children = n.has_children || !n.children.is_empty();
                let expanded = overrides.get(idx).and_then(|o| *o).unwrap_or(n.expanded);
                out.push(VisibleRow {
                    index: idx,
                    parent,
                    depth,
                    label: n.label.clone(),
                    icon: n.icon,
                    badge: n.badge.clone(),
                    tooltip: n.tooltip.clone(),
                    has_children,
                    expanded,
                });
                if !n.children.is_empty() {
                    if expanded {
                        walk(&n.children, Some(idx), depth + 1, next_idx, overrides, out);
                    } else {
                        // Advance pre-order counter past hidden subtree so sibling indices stay stable.
                        fn count_nodes(list: &[TreeNode]) -> usize {
                            list.iter().map(|c| 1 + count_nodes(&c.children)).sum()
                        }
                        *next_idx += count_nodes(&n.children);
                    }
                }
            }
        }
        walk(
            &roots,
            None,
            0,
            &mut next_idx,
            &self.overrides,
            &mut self.visible,
        );
        if self.overrides.len() < next_idx {
            self.overrides.resize(next_idx, None);
        }
        self.clamp_scroll();
    }

    fn max_scroll(&self) -> f32 {
        let total = self.visible.len() as f32 * self.item_height;
        (total - self.bounds.get().h).max(0.0)
    }

    fn v_scrollbar(&self) -> Option<ScrollbarBar> {
        let b = self.bounds.get();
        let total = self.visible.len() as f32 * self.item_height;
        let sb_w = self.bar_w.get();
        ScrollbarBar::vertical(
            b.y,
            b.h,
            total,
            self.thumb_min.get(),
            self.scroll_y.get(),
            ScrollbarBar::right_hit(b, b.y, b.h, sb_w + 2.0),
        )
    }

    fn clamp_scroll(&self) {
        self.scroll_y
            .set(self.scroll_y.get().clamp(0.0, self.max_scroll()));
    }

    fn apply_touch_step(&self) {
        if self.touch.has_step() {
            let step = self.touch.take_step().y;
            let before = self.scroll_y.get();
            let after = (before - step).clamp(0.0, self.max_scroll());
            self.scroll_y.set(after);
            if after == before && self.touch.is_flinging() {
                self.touch.stop_fling();
            }
        }
    }

    fn set_expanded(&mut self, index: usize, expanded: bool) {
        if index >= self.overrides.len() {
            self.overrides.resize(index + 1, None);
        }
        self.overrides[index] = Some(expanded);
        self.rebuild_visible();
        if let Some(cb) = &self.on_toggle {
            cb(index as i32, expanded);
        }
    }

    fn select(&mut self, index: i32) {
        if index != *self.selected.get() {
            self.selected.set(index);
            if let Some(cb) = &self.on_select {
                cb(index);
            }
        }
        // Keep selected row in view
        if let Some(vis_pos) = self.visible.iter().position(|r| r.index as i32 == index) {
            let row_top = vis_pos as f32 * self.item_height;
            let row_bot = row_top + self.item_height;
            let h = self.bounds.get().h;
            let cur = self.scroll_y.get();
            if row_top < cur {
                self.scroll_y.set(row_top);
            } else if row_bot > cur + h {
                self.scroll_y.set((row_bot - h).max(0.0));
            }
        }
    }

    fn row_at(&self, pos: Point) -> Option<usize> {
        let b = self.bounds.get();
        if !b.contains(pos) {
            return None;
        }
        let rel_y = pos.y - b.y + self.scroll_y.get();
        if rel_y < 0.0 {
            return None;
        }
        let idx = (rel_y / self.item_height) as usize;
        (idx < self.visible.len()).then_some(idx)
    }

    fn chevron_end_x(&self, depth: usize) -> f32 {
        self.bounds.get().x + PAD_X + depth as f32 * INDENT + CHEVRON_W + 4.0
    }

    fn tap_row(&mut self, pos: Point, cx: &EventCx<'_>) -> bool {
        let Some(vis_i) = self.row_at(pos) else {
            return false;
        };
        let row = self.visible[vis_i].clone();
        if row.has_children && pos.x <= self.chevron_end_x(row.depth) {
            self.set_expanded(row.index, !row.expanded);
        }
        self.select(row.index as i32);
        cx.repaint(self.bounds.get());
        true
    }
}

impl Node for TreeView {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        self.bar_w.set(cx.theme.metrics().scrollbar_width);
        self.thumb_min.set(cx.theme.metrics().scroll_thumb_min);
        let w = self.width.resolve(constraints.max.w, 220.0);
        let h = self.height.resolve(constraints.max.h, 180.0);
        let size = constraints.constrain(Size::new(w, h));
        self.bounds
            .set(Rect::from_origin_size(constraints.origin, size));
        self.rebuild_visible();
        size
    }

    fn bounds(&self) -> Rect {
        self.bounds.get()
    }

    fn translate(&mut self, d: Point) -> bool {
        self.bounds.set(self.bounds.get().offset(d.x, d.y));
        true
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        self.apply_touch_step();
        let b = self.bounds.get();
        let scroll_y = self.scroll_y.get();
        let theme = cx.theme;
        let radii = theme.shape().panel();
        cx.canvas
            .fill_round_rect(b, radii, &Paint::from(theme.surface()));
        cx.canvas.push_clip(b, radii);

        let first = (scroll_y / self.item_height) as usize;
        let visible_count = (b.h / self.item_height) as usize + 2;
        let end = (first + visible_count).min(self.visible.len());
        let selected = *self.selected.get();
        let mut hovered_tip: Option<(Rect, &str)> = None;

        for vis_i in first..end {
            let row = &self.visible[vis_i];
            let ry = b.y + vis_i as f32 * self.item_height - scroll_y;
            let row_rect = Rect::new(b.x, ry, b.w, self.item_height);
            let is_sel = selected == row.index as i32;
            if is_sel {
                cx.canvas.fill_rect(row_rect, theme.list_selected_bg());
            } else if self.hovered_row == Some(vis_i) {
                cx.canvas.fill_rect(row_rect, theme.button_hovered());
            }
            if self.hovered_row == Some(vis_i) {
                if let Some(tip) = row.tooltip.as_deref() {
                    hovered_tip = Some((row_rect, tip));
                }
            }

            let mut x = b.x + PAD_X + row.depth as f32 * INDENT;
            if self.show_chevrons {
                if row.has_children {
                    let chev = Rect::new(x, ry + (self.item_height - 14.0) * 0.5, 14.0, 14.0);
                    paint_chevron(cx.canvas, chev, row.expanded, theme.text_secondary());
                }
                x += CHEVRON_W + 2.0;
            }

            if let Some(icon) = row.icon {
                let ir = Rect::new(x, ry + (self.item_height - ICON_W) * 0.5, ICON_W, ICON_W);
                paint_line_icon(cx.canvas, icon, ir, theme.text_secondary());
                x += ICON_W + 6.0;
            }

            let fg = if is_sel {
                theme.list_selected_fg()
            } else {
                theme.text_primary()
            };
            let ty = ry + (self.item_height - cx.line_height()) * 0.5;
            cx.draw_text(Point::new(x, ty), &row.label, fg);

            if let Some((badge_text, badge_color)) = &row.badge {
                let bs = TextStyle {
                    size: Some(11.0),
                    ..TextStyle::default()
                };
                let bo = cx.font.options(&bs);
                let run = cx.font.fonts().shape(badge_text, bo.font, bo.px);
                let bw = run.width + 8.0;
                let bh = (run.line_height + 4.0).min(self.item_height - 6.0);
                let bx = b.x + b.w - bw - 10.0;
                let by = ry + (self.item_height - bh) * 0.5;
                cx.canvas.fill_round_rect(
                    Rect::new(bx, by, bw, bh),
                    Radii::all(4.0),
                    &Paint::from(badge_color.with_alpha(32)),
                );
                cx.draw_run(
                    Point::new(bx + 4.0, by + (bh - run.line_height) * 0.5),
                    &run,
                    *badge_color,
                );
            }
        }

        if let Some(v) = self.v_scrollbar() {
            let sb_w = self.bar_w.get();
            let thumb = Rect::new(b.x + b.w - sb_w - 2.0, v.thumb_start, sb_w, v.thumb_len);
            theme.look().scrollbar(cx, None, thumb);
        }

        cx.canvas.pop_clip();
        if let Some((row_rect, tip_text)) = hovered_tip {
            let tw = cx.measure(tip_text) + 12.0;
            let th = cx.line_height() + 8.0;
            let tip_y = if row_rect.y - th - 2.0 >= b.y {
                row_rect.y - th - 2.0
            } else {
                (row_rect.y + row_rect.h + 2.0).min((b.y + b.h - th).max(b.y))
            };
            let tip = Rect::new(
                (row_rect.x + PAD_X).min((b.x + b.w - tw).max(b.x)),
                tip_y,
                tw.min(b.w),
                th,
            );
            crate::theme::draw_elevation(cx, crate::theme::Elevation::Popup, tip, Radii::all(4.0));
            cx.canvas
                .fill_round_rect(tip, Radii::all(4.0), &Paint::from(theme.surface()));
            cx.canvas
                .stroke_round_rect(tip, Radii::all(4.0), 1.0, &Paint::from(theme.border()));
            cx.draw_text(
                Point::new(tip.x + 6.0, tip.y + 4.0),
                tip_text,
                theme.text_primary(),
            );
        }
        cx.canvas
            .stroke_round_rect(b, radii, 1.0, &Paint::from(theme.border()));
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
        let b = self.bounds.get();
        let scroll_y = self.scroll_y.get();
        let sel = *self.selected.get();
        node.parts = self
            .visible
            .iter()
            .enumerate()
            .map(|(vis_i, row)| {
                let mut item = AccessNode::new(AccessRole::ListItem, row.label.clone());
                item.bounds = Rect::new(
                    b.x,
                    b.y + vis_i as f32 * self.item_height - scroll_y,
                    b.w,
                    self.item_height,
                );
                item.selected = Some(sel == row.index as i32);
                if row.has_children {
                    item.expanded = Some(row.expanded);
                }
                item.clickable = true;
                item
            })
            .collect();
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        self.apply_touch_step();
        let b = self.bounds.get();
        if let Event::Access(crate::access::AccessRequest {
            action: crate::access::AccessAction::Click,
            part: Some(vis_i),
        }) = event
        {
            if let Some(row) = self.visible.get(*vis_i).cloned() {
                self.select(row.index as i32);
                if row.has_children {
                    self.set_expanded(row.index, !row.expanded);
                }
                cx.repaint(b);
            }
            return true;
        }
        let v_bar = self.v_scrollbar();
        match scrollbar::handle_event(&self.scrollbar_drag, v_bar, None, event, cx) {
            ScrollbarAction::ScrollTo { offset, .. } => {
                self.touch.stop_fling();
                self.hovered_row = None;
                self.scroll_y.set(offset.clamp(0.0, self.max_scroll()));
                cx.repaint(b);
                return true;
            }
            ScrollbarAction::Consumed { .. } => {
                self.touch.stop_fling();
                return true;
            }
            ScrollbarAction::None => {}
        }
        match event {
            Event::MouseMove { pos } => {
                let next = if scrollbar::hit_any(v_bar, None, *pos) {
                    None
                } else {
                    self.row_at(*pos)
                };
                if next != self.hovered_row {
                    self.hovered_row = next;
                    cx.repaint(b);
                }
                false
            }
            Event::Scroll {
                pos, delta_y, unit, ..
            } if b.contains(*pos) => {
                self.touch.stop_fling();
                let px = match unit {
                    ScrollUnit::Lines => -*delta_y * self.item_height * 2.0,
                    ScrollUnit::Pixels => -*delta_y,
                };
                let before = self.scroll_y.get();
                let after = (before + px).clamp(0.0, self.max_scroll());
                self.scroll_y.set(after);
                if (after - before).abs() > 0.1 {
                    cx.repaint(b);
                    return true;
                }
                false
            }
            Event::MousePress {
                pos,
                button: MouseButton::Left,
            } => self.tap_row(*pos, cx),
            Event::MousePress {
                pos,
                button: MouseButton::Right,
            } => {
                if let (Some(vis_i), Some(build)) =
                    (self.row_at(*pos), self.on_context_menu.clone())
                {
                    let idx = self.visible[vis_i].index as i32;
                    self.select(idx);
                    if let Some(menu) = build(idx, *pos) {
                        let popup = MenuPopup::new(Rc::new(menu), 0, None);
                        cx.push_menu_at(Rect::ZERO, Placement::At(*pos), popup);
                        return true;
                    }
                }
                false
            }
            Event::DoubleClick { pos } => {
                let Some(vis_i) = self.row_at(*pos) else {
                    return false;
                };
                let row = self.visible[vis_i].clone();
                if pos.x <= self.chevron_end_x(row.depth) {
                    return false;
                }
                if row.has_children {
                    self.set_expanded(row.index, !row.expanded);
                }
                if let Some(cb) = &self.on_activate {
                    cb(row.index as i32);
                }
                cx.repaint(b);
                true
            }
            Event::TouchBegin { .. }
            | Event::TouchMove { .. }
            | Event::TouchEnd { .. }
            | Event::TouchCancel { .. } => {
                self.hovered_row = None;
                let can_y = self.max_scroll() > 0.0;
                match self.touch.on_event(event, b, false, can_y) {
                    TouchScrollAction::PassToChild => match *event {
                        Event::TouchBegin { pos, finger_id } if b.contains(pos) => {
                            if self.tap_finger.get().is_none() {
                                self.tap_finger.set(Some(finger_id));
                            }
                            true
                        }
                        Event::TouchEnd { pos, finger_id }
                            if self.tap_finger.get() == Some(finger_id) =>
                        {
                            self.tap_finger.set(None);
                            self.tap_row(pos, cx)
                        }
                        Event::TouchCancel { finger_id }
                            if self.tap_finger.get() == Some(finger_id) =>
                        {
                            self.tap_finger.set(None);
                            false
                        }
                        _ => false,
                    },
                    TouchScrollAction::CancelChildAndScroll { delta, .. }
                    | TouchScrollAction::Scroll(delta) => {
                        self.tap_finger.set(None);
                        let before = self.scroll_y.get();
                        let after = (before - delta.y).clamp(0.0, self.max_scroll());
                        self.scroll_y.set(after);
                        if (after - before).abs() > 0.1 {
                            cx.repaint(b);
                        }
                        true
                    }
                    TouchScrollAction::Consume => {
                        self.tap_finger.set(None);
                        true
                    }
                }
            }
            Event::KeyPress { key, .. } => {
                if self.visible.is_empty() {
                    return false;
                }
                let sel = *self.selected.get();
                let cur_vis = self.visible.iter().position(|r| r.index as i32 == sel);
                match key {
                    KeyCode::Down => {
                        let next_vis = cur_vis.map_or(0, |i| (i + 1).min(self.visible.len() - 1));
                        let idx = self.visible[next_vis].index as i32;
                        self.select(idx);
                    }
                    KeyCode::Up => {
                        let next_vis = cur_vis.map_or(0, |i| i.saturating_sub(1));
                        let idx = self.visible[next_vis].index as i32;
                        self.select(idx);
                    }
                    KeyCode::Home => {
                        let idx = self.visible[0].index as i32;
                        self.select(idx);
                    }
                    KeyCode::End => {
                        let idx = self.visible[self.visible.len() - 1].index as i32;
                        self.select(idx);
                    }
                    KeyCode::Right => {
                        if let Some(vi) = cur_vis {
                            let row = self.visible[vi].clone();
                            if row.has_children && !row.expanded {
                                self.set_expanded(row.index, true);
                            } else if row.has_children && vi + 1 < self.visible.len() {
                                let child_idx = self.visible[vi + 1].index as i32;
                                self.select(child_idx);
                            }
                        }
                    }
                    KeyCode::Left => {
                        if let Some(vi) = cur_vis {
                            let row = self.visible[vi].clone();
                            if row.has_children && row.expanded {
                                self.set_expanded(row.index, false);
                            } else if let Some(parent_idx) = row.parent {
                                self.select(parent_idx as i32);
                            }
                        }
                    }
                    KeyCode::Enter => {
                        if let Some(vi) = cur_vis {
                            let row = self.visible[vi].clone();
                            if let Some(cb) = &self.on_activate {
                                cb(row.index as i32);
                            }
                        }
                    }
                    KeyCode::Space => {
                        if let Some(vi) = cur_vis {
                            let row = self.visible[vi].clone();
                            if row.has_children {
                                self.set_expanded(row.index, !row.expanded);
                            }
                        }
                    }
                    _ => return false,
                }
                cx.repaint(b);
                true
            }
            Event::Blur => {
                if self.hovered_row.take().is_some() {
                    cx.repaint(b);
                }
                false
            }
            _ => false,
        }
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let clock: Rc<dyn Clock> = self.touch.clone();
        region.borrow_mut().add_clock(&clock);
        let b = self.bounds.get();
        self.touch.watch(region.clone(), b);
        let mut handles = self
            .focus
            .as_ref()
            .map_or_else(Vec::new, |f| f.watch(&region));
        let r2 = region.clone();
        handles.push(self.selected.subscribe(move || region.borrow_mut().mark(b)));
        handles.push(
            self.roots
                .subscribe(move || r2.borrow_mut().request_layout()),
        );
        handles
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::node::send;
    use crate::signal::Signal;
    use crate::theme::LIGHT_THEME;
    use crate::widgets::style::test_support::paint_node;

    #[test]
    fn tree_view_expands_collapses_and_keeps_stable_preorder_indices() {
        let sel = Signal::new(0);
        let mut tree = TreeView::new()
            .selected(&sel)
            .item(
                TreeNode::new("src")
                    .icon(LineIcon::Folder)
                    .expanded(false)
                    .child(TreeNode::new("lib.rs").icon(LineIcon::Code)),
            )
            .item(TreeNode::new("README.md").icon(LineIcon::Document));
        paint_node(&mut tree, &LIGHT_THEME);
        assert_eq!(tree.visible.len(), 2);
        assert_eq!(tree.visible[1].index, 2); // README.md is index 2 even while src is collapsed

        // Expand src with Right arrow
        assert!(send(
            &mut tree,
            &Event::KeyPress {
                key: KeyCode::Right,
                modifiers: crate::event::Modifiers::default(),
            }
        ));
        assert_eq!(tree.visible.len(), 3);
        assert!(send(
            &mut tree,
            &Event::KeyPress {
                key: KeyCode::Down,
                modifiers: crate::event::Modifiers::default(),
            }
        ));
        assert_eq!(*sel.get(), 1); // src/lib.rs
    }

    #[test]
    fn tree_view_activates_only_on_double_click_not_two_single_clicks() {
        let activated = Rc::new(Cell::new(0));
        let a = activated.clone();
        let mut tree = TreeView::new()
            .item(TreeNode::new("README.md"))
            .on_activated(move |_| a.set(a.get() + 1));
        paint_node(&mut tree, &LIGHT_THEME);
        let pos = Point::new(40.0, 12.0);
        assert!(send(
            &mut tree,
            &Event::MousePress {
                pos,
                button: MouseButton::Left,
            }
        ));
        assert!(send(
            &mut tree,
            &Event::MousePress {
                pos,
                button: MouseButton::Left,
            }
        ));
        assert_eq!(activated.get(), 0);
        assert!(send(&mut tree, &Event::DoubleClick { pos }));
        assert_eq!(activated.get(), 1);
    }

    #[test]
    fn lazy_has_children_fires_on_toggled_and_right_click_opens_context_menu() {
        use super::super::menu::MenuItem;
        use crate::testing::Harness;
        use core::cell::RefCell;

        let toggled = Rc::new(RefCell::new(Vec::new()));
        let menu_clicked = Rc::new(Cell::new(0usize));
        let t_cb = toggled.clone();
        let m_cb = menu_clicked.clone();

        let tree = TreeView::new()
            .item(
                TreeNode::new("src")
                    .has_children(true)
                    .badge("M", Color::rgb(200, 140, 0))
                    .tooltip("/repo/src"),
            )
            .on_toggled(move |idx, exp| t_cb.borrow_mut().push((idx, exp)))
            .on_context_menu(move |_idx, _pos| {
                let mc = m_cb.clone();
                Some(
                    Menu::new("").item(MenuItem::new("Rename").on_activated(move || {
                        mc.set(mc.get() + 1);
                    })),
                )
            });

        let mut h = Harness::new(tree, (260, 180));
        h.frame();

        // Click chevron on row 0 -> fires on_toggled(0, true) even though children is empty.
        h.click(12.0, 14.0);
        assert_eq!(*toggled.borrow(), [(0, true)]);

        // Right-click row 0 -> opens context menu; press Enter on first item.
        h.send(&[Event::MousePress {
            pos: Point::new(50.0, 14.0),
            button: MouseButton::Right,
        }]);
        h.frame();
        h.press(KeyCode::Down);
        h.press(KeyCode::Enter);
        assert_eq!(menu_clicked.get(), 1);
    }
}
