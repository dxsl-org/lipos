// SPDX-License-Identifier: MIT OR Apache-2.0
//! `ZoomPanArea` — zoomable, 2D-pannable viewport for images and rendered PDF
//! pages, with optional positioned-glyph [`SelectableText`] overlay.

extern crate alloc;
use alloc::{boxed::Box, rc::Rc, string::String, vec::Vec};
use core::cell::Cell;
use core::ops::Range;

use super::scrollbar::{self, ScrollAxis, ScrollbarAction, ScrollbarBar, ScrollbarDrag};
use crate::canvas::{Paint, Radii};
use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx, ScrollUnit};
use crate::layout::{Constraints, LayoutCx, Length, Point, Rect, Size};
use crate::node::{IntoNode, Node};
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;
use crate::value::Value;
use crate::widgets::text::SelectableText;

/// Minimum allowed zoom factor (`10%`).
pub const MIN_ZOOM: f32 = 0.10;
/// Maximum allowed zoom factor (`800%`).
pub const MAX_ZOOM: f32 = 8.00;
const BAR_W: f32 = 6.0;

/// How [`ZoomPanArea`] sizes its content relative to the viewport.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub enum ZoomMode {
    /// Fit content width to the viewport width.
    #[default]
    FitWidth,
    /// Fit the entire content inside the viewport while preserving aspect ratio.
    FitContain,
    /// Explicit zoom scale factor (`0.10..=8.00`, where `1.0` is `100%`).
    Scale(f32),
}

/// One positioned character box in unscaled content coordinates (e.g. a
/// `pdfium` character box on a PDF page).
#[derive(Clone, Debug, PartialEq)]
pub struct PositionedGlyph {
    /// Unicode character.
    pub ch: char,
    /// Bounding rectangle in unscaled content coordinates (`0..content_size`).
    pub rect: Rect,
}

/// Positioned-character text overlay enabling native [`SelectableText`]
/// hit-testing and copy over rasterized pages (such as PDF pages rendered via
/// `pdfium`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PositionedTextLayer {
    text: String,
    /// Byte offset of each glyph in `text`, paired with its unscaled rect.
    glyphs: Vec<(usize, Rect)>,
}

impl PositionedTextLayer {
    /// Build a selectable overlay from positioned characters in reading order.
    pub fn new(glyphs: Vec<PositionedGlyph>) -> Self {
        let mut text = String::with_capacity(glyphs.len());
        let mut out = Vec::with_capacity(glyphs.len());
        for g in glyphs {
            let start = text.len();
            text.push(g.ch);
            out.push((start, g.rect));
        }
        Self { text, glyphs: out }
    }

    /// Plain text concatenated in reading order.
    pub fn text(&self) -> &str {
        &self.text
    }

    fn clamp_boundary(&self, mut byte: usize) -> usize {
        byte = byte.min(self.text.len());
        while byte > 0 && !self.text.is_char_boundary(byte) {
            byte -= 1;
        }
        byte
    }
}

/// Zoomable and 2D-pannable container for high-resolution images and PDF pages.
///
/// - `Ctrl+Wheel` zooms (`10%–800%`) anchored around the pointer position and
///   updates `zoom_mode` to `ZoomMode::Scale(next)`.
/// - Plain `Wheel` scrolls vertically; `Shift+Wheel` or horizontal deltas
///   scroll horizontally.
/// - When [`text_layer`](Self::text_layer) is provided, `ZoomPanArea`
///   implements [`SelectableText`] mapped through the active zoom & pan so a
///   surrounding [`SelectableArea`](crate::widgets::SelectableArea) can select
///   and copy text directly over rendered PDF pages.
pub struct ZoomPanArea {
    content_size: Value<Size>,
    child: Box<dyn Node>,
    zoom_mode: Value<ZoomMode>,
    text_layer: Value<Option<PositionedTextLayer>>,
    on_zoom_changed: Option<Rc<dyn Fn(f32)>>,
    width: Length,
    height: Length,
    scroll: Cell<Point>,
    scrollbar_drag: Cell<Option<ScrollbarDrag>>,
    effective_scale: Cell<f32>,
    content_origin: Cell<Point>,
    bounds: Cell<Rect>,
    cached_layer: Option<PositionedTextLayer>,
}

impl ZoomPanArea {
    /// Create a zoom/pan viewport wrapping `child` whose natural unscaled size
    /// is `content_size`.
    pub fn new(content_size: impl Into<Value<Size>>, child: impl IntoNode) -> Self {
        Self {
            content_size: content_size.into(),
            child: child.into_node(),
            zoom_mode: Value::constant(ZoomMode::FitWidth),
            text_layer: Value::constant(None),
            on_zoom_changed: None,
            width: Length::Fill,
            height: Length::Fill,
            scroll: Cell::new(Point::ZERO),
            scrollbar_drag: Cell::new(None),
            effective_scale: Cell::new(1.0),
            content_origin: Cell::new(Point::ZERO),
            bounds: Cell::new(Rect::ZERO),
            cached_layer: None,
        }
    }

    /// Bind the zoom mode (`FitWidth`, `FitContain`, or `Scale(f32)`).
    pub fn zoom_mode(mut self, mode: impl Into<Value<ZoomMode>>) -> Self {
        self.zoom_mode = mode.into();
        self
    }

    /// Attach an optional positioned-glyph text layer for PDF text selection.
    pub fn text_layer(mut self, layer: impl Into<Value<Option<PositionedTextLayer>>>) -> Self {
        self.text_layer = layer.into();
        self.cached_layer = self.text_layer.get().clone();
        self
    }

    /// Fired with the new effective scale whenever the user zooms via
    /// `Ctrl+Wheel`.
    pub fn on_zoom_changed(mut self, f: impl Fn(f32) + 'static) -> Self {
        self.on_zoom_changed = Some(Rc::new(f));
        self
    }

    /// Width of the viewport (default: [`Length::Fill`]).
    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    /// Height of the viewport (default: [`Length::Fill`]).
    pub fn height(mut self, height: impl Into<Length>) -> Self {
        self.height = height.into();
        self
    }

    /// Current computed zoom factor (`0.10..=8.00`).
    pub fn current_scale(&self) -> f32 {
        self.effective_scale.get()
    }

    fn compute_scale(&self, viewport: Size, content: Size) -> f32 {
        let cw = content.w.max(1.0);
        let ch = content.h.max(1.0);
        let raw = match *self.zoom_mode.get() {
            ZoomMode::FitWidth => viewport.w / cw,
            ZoomMode::FitContain => (viewport.w / cw).min(viewport.h / ch),
            ZoomMode::Scale(s) => s,
        };
        if raw.is_finite() {
            raw.clamp(MIN_ZOOM, MAX_ZOOM)
        } else {
            1.0
        }
    }

    fn scaled_size(&self) -> Size {
        let c = *self.content_size.get();
        let s = self.effective_scale.get();
        Size::new((c.w * s).max(1.0), (c.h * s).max(1.0))
    }

    fn max_scroll(&self) -> Point {
        let b = self.bounds.get();
        let ss = self.scaled_size();
        Point::new((ss.w - b.w).max(0.0), (ss.h - b.h).max(0.0))
    }

    fn map_content_rect(&self, r: Rect) -> Rect {
        let o = self.content_origin.get();
        let s = self.effective_scale.get();
        Rect::new(o.x + r.x * s, o.y + r.y * s, r.w * s, r.h * s)
    }

    fn to_content_point(&self, p: Point) -> Point {
        let o = self.content_origin.get();
        let s = self.effective_scale.get().max(MIN_ZOOM);
        Point::new((p.x - o.x) / s, (p.y - o.y) / s)
    }

    fn v_scrollbar(&self) -> Option<ScrollbarBar> {
        let b = self.bounds.get();
        let max_s = self.max_scroll();
        if max_s.y <= 0.0 {
            return None;
        }
        let ss = self.scaled_size();
        let hit_h = if max_s.x > 0.0 {
            (b.h - BAR_W).max(0.0)
        } else {
            b.h
        };
        ScrollbarBar::vertical(
            b.y,
            b.h,
            ss.h,
            20.0,
            self.scroll.get().y,
            ScrollbarBar::right_hit(b, b.y, hit_h, BAR_W),
        )
    }

    fn h_scrollbar(&self) -> Option<ScrollbarBar> {
        let b = self.bounds.get();
        let max_s = self.max_scroll();
        if max_s.x <= 0.0 {
            return None;
        }
        let ss = self.scaled_size();
        let hit_w = if max_s.y > 0.0 {
            (b.w - BAR_W).max(0.0)
        } else {
            b.w
        };
        ScrollbarBar::horizontal(
            b.x,
            b.w,
            ss.w,
            20.0,
            self.scroll.get().x,
            ScrollbarBar::bottom_hit(b, b.x, hit_w, BAR_W),
        )
    }
}

impl Node for ZoomPanArea {
    fn layout(&mut self, constraints: Constraints, cx: &mut LayoutCx<'_>) -> Size {
        self.cached_layer = self.text_layer.get().clone();
        let w = self.width.resolve(constraints.max.w, 400.0);
        let h = self.height.resolve(constraints.max.h, 300.0);
        let size = constraints.constrain(Size::new(w, h));
        let b = Rect::from_origin_size(constraints.origin, size);
        self.bounds.set(b);

        let content = *self.content_size.get();
        let scale = self.compute_scale(size, content);
        self.effective_scale.set(scale);
        let ss = Size::new((content.w * scale).max(1.0), (content.h * scale).max(1.0));
        let max_s = Point::new((ss.w - b.w).max(0.0), (ss.h - b.h).max(0.0));
        let cur = self.scroll.get();
        let clamped = Point::new(cur.x.clamp(0.0, max_s.x), cur.y.clamp(0.0, max_s.y));
        self.scroll.set(clamped);

        // Center content when smaller than viewport; otherwise offset by scroll.
        let ox = if ss.w < b.w {
            b.x + (b.w - ss.w) * 0.5
        } else {
            b.x - clamped.x
        };
        let oy = if ss.h < b.h {
            b.y + (b.h - ss.h) * 0.5
        } else {
            b.y - clamped.y
        };
        self.content_origin.set(Point::new(ox, oy));
        let mut cc = Constraints::new(Point::new(ox, oy), ss);
        cc.min = ss;
        self.child.layout(cc, cx);
        size
    }

    fn bounds(&self) -> Rect {
        self.bounds.get()
    }

    fn translate(&mut self, d: Point) -> bool {
        self.bounds.set(self.bounds.get().offset(d.x, d.y));
        self.content_origin.set(Point::new(
            self.content_origin.get().x + d.x,
            self.content_origin.get().y + d.y,
        ));
        self.child.translate(d)
    }

    fn selectable_text(&self) -> Option<&dyn SelectableText> {
        self.cached_layer
            .as_ref()
            .map(|_| self as &dyn SelectableText)
    }

    fn scroll_by(&mut self, delta: Point, cx: &EventCx<'_>) -> bool {
        let max_s = self.max_scroll();
        let cur = self.scroll.get();
        let next = Point::new(
            (cur.x - delta.x).clamp(0.0, max_s.x),
            (cur.y - delta.y).clamp(0.0, max_s.y),
        );
        if (next.x - cur.x).abs() < 0.01 && (next.y - cur.y).abs() < 0.01 {
            return false;
        }
        self.scroll.set(next);
        cx.relayout();
        true
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let b = self.bounds.get();
        let theme = cx.theme;
        cx.canvas.push_clip(b, Radii::ZERO);
        self.child.paint(cx);

        // Subtle scrollbars when zoomed content overflows viewport.
        let dragging = self.scrollbar_drag.get();
        if let Some(v) = self.v_scrollbar() {
            let alpha = if dragging.is_some_and(|d| d.axis == ScrollAxis::Vertical) {
                190
            } else {
                110
            };
            cx.canvas.fill_round_rect(
                Rect::new(b.x + b.w - BAR_W, v.thumb_start, BAR_W - 1.0, v.thumb_len),
                Radii::all(BAR_W * 0.5),
                &Paint::from(theme.text_secondary().with_alpha(alpha)),
            );
        }
        if let Some(h) = self.h_scrollbar() {
            let alpha = if dragging.is_some_and(|d| d.axis == ScrollAxis::Horizontal) {
                190
            } else {
                110
            };
            cx.canvas.fill_round_rect(
                Rect::new(h.thumb_start, b.y + b.h - BAR_W, h.thumb_len, BAR_W - 1.0),
                Radii::all(BAR_W * 0.5),
                &Paint::from(theme.text_secondary().with_alpha(alpha)),
            );
        }
        cx.canvas.pop_clip();
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        let b = self.bounds.get();
        if matches!(event, Event::Blur) && self.scrollbar_drag.take().is_some() {
            cx.repaint(b);
        }
        match scrollbar::handle_event(
            &self.scrollbar_drag,
            self.v_scrollbar(),
            self.h_scrollbar(),
            event,
            cx,
        ) {
            ScrollbarAction::ScrollTo {
                axis,
                offset,
                drag_changed,
            } => {
                let cur = self.scroll.get();
                let delta = match axis {
                    ScrollAxis::Vertical => Point::new(0.0, cur.y - offset),
                    ScrollAxis::Horizontal => Point::new(cur.x - offset, 0.0),
                };
                if !self.scroll_by(delta, cx) && drag_changed {
                    cx.repaint(b);
                }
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
        if let Event::Scroll {
            pos,
            delta_x,
            delta_y,
            unit,
        } = *event
        {
            if b.contains(pos) {
                let mods = cx.modifiers();
                if mods.ctrl || mods.logo {
                    let notches = match unit {
                        ScrollUnit::Lines => delta_y,
                        ScrollUnit::Pixels => delta_y / 60.0,
                    };
                    if notches.abs() > 0.001 {
                        let old_scale = self.effective_scale.get();
                        let factor = if notches > 0.0 {
                            1.0 + (notches * 0.12).min(0.5)
                        } else {
                            1.0 / (1.0 + (-notches * 0.12).min(0.5))
                        };
                        let next_scale = (old_scale * factor).clamp(MIN_ZOOM, MAX_ZOOM);
                        if (next_scale - old_scale).abs() > 0.0005 {
                            // Keep the content point under the pointer anchored.
                            let content_pt = self.to_content_point(pos);
                            self.effective_scale.set(next_scale);
                            let new_scroll = Point::new(
                                content_pt.x * next_scale - (pos.x - b.x),
                                content_pt.y * next_scale - (pos.y - b.y),
                            );
                            let max_s = self.max_scroll();
                            self.scroll.set(Point::new(
                                new_scroll.x.clamp(0.0, max_s.x),
                                new_scroll.y.clamp(0.0, max_s.y),
                            ));
                            self.zoom_mode.set(ZoomMode::Scale(next_scale));
                            if let Some(cb) = &self.on_zoom_changed {
                                cb(next_scale);
                            }
                            cx.relayout();
                            return true;
                        }
                    }
                    return true;
                }
                let (mut dx, mut dy) = match unit {
                    ScrollUnit::Lines => (delta_x * 32.0, delta_y * 32.0),
                    ScrollUnit::Pixels => (delta_x, delta_y),
                };
                if mods.shift && dx == 0.0 {
                    dx = dy;
                    dy = 0.0;
                }
                if self.scroll_by(Point::new(dx, dy), cx) {
                    return true;
                }
            }
        }
        self.child.event(event, cx)
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let r1 = region.clone();
        let r2 = region.clone();
        alloc::vec![
            self.content_size
                .subscribe(move || r1.borrow_mut().request_layout()),
            self.zoom_mode
                .subscribe(move || r2.borrow_mut().request_layout()),
            self.text_layer
                .subscribe(move || region.borrow_mut().request_layout()),
        ]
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

impl SelectableText for ZoomPanArea {
    fn text_len(&self) -> usize {
        self.cached_layer.as_ref().map_or(0, |l| l.text.len())
    }

    fn text_bounds(&self) -> Rect {
        self.bounds.get()
    }

    fn hit(&self, p: Point) -> usize {
        let Some(layer) = &self.cached_layer else {
            return 0;
        };
        if layer.glyphs.is_empty() {
            return 0;
        }
        let cp = self.to_content_point(p);
        let mut best_dist = f32::INFINITY;
        let mut best_pos = 0usize;
        for (byte, rect) in &layer.glyphs {
            let cx = rect.x + rect.w * 0.5;
            let cy = rect.y + rect.h * 0.5;
            let dx = cp.x - cx;
            let dy = (cp.y - cy) * 2.0; // bias toward same line
            let d2 = dx * dx + dy * dy;
            if d2 < best_dist {
                best_dist = d2;
                best_pos = if cp.x >= cx {
                    layer.text[*byte..]
                        .chars()
                        .next()
                        .map_or(layer.text.len(), |c| *byte + c.len_utf8())
                } else {
                    *byte
                };
            }
        }
        best_pos
    }

    fn selection_rects(&self, range: Range<usize>, out: &mut Vec<Rect>) {
        let Some(layer) = &self.cached_layer else {
            return;
        };
        let a = layer.clamp_boundary(range.start);
        let z = layer.clamp_boundary(range.end);
        if a >= z {
            return;
        }
        let b = self.bounds.get();
        for (byte, rect) in &layer.glyphs {
            if *byte >= a && *byte < z {
                if let Some(clipped) = self.map_content_rect(*rect).intersect(&b) {
                    out.push(clipped);
                }
            }
        }
    }

    fn text_in(&self, range: Range<usize>) -> String {
        let Some(layer) = &self.cached_layer else {
            return String::new();
        };
        let a = layer.clamp_boundary(range.start);
        let z = layer.clamp_boundary(range.end);
        if a >= z {
            String::new()
        } else {
            String::from(&layer.text[a..z])
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::{KeyCode, Modifiers};
    use crate::signal::Signal;
    use crate::testing::Harness;
    use crate::widgets::{SelectableArea, Space};

    #[test]
    fn zoom_pan_area_fits_width_zooms_with_ctrl_wheel_and_selects_pdf_text() {
        let mode = Signal::new(ZoomMode::FitWidth);
        let glyphs: Vec<PositionedGlyph> = "Hello PDF"
            .chars()
            .enumerate()
            .map(|(i, ch)| PositionedGlyph {
                ch,
                rect: Rect::new(10.0 + i as f32 * 10.0, 20.0, 10.0, 14.0),
            })
            .collect();
        let zoomed = Rc::new(Cell::new(0.0f32));
        let z = zoomed.clone();
        let area = ZoomPanArea::new(Size::new(200.0, 400.0), Space::new(200.0, 400.0))
            .zoom_mode(&mode)
            .text_layer(Some(PositionedTextLayer::new(glyphs)))
            .on_zoom_changed(move |s| z.set(s));

        let mut h = Harness::new(SelectableArea::new(area), (400, 300));
        h.frame();

        // Ctrl+Wheel zooms in from FitWidth (400/200 = 2.0) to > 2.0.
        h.app().tick(&[
            Event::ModifiersChanged(Modifiers::new(false, true, false, false)),
            Event::Scroll {
                pos: Point::new(100.0, 100.0),
                delta_x: 0.0,
                delta_y: 2.0,
                unit: ScrollUnit::Lines,
            },
            Event::ModifiersChanged(Modifiers::NONE),
        ]);
        h.frame();
        assert!(
            zoomed.get() > 2.0,
            "expected scale > 2.0, got {}",
            zoomed.get()
        );

        // Select All + Copy extracts the positioned PDF text layer.
        h.click(50.0, 50.0);
        h.press_with(
            KeyCode::Char('a'),
            Modifiers::new(false, true, false, false),
        );
        h.press_with(
            KeyCode::Char('c'),
            Modifiers::new(false, true, false, false),
        );
        assert_eq!(h.app().platform_clipboard().as_deref(), Some("Hello PDF"));
    }
}
