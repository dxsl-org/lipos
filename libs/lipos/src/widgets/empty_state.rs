// SPDX-License-Identifier: MIT OR Apache-2.0
//! EmptyState — centered placeholder with optional icon, title, description,
//! and action widgets.

extern crate alloc;
use alloc::{boxed::Box, string::String, vec::Vec};
use core::cell::Cell;

use lipos_raster::icons::LineIcon;

use crate::canvas::{Color, Paint, Radii};
use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx};
use crate::layout::{Constraints, Length, Point, Rect, Size};
use crate::node::{event_children, paint_children, translate_children, IntoNode, Node};
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;
use crate::text::{FontWeight, TextStyle};
use crate::value::Value;
use crate::widgets::icon_draw::paint_line_icon;

const PAD: f32 = 24.0;
const BADGE_D: f32 = 44.0;
const ICON_D: f32 = 20.0;
const GAP: f32 = 10.0;

/// Centered empty-state placeholder for empty lists, search results, or views.
pub struct EmptyState {
    title: Value<String>,
    description: Value<String>,
    icon: Option<LineIcon>,
    children: Vec<Box<dyn Node>>,
    width: Length,
    bounds: Cell<Rect>,
    content_top: Cell<f32>,
}

impl EmptyState {
    /// An empty state displaying `title`.
    pub fn new(title: impl Into<Value<String>>) -> Self {
        Self {
            title: title.into(),
            description: Value::constant(String::new()),
            icon: None,
            children: Vec::new(),
            width: Length::Fill,
            bounds: Cell::new(Rect::ZERO),
            content_top: Cell::new(0.0),
        }
    }

    /// Secondary explanatory text shown under the title.
    pub fn description(mut self, description: impl Into<Value<String>>) -> Self {
        self.description = description.into();
        self
    }

    /// Optional [`LineIcon`] shown in a tinted badge above the title.
    pub fn icon(mut self, icon: LineIcon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Add an action child (for example a [`Button`](super::Button)) centered below the description.
    pub fn child(mut self, child: impl IntoNode) -> Self {
        self.children.push(child.into_node());
        self
    }

    /// Width of the container (default: [`Length::Fill`]).
    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    fn title_style() -> TextStyle {
        TextStyle {
            size: Some(16.0),
            weight: FontWeight::SemiBold,
            ..TextStyle::default()
        }
    }

    fn desc_style() -> TextStyle {
        TextStyle {
            size: Some(13.0),
            ..TextStyle::default()
        }
    }
}

impl Node for EmptyState {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let max_w = if constraints.max.w.is_finite() {
            constraints.max.w
        } else {
            320.0
        };
        let w = self.width.resolve(max_w, max_w.min(320.0));
        let inner_w = (w - PAD * 2.0).max(40.0);

        let mut h = 0.0f32;
        if self.icon.is_some() {
            h += BADGE_D + GAP;
        }
        let title = self.title.get();
        if !title.is_empty() {
            let ts = Self::title_style();
            let o = cx.font.options(&ts);
            h += cx.font.fonts().line_height(o.font, o.px);
        }
        let desc = self.description.get();
        if !desc.is_empty() {
            if h > 0.0 {
                h += 6.0;
            }
            let ds = Self::desc_style();
            let mut o = cx.font.options(&ds);
            o.max_width = inner_w.min(340.0);
            o.wrap = true;
            let layout = cx.font.fonts().layout(&desc, &o);
            h += layout.height.max(layout.line_height);
        }

        let mut child_sizes = Vec::with_capacity(self.children.len());
        for child in &mut self.children {
            let s = child.measure(
                Constraints::new(Point::ZERO, Size::new(inner_w, f32::INFINITY)),
                cx,
            );
            child_sizes.push(s);
            if h > 0.0 {
                h += GAP;
            }
            h += s.h;
        }

        let total_h = h + PAD * 2.0;
        let size = constraints.constrain(Size::new(w, total_h));
        let origin = constraints.origin;
        self.bounds.set(Rect::from_origin_size(origin, size));

        let top = origin.y + ((size.h - h) * 0.5).max(PAD);
        self.content_top.set(top);

        let mut cy = top;
        if self.icon.is_some() {
            cy += BADGE_D + GAP;
        }
        if !title.is_empty() {
            let ts = Self::title_style();
            let o = cx.font.options(&ts);
            cy += cx.font.fonts().line_height(o.font, o.px);
        }
        if !desc.is_empty() {
            if !title.is_empty() || self.icon.is_some() {
                cy += 6.0;
            }
            let ds = Self::desc_style();
            let mut o = cx.font.options(&ds);
            o.max_width = inner_w.min(340.0);
            o.wrap = true;
            let layout = cx.font.fonts().layout(&desc, &o);
            cy += layout.height.max(layout.line_height);
        }

        for (child, s) in self.children.iter_mut().zip(child_sizes) {
            if cy > top {
                cy += GAP;
            }
            let cx_pos = origin.x + (size.w - s.w) * 0.5;
            child.layout(Constraints::new(Point::new(cx_pos, cy), s), cx);
            cy += s.h;
        }

        size
    }

    fn bounds(&self) -> Rect {
        self.bounds.get()
    }

    fn translate(&mut self, d: Point) -> bool {
        self.bounds.set(self.bounds.get().offset(d.x, d.y));
        self.content_top.set(self.content_top.get() + d.y);
        translate_children(self, d)
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let b = self.bounds.get();
        let theme = cx.theme;
        let inner_w = (b.w - PAD * 2.0).max(40.0);
        let mut y = self.content_top.get();

        if let Some(icon) = self.icon {
            let badge = Rect::new(b.x + (b.w - BADGE_D) * 0.5, y, BADGE_D, BADGE_D);
            let tint = Color::blend_over(theme.accent().with_alpha(30), theme.surface());
            cx.canvas
                .fill_round_rect(badge, Radii::all(BADGE_D * 0.5), &Paint::from(tint));
            let ir = Rect::new(
                badge.x + (BADGE_D - ICON_D) * 0.5,
                badge.y + (BADGE_D - ICON_D) * 0.5,
                ICON_D,
                ICON_D,
            );
            paint_line_icon(cx.canvas, icon, ir, theme.accent());
            y += BADGE_D + GAP;
        }

        let title = self.title.get();
        if !title.is_empty() {
            let ts = Self::title_style();
            let o = cx.font.options(&ts);
            let run = cx.font.fonts().shape(&title, o.font, o.px);
            cx.draw_run(
                Point::new(b.x + (b.w - run.width) * 0.5, y),
                &run,
                theme.text_primary(),
            );
            y += run.line_height;
        }

        let desc = self.description.get();
        if !desc.is_empty() {
            if !title.is_empty() || self.icon.is_some() {
                y += 6.0;
            }
            let ds = Self::desc_style();
            let mut o = cx.font.options(&ds);
            o.max_width = inner_w.min(340.0);
            o.wrap = true;
            let layout = cx.font.fonts().layout(&desc, &o);
            for line in &layout.lines {
                cx.draw_run(
                    Point::new(b.x + (b.w - line.run.width) * 0.5, y),
                    &line.run,
                    theme.text_secondary(),
                );
                y += layout.line_height;
            }
        }

        paint_children(self.children.iter().map(|c| &**c), cx);
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        event_children(self.children.iter_mut().map(|c| &mut **c), event, cx)
    }

    fn accessibility(&self, node: &mut crate::access::AccessNode) {
        node.role = Some(crate::access::AccessRole::Group);
        node.label.clone_from(&self.title.get());
        node.description.clone_from(&self.description.get());
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let r2 = region.clone();
        alloc::vec![
            self.title
                .subscribe(move || region.borrow_mut().request_layout()),
            self.description
                .subscribe(move || r2.borrow_mut().request_layout()),
        ]
    }

    fn child_count(&self) -> usize {
        self.children.len()
    }

    fn child(&self, index: usize) -> Option<&dyn Node> {
        self.children.get(index).map(|c| &**c)
    }

    fn child_mut(&mut self, index: usize) -> Option<&mut dyn Node> {
        self.children.get_mut(index).map(|c| &mut **c)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::LIGHT_THEME;
    use crate::widgets::style::test_support::{paint_node, text_color};
    use crate::widgets::Button;

    #[test]
    fn empty_state_centers_icon_title_description_and_action() {
        let mut empty = EmptyState::new("No files yet")
            .description("Upload or create a document to begin.")
            .icon(LineIcon::Folder)
            .child(Button::new("New file"));
        let buf = paint_node(&mut empty, &LIGHT_THEME);
        assert!(text_color(&buf, "No files yet").is_some());
        assert!(text_color(&buf, "New file").is_some());
    }
}
