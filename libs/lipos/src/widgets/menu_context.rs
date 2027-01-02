// SPDX-License-Identifier: MIT OR Apache-2.0
//! `ContextMenuArea` — opens a menu where its child is right-clicked.

extern crate alloc;
use alloc::{boxed::Box, rc::Rc};
use core::cell::Cell;

use super::popup::MenuPopup;
use super::Menu;
use crate::event::{Event, EventCx, KeyCode, MouseButton};
use crate::layout::{Constraints, Point, Rect, Size};
use crate::node::{IntoNode, Node};
use crate::popup::Placement;
use crate::render_ctx::RenderCtx;

type MenuBuilder = Rc<dyn Fn(Point) -> Option<Menu>>;

enum MenuSource {
    Static(Rc<Menu>),
    Dynamic(MenuBuilder),
}

/// Wraps `child` and opens a menu at the pointer on a right click over it, or
/// at the child's top-left corner on `Shift+F10` / `ContextMenu` while the
/// focus is inside it. The menu takes the keys while open.
pub struct ContextMenuArea {
    child: Box<dyn Node>,
    source: MenuSource,
    pressed: Cell<bool>,
}

impl ContextMenuArea {
    /// `child` with a fixed `menu` as its context menu.
    pub fn new(child: impl IntoNode, menu: Menu) -> Self {
        Self {
            child: child.into_node(),
            source: MenuSource::Static(Rc::new(menu)),
            pressed: Cell::new(false),
        }
    }

    /// `child` with a context menu built lazily at the click point; returning
    /// `None` suppresses opening the menu.
    pub fn dynamic(child: impl IntoNode, build: impl Fn(Point) -> Option<Menu> + 'static) -> Self {
        Self {
            child: child.into_node(),
            source: MenuSource::Dynamic(Rc::new(build)),
            pressed: Cell::new(false),
        }
    }

    fn open(&self, at: Point, cx: &EventCx<'_>) -> bool {
        let menu = match &self.source {
            MenuSource::Static(m) => m.clone(),
            MenuSource::Dynamic(build) => match build(at) {
                Some(m) => Rc::new(m),
                None => return false,
            },
        };
        let popup = MenuPopup::new(menu, 0, None);
        cx.push_menu_at(Rect::ZERO, Placement::At(at), popup);
        true
    }
}

impl Node for ContextMenuArea {
    fn layout(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        self.child.layout(constraints, cx)
    }

    fn measure(&mut self, constraints: Constraints, cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        self.child.measure(constraints, cx)
    }

    fn bounds(&self) -> Rect {
        self.child.bounds()
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        self.child.paint(cx);
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        match event {
            Event::MousePress {
                pos,
                button: MouseButton::Right,
            } => {
                if self.child.event(event, cx) {
                    self.pressed.set(false);
                    return true;
                }
                if self.child.bounds().contains(*pos) {
                    self.pressed.set(true);
                    return true;
                }
                false
            }
            Event::MouseRelease {
                pos,
                button: MouseButton::Right,
            } => {
                if self.pressed.replace(false) {
                    self.child.bounds().contains(*pos) && self.open(*pos, cx)
                } else {
                    self.child.event(event, cx)
                }
            }
            Event::Blur => {
                self.pressed.set(false);
                self.child.event(event, cx)
            }
            _ => self.child.event(event, cx),
        }
    }

    fn unhandled_key(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        match event {
            Event::KeyPress {
                key: KeyCode::F(10),
                modifiers,
            } if modifiers.shift => {
                let b = self.child.bounds();
                self.open(Point::new(b.x, b.y), cx)
            }
            Event::KeyPress {
                key: KeyCode::ContextMenu,
                ..
            } => {
                let b = self.child.bounds();
                self.open(Point::new(b.x, b.y), cx)
            }
            _ => false,
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::popup::{place, Placement};
    use crate::testing::Harness;
    use crate::widgets::{MenuItem, Space};
    use alloc::rc::Rc;

    #[test]
    fn dynamic_context_menu_suppresses_when_none_and_runs_destructive_item() {
        let ran = Rc::new(Cell::new(0u32));
        let r = ran.clone();
        let area = ContextMenuArea::dynamic(Space::new(200.0, 100.0), move |pos| {
            if pos.x < 50.0 {
                return None;
            }
            let r = r.clone();
            Some(
                Menu::new("Actions").item(
                    MenuItem::new("Delete")
                        .hint("permanent")
                        .destructive(true)
                        .on_activated(move || r.set(r.get() + 1)),
                ),
            )
        });
        let mut h = Harness::new(area, (200, 100));
        h.frame();
        // Right-click on left side (x < 50): returns None, opens nothing.
        h.app().tick(&[
            Event::MousePress {
                pos: Point::new(20.0, 20.0),
                button: MouseButton::Right,
            },
            Event::MouseRelease {
                pos: Point::new(20.0, 20.0),
                button: MouseButton::Right,
            },
        ]);
        h.press(KeyCode::Down);
        h.press(KeyCode::Enter);
        assert_eq!(ran.get(), 0);

        // Right-click on right side (x >= 50): opens dynamic menu and executes item.
        h.app().tick(&[
            Event::MousePress {
                pos: Point::new(100.0, 20.0),
                button: MouseButton::Right,
            },
            Event::MouseRelease {
                pos: Point::new(100.0, 20.0),
                button: MouseButton::Right,
            },
        ]);
        h.frame();
        h.press(KeyCode::Down);
        h.press(KeyCode::Enter);
        assert_eq!(ran.get(), 1);
    }

    #[test]
    fn below_end_and_above_end_align_right_edges_and_flip_vertically() {
        let anchor = Rect::new(200.0, 300.0, 80.0, 30.0);
        let size = Size::new(120.0, 100.0);
        let win = Size::new(400.0, 360.0);
        let above_end = place(anchor, size, win, Placement::AboveEnd);
        assert_eq!(above_end, Point::new(160.0, 200.0));
        // BelowEnd flips above when not enough room below y=330 in 360px window.
        let below_end = place(anchor, size, win, Placement::BelowEnd);
        assert_eq!(below_end, Point::new(160.0, 200.0));
    }
}
