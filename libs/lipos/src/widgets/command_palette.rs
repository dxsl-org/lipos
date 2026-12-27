// SPDX-License-Identifier: MIT OR Apache-2.0
//! CommandPalette — fuzzy-searchable command list with shortcuts and categories
//! (Zed / GPUI Command Palette).

extern crate alloc;
use alloc::{boxed::Box, rc::Rc, string::String, vec::Vec};
use core::cell::{Cell, RefCell};

use lipos_raster::icons::LineIcon;

use crate::canvas::{Paint, Radii};
use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx, KeyCode, MouseButton, ScrollUnit};
use crate::layout::{Constraints, Length, Point, Rect, Size};
use crate::node::{IntoNode, Node};
use crate::render_ctx::RenderCtx;
use crate::signal::{Signal, SubscriptionHandle};
use crate::text::{FontFamily, TextStyle};
use crate::theme::Elevation;
use crate::value::Value;
use crate::widgets::icon_draw::paint_line_icon;
use crate::widgets::TextEdit;

const INPUT_PAD: f32 = 8.0;
const ROW_H: f32 = 32.0;
const SECTION_H: f32 = 22.0;
const SUBTITLE_EXTRA_H: f32 = 16.0;

/// One structured command in a [`CommandPalette`].
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct CommandItem {
    /// Display title.
    pub title: String,
    /// Optional muted second line rendered below `title`.
    pub subtitle: Option<String>,
    /// Optional section group header (consecutive items sharing `section` appear
    /// under one non-selectable section header).
    pub section: Option<String>,
    /// Optional shortcut hint shown on the right (e.g. `"Ctrl+S"`).
    pub shortcut: Option<String>,
    /// Optional category prefix (e.g. `"File"`).
    pub category: Option<String>,
    /// Optional leading [`LineIcon`].
    pub icon: Option<LineIcon>,
}

impl CommandItem {
    /// A command titled `title`.
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            subtitle: None,
            section: None,
            shortcut: None,
            category: None,
            icon: None,
        }
    }

    /// Muted secondary line rendered below the title.
    pub fn subtitle(mut self, text: impl Into<String>) -> Self {
        self.subtitle = Some(text.into());
        self
    }

    /// Group this item under a non-selectable section header.
    pub fn section(mut self, name: impl Into<String>) -> Self {
        self.section = Some(name.into());
        self
    }

    /// Shortcut hint displayed on the right.
    pub fn shortcut(mut self, shortcut: impl Into<String>) -> Self {
        self.shortcut = Some(shortcut.into());
        self
    }

    /// Category label shown before the title.
    pub fn category(mut self, category: impl Into<String>) -> Self {
        self.category = Some(category.into());
        self
    }

    /// Optional leading [`LineIcon`].
    pub fn icon(mut self, icon: LineIcon) -> Self {
        self.icon = Some(icon);
        self
    }
}

fn fold(s: &str) -> String {
    lipos_text::typography::normalized_chars(s)
        .flat_map(char::to_lowercase)
        .collect()
}

/// Fuzzy subsequence score (higher is better; `None` if no match).
fn fuzzy_score(haystack: &str, needle: &str) -> Option<i32> {
    if needle.is_empty() {
        return Some(0);
    }
    let h = fold(haystack);
    let n = fold(needle);
    if h.starts_with(&n) {
        return Some(1000 - (h.len() as i32));
    }
    if let Some(pos) = h.find(&n) {
        return Some(500 - pos as i32);
    }
    let mut score = 0i32;
    let mut last_idx = None::<usize>;
    let h_chars: Vec<char> = h.chars().collect();
    let mut hi = 0usize;
    for nc in n.chars() {
        let mut found = None;
        while hi < h_chars.len() {
            if h_chars[hi] == nc {
                found = Some(hi);
                hi += 1;
                break;
            }
            hi += 1;
        }
        let idx = found?;
        if idx == 0
            || matches!(
                h_chars.get(idx.wrapping_sub(1)),
                Some(' ' | ':' | '/' | '_')
            )
        {
            score += 20;
        }
        if last_idx.is_some_and(|prev| prev + 1 == idx) {
            score += 15;
        }
        score += 5;
        last_idx = Some(idx);
    }
    Some(score)
}

type OnActivate = RefCell<Option<Box<dyn Fn(i32)>>>;
type OnDismiss = RefCell<Option<Box<dyn Fn()>>>;

enum PaletteRow {
    Section(String),
    Match { vis_idx: usize, orig_idx: usize },
}

struct PlacedPaletteRow {
    kind: PaletteRow,
    y: f32,
    h: f32,
}

struct Shared {
    items: Value<Vec<String>>,
    commands: RefCell<Value<Vec<CommandItem>>>,
    external_filter: Cell<bool>,
    query_sig: RefCell<Signal<String>>,
    highlight: Signal<usize>,
    matches: RefCell<Vec<usize>>,
    rows: RefCell<Vec<PlacedPaletteRow>>,
    content_h: Cell<f32>,
    on_activate: OnActivate,
    on_secondary: OnActivate,
    on_dismiss: OnDismiss,
}

impl Shared {
    fn entry_count(&self) -> usize {
        let cmds = self.commands.borrow();
        let n = cmds.get().len();
        if n > 0 {
            n
        } else {
            self.items.get().len()
        }
    }

    fn entry_text(&self, i: usize) -> String {
        let cmds = self.commands.borrow();
        let list = cmds.get();
        if let Some(c) = list.get(i) {
            match &c.category {
                Some(cat) => alloc::format!("{cat}: {}", c.title),
                None => c.title.clone(),
            }
        } else {
            self.items.get().get(i).cloned().unwrap_or_default()
        }
    }

    fn refilter(&self) {
        let q = self.query_sig.borrow().get().clone();
        let n = self.entry_count();
        let ids: Vec<usize> = if self.external_filter.get() {
            (0..n).collect()
        } else {
            let mut scored: Vec<(usize, i32)> = (0..n)
                .filter_map(|i| fuzzy_score(&self.entry_text(i), &q).map(|s| (i, s)))
                .collect();
            if !q.is_empty() {
                scored.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            }
            scored.into_iter().map(|(i, _)| i).collect()
        };
        let len = ids.len();
        let mut rows = Vec::new();
        let mut y = 0.0;
        let mut last_section: Option<String> = None;
        let cmds = self.commands.borrow();
        let cmd_list = cmds.get();
        for (vis_idx, &orig_idx) in ids.iter().enumerate() {
            let (sec, has_sub) = match cmd_list.get(orig_idx) {
                Some(c) => (c.section.as_deref(), c.subtitle.is_some()),
                None => (None, false),
            };
            if let Some(sec) = sec {
                if last_section.as_deref() != Some(sec) {
                    rows.push(PlacedPaletteRow {
                        kind: PaletteRow::Section(String::from(sec)),
                        y,
                        h: SECTION_H,
                    });
                    y += SECTION_H;
                    last_section = Some(String::from(sec));
                }
            } else {
                last_section = None;
            }
            let h = if has_sub {
                ROW_H + SUBTITLE_EXTRA_H
            } else {
                ROW_H
            };
            rows.push(PlacedPaletteRow {
                kind: PaletteRow::Match { vis_idx, orig_idx },
                y,
                h,
            });
            y += h;
        }
        drop(cmd_list);
        drop(cmds);
        *self.matches.borrow_mut() = ids;
        *self.rows.borrow_mut() = rows;
        self.content_h.set(y);
        if len == 0 || *self.highlight.get() >= len {
            self.highlight.set(0);
        }
    }

    fn activate_highlighted(&self) {
        let h = *self.highlight.get();
        let orig = self.matches.borrow().get(h).copied();
        if let Some(idx) = orig {
            if let Some(cb) = &*self.on_activate.borrow() {
                cb(idx as i32);
            }
        }
    }

    fn activate_secondary(&self) {
        let h = *self.highlight.get();
        let orig = self.matches.borrow().get(h).copied();
        if let Some(idx) = orig {
            if let Some(cb) = &*self.on_secondary.borrow() {
                cb(idx as i32);
            }
        }
    }
}

/// Searchable fuzzy-filtered or externally-filtered command palette.
pub struct CommandPalette {
    shared: Rc<Shared>,
    query: Value<String>,
    input: Box<dyn Node>,
    placeholder: Signal<String>,
    empty_text: Value<String>,
    width: Length,
    height: Length,
    scroll_y: f32,
    hovered_row: Option<usize>,
    bounds: Cell<Rect>,
    list_rect: Cell<Rect>,
    focus: Option<crate::FocusHandle>,
}

impl CommandPalette {
    fn build_input(
        shared: &Rc<Shared>,
        query: &Value<String>,
        placeholder: &Signal<String>,
        focus: Option<&crate::FocusHandle>,
    ) -> Box<dyn Node> {
        let s_edit = shared.clone();
        let s_sub = shared.clone();
        let s_key = shared.clone();
        let mut field = TextEdit::new(Signal::clone(query))
            .placeholder(placeholder)
            .width(Length::Fill)
            .on_edited(move |_| s_edit.refilter())
            .on_key_down(move |ev| {
                if ev.key == "Enter" && ev.shift && s_key.on_secondary.borrow().is_some() {
                    s_key.activate_secondary();
                    return true;
                }
                false
            })
            .on_submitted(move |_| s_sub.activate_highlighted());
        if let Some(f) = focus {
            field = field.focus_handle(f);
        }
        field.into_node()
    }

    fn rebuild_input(&mut self) {
        self.input = Self::build_input(
            &self.shared,
            &self.query,
            &self.placeholder,
            self.focus.as_ref(),
        );
    }

    /// A command palette filtering `items`.
    pub fn new(items: impl Into<Value<Vec<String>>>) -> Self {
        let query = Value::constant(String::new());
        let placeholder = Signal::new(String::from("Type a command…"));
        let shared = Rc::new(Shared {
            items: items.into(),
            commands: RefCell::new(Value::constant(Vec::new())),
            external_filter: Cell::new(false),
            query_sig: RefCell::new(Signal::clone(&query)),
            highlight: Signal::new(0),
            matches: RefCell::new(Vec::new()),
            rows: RefCell::new(Vec::new()),
            content_h: Cell::new(0.0),
            on_activate: RefCell::new(None),
            on_secondary: RefCell::new(None),
            on_dismiss: RefCell::new(None),
        });
        shared.refilter();
        let input = Self::build_input(&shared, &query, &placeholder, None);
        Self {
            shared,
            query,
            input,
            placeholder,
            empty_text: Value::constant(String::from("No matching commands")),
            width: Length::Fixed(360.0),
            height: Length::Fixed(240.0),
            scroll_y: 0.0,
            hovered_row: None,
            bounds: Cell::new(Rect::ZERO),
            list_rect: Cell::new(Rect::ZERO),
            focus: None,
        }
    }

    /// Supply structured [`CommandItem`]s (with icons, sections, subtitles,
    /// categories, and shortcuts).
    pub fn commands(self, commands: Vec<CommandItem>) -> Self {
        *self.shared.commands.borrow_mut() = Value::constant(commands);
        self.shared.refilter();
        self
    }

    /// Bind reactive structured [`CommandItem`]s (ideal for async/daemon search
    /// results together with [`external_filter`](Self::external_filter)).
    pub fn commands_value(self, commands: impl Into<Value<Vec<CommandItem>>>) -> Self {
        *self.shared.commands.borrow_mut() = commands.into();
        self.shared.refilter();
        self
    }

    /// When `true`, display items in their provided order without applying the
    /// built-in local fuzzy filter (preserves async/semantic search results).
    pub fn external_filter(self, external: bool) -> Self {
        self.shared.external_filter.set(external);
        self.shared.refilter();
        self
    }

    /// Custom message shown when no results are present (e.g. localized
    /// searching/empty states).
    pub fn empty_text(mut self, text: impl Into<Value<String>>) -> Self {
        self.empty_text = text.into();
        self
    }

    /// Callback fired with the highlighted item's original index on `Shift+Enter`.
    pub fn on_secondary_selected(self, f: impl Fn(i32) + 'static) -> Self {
        *self.shared.on_secondary.borrow_mut() = Some(Box::new(f));
        self
    }

    /// Bind the search query string (two-way or reactive).
    pub fn query(mut self, query: impl Into<Value<String>>) -> Self {
        self.query = query.into();
        *self.shared.query_sig.borrow_mut() = Signal::clone(&self.query);
        self.rebuild_input();
        self.shared.refilter();
        self
    }

    /// Placeholder text in the search field.
    pub fn placeholder(self, placeholder: impl Into<Value<String>>) -> Self {
        let p: Value<String> = placeholder.into();
        self.placeholder.follow(Signal::clone(&p));
        self
    }

    /// Width of the palette (default `360.0`).
    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    /// Height of the palette (default `240.0`).
    pub fn height(mut self, height: impl Into<Length>) -> Self {
        self.height = height.into();
        self
    }

    /// Callback fired with the activated command's original index.
    pub fn on_activated(self, f: impl Fn(i32) + 'static) -> Self {
        *self.shared.on_activate.borrow_mut() = Some(Box::new(f));
        self
    }

    /// Callback fired when Escape is pressed.
    pub fn on_dismissed(self, f: impl Fn() + 'static) -> Self {
        *self.shared.on_dismiss.borrow_mut() = Some(Box::new(f));
        self
    }

    /// Let `handle.focus()` focus the palette's search field.
    pub fn focus_handle(mut self, handle: &crate::FocusHandle) -> Self {
        self.focus = Some(handle.clone());
        self.rebuild_input();
        self
    }

    fn reveal_highlighted(&mut self) {
        let hl = *self.shared.highlight.get();
        let rows = self.shared.rows.borrow();
        let Some(row) = rows
            .iter()
            .find(|r| matches!(r.kind, PaletteRow::Match { vis_idx, .. } if vis_idx == hl))
        else {
            return;
        };
        let top = row.y;
        let bot = row.y + row.h;
        drop(rows);
        let view_h = self.list_rect.get().h;
        if top < self.scroll_y {
            self.scroll_y = top;
        } else if bot > self.scroll_y + view_h {
            self.scroll_y = (bot - view_h).max(0.0);
        }
        self.scroll_y = self.scroll_y.clamp(0.0, self.max_scroll());
    }

    fn max_scroll(&self) -> f32 {
        (self.shared.content_h.get() - self.list_rect.get().h).max(0.0)
    }

    fn row_at(&self, pos: Point) -> Option<usize> {
        let lr = self.list_rect.get();
        if !lr.contains(pos) {
            return None;
        }
        let y = pos.y - lr.y + self.scroll_y;
        self.shared.rows.borrow().iter().find_map(|r| {
            if y >= r.y && y < r.y + r.h {
                match r.kind {
                    PaletteRow::Match { vis_idx, .. } => Some(vis_idx),
                    PaletteRow::Section(_) => None,
                }
            } else {
                None
            }
        })
    }
}

impl Node for CommandPalette {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let w = self.width.resolve(constraints.max.w, 360.0);
        let h = self.height.resolve(constraints.max.h, 240.0);
        let size = constraints.constrain(Size::new(w, h));
        let b = Rect::from_origin_size(constraints.origin, size);
        self.bounds.set(b);

        let icon_pad = 26.0;
        let input_c = Constraints::new(
            Point::new(b.x + INPUT_PAD + icon_pad, b.y + INPUT_PAD),
            Size::new((b.w - INPUT_PAD * 2.0 - icon_pad).max(40.0), 40.0),
        );
        let input_s = self.input.layout(input_c, cx);
        let list_y = b.y + INPUT_PAD + input_s.h + INPUT_PAD;
        self.list_rect.set(Rect::new(
            b.x + 1.0,
            list_y,
            (b.w - 2.0).max(0.0),
            (b.y + b.h - list_y - 1.0).max(0.0),
        ));
        self.shared.refilter();
        self.scroll_y = self.scroll_y.clamp(0.0, self.max_scroll());
        size
    }

    fn bounds(&self) -> Rect {
        self.bounds.get()
    }

    fn translate(&mut self, d: Point) -> bool {
        self.bounds.set(self.bounds.get().offset(d.x, d.y));
        self.list_rect.set(self.list_rect.get().offset(d.x, d.y));
        self.input.translate(d)
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let b = self.bounds.get();
        let lr = self.list_rect.get();
        let theme = cx.theme;
        let radii = theme.shape().panel();

        crate::theme::draw_elevation(cx, Elevation::Dialog, b, radii);
        cx.canvas
            .fill_round_rect(b, radii, &Paint::from(theme.surface()));

        // Search icon beside input
        let ib = self.input.bounds();
        let search_r = Rect::new(
            b.x + INPUT_PAD + 4.0,
            ib.y + (ib.h - 16.0) * 0.5,
            16.0,
            16.0,
        );
        paint_line_icon(
            cx.canvas,
            LineIcon::Search,
            search_r,
            theme.text_secondary(),
        );
        self.input.paint(cx);

        cx.canvas.draw_line(
            Point::new(b.x, lr.y),
            Point::new(b.x + b.w, lr.y),
            theme.divider(),
        );

        cx.canvas.push_clip(lr, Radii::ZERO);
        let matches = self.shared.matches.borrow();
        if matches.is_empty() {
            let empty = self.empty_text.get();
            let tx = lr.x + (lr.w - cx.measure(&empty)) * 0.5;
            let ty = lr.y + 18.0;
            cx.draw_text(Point::new(tx, ty), &empty, theme.text_secondary());
        } else {
            let hl = *self.shared.highlight.get();
            let cmds_val = self.shared.commands.borrow();
            let cmds = cmds_val.get();
            let items = self.shared.items.get();
            let rows = self.shared.rows.borrow();
            let sc_style = TextStyle {
                size: Some(11.0),
                family: FontFamily::Mono,
                ..TextStyle::default()
            };
            let sco = cx.font.options(&sc_style);
            let sub_style = TextStyle {
                size: Some((cx.font.size_px() - 2.0).max(10.0)),
                ..TextStyle::default()
            };
            let sub_o = cx.font.options(&sub_style);

            for placed in rows.iter() {
                let ry = lr.y + placed.y - self.scroll_y;
                if ry + placed.h < lr.y || ry > lr.y + lr.h {
                    continue;
                }
                match &placed.kind {
                    PaletteRow::Section(title) => {
                        let run = cx.font.fonts().shape(title, sub_o.font, sub_o.px);
                        cx.draw_run(
                            Point::new(lr.x + 10.0, ry + (placed.h - run.line_height) * 0.5),
                            &run,
                            theme.text_secondary(),
                        );
                    }
                    PaletteRow::Match { vis_idx, orig_idx } => {
                        let row = Rect::new(lr.x, ry, lr.w, placed.h);
                        if *vis_idx == hl {
                            cx.canvas.fill_rect(row, theme.list_selected_bg());
                        } else if self.hovered_row == Some(*vis_idx) {
                            cx.canvas.fill_rect(row, theme.button_hovered());
                        }
                        let mut x = row.x + 10.0;
                        if let Some(cmd) = cmds.get(*orig_idx) {
                            if let Some(icon) = cmd.icon {
                                let ir = Rect::new(x, ry + (placed.h - 16.0) * 0.5, 16.0, 16.0);
                                paint_line_icon(cx.canvas, icon, ir, theme.text_secondary());
                                x += 22.0;
                            }
                            let text_x = x;
                            let title_y = if cmd.subtitle.is_some() {
                                ry + 5.0
                            } else {
                                ry + (placed.h - cx.line_height()) * 0.5
                            };
                            if let Some(cat) = &cmd.category {
                                let cat_s = alloc::format!("{cat} › ");
                                cx.draw_text(
                                    Point::new(x, title_y),
                                    &cat_s,
                                    theme.text_secondary(),
                                );
                                x += cx.measure(&cat_s);
                            }
                            cx.draw_text(Point::new(x, title_y), &cmd.title, theme.text_primary());
                            if let Some(sub) = &cmd.subtitle {
                                let run = cx.font.fonts().shape(sub, sub_o.font, sub_o.px);
                                cx.draw_run(
                                    Point::new(text_x, title_y + cx.line_height()),
                                    &run,
                                    theme.text_secondary(),
                                );
                            }
                            if let Some(sc) = &cmd.shortcut {
                                let run = cx.font.fonts().shape(sc, sco.font, sco.px);
                                let badge = Rect::new(
                                    row.x + row.w - run.width - 20.0,
                                    ry + (placed.h - (run.line_height + 4.0)) * 0.5,
                                    run.width + 10.0,
                                    run.line_height + 4.0,
                                );
                                cx.canvas.fill_round_rect(
                                    badge,
                                    Radii::all(4.0),
                                    &Paint::from(theme.button_normal()),
                                );
                                cx.draw_run(
                                    Point::new(badge.x + 5.0, badge.y + 2.0),
                                    &run,
                                    theme.text_secondary(),
                                );
                            }
                        } else if let Some(label) = items.get(*orig_idx) {
                            cx.draw_text(
                                Point::new(x, ry + (placed.h - cx.line_height()) * 0.5),
                                label,
                                theme.text_primary(),
                            );
                        }
                    }
                }
            }
        }
        cx.canvas.pop_clip();
        cx.canvas
            .stroke_round_rect(b, radii, 1.0, &Paint::from(theme.border()));
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        let lr = self.list_rect.get();
        match event {
            Event::MouseMove { pos } => {
                let next = self.row_at(*pos);
                if next != self.hovered_row {
                    self.hovered_row = next;
                    cx.repaint(lr);
                }
                self.input.event(event, cx)
            }
            Event::Scroll {
                pos, delta_y, unit, ..
            } if lr.contains(*pos) => {
                let px = match unit {
                    ScrollUnit::Lines => -*delta_y * ROW_H * 2.0,
                    ScrollUnit::Pixels => -*delta_y,
                };
                self.scroll_y = (self.scroll_y + px).clamp(0.0, self.max_scroll());
                cx.repaint(lr);
                true
            }
            Event::MousePress {
                pos,
                button: MouseButton::Left,
            }
            | Event::TouchBegin { pos, .. }
                if lr.contains(*pos) =>
            {
                if let Some(vis_i) = self.row_at(*pos) {
                    self.shared.highlight.set(vis_i);
                    self.shared.activate_highlighted();
                    cx.repaint(lr);
                    return true;
                }
                false
            }
            _ => self.input.event(event, cx),
        }
    }

    fn unhandled_key(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        let Event::KeyPress { key, .. } = event else {
            return false;
        };
        let len = self.shared.matches.borrow().len();
        match key {
            KeyCode::Down if len > 0 => {
                let next = (*self.shared.highlight.get() + 1) % len;
                self.shared.highlight.set(next);
                self.reveal_highlighted();
                cx.repaint(self.list_rect.get());
                true
            }
            KeyCode::Up if len > 0 => {
                let next = (*self.shared.highlight.get() + len - 1) % len;
                self.shared.highlight.set(next);
                self.reveal_highlighted();
                cx.repaint(self.list_rect.get());
                true
            }
            KeyCode::Escape => {
                if let Some(cb) = &*self.shared.on_dismiss.borrow() {
                    cb();
                }
                true
            }
            _ => false,
        }
    }

    fn accessibility(&self, node: &mut crate::access::AccessNode) {
        node.role = Some(crate::access::AccessRole::Group);
        node.label = String::from("Command Palette");
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let b = self.bounds.get();
        let r1 = region.clone();
        let s1 = self.shared.clone();
        let r2 = region.clone();
        let s2 = self.shared.clone();
        let r3 = region.clone();
        let r4 = region.clone();
        let s4 = self.shared.clone();
        let r5 = region.clone();
        alloc::vec![
            self.shared.items.subscribe(move || {
                s1.refilter();
                r1.borrow_mut().mark(b);
            }),
            self.shared.commands.borrow().subscribe(move || {
                s4.refilter();
                r4.borrow_mut().mark(b);
            }),
            self.query.subscribe(move || {
                s2.refilter();
                r2.borrow_mut().mark(b);
            }),
            self.shared
                .highlight
                .subscribe(move || r3.borrow_mut().mark(b)),
            self.empty_text.subscribe(move || r5.borrow_mut().mark(b)),
        ]
    }

    fn child_count(&self) -> usize {
        1
    }

    fn child(&self, index: usize) -> Option<&dyn Node> {
        (index == 0).then_some(&*self.input)
    }

    fn child_mut(&mut self, index: usize) -> Option<&mut dyn Node> {
        (index == 0).then_some(&mut *self.input)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Harness;

    #[test]
    fn command_palette_fuzzy_filters_and_activates_original_index() {
        assert!(fuzzy_score("Open File", "of").is_some());
        assert!(fuzzy_score("Save All", "xyz").is_none());

        let picked = Rc::new(Cell::new(-1));
        let p = picked.clone();
        let items = alloc::vec![
            String::from("Open File"),
            String::from("Save All"),
            String::from("Toggle Theme"),
        ];
        let mut h = Harness::new(
            CommandPalette::new(items).on_activated(move |i| p.set(i)),
            (380, 260),
        );
        h.frame();
        h.click(60.0, 20.0);
        h.type_text("th");
        h.press(KeyCode::Enter);
        assert_eq!(picked.get(), 2);
    }

    #[test]
    fn command_palette_preserves_query_binding_across_focus_handle_and_external_updates() {
        let q = Signal::new(String::new());
        let fh = crate::FocusHandle::new();
        let picked = Rc::new(Cell::new(-1));
        let p = picked.clone();
        let items = alloc::vec![
            String::from("Open File"),
            String::from("Save All"),
            String::from("Toggle Theme"),
        ];
        let mut h = Harness::new(
            CommandPalette::new(items)
                .query(&q)
                .focus_handle(&fh)
                .on_activated(move |i| p.set(i)),
            (380, 260),
        );
        h.frame();
        fh.focus();
        h.frame();
        h.type_text("sa");
        assert_eq!(*q.get(), "sa");
        h.press(KeyCode::Enter);
        assert_eq!(picked.get(), 1);

        // External mutation to `q` refilters and updates the activated target.
        q.set(String::from("open"));
        h.frame();
        h.press(KeyCode::Enter);
        assert_eq!(picked.get(), 0);
    }

    #[test]
    fn external_filter_sections_subtitles_and_shift_enter_secondary_action() {
        let q = Signal::new(String::from("ngữ nghĩa không khớp ASCII"));
        let cmds = Signal::new(alloc::vec![
            CommandItem::new("Semantic Hit A")
                .subtitle("session-1")
                .section("Hội thoại"),
            CommandItem::new("Semantic Hit B")
                .subtitle("docs/guide.md")
                .section("Tài liệu"),
        ]);
        let secondary = Rc::new(Cell::new(-1));
        let sec = secondary.clone();
        let fh = crate::FocusHandle::new();
        let mut h = Harness::new(
            CommandPalette::new(Vec::<String>::new())
                .commands_value(&cmds)
                .query(&q)
                .external_filter(true)
                .empty_text("Không có kết quả")
                .focus_handle(&fh)
                .on_secondary_selected(move |i| sec.set(i)),
            (400, 260),
        );
        fh.focus();
        h.frame();
        h.press(KeyCode::Down);
        h.press_with(
            KeyCode::Enter,
            crate::event::Modifiers::new(true, false, false, false),
        );
        assert_eq!(secondary.get(), 1);
    }
}
