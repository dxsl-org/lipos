// SPDX-License-Identifier: MIT OR Apache-2.0
//! Drawing — free drawing that still lives in the widget tree.
//!
//! The app's paint callback draws into the canvas's bounds (clipped to them)
//! with the theme and fonts at hand; layout, event routing and partial repaint
//! work as for any other widget.

extern crate alloc;
use crate::canvas::Radii;
use alloc::{boxed::Box, vec::Vec};

use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx};
use crate::layout::{Constraints, Length, Rect, Size};
use crate::node::Node;
use crate::platform::{TextInputConfig, TextInputKind};
use crate::render_ctx::RenderCtx;
use crate::signal::{Signal, SubscriptionHandle};
use crate::value::Value;
use crate::FocusHandle;

type Paint = Box<dyn Fn(&mut RenderCtx<'_>, Rect)>;
type Handler = Box<dyn FnMut(&Event, Rect, &EventCx<'_>) -> bool>;
/// Subscribes a repaint callback to one signal the drawing reads.
type Trigger = Box<dyn Fn(Box<dyn Fn()>) -> SubscriptionHandle>;
type ResizeHandler = Box<dyn Fn(Size)>;

/// Widget whose content is painted by an app callback into its bounds.
///
/// Supports optional focus, IME delivery (`ime_area`), pointer capture during
/// active drags, and layout resize notifications (`on_resized`) for
/// interactive canvases such as remote browser viewports and voice meters.
pub struct Drawing {
    paint: Paint,
    on_event: Option<Handler>,
    on_resized: Option<ResizeHandler>,
    triggers: Vec<Trigger>,
    width: Length,
    height: Length,
    bounds: Rect,
    last_size: Option<Size>,
    focusable: bool,
    draws_focus_ring: bool,
    focus: Option<FocusHandle>,
    focused: bool,
    ime_area: Option<Value<Option<Rect>>>,
    input_kind: TextInputKind,
    capture_pointer: bool,
    pointer_captured: bool,
}

impl Drawing {
    /// A drawing filling both axes, painted by `paint` with the context and its screen-space bounds.
    pub fn new(paint: impl Fn(&mut RenderCtx<'_>, Rect) + 'static) -> Self {
        Self {
            paint: Box::new(paint),
            on_event: None,
            on_resized: None,
            triggers: Vec::new(),
            width: Length::Fill,
            height: Length::Fill,
            bounds: Rect::ZERO,
            last_size: None,
            focusable: false,
            draws_focus_ring: true,
            focus: None,
            focused: false,
            ime_area: None,
            input_kind: TextInputKind::Text,
            capture_pointer: false,
            pointer_captured: false,
        }
    }

    /// Width; by default the canvas fills the width it is offered.
    pub fn width(mut self, w: impl Into<Length>) -> Self {
        self.width = w.into();
        self
    }

    /// Height; by default the canvas fills the height it is offered
    /// (none inside a scroll area, so give it one there).
    pub fn height(mut self, h: impl Into<Length>) -> Self {
        self.height = h.into();
        self
    }

    /// Handle input with the canvas's bounds at hand. Return `true` to consume
    /// the event; call `cx.repaint(bounds)` when the drawing changed.
    pub fn on_event(mut self, f: impl FnMut(&Event, Rect, &EventCx<'_>) -> bool + 'static) -> Self {
        self.on_event = Some(Box::new(f));
        self
    }

    /// Repaint the canvas whenever `signal` changes.
    pub fn redraw<T: 'static>(mut self, signal: &Signal<T>) -> Self {
        let signal = signal.clone();
        self.triggers
            .push(Box::new(move |repaint| signal.subscribe(repaint)));
        self
    }

    /// Allow this drawing surface to hold keyboard focus (receiving `KeyPress`,
    /// `KeyRelease`, `Char`, and IME events while focused).
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    /// Let `handle.focus()` give this surface keyboard focus (also enables
    /// [`focusable`](Self::focusable)).
    pub fn focus_handle(mut self, handle: &FocusHandle) -> Self {
        self.focusable = true;
        self.focus = Some(handle.clone());
        self
    }

    /// Whether the app draws a focus ring around this surface while focused
    /// (default: `true`).
    pub fn draws_focus_ring(mut self, draws: bool) -> Self {
        self.draws_focus_ring = draws;
        self
    }

    /// Enable OS IME delivery while this surface is focused by reporting a
    /// caret rectangle (in window logical coordinates; `Some(Rect::ZERO)`
    /// defaults to the surface's own bounds).
    pub fn ime_area(mut self, area: impl Into<Value<Option<Rect>>>) -> Self {
        self.focusable = true;
        self.ime_area = Some(area.into());
        self
    }

    /// Virtual keyboard / IME input kind reported when [`ime_area`](Self::ime_area)
    /// is active (default: [`TextInputKind::Text`]).
    pub fn text_input_kind(mut self, kind: TextInputKind) -> Self {
        self.input_kind = kind;
        self
    }

    /// Keep forwarding `MouseMove` / `MouseRelease` events to `on_event` after
    /// a press inside `bounds` even when the pointer moves outside `bounds`.
    pub fn capture_pointer(mut self, capture: bool) -> Self {
        self.capture_pointer = capture;
        self
    }

    /// Called whenever this surface's laid-out logical `Size` changes.
    pub fn on_resized(mut self, f: impl Fn(Size) + 'static) -> Self {
        self.on_resized = Some(Box::new(f));
        self
    }
}

impl Node for Drawing {
    fn layout(&mut self, constraints: Constraints, _cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let size = constraints.constrain(Size {
            // Filling unbounded space draws nothing rather than forever.
            w: self.width.resolve(constraints.max.w, 0.0),
            h: self.height.resolve(constraints.max.h, 0.0),
        });
        self.bounds = Rect::from_origin_size(constraints.origin, size);
        if self.last_size != Some(size) {
            self.last_size = Some(size);
            if let Some(cb) = &self.on_resized {
                cb(size);
            }
        }
        size
    }

    fn bounds(&self) -> Rect {
        self.bounds
    }

    fn is_focusable(&self) -> bool {
        self.focusable
    }

    fn draws_focus_ring(&self) -> bool {
        self.draws_focus_ring
    }

    fn take_focus_request(&mut self) -> bool {
        self.focus.as_ref().is_some_and(FocusHandle::take)
    }

    fn text_input_area(&self) -> Option<Rect> {
        if !self.focused {
            return None;
        }
        let area = self.ime_area.as_ref()?.get();
        area.map(|r| if r == Rect::ZERO { self.bounds } else { r })
    }

    fn text_input_config(&self) -> Option<TextInputConfig> {
        let area = self.text_input_area()?;
        let mut cfg = TextInputConfig::from_area(area);
        cfg.kind = self.input_kind;
        Some(cfg)
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        // Containers cull by bounds, so the drawing must stay inside them.
        cx.canvas.push_clip(self.bounds, Radii::ZERO);
        (self.paint)(cx, self.bounds);
        cx.canvas.pop_clip();
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        let bounds = self.bounds;
        match event {
            Event::Focus => self.focused = true,
            Event::Blur => {
                self.focused = false;
                self.pointer_captured = false;
            }
            Event::MousePress { pos, .. } if self.capture_pointer && bounds.contains(*pos) => {
                self.pointer_captured = true;
            }
            Event::MouseRelease { .. } if self.pointer_captured => {
                self.pointer_captured = false;
                if let Some(handler) = &mut self.on_event {
                    let _ = handler(event, bounds, cx);
                }
                return true;
            }
            Event::MouseMove { .. } if self.pointer_captured => {
                let _ = self
                    .on_event
                    .as_mut()
                    .map(|handler| handler(event, bounds, cx));
                return true;
            }
            _ => {}
        }
        self.on_event
            .as_mut()
            .is_some_and(|handler| handler(event, bounds, cx))
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let bounds = self.bounds;
        let mut handles: Vec<SubscriptionHandle> = self
            .triggers
            .iter()
            .map(|subscribe| {
                let region = region.clone();
                subscribe(Box::new(move || region.borrow_mut().mark(bounds)))
            })
            .collect();
        if let Some(focus) = &self.focus {
            handles.extend(focus.watch(&region));
        }
        if let Some(ime) = &self.ime_area {
            let r = region.clone();
            handles.push(ime.subscribe(move || r.borrow_mut().mark(bounds)));
        }
        handles
    }
}

#[cfg(test)]
mod tests {
    extern crate alloc;
    use alloc::{boxed::Box, rc::Rc};
    use core::cell::Cell;

    use super::Drawing;
    use crate::app_runner::App;
    use crate::renderer::TargetRenderer;
    use crate::signal::Signal;
    use crate::target::BufferTarget;

    fn counting(paints: &Rc<Cell<u32>>) -> Drawing {
        let paints = Rc::clone(paints);
        Drawing::new(move |_, _| paints.set(paints.get() + 1)).height(10.0)
    }

    #[test]
    fn a_redraw_signal_repaints_only_its_canvas() {
        let data = Signal::new(0u8);
        let (watched, other) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
        let root = crate::column![counting(&watched).redraw(&data), counting(&other)];
        let mut app = App::new(
            root,
            Box::new(TargetRenderer::new(BufferTarget::new(40, 40))),
        );
        app.tick(&[]);
        assert_eq!((watched.get(), other.get()), (1, 1));

        data.set(1);
        assert!(app.tick(&[]));
        assert_eq!((watched.get(), other.get()), (2, 1));
    }

    #[test]
    fn interactive_drawing_reports_ime_resize_and_pointer_capture() {
        use crate::event::{Event, Modifiers, MouseButton};
        use crate::layout::{Point, Rect, Size};
        use crate::testing::Harness;
        use crate::FocusHandle;
        use alloc::{string::String, vec::Vec};
        use core::cell::RefCell;

        let resizes: Rc<RefCell<Vec<Size>>> = Rc::default();
        let rz = resizes.clone();
        let commits: Rc<RefCell<Vec<String>>> = Rc::default();
        let cm = commits.clone();
        let seen_mods = Rc::new(Cell::new(Modifiers::NONE));
        let sm = seen_mods.clone();
        let focus = FocusHandle::new();

        let surface = Drawing::new(|_, _| {})
            .focus_handle(&focus)
            .ime_area(Some(Rect::ZERO))
            .capture_pointer(true)
            .on_resized(move |s| rz.borrow_mut().push(s))
            .on_event(move |ev, _, cx| {
                match ev {
                    Event::ImeCommit(text) => cm.borrow_mut().push(text.clone()),
                    Event::MouseMove { .. } => sm.set(cx.modifiers()),
                    _ => {}
                }
                true
            });

        let mut h = Harness::new(surface, (320, 200));
        h.frame();
        assert_eq!(*resizes.borrow(), alloc::vec![Size::new(320.0, 200.0)]);

        focus.focus();
        h.frame();
        assert!(h.app().text_area().is_some());
        h.app().tick(&[Event::ImeCommit(String::from("Việt"))]);
        assert_eq!(*commits.borrow(), alloc::vec![String::from("Việt")]);

        // Capture pointer inside bounds and drag outside while Shift is held.
        let shift = Modifiers::new(true, false, false, false);
        h.app().tick(&[
            Event::ModifiersChanged(shift),
            Event::MousePress {
                pos: Point::new(20.0, 20.0),
                button: MouseButton::Left,
            },
            Event::MouseMove {
                pos: Point::new(500.0, 500.0),
            },
            Event::MouseRelease {
                pos: Point::new(500.0, 500.0),
                button: MouseButton::Left,
            },
        ]);
        assert_eq!(seen_mods.get(), shift);
    }
}
