// SPDX-License-Identifier: MIT OR Apache-2.0
//! Drop-down selector widget.
//!
//! Renders a labelled trigger button showing the selected value. When clicked,
//! a `DropdownPopup` is pushed as a popup overlay (`EventCx::push_popup`).
//! The popup lays out below (or above, if there is no room) the trigger button
//! and dismisses itself on item selection or outside click.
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

use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx, MouseButton};
use crate::layout::{Constraints, Length, Point, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::{Signal, SubscriptionHandle};
use crate::value::Value;

type OnSelect = Rc<dyn Fn(&str)>;

/// Inset of popup row highlights from the panel edge.
const ROW_INSET: f32 = 2.0;

// ─── Dropdown ────────────────────────────────────────────────────────────────

/// Trigger widget for a drop-down selector.
///
/// Lays out as a fixed-height bar that shows the selected value and a
/// down-arrow indicator. A click pushes `DropdownPopup` as an overlay.
pub struct Dropdown {
    selected: Value<String>,
    items: Value<Vec<String>>,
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

    /// Create a drop-down with the given `selected` value and item list.
    pub fn new(selected: impl Into<Value<String>>, items: impl Into<Value<Vec<String>>>) -> Self {
        Self {
            selected: selected.into(),
            items: items.into(),
            on_select: None,
            bounds: Cell::new(Rect::ZERO),
            width: Length::Fixed(200.0),
            hovered: false,
        }
    }

    /// Called with each item the user picks from the drop-down popup.
    pub fn on_selected(mut self, f: impl Fn(&str) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }

    /// Open the popup under (or above) the trigger's current bounds.
    fn open_popup(&self, cx: &EventCx<'_>) {
        cx.push_popup(DropdownPopup::new(
            self.items.get().clone(),
            Signal::clone(&self.selected),
            self.bounds.get(),
            self.on_select.clone(),
        ));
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

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let b = self.bounds.get();
        let theme = cx.theme;
        let color = theme.look().dropdown(cx, b, self.hovered);
        let text = self.selected.get();
        let y = b.y + (b.h - cx.line_height()) * 0.5;
        let pad = theme.metrics().field_pad_x.max(8.0);
        cx.draw_text(Point::new(b.x + pad, y), &text, color);
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        match event {
            // Hover never consumes: siblings must see the pointer leave them.
            Event::MouseMove { pos } => {
                let was = self.hovered;
                self.hovered = self.bounds.get().contains(*pos);
                if was != self.hovered {
                    cx.repaint(self.bounds.get());
                }
                false
            }
            Event::MousePress {
                pos,
                button: MouseButton::Left,
            } if self.bounds.get().contains(*pos) => {
                self.open_popup(cx);
                true
            }
            _ => false,
        }
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let b = self.bounds.get();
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

/// Popup list rendered as a non-blocking overlay below (or above) the trigger.
///
/// Selecting an item updates the `selected` signal and closes the popup; so
/// does a press outside it.
struct DropdownPopup {
    items: Vec<String>,
    selected: Signal<String>,
    on_select: Option<OnSelect>,
    anchor: Rect,
    bounds: Cell<Rect>,
    hovered: Option<usize>,
    item_height: f32,
}

impl DropdownPopup {
    fn new(
        items: Vec<String>,
        selected: Signal<String>,
        anchor: Rect,
        on_select: Option<OnSelect>,
    ) -> Self {
        Self {
            items,
            selected,
            on_select,
            anchor,
            bounds: Cell::new(Rect::ZERO),
            hovered: None,
            item_height: crate::theme::Metrics::DEFAULT.menu_row_height,
        }
    }

    /// Maximum popup height before clipping.
    const MAX_H: f32 = 200.0;
}

impl Node for DropdownPopup {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let m = cx.theme.metrics();
        self.item_height = m
            .menu_row_height
            .max(cx.font.line_height() + m.field_pad_y * 2.0);
        let item_h = self.item_height;
        let w = self.anchor.w;
        let h = (self.items.len() as f32 * item_h).min(Self::MAX_H);
        let size = Size::new(w, h);
        let at = crate::popup::place(
            self.anchor,
            size,
            constraints.max,
            crate::popup::Placement::Below,
        );
        self.bounds.set(Rect::from_origin_size(at, size));
        Size::new(w, h)
    }

    fn bounds(&self) -> Rect {
        self.bounds.get()
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let b = self.bounds.get();
        let item_h = self.item_height;
        let current = self.selected.get();
        let look = cx.theme.look();
        look.popup(cx, b);

        for (i, item) in self.items.iter().enumerate() {
            let iy = b.y + i as f32 * item_h;
            // Highlights sit 2 px inside the panel so they clear its rounded corners.
            let row = Rect {
                x: b.x + ROW_INSET,
                y: iy + ROW_INSET,
                w: b.w - ROW_INSET * 2.0,
                h: item_h - ROW_INSET * 2.0,
            };
            let selected = item.as_str() == current.as_str();
            let fg = look.popup_row(cx, row, self.hovered == Some(i), selected);
            let text_y = iy + (item_h - cx.line_height()) * 0.5;
            cx.draw_text(Point::new(b.x + 8.0, text_y), item, fg);
        }
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        let item_h = self.item_height;
        let b = self.bounds.get();

        match event {
            Event::MouseMove { pos } => {
                let was = self.hovered;
                if b.contains(*pos) {
                    let idx = ((pos.y - b.y) / item_h) as usize;
                    self.hovered = if idx < self.items.len() {
                        Some(idx)
                    } else {
                        None
                    };
                } else {
                    self.hovered = None;
                }
                if was != self.hovered {
                    cx.repaint(b);
                }
                // Don't consume: non-blocking so root still sees moves.
                false
            }
            Event::MousePress {
                pos,
                button: MouseButton::Left,
            } if b.contains(*pos) => {
                true // inside popup — consume to prevent root from acting
            }
            Event::MouseRelease {
                pos,
                button: MouseButton::Left,
            } if b.contains(*pos) => {
                let idx = ((pos.y - b.y) / item_h) as usize;
                if idx < self.items.len() {
                    let chosen = self.items[idx].clone();
                    if *self.selected.get() != chosen {
                        self.selected.set(chosen.clone());
                        if let Some(cb) = &self.on_select {
                            cb(&chosen);
                        }
                    }
                }
                cx.pop_overlay();
                true
            }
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

    use super::{Dropdown, DropdownPopup};
    use alloc::string::String;

    use crate::event::Event;
    use crate::layout::{Point, Rect};
    use crate::node::send;
    use crate::signal::Signal;
    use crate::theme::{Theme, DARK_THEME, LIGHT_THEME};
    use crate::widgets::style::test_support::{fills, paint_node, strokes, text_color};

    fn items() -> alloc::vec::Vec<String> {
        alloc::vec!["One".into(), "Two".into(), "Three".into()]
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
                items(),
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
}
