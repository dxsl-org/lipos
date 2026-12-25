// SPDX-License-Identifier: MIT OR Apache-2.0
//! Tag — an interactive, selectable, optionally closable chip.

extern crate alloc;
use alloc::{boxed::Box, string::String, vec::Vec};
use core::cell::Cell;

use crate::canvas::Paint;
use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx, KeyCode, MouseButton};
use crate::layout::{Constraints, Point, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;
use crate::text::TextStyle;
use crate::value::Value;
use crate::widgets::badge::BadgeKind;
use crate::widgets::icon_draw::paint_close_x;
use crate::widgets::style;

const PAD_X: f32 = 8.0;
const PAD_Y: f32 = 3.0;
const CLOSE_SIZE: f32 = 16.0;
const CLOSE_GAP: f32 = 4.0;

/// Interactive label chip that can be selected, clicked, or dismissed.
pub struct Tag {
    focus: Option<crate::FocusHandle>,
    text: Value<String>,
    kind: BadgeKind,
    selected: Value<bool>,
    closable: bool,
    on_click: Option<Box<dyn Fn()>>,
    on_close: Option<Box<dyn Fn()>>,
    hovered: bool,
    close_hovered: bool,
    bounds: Cell<Rect>,
}

impl Tag {
    /// A tag showing `text`.
    pub fn new(text: impl Into<Value<String>>) -> Self {
        Self {
            focus: None,
            text: text.into(),
            kind: BadgeKind::Neutral,
            selected: Value::constant(false),
            closable: false,
            on_click: None,
            on_close: None,
            hovered: false,
            close_hovered: false,
            bounds: Cell::new(Rect::ZERO),
        }
    }

    /// Semantic colour tone (default: [`BadgeKind::Neutral`]).
    pub fn kind(mut self, kind: BadgeKind) -> Self {
        self.kind = kind;
        self
    }

    /// Whether the tag is currently selected.
    pub fn selected(mut self, selected: impl Into<Value<bool>>) -> Self {
        self.selected = selected.into();
        self
    }

    /// Show a trailing `×` close button that fires [`on_closed`](Self::on_closed).
    pub fn closable(mut self) -> Self {
        self.closable = true;
        self
    }

    /// Callback fired when the tag body is clicked or activated.
    pub fn on_clicked(mut self, f: impl Fn() + 'static) -> Self {
        self.on_click = Some(Box::new(f));
        self
    }

    /// Callback fired when the close mark is clicked (or Delete/Backspace pressed).
    pub fn on_closed(mut self, f: impl Fn() + 'static) -> Self {
        self.on_close = Some(Box::new(f));
        self
    }

    /// Let `handle.focus()` give this tag the keyboard focus.
    pub fn focus_handle(mut self, handle: &crate::FocusHandle) -> Self {
        self.focus = Some(handle.clone());
        self
    }

    fn text_style() -> TextStyle {
        TextStyle {
            size: Some(13.0),
            ..TextStyle::default()
        }
    }

    fn close_rect(&self) -> Option<Rect> {
        if !self.closable {
            return None;
        }
        let b = self.bounds.get();
        Some(Rect::new(
            b.x + b.w - PAD_X * 0.5 - CLOSE_SIZE,
            b.y + (b.h - CLOSE_SIZE) * 0.5,
            CLOSE_SIZE,
            CLOSE_SIZE,
        ))
    }
}

impl Node for Tag {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let ts = Self::text_style();
        let o = cx.font.options(&ts);
        let fonts = cx.font.fonts();
        let run = fonts.shape(&self.text.get(), o.font, o.px);
        let close_w = if self.closable {
            CLOSE_GAP + CLOSE_SIZE
        } else {
            0.0
        };
        let desired = Size::new(
            PAD_X * 2.0 + run.width + close_w,
            (run.line_height + PAD_Y * 2.0).max(24.0),
        );
        let size = constraints.constrain(desired);
        self.bounds
            .set(Rect::from_origin_size(constraints.origin, size));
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
        let b = self.bounds.get();
        let theme = cx.theme;
        let shape = theme.shape();
        let radii = shape.control();
        let selected = *self.selected.get();
        let tone = self.kind.color(theme);

        let (bg, border, fg) = if selected {
            let fill = if self.kind == BadgeKind::Neutral {
                theme.accent()
            } else {
                tone
            };
            let bg = if self.hovered {
                style::tint(theme, fill, theme.state_layer().hover)
            } else {
                fill
            };
            (bg, fill, style::text_on(theme, fill))
        } else if self.kind == BadgeKind::Neutral {
            let bg = if self.hovered {
                theme.button_hovered()
            } else {
                theme.button_normal()
            };
            (bg, theme.border(), theme.text_primary())
        } else {
            let base = crate::canvas::Color::blend_over(tone.with_alpha(38), theme.surface());
            let bg = if self.hovered {
                style::tint(theme, base, theme.state_layer().hover)
            } else {
                base
            };
            (bg, tone.with_alpha(150), theme.text_primary())
        };

        cx.canvas.fill_round_rect(b, radii, &Paint::from(bg));
        cx.canvas
            .stroke_round_rect(b, radii, 1.0, &Paint::from(border));

        let ts = Self::text_style();
        let o = cx.font.options(&ts);
        let run = cx.font.fonts().shape(&self.text.get(), o.font, o.px);
        let ty = b.y + (b.h - run.line_height) * 0.5;
        cx.draw_run(Point::new(b.x + PAD_X, ty), &run, fg);

        if let Some(cr) = self.close_rect() {
            if self.close_hovered {
                cx.canvas.fill_round_rect(
                    cr,
                    crate::canvas::Radii::all(cr.h * 0.5),
                    &Paint::from(fg.with_alpha(40)),
                );
            }
            paint_close_x(cx.canvas, cr, fg);
        }
    }

    fn is_focusable(&self) -> bool {
        true
    }

    fn take_focus_request(&mut self) -> bool {
        self.focus.as_ref().is_some_and(crate::FocusHandle::take)
    }

    fn accessibility(&self, node: &mut crate::access::AccessNode) {
        node.role = Some(crate::access::AccessRole::Button);
        node.label.clone_from(&self.text.get());
        node.selected = Some(*self.selected.get());
        node.clickable = true;
    }

    fn activate(&mut self, _cx: &EventCx<'_>) -> bool {
        if let Some(cb) = &self.on_click {
            cb();
        }
        true
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        let b = self.bounds.get();
        let before = (self.hovered, self.close_hovered);
        let consumed = match event {
            Event::MouseMove { pos } => {
                self.hovered = b.contains(*pos);
                self.close_hovered = self.close_rect().is_some_and(|r| r.contains(*pos));
                false
            }
            Event::MousePress {
                pos,
                button: MouseButton::Left,
            }
            | Event::TouchBegin { pos, .. }
                if b.contains(*pos) =>
            {
                if self.close_rect().is_some_and(|r| r.contains(*pos)) {
                    if let Some(cb) = &self.on_close {
                        cb();
                    }
                } else if let Some(cb) = &self.on_click {
                    cb();
                }
                true
            }
            Event::KeyPress {
                key: KeyCode::Backspace | KeyCode::Delete,
                ..
            } if self.closable => {
                if let Some(cb) = &self.on_close {
                    cb();
                }
                true
            }
            Event::KeyPress {
                key: KeyCode::Space | KeyCode::Enter,
                ..
            } => {
                if let Some(cb) = &self.on_click {
                    cb();
                }
                true
            }
            Event::Blur => {
                self.hovered = false;
                self.close_hovered = false;
                false
            }
            _ => false,
        };
        if before != (self.hovered, self.close_hovered) {
            cx.repaint(b);
        }
        consumed
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let mut handles = self
            .focus
            .as_ref()
            .map_or_else(Vec::new, |f| f.watch(&region));
        let b = self.bounds.get();
        let r2 = region.clone();
        handles.push(
            self.text
                .subscribe(move || region.borrow_mut().request_layout()),
        );
        handles.push(self.selected.subscribe(move || r2.borrow_mut().mark(b)));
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
    fn tag_distinguishes_body_click_and_close_click() {
        let clicked = Rc::new(Cell::new(0));
        let closed = Rc::new(Cell::new(0));
        let c1 = clicked.clone();
        let c2 = closed.clone();
        let mut tag = Tag::new("rust")
            .closable()
            .on_clicked(move || c1.set(c1.get() + 1))
            .on_closed(move || c2.set(c2.get() + 1));
        paint_node(&mut tag, &LIGHT_THEME);
        let b = tag.bounds();
        let cr = tag.close_rect().unwrap();
        assert!(send(
            &mut tag,
            &Event::MousePress {
                pos: Point::new(b.x + 6.0, b.y + b.h * 0.5),
                button: MouseButton::Left,
            }
        ));
        assert_eq!((clicked.get(), closed.get()), (1, 0));

        assert!(send(
            &mut tag,
            &Event::MousePress {
                pos: Point::new(cr.x + cr.w * 0.5, cr.y + cr.h * 0.5),
                button: MouseButton::Left,
            }
        ));
        assert_eq!((clicked.get(), closed.get()), (1, 1));
    }
}
