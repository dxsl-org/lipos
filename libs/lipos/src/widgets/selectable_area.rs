// SPDX-License-Identifier: MIT OR Apache-2.0
//! `SelectableArea` — selection across the read-only text inside it.
//!
//! The area finds the widgets with [`SelectableText`] among its descendants
//! (pre-order, not looking inside one that has some) and keeps a selection
//! from an anchor to a focus, each a widget index and a text position. Drag
//! selects, a double click a word, a triple click a block; Shift+arrows,
//! Shift+Home/End move the focus; Ctrl+A selects all, Esc clears, Ctrl+C
//! copies (text joined by `\n` between widgets, or what `on_copy` returns).
//! Presses the content takes (a link) start no selection.

extern crate alloc;
use alloc::{boxed::Box, rc::Rc, string::String, vec::Vec};
use core::cell::Cell;

use super::text_handles::{paint_handle, HandleEnd, HANDLE_OVERFLOW};
use crate::event::{Event, EventCx};
use crate::layout::{Constraints, Point, Rect, Size};
use crate::node::{IntoNode, Node};
use crate::render_ctx::RenderCtx;
use crate::value::Value;
use crate::widgets::text::SelectableText;

/// Stable anchor identifying a selectable widget inside a virtualized list
/// (`key` = row key from [`Node::child_key`], `rank` = document rank from
/// [`Node::key_rank`], `sub` = selectable index within that row).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct StableKey {
    pub key: u64,
    pub rank: usize,
    pub sub: usize,
}

/// A place in the area's text: the `index`th selectable widget (plus an
/// optional [`StableKey`] when inside a virtualized container like
/// [`MessageList`](crate::widgets::MessageList)), and a byte offset in its text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SelPoint {
    pub index: usize,
    pub stable: Option<StableKey>,
    pub pos: usize,
}

impl PartialOrd for SelPoint {
    fn partial_cmp(&self, other: &Self) -> Option<core::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for SelPoint {
    fn cmp(&self, other: &Self) -> core::cmp::Ordering {
        match (self.stable, other.stable) {
            (Some(a), Some(b)) => (a.rank, a.sub, self.pos).cmp(&(b.rank, b.sub, other.pos)),
            _ => (self.index, self.pos).cmp(&(other.index, other.pos)),
        }
    }
}

/// One collected selectable widget alongside its optional stable identity.
pub(super) struct SelectableEntry<'a> {
    pub stable: Option<StableKey>,
    pub text: &'a dyn SelectableText,
}

/// What a copy would put on the clipboard, for [`SelectableArea::on_copy`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct CopiedText {
    /// The selected text, widgets joined by `\n`.
    pub text: String,
    /// The same selection as source where widgets have one (Markdown: its
    /// source of the blocks touched), other widgets' text otherwise, joined
    /// by a blank line; `None` if no widget has a source form.
    pub source: Option<String>,
}

/// Maps a selection to the clipboard text; `None` copies nothing.
type CopyHook = Option<Rc<dyn Fn(&CopiedText) -> Option<String>>>;

/// Read-only text selection over its content. See the module docs.
pub struct SelectableArea {
    pub(super) child: Box<dyn Node>,
    pub(super) anchor: Rc<Cell<Option<SelPoint>>>,
    pub(super) focus: Rc<Cell<Option<SelPoint>>>,
    pub(super) dragging: bool,
    pub(super) touch_handles: Cell<bool>,
    pub(super) dragging_handle: Option<(u64, HandleEnd)>,
    pub(super) handle_tips: Cell<Option<(Point, Point)>>,
    pub(super) on_copy: CopyHook,
    pub(super) context_copy: bool,
    pub(super) context_copy_label: Value<String>,
    pub(super) bounds: Rect,
}

/// The selectable widgets under `node`, in reading order (`access_order` when
/// the container recycles child slots, such as `MessageList`).
fn selectables<'a>(
    node: &'a dyn Node,
    row_scope: Option<(u64, usize)>,
    sub_counter: &mut usize,
    out: &mut Vec<SelectableEntry<'a>>,
) {
    if let Some(text) = node.selectable_text() {
        let stable = row_scope.map(|(key, rank)| {
            let sub = *sub_counter;
            *sub_counter += 1;
            StableKey { key, rank, sub }
        });
        out.push(SelectableEntry { stable, text });
        return;
    }
    if let Some(order) = node.access_order() {
        for &slot in order {
            if let Some(child) = node.child(slot) {
                if let Some(key) = node.child_key(slot) {
                    let rank = node.key_rank(key).unwrap_or(out.len());
                    let mut sub = 0;
                    selectables(child, Some((key, rank)), &mut sub, out);
                } else {
                    selectables(child, row_scope, sub_counter, out);
                }
            }
        }
    } else {
        for i in 0..node.child_count() {
            if let Some(child) = node.child(i) {
                if let Some(key) = node.child_key(i) {
                    let rank = node.key_rank(key).unwrap_or(out.len());
                    let mut sub = 0;
                    selectables(child, Some((key, rank)), &mut sub, out);
                } else {
                    selectables(child, row_scope, sub_counter, out);
                }
            }
        }
    }
}

impl SelectableArea {
    /// An area selecting across the read-only text in `child`.
    pub fn new(child: impl IntoNode) -> Self {
        Self {
            child: child.into_node(),
            anchor: Rc::new(Cell::new(None)),
            focus: Rc::new(Cell::new(None)),
            dragging: false,
            touch_handles: Cell::new(false),
            dragging_handle: None,
            handle_tips: Cell::new(None),
            on_copy: None,
            context_copy: false,
            context_copy_label: Value::constant(String::from("Copy")),
            bounds: Rect::ZERO,
        }
    }

    /// Decides what Ctrl+C puts on the clipboard (plain text, the source,
    /// or anything else); `None` copies nothing.
    pub fn on_copy(mut self, f: impl Fn(&CopiedText) -> Option<String> + 'static) -> Self {
        self.on_copy = Some(Rc::new(f));
        self
    }

    /// Enable a built-in right-click "Copy" menu when text is selected.
    pub fn context_copy(mut self, enabled: bool) -> Self {
        self.context_copy = enabled;
        self
    }

    /// Customize the label of the built-in right-click Copy menu item (and
    /// enable it).
    pub fn context_copy_label(mut self, label: impl Into<Value<String>>) -> Self {
        self.context_copy = true;
        self.context_copy_label = label.into();
        self
    }

    pub(super) fn entries(&self) -> Vec<SelectableEntry<'_>> {
        let mut out = Vec::new();
        let mut sub = 0;
        selectables(&*self.child, None, &mut sub, &mut out);
        out
    }

    /// Resolve a `SelPoint` against the currently realized entries, preserving
    /// stable row keys across virtualized slot recycling and clamping rows
    /// scrolled offscreen to the visible edges.
    pub(super) fn resolve_point(
        entries: &[SelectableEntry<'_>],
        pt: SelPoint,
    ) -> Option<(usize, usize)> {
        if entries.is_empty() {
            return None;
        }
        if let Some(sk) = pt.stable {
            if let Some(idx) = entries
                .iter()
                .position(|e| e.stable.is_some_and(|s| s.key == sk.key && s.sub == sk.sub))
            {
                let len = entries[idx].text.text_len();
                return Some((idx, pt.pos.min(len)));
            }
            if let Some(first_rank) = entries.iter().find_map(|e| e.stable.map(|s| s.rank)) {
                if sk.rank < first_rank {
                    return Some((0, 0));
                }
            }
            if let Some(last_rank) = entries.iter().rev().find_map(|e| e.stable.map(|s| s.rank)) {
                if sk.rank > last_rank {
                    let last = entries.len() - 1;
                    return Some((last, entries[last].text.text_len()));
                }
            }
            // Same rank range, different sub-index: clamp to nearest rank.
            if let Some(idx) = entries
                .iter()
                .position(|e| e.stable.is_some_and(|s| s.rank >= sk.rank))
            {
                return Some((idx, 0));
            }
        }
        let idx = pt.index.min(entries.len() - 1);
        let len = entries[idx].text.text_len();
        Some((idx, pt.pos.min(len)))
    }

    /// The place nearest `p`: the widget under it, else the last one starting
    /// above it (the first if none does).
    pub(super) fn point_at(&self, p: Point) -> Option<SelPoint> {
        let entries = self.entries();
        let index = entries
            .iter()
            .position(|e| e.text.text_bounds().contains(p))
            .or_else(|| entries.iter().rposition(|e| e.text.text_bounds().y <= p.y))
            .or((!entries.is_empty()).then_some(0))?;
        Some(SelPoint {
            index,
            stable: entries[index].stable,
            pos: entries[index].text.hit(p),
        })
    }

    /// The selection in order, `None` if empty.
    pub(super) fn ordered(&self) -> Option<(SelPoint, SelPoint)> {
        let (a, f) = (self.anchor.get()?, self.focus.get()?);
        (a != f).then(|| if a < f { (a, f) } else { (f, a) })
    }

    /// Each selected widget with its selected range.
    fn ranges<'a>(
        &self,
        entries: &[SelectableEntry<'a>],
    ) -> Vec<(&'a dyn SelectableText, core::ops::Range<usize>)> {
        let Some((from, to)) = self.ordered() else {
            return Vec::new();
        };
        let (Some((from_i, from_p)), Some((to_i, to_p))) = (
            Self::resolve_point(entries, from),
            Self::resolve_point(entries, to),
        ) else {
            return Vec::new();
        };
        let ((from_i, from_p), (to_i, to_p)) = if (from_i, from_p) <= (to_i, to_p) {
            ((from_i, from_p), (to_i, to_p))
        } else {
            ((to_i, to_p), (from_i, from_p))
        };
        let last = to_i.min(entries.len().saturating_sub(1));
        (from_i..=last)
            .filter_map(|i| {
                let t = entries.get(i)?.text;
                let len = t.text_len();
                let start = if i == from_i { from_p.min(len) } else { 0 };
                let end = if i == to_i { to_p.min(len) } else { len };
                (start < end).then_some((t, start..end))
            })
            .collect()
    }

    /// What a copy takes now.
    pub(super) fn copied(&self) -> CopiedText {
        let entries = self.entries();
        let ranges = self.ranges(&entries);
        let mut copied = CopiedText::default();
        let mut source = String::new();
        let mut any_source = false;
        for (i, (t, range)) in ranges.iter().enumerate() {
            let text = t.text_in(range.clone());
            if i > 0 {
                copied.text.push('\n');
                source.push_str("\n\n");
            }
            match t.source_in(range.clone()) {
                Some(s) => {
                    any_source = true;
                    source.push_str(&s);
                }
                None => source.push_str(&text),
            }
            copied.text.push_str(&text);
        }
        copied.source = any_source.then_some(source);
        copied
    }
}

impl Node for SelectableArea {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let size = self.child.layout(constraints, cx);
        self.bounds = self.child.bounds();
        size
    }

    fn measure(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        self.child.measure(constraints, cx)
    }

    fn layout_in_place(&mut self, cx: &mut crate::layout::LayoutCx<'_>) -> bool {
        let moved = self.child.layout_in_place(cx);
        self.bounds = self.child.bounds();
        moved
    }

    fn bounds(&self) -> Rect {
        self.bounds
    }

    fn paint_overflow(&self) -> f32 {
        if self.touch_handles.get() && self.ordered().is_some() {
            HANDLE_OVERFLOW
        } else {
            0.0
        }
    }

    fn translate(&mut self, d: crate::layout::Point) -> bool {
        self.bounds = self.bounds.offset(d.x, d.y);
        crate::node::translate_children(self, d)
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        self.child.paint(cx);
        let entries = self.entries();
        let fill = cx.theme.accent().with_alpha(90);
        let mut boxes = Vec::new();
        for (t, range) in self.ranges(&entries) {
            t.selection_rects(range, &mut boxes);
        }
        let clipped: Vec<Rect> = boxes
            .into_iter()
            .filter_map(|b| b.intersect(&self.bounds))
            .collect();
        for b in &clipped {
            cx.canvas.fill_rect(*b, fill);
        }
        let tips = clipped.first().zip(clipped.last()).map(|(first, last)| {
            (
                Point::new(first.x, first.y + first.h),
                Point::new(last.x + last.w, last.y + last.h),
            )
        });
        self.handle_tips.set(tips);
        if self.touch_handles.get() {
            if let Some((start, end)) = tips {
                let accent = cx.theme.accent();
                paint_handle(cx.canvas, start, HandleEnd::Start, accent);
                paint_handle(cx.canvas, end, HandleEnd::End, accent);
            }
        }
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        if let Event::KeyPress { key, modifiers } = event {
            let cmd = modifiers.ctrl || modifiers.logo;
            if self.child.event(event, cx) {
                return true;
            }
            return self.key(*key, modifiers.shift, cmd, cx);
        }
        // Active selection handle drags (or touches hitting a teardrop handle)
        // take precedence over child links so dragging a handle over a link
        // never gets stolen by the link.
        let handle_priority = self.dragging_handle.is_some()
            || matches!(event, Event::TouchBegin { pos, .. } if self.touch_handles.get()
            && self.handle_tips.get().is_some_and(|(s, e)| {
                super::text_handles::hit_handles(*pos, s, e).is_some()
            }));
        if handle_priority && self.pointer(event, cx) {
            return true;
        }
        // The content first: a press on a link is the link's.
        if self.child.event(event, cx) {
            return true;
        }
        self.pointer(event, cx)
    }

    fn is_focusable(&self) -> bool {
        true
    }

    fn draws_focus_ring(&self) -> bool {
        false
    }

    /// The highlight it paints over its content follows the text.
    fn paints_over_children(&self) -> bool {
        false
    }

    fn child_count(&self) -> usize {
        1
    }

    fn child(&self, index: usize) -> Option<&dyn Node> {
        (index == 0).then_some(&*self.child)
    }

    fn child_mut(&mut self, index: usize) -> Option<&mut dyn Node> {
        (index == 0).then_some(&mut *self.child)
    }
}
