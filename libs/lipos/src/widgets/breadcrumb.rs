// SPDX-License-Identifier: MIT OR Apache-2.0
//! Breadcrumb — clickable navigation path trail.

extern crate alloc;
use alloc::{boxed::Box, string::String, vec::Vec};
use core::cell::Cell;

use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx, KeyCode, MouseButton};
use crate::layout::{Constraints, Point, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;
use crate::text::{FontWeight, TextStyle};
use crate::value::Value;

const SEP_GAP: f32 = 8.0;

/// Horizontal navigation trail where ancestor segments can be clicked or
/// activated with the keyboard.
pub struct Breadcrumb {
    focus: Option<crate::FocusHandle>,
    items: Value<Vec<String>>,
    separator: String,
    on_activate: Option<Box<dyn Fn(i32)>>,
    hovered: Option<usize>,
    cursor: usize,
    bounds: Cell<Rect>,
    rects: Vec<Rect>,
}

impl Breadcrumb {
    /// A breadcrumb trail showing `items` separated by `"/"`.
    pub fn new(items: impl Into<Value<Vec<String>>>) -> Self {
        Self {
            focus: None,
            items: items.into(),
            separator: String::from("/"),
            on_activate: None,
            hovered: None,
            cursor: 0,
            bounds: Cell::new(Rect::ZERO),
            rects: Vec::new(),
        }
    }

    /// Separator string between segments (default `"/"`).
    pub fn separator(mut self, sep: impl Into<String>) -> Self {
        self.separator = sep.into();
        self
    }

    /// Callback fired with the activated segment index (`0..items.len() - 1`).
    pub fn on_activated(mut self, f: impl Fn(i32) + 'static) -> Self {
        self.on_activate = Some(Box::new(f));
        self
    }

    /// Let `handle.focus()` give this breadcrumb the keyboard focus.
    pub fn focus_handle(mut self, handle: &crate::FocusHandle) -> Self {
        self.focus = Some(handle.clone());
        self
    }

    fn current_style() -> TextStyle {
        TextStyle {
            weight: FontWeight::SemiBold,
            ..TextStyle::default()
        }
    }
}

impl Node for Breadcrumb {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let items = self.items.get();
        let n = items.len();
        let sep_w = cx.font.measure(&self.separator);
        let h = (cx.font.line_height() + 8.0).max(24.0);
        let mut x = constraints.origin.x;
        self.rects.clear();
        let cs = Self::current_style();
        let co = cx.font.options(&cs);
        for (i, item) in items.iter().enumerate() {
            if i > 0 {
                x += SEP_GAP + sep_w + SEP_GAP;
            }
            let w = if i + 1 == n {
                cx.font.fonts().measure(item, co.font, co.px)
            } else {
                cx.font.measure(item)
            };
            self.rects.push(Rect::new(x, constraints.origin.y, w, h));
            x += w;
        }
        let total_w = (x - constraints.origin.x).max(0.0);
        let size = constraints.constrain(Size::new(total_w, h));
        self.bounds
            .set(Rect::from_origin_size(constraints.origin, size));
        size
    }

    fn bounds(&self) -> Rect {
        self.bounds.get()
    }

    fn translate(&mut self, d: Point) -> bool {
        self.bounds.set(self.bounds.get().offset(d.x, d.y));
        for r in &mut self.rects {
            *r = r.offset(d.x, d.y);
        }
        true
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let theme = cx.theme;
        let items = self.items.get();
        let n = items.len();
        let cs = Self::current_style();
        let co = cx.font.options(&cs);
        for (i, (item, &r)) in items.iter().zip(self.rects.iter()).enumerate() {
            if i > 0 {
                let prev = self.rects[i - 1];
                let sx = prev.x + prev.w + SEP_GAP;
                let sy = r.y + (r.h - cx.line_height()) * 0.5;
                cx.draw_text(Point::new(sx, sy), &self.separator, theme.text_secondary());
            }
            let is_last = i + 1 == n;
            if is_last {
                let run = cx.font.fonts().shape(item, co.font, co.px);
                let ty = r.y + (r.h - run.line_height) * 0.5;
                cx.draw_run(Point::new(r.x, ty), &run, theme.text_primary());
            } else {
                let hot = self.hovered == Some(i);
                let fg = if hot {
                    theme.link()
                } else {
                    theme.text_secondary()
                };
                let ty = r.y + (r.h - cx.line_height()) * 0.5;
                cx.draw_text(Point::new(r.x, ty), item, fg);
                if hot {
                    let uy = ty + cx.line_height() - 1.0;
                    cx.canvas
                        .draw_line(Point::new(r.x, uy), Point::new(r.x + r.w, uy), fg);
                }
            }
        }
    }

    fn is_focusable(&self) -> bool {
        self.items.get().len() > 1
    }

    fn take_focus_request(&mut self) -> bool {
        self.focus.as_ref().is_some_and(crate::FocusHandle::take)
    }

    fn accessibility(&self, node: &mut crate::access::AccessNode) {
        use crate::access::{AccessNode, AccessRole};
        node.role = Some(AccessRole::Group);
        let items = self.items.get();
        let n = items.len();
        node.parts = items
            .iter()
            .zip(self.rects.iter())
            .enumerate()
            .map(|(i, (label, &r))| {
                let role = if i + 1 == n {
                    AccessRole::Label
                } else {
                    AccessRole::Button
                };
                let mut part = AccessNode::new(role, label.clone());
                part.bounds = r;
                part.clickable = i + 1 < n;
                part
            })
            .collect();
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        let b = self.bounds.get();
        let n = self.rects.len();
        if n <= 1 {
            return false;
        }
        let interactive_count = n - 1;
        if let Event::Access(crate::access::AccessRequest {
            action: crate::access::AccessAction::Click,
            part: Some(i),
        }) = event
        {
            if *i < interactive_count {
                if let Some(cb) = &self.on_activate {
                    cb(*i as i32);
                }
            }
            return true;
        }
        match event {
            Event::MouseMove { pos } => {
                let next = self.rects[..interactive_count]
                    .iter()
                    .position(|r| r.contains(*pos));
                if next != self.hovered {
                    self.hovered = next;
                    cx.repaint(b);
                }
                false
            }
            Event::MousePress {
                pos,
                button: MouseButton::Left,
            }
            | Event::TouchBegin { pos, .. } => {
                if let Some(i) = self.rects[..interactive_count]
                    .iter()
                    .position(|r| r.contains(*pos))
                {
                    self.cursor = i;
                    if let Some(cb) = &self.on_activate {
                        cb(i as i32);
                    }
                    return true;
                }
                false
            }
            Event::KeyPress { key, .. } => match key {
                KeyCode::Left => {
                    self.cursor = self.cursor.saturating_sub(1);
                    self.hovered = Some(self.cursor);
                    cx.repaint(b);
                    true
                }
                KeyCode::Right => {
                    self.cursor = (self.cursor + 1).min(interactive_count - 1);
                    self.hovered = Some(self.cursor);
                    cx.repaint(b);
                    true
                }
                KeyCode::Enter | KeyCode::Space => {
                    let idx = self.cursor.min(interactive_count - 1);
                    if let Some(cb) = &self.on_activate {
                        cb(idx as i32);
                    }
                    true
                }
                _ => false,
            },
            Event::Blur => {
                if self.hovered.take().is_some() {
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
        handles.push(
            self.items
                .subscribe(move || region.borrow_mut().request_layout()),
        );
        handles
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::node::send;
    use crate::theme::LIGHT_THEME;
    use crate::widgets::style::test_support::paint_node;
    use alloc::rc::Rc;

    #[test]
    fn breadcrumb_activates_ancestor_but_not_current_leaf() {
        let picked = Rc::new(Cell::new(-1));
        let p = picked.clone();
        let mut bc = Breadcrumb::new(alloc::vec![
            String::from("Home"),
            String::from("Docs"),
            String::from("API"),
        ])
        .separator("›")
        .on_activated(move |i| p.set(i));
        paint_node(&mut bc, &LIGHT_THEME);
        let docs = bc.rects[1];
        assert!(send(
            &mut bc,
            &Event::MousePress {
                pos: Point::new(docs.x + 2.0, docs.y + 4.0),
                button: MouseButton::Left,
            }
        ));
        assert_eq!(picked.get(), 1);
        let leaf = bc.rects[2];
        assert!(!send(
            &mut bc,
            &Event::MousePress {
                pos: Point::new(leaf.x + 2.0, leaf.y + 4.0),
                button: MouseButton::Left,
            }
        ));
    }
}
