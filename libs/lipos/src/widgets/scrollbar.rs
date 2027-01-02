// SPDX-License-Identifier: MIT OR Apache-2.0
//! Shared 1D/2D scrollbar thumb geometry and mouse click-and-drag state.
//!
//! Used by every widget that paints a scrollbar (`ScrollArea`, `ListView`,
//! `VirtualListView`, `TreeView`, `CodeView`, `TableView`, `MessageList`,
//! `Dropdown` popup, and `ZoomPanArea`).

use core::cell::Cell;

use crate::event::{Event, EventCx, MouseButton};
use crate::layout::{Point, Rect};
use crate::platform::CursorIcon;

/// Minimum pointer hit thickness (logical px) for narrow overlay scrollbars so
/// 4–6 px bars remain easy to grab with a mouse.
pub(crate) const MIN_HIT_THICKNESS: f32 = 8.0;

/// Scrollbar orientation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ScrollAxis {
    Vertical,
    Horizontal,
}

/// Active mouse drag on a vertical or horizontal scrollbar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ScrollbarDrag {
    pub axis: ScrollAxis,
    /// Pointer offset from the thumb's start (`pos - thumb_start`) when
    /// grabbed, or `thumb_len * 0.5` when initiated by clicking the track.
    pub grab_offset: f32,
}

/// 1D thumb placement and mouse hit-region along one scrollbar axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ScrollbarBar {
    pub axis: ScrollAxis,
    pub track_start: f32,
    pub track_len: f32,
    pub thumb_start: f32,
    pub thumb_len: f32,
    pub max_scroll: f32,
    pub hit_rect: Rect,
}

/// Outcome of routing an input event through a widget's scrollbar(s).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ScrollbarAction {
    /// Event was not for the scrollbar.
    None,
    /// Event was consumed by the scrollbar without changing scroll offset.
    Consumed { drag_changed: bool },
    /// Scrollbar changed the target scroll offset on `axis` to `offset`.
    ScrollTo {
        axis: ScrollAxis,
        offset: f32,
        drag_changed: bool,
    },
}

impl ScrollbarBar {
    /// Construct a scrollbar axis from explicit track, thumb, and max scroll values.
    pub fn from_parts(
        axis: ScrollAxis,
        track_start: f32,
        track_len: f32,
        thumb_len: f32,
        max_scroll: f32,
        scroll: f32,
        hit_rect: Rect,
    ) -> Option<Self> {
        if max_scroll <= 0.0
            || track_len <= 0.0
            || !max_scroll.is_finite()
            || !track_len.is_finite()
        {
            return None;
        }
        let thumb_len = thumb_len.clamp(0.0, track_len);
        let travel = (track_len - thumb_len).max(0.0);
        let ratio = (scroll.clamp(0.0, max_scroll) / max_scroll).clamp(0.0, 1.0);
        let thumb_start = (track_start + ratio * travel).clamp(track_start, track_start + travel);
        Some(Self {
            axis,
            track_start,
            track_len,
            thumb_start,
            thumb_len,
            max_scroll,
            hit_rect,
        })
    }

    /// Standard vertical scrollbar where viewport height equals `track_h`.
    pub fn vertical(
        track_y: f32,
        track_h: f32,
        content_h: f32,
        min_thumb: f32,
        scroll: f32,
        hit_rect: Rect,
    ) -> Option<Self> {
        if content_h <= track_h || track_h <= 0.0 || !content_h.is_finite() {
            return None;
        }
        let thumb_h = (track_h * track_h / content_h).max(min_thumb).min(track_h);
        Self::from_parts(
            ScrollAxis::Vertical,
            track_y,
            track_h,
            thumb_h,
            content_h - track_h,
            scroll,
            hit_rect,
        )
    }

    /// Standard horizontal scrollbar where viewport width equals `track_w`.
    pub fn horizontal(
        track_x: f32,
        track_w: f32,
        content_w: f32,
        min_thumb: f32,
        scroll: f32,
        hit_rect: Rect,
    ) -> Option<Self> {
        if content_w <= track_w || track_w <= 0.0 || !content_w.is_finite() {
            return None;
        }
        let thumb_w = (track_w * track_w / content_w).max(min_thumb).min(track_w);
        Self::from_parts(
            ScrollAxis::Horizontal,
            track_x,
            track_w,
            thumb_w,
            content_w - track_w,
            scroll,
            hit_rect,
        )
    }

    /// Right-aligned vertical hit strip anchored to `bounds`'s right edge.
    pub fn right_hit(bounds: Rect, y: f32, h: f32, bar_w: f32) -> Rect {
        let w = bar_w.max(MIN_HIT_THICKNESS).min(bounds.w.max(0.0));
        Rect::new((bounds.x + bounds.w - w).max(bounds.x), y, w, h.max(0.0))
    }

    /// Bottom-aligned horizontal hit strip anchored to `bounds`'s bottom edge.
    pub fn bottom_hit(bounds: Rect, x: f32, w: f32, bar_h: f32) -> Rect {
        let h = bar_h.max(MIN_HIT_THICKNESS).min(bounds.h.max(0.0));
        Rect::new(x, (bounds.y + bounds.h - h).max(bounds.y), w.max(0.0), h)
    }

    fn coord(&self, pos: Point) -> f32 {
        match self.axis {
            ScrollAxis::Vertical => pos.y,
            ScrollAxis::Horizontal => pos.x,
        }
    }

    /// Target scroll offset for pointer `pos` given `grab_offset`.
    pub fn scroll_for(&self, pos: Point, grab_offset: f32) -> f32 {
        let travel = (self.track_len - self.thumb_len).max(0.0);
        if travel <= 0.0 {
            return 0.0;
        }
        let desired =
            (self.coord(pos) - grab_offset).clamp(self.track_start, self.track_start + travel);
        (((desired - self.track_start) / travel) * self.max_scroll).clamp(0.0, self.max_scroll)
    }

    /// Start a drag at `pos`: grabbing the thumb anchors without jumping;
    /// clicking the track centers the thumb on `pos` and starts dragging.
    pub fn begin_press(&self, pos: Point) -> (ScrollbarDrag, Option<f32>) {
        let c = self.coord(pos);
        if c >= self.thumb_start - 0.5 && c <= self.thumb_start + self.thumb_len + 0.5 {
            let grab_offset = (c - self.thumb_start).clamp(0.0, self.thumb_len);
            (
                ScrollbarDrag {
                    axis: self.axis,
                    grab_offset,
                },
                None,
            )
        } else {
            let grab_offset = self.thumb_len * 0.5;
            let next = self.scroll_for(pos, grab_offset);
            (
                ScrollbarDrag {
                    axis: self.axis,
                    grab_offset,
                },
                Some(next),
            )
        }
    }
}

/// Whether `pos` lies inside either scrollbar's hit strip.
pub(crate) fn hit_any(
    v_bar: Option<ScrollbarBar>,
    h_bar: Option<ScrollbarBar>,
    pos: Point,
) -> bool {
    v_bar.is_some_and(|b| b.hit_rect.contains(pos))
        || h_bar.is_some_and(|b| b.hit_rect.contains(pos))
}

/// Route pointer/blur events for a widget's vertical and/or horizontal scrollbar.
pub(crate) fn handle_event(
    drag: &Cell<Option<ScrollbarDrag>>,
    v_bar: Option<ScrollbarBar>,
    h_bar: Option<ScrollbarBar>,
    event: &Event,
    cx: &EventCx<'_>,
) -> ScrollbarAction {
    match event {
        Event::Blur => {
            drag.set(None);
            ScrollbarAction::None
        }
        Event::MouseRelease {
            button: MouseButton::Left,
            ..
        } => {
            if drag.take().is_some() {
                ScrollbarAction::Consumed { drag_changed: true }
            } else {
                ScrollbarAction::None
            }
        }
        Event::MouseMove { pos } => {
            if let Some(d) = drag.get() {
                cx.set_cursor(CursorIcon::Default);
                let bar = match d.axis {
                    ScrollAxis::Vertical => v_bar,
                    ScrollAxis::Horizontal => h_bar,
                };
                if let Some(bar) = bar {
                    ScrollbarAction::ScrollTo {
                        axis: d.axis,
                        offset: bar.scroll_for(*pos, d.grab_offset),
                        drag_changed: false,
                    }
                } else {
                    drag.set(None);
                    ScrollbarAction::Consumed { drag_changed: true }
                }
            } else {
                if hit_any(v_bar, h_bar, *pos) {
                    cx.set_cursor(CursorIcon::Default);
                }
                ScrollbarAction::None
            }
        }
        Event::MousePress {
            pos,
            button: MouseButton::Left,
        } => {
            let hit = v_bar
                .filter(|b| b.hit_rect.contains(*pos))
                .or_else(|| h_bar.filter(|b| b.hit_rect.contains(*pos)));
            if let Some(bar) = hit {
                cx.set_cursor(CursorIcon::Default);
                let (d, jump) = bar.begin_press(*pos);
                drag.set(Some(d));
                match jump {
                    Some(offset) => ScrollbarAction::ScrollTo {
                        axis: bar.axis,
                        offset,
                        drag_changed: true,
                    },
                    None => ScrollbarAction::Consumed { drag_changed: true },
                }
            } else {
                ScrollbarAction::None
            }
        }
        Event::DoubleClick { pos } | Event::TripleClick { pos } => {
            if hit_any(v_bar, h_bar, *pos) {
                ScrollbarAction::Consumed {
                    drag_changed: false,
                }
            } else {
                ScrollbarAction::None
            }
        }
        _ => ScrollbarAction::None,
    }
}

#[cfg(test)]
mod tests {
    use core::cell::Cell;

    use super::{handle_event, ScrollAxis, ScrollbarAction, ScrollbarBar, ScrollbarDrag};
    use crate::dirty::DirtyRegion;
    use crate::event::{Event, EventCx, MouseButton};
    use crate::layout::{Point, Rect};
    use crate::overlay::ActionQueue;

    fn bar(scroll: f32) -> ScrollbarBar {
        // Viewport 200 px, content 1000 px -> max_scroll = 800, thumb_h = 40, travel = 160.
        let b = Rect::new(10.0, 20.0, 100.0, 200.0);
        ScrollbarBar::vertical(
            b.y,
            b.h,
            1000.0,
            24.0,
            scroll,
            ScrollbarBar::right_hit(b, b.y, b.h, 6.0),
        )
        .expect("overflowing bar")
    }

    #[test]
    fn thumb_grab_anchors_without_jumping_and_drags_outside_bounds() {
        let region = DirtyRegion::default();
        let actions = ActionQueue::default();
        let cx = EventCx::new(&region, &actions);
        let drag = Cell::new(None::<ScrollbarDrag>);

        // Initial scroll 0 -> thumb covers y in [20, 60]. Grab at y = 30 (offset 10).
        let act = handle_event(
            &drag,
            Some(bar(0.0)),
            None,
            &Event::MousePress {
                pos: Point::new(106.0, 30.0),
                button: MouseButton::Left,
            },
            &cx,
        );
        assert_eq!(act, ScrollbarAction::Consumed { drag_changed: true });
        assert_eq!(
            drag.get(),
            Some(ScrollbarDrag {
                axis: ScrollAxis::Vertical,
                grab_offset: 10.0,
            })
        );

        // Drag halfway down (thumb top -> 20 + 80 = 100 -> pos.y = 110), even far left at x = -50.
        let act = handle_event(
            &drag,
            Some(bar(0.0)),
            None,
            &Event::MouseMove {
                pos: Point::new(-50.0, 110.0),
            },
            &cx,
        );
        assert_eq!(
            act,
            ScrollbarAction::ScrollTo {
                axis: ScrollAxis::Vertical,
                offset: 400.0,
                drag_changed: false,
            }
        );

        // Drag way past bottom -> clamped to max_scroll = 800.
        let act = handle_event(
            &drag,
            Some(bar(400.0)),
            None,
            &Event::MouseMove {
                pos: Point::new(500.0, 900.0),
            },
            &cx,
        );
        assert_eq!(
            act,
            ScrollbarAction::ScrollTo {
                axis: ScrollAxis::Vertical,
                offset: 800.0,
                drag_changed: false,
            }
        );

        // Drag way past top -> clamped to 0.
        let act = handle_event(
            &drag,
            Some(bar(800.0)),
            None,
            &Event::MouseMove {
                pos: Point::new(106.0, -40.0),
            },
            &cx,
        );
        assert_eq!(
            act,
            ScrollbarAction::ScrollTo {
                axis: ScrollAxis::Vertical,
                offset: 0.0,
                drag_changed: false,
            }
        );

        // Release ends drag.
        let act = handle_event(
            &drag,
            Some(bar(0.0)),
            None,
            &Event::MouseRelease {
                pos: Point::new(106.0, 30.0),
                button: MouseButton::Left,
            },
            &cx,
        );
        assert_eq!(act, ScrollbarAction::Consumed { drag_changed: true });
        assert!(drag.get().is_none());
    }

    #[test]
    fn track_click_jumps_and_continues_dragging_and_blur_clears_without_consuming() {
        let region = DirtyRegion::default();
        let actions = ActionQueue::default();
        let cx = EventCx::new(&region, &actions);
        let drag = Cell::new(None::<ScrollbarDrag>);

        // Thumb is at [20, 60] (height 40). Click track at y = 120 -> thumb centers at [100, 140], scroll = 400.
        let act = handle_event(
            &drag,
            Some(bar(0.0)),
            None,
            &Event::MousePress {
                pos: Point::new(106.0, 120.0),
                button: MouseButton::Left,
            },
            &cx,
        );
        assert_eq!(
            act,
            ScrollbarAction::ScrollTo {
                axis: ScrollAxis::Vertical,
                offset: 400.0,
                drag_changed: true,
            }
        );

        // Continuing to drag down by 80 px reaches bottom (800).
        let act = handle_event(
            &drag,
            Some(bar(400.0)),
            None,
            &Event::MouseMove {
                pos: Point::new(106.0, 200.0),
            },
            &cx,
        );
        assert_eq!(
            act,
            ScrollbarAction::ScrollTo {
                axis: ScrollAxis::Vertical,
                offset: 800.0,
                drag_changed: false,
            }
        );

        // DoubleClick on scrollbar is consumed so rows behind don't activate.
        let act = handle_event(
            &drag,
            Some(bar(800.0)),
            None,
            &Event::DoubleClick {
                pos: Point::new(106.0, 200.0),
            },
            &cx,
        );
        assert_eq!(
            act,
            ScrollbarAction::Consumed {
                drag_changed: false
            }
        );

        // Blur clears active drag without swallowing the Blur event.
        let act = handle_event(&drag, Some(bar(800.0)), None, &Event::Blur, &cx);
        assert_eq!(act, ScrollbarAction::None);
        assert!(drag.get().is_none());
    }

    #[test]
    fn list_virtual_list_and_tree_view_drag_scrollbars_without_selecting_rows() {
        extern crate alloc;
        use alloc::rc::Rc;
        use alloc::string::String;
        use alloc::vec::Vec;
        use core::cell::Cell;

        use crate::event::{Event, MouseButton};
        use crate::layout::Point;
        use crate::prelude::*;
        use crate::testing::Harness;
        use crate::widgets::{ListView, TreeNode, TreeView, VecProvider, VirtualListView};

        // 1. ListView: drag thumb to bottom without firing on_selected, then click last item.
        let items = Signal::new(
            (0..40)
                .map(|i| alloc::format!("Item {i}"))
                .collect::<Vec<_>>(),
        );
        let picked = Rc::new(Cell::new(-1i32));
        let p = picked.clone();
        let mut h = Harness::new(
            ListView::new(items.clone())
                .height(Length::Fixed(120.0))
                .on_selected(move |i| p.set(i)),
            (200, 120),
        );
        h.frame();
        h.send(&[
            Event::MousePress {
                pos: Point::new(198.0, 8.0),
                button: MouseButton::Left,
            },
            Event::MouseMove {
                pos: Point::new(198.0, 118.0),
            },
            Event::MouseRelease {
                pos: Point::new(198.0, 118.0),
                button: MouseButton::Left,
            },
        ]);
        h.frame();
        assert_eq!(
            picked.get(),
            -1,
            "dragging ListView scrollbar did not select a row"
        );
        h.click(50.0, 110.0);
        assert_eq!(
            picked.get(),
            39,
            "last row visible after dragging ListView thumb"
        );

        // 2. VirtualListView: drag thumb to bottom without firing on_selected, then click bottom row.
        let v_items = Signal::new((0..50usize).collect::<Vec<_>>());
        let v_picked = Rc::new(Cell::new(-1i32));
        let vp = v_picked.clone();
        let mut vh = Harness::new(
            VirtualListView::new(VecProvider::new(v_items, 20.0, |i, _| {
                alloc::boxed::Box::new(Text::new(alloc::format!("Row {i}")))
            }))
            .on_selected(move |i| vp.set(i)),
            (200, 120),
        );
        vh.frame();
        vh.send(&[
            Event::MousePress {
                pos: Point::new(197.0, 8.0),
                button: MouseButton::Left,
            },
            Event::MouseMove {
                pos: Point::new(197.0, 118.0),
            },
            Event::MouseRelease {
                pos: Point::new(197.0, 118.0),
                button: MouseButton::Left,
            },
        ]);
        vh.frame();
        assert_eq!(
            v_picked.get(),
            -1,
            "dragging VirtualListView scrollbar did not select a row"
        );
        vh.click(50.0, 110.0);
        assert_eq!(
            v_picked.get(),
            49,
            "bottom virtual row clickable after drag"
        );

        // 3. TreeView: drag thumb to bottom & double-click on scrollbar does not select/activate.
        let nodes = (0..30)
            .map(|i| TreeNode::new(alloc::format!("Node {i}")))
            .collect::<Vec<_>>();
        let t_sel = Signal::new(-1i32);
        let t_act = Rc::new(Cell::new(0u32));
        let ta = t_act.clone();
        let mut th = Harness::new(
            TreeView::new()
                .nodes(nodes)
                .selected(t_sel.clone())
                .height(Length::Fixed(140.0))
                .on_activated(move |_| ta.set(ta.get() + 1)),
            (200, 140),
        );
        th.frame();
        th.send(&[
            Event::MousePress {
                pos: Point::new(196.0, 10.0),
                button: MouseButton::Left,
            },
            Event::MouseMove {
                pos: Point::new(196.0, 138.0),
            },
            Event::MouseRelease {
                pos: Point::new(196.0, 138.0),
                button: MouseButton::Left,
            },
            Event::DoubleClick {
                pos: Point::new(196.0, 138.0),
            },
        ]);
        th.frame();
        assert_eq!(
            *t_sel.get(),
            -1,
            "TreeView scrollbar drag did not select row"
        );
        assert_eq!(
            t_act.get(),
            0,
            "double-clicking TreeView scrollbar did not activate row"
        );
        th.click(50.0, 130.0);
        assert_eq!(
            *t_sel.get(),
            29,
            "last TreeView node clickable after dragging thumb"
        );
        let _ = String::new();
    }

    #[test]
    fn code_view_table_message_list_dropdown_and_zoom_pan_drag_scrollbars() {
        extern crate alloc;
        use alloc::rc::Rc;
        use alloc::string::String;
        use alloc::vec::Vec;
        use core::cell::Cell;

        use crate::event::{Event, MouseButton};
        use crate::layout::{Point, Size};
        use crate::model::{ModelRc, VecModel};
        use crate::prelude::*;
        use crate::testing::Harness;
        use crate::widgets::{
            CodeView, Dropdown, KeyedProvider, MessageList, SelectableArea, Space, TableColumn,
            TableView, Text, ZoomMode, ZoomPanArea,
        };

        // 1. CodeView inside SelectableArea: dragging vertical & horizontal scrollbars must not select text.
        let src: String = (0..60)
            .map(|i| alloc::format!("let line_{i:02} = \"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\";\n"))
            .collect();
        let mut ch = Harness::new(
            SelectableArea::new(CodeView::new(src).height(Length::Fixed(160.0))),
            (240, 160),
        );
        let before_code = ch.frame();
        ch.send(&[
            Event::MousePress {
                pos: Point::new(237.0, 8.0),
                button: MouseButton::Left,
            },
            Event::MouseMove {
                pos: Point::new(237.0, 140.0),
            },
            Event::MouseRelease {
                pos: Point::new(237.0, 140.0),
                button: MouseButton::Left,
            },
        ]);
        let after_v_code = ch.frame();
        assert_ne!(
            before_code, after_v_code,
            "CodeView vertical scrollbar drag repainted"
        );
        // Horizontal drag along bottom scrollbar (past gutter x ~ 50).
        ch.send(&[
            Event::MousePress {
                pos: Point::new(70.0, 157.0),
                button: MouseButton::Left,
            },
            Event::MouseMove {
                pos: Point::new(210.0, 157.0),
            },
            Event::MouseRelease {
                pos: Point::new(210.0, 157.0),
                button: MouseButton::Left,
            },
        ]);
        let after_h_code = ch.frame();
        assert_ne!(
            after_v_code, after_h_code,
            "CodeView horizontal scrollbar drag repainted"
        );

        // 2. TableView: drag vertical scrollbar without selecting rows, then click last row.
        let model: ModelRc<usize> = ModelRc::new(VecModel::from((0..40usize).collect::<Vec<_>>()));
        let rows_sig = Signal::new(model);
        let cur = Signal::new(-1i32);
        let mut tbh = Harness::new(
            TableView::new(&rows_sig)
                .column(TableColumn::new("Name", |i| alloc::format!("Row {i}")).width(160.0))
                .column(TableColumn::new("Extra", |i| alloc::format!("Val {i}")).width(180.0))
                .current_row(cur.clone()),
            (220, 160),
        );
        tbh.frame();
        // Header is ~24 px tall; vertical scrollbar starts at y >= 24.
        tbh.send(&[
            Event::MousePress {
                pos: Point::new(217.0, 32.0),
                button: MouseButton::Left,
            },
            Event::MouseMove {
                pos: Point::new(217.0, 150.0),
            },
            Event::MouseRelease {
                pos: Point::new(217.0, 150.0),
                button: MouseButton::Left,
            },
        ]);
        tbh.frame();
        assert_eq!(
            *cur.get(),
            -1,
            "TableView scrollbar drag did not select a row"
        );
        tbh.click(50.0, 140.0);
        assert_eq!(
            *cur.get(),
            39,
            "last TableView row clickable after vertical drag"
        );

        // 3. MessageList: starts stuck at bottom; drag thumb to top unsticks, drag back re-sticks.
        struct SimpleMsgs(usize);
        impl KeyedProvider for SimpleMsgs {
            fn len(&self) -> usize {
                self.0
            }
            fn key(&self, i: usize) -> u64 {
                i as u64 + 1
            }
            fn estimate(&self, _: usize) -> f32 {
                30.0
            }
            fn build(&self, i: usize) -> alloc::boxed::Box<dyn crate::node::Node> {
                alloc::boxed::Box::new(Text::new(alloc::format!("Msg {i}")))
            }
        }
        let ml = MessageList::new(SimpleMsgs(40));
        let ml_handle = ml.handle();
        let mut mlh = Harness::new(ml, (240, 150));
        mlh.frame();
        assert!(
            *ml_handle.is_at_bottom().get(),
            "MessageList starts at bottom"
        );
        // Thumb starts at bottom (y ~ 126..150); drag up to top (y = 5).
        mlh.send(&[
            Event::MousePress {
                pos: Point::new(237.0, 140.0),
                button: MouseButton::Left,
            },
            Event::MouseMove {
                pos: Point::new(237.0, 5.0),
            },
            Event::MouseRelease {
                pos: Point::new(237.0, 5.0),
                button: MouseButton::Left,
            },
        ]);
        mlh.frame();
        assert!(
            !*ml_handle.is_at_bottom().get(),
            "dragging MessageList scrollbar up unsticks at_bottom"
        );
        // Drag thumb back to bottom -> re-sticks at_bottom.
        mlh.send(&[
            Event::MousePress {
                pos: Point::new(237.0, 10.0),
                button: MouseButton::Left,
            },
            Event::MouseMove {
                pos: Point::new(237.0, 145.0),
            },
            Event::MouseRelease {
                pos: Point::new(237.0, 145.0),
                button: MouseButton::Left,
            },
        ]);
        mlh.frame();
        assert!(
            *ml_handle.is_at_bottom().get(),
            "dragging MessageList scrollbar to bottom re-sticks at_bottom"
        );

        // 4. Dropdown popup: drag & release scrollbar must NOT close popup or commit a row.
        let dd_items: Vec<String> = (0..25).map(|i| alloc::format!("Choice {i}")).collect();
        let dd_sel = Signal::new(String::from("Choice 0"));
        let mut ddh = Harness::new(
            crate::column![Dropdown::new(dd_sel.clone(), dd_items).width(Length::Fixed(180.0))],
            (240, 320),
        );
        ddh.frame();
        // Open dropdown popup.
        ddh.click(60.0, 15.0);
        ddh.frame();
        // Popup sits below trigger (~y = 32..272, x = 0..180); drag scrollbar on right edge (x = 177) to bottom.
        ddh.send(&[
            Event::MousePress {
                pos: Point::new(177.0, 45.0),
                button: MouseButton::Left,
            },
            Event::MouseMove {
                pos: Point::new(177.0, 265.0),
            },
            Event::MouseRelease {
                pos: Point::new(177.0, 265.0),
                button: MouseButton::Left,
            },
        ]);
        ddh.frame();
        assert_eq!(
            *dd_sel.get(),
            "Choice 0",
            "releasing Dropdown scrollbar drag must not close popup or select a row"
        );
        // Now click the bottom revealed row in the still-open popup -> selects Choice 24.
        ddh.click(60.0, 255.0);
        ddh.frame();
        assert_eq!(
            *dd_sel.get(),
            "Choice 24",
            "bottom Dropdown item selectable after scrolling via scrollbar drag"
        );

        // 5. ZoomPanArea: drag vertical & horizontal scrollbars to pan zoomed child.
        let zp_hits = Rc::new(Cell::new(0u32));
        let zh = zp_hits.clone();
        let content = crate::column![
            Space::new(400.0, 400.0),
            crate::row![
                Space::new(340.0, 60.0),
                TouchArea::new(Space::new(60.0, 60.0)).on_tapped(move || zh.set(zh.get() + 1)),
            ]
            .gap(0.0),
        ]
        .gap(0.0);
        let mut zph = Harness::new(
            ZoomPanArea::new(Size::new(400.0, 460.0), content).zoom_mode(ZoomMode::Scale(1.0)),
            (200, 200),
        );
        zph.frame();
        // Drag vertical scrollbar to bottom and horizontal scrollbar to right.
        zph.send(&[
            Event::MousePress {
                pos: Point::new(197.0, 15.0),
                button: MouseButton::Left,
            },
            Event::MouseMove {
                pos: Point::new(197.0, 190.0),
            },
            Event::MouseRelease {
                pos: Point::new(197.0, 190.0),
                button: MouseButton::Left,
            },
        ]);
        zph.frame();
        zph.send(&[
            Event::MousePress {
                pos: Point::new(15.0, 197.0),
                button: MouseButton::Left,
            },
            Event::MouseMove {
                pos: Point::new(190.0, 197.0),
            },
            Event::MouseRelease {
                pos: Point::new(190.0, 197.0),
                button: MouseButton::Left,
            },
        ]);
        zph.frame();
        zph.click(170.0, 170.0);
        assert_eq!(
            zp_hits.get(),
            1,
            "bottom-right corner of ZoomPanArea reached after dragging both scrollbars"
        );
    }
}
