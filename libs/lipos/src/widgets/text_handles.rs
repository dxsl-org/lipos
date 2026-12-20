// SPDX-License-Identifier: MIT OR Apache-2.0
//! Mobile touch text-selection helpers: teardrop selection handles (≥44×44
//! hit targets) and the floating Cut/Copy/Paste/Select All toolbar.

extern crate alloc;
use alloc::{rc::Rc, vec::Vec};

use crate::canvas::{Canvas, Color, Paint, Radii};
use crate::event::EventCx;
use crate::layout::{Point, Rect};
use crate::node::IntoNode;
use crate::popup::Placement;
use crate::widgets::{Button, Card, FlexBox};

/// Radius of the painted teardrop bulb (logical pixels).
pub(crate) const HANDLE_RADIUS: f32 = 7.0;

/// Half-width/height of the invisible touch hit zone around each handle
/// (`44 × 44` logical px for reliable thumb grabbing).
pub(crate) const HANDLE_HIT_HALF: f32 = 22.0;

/// Extra paint overflow needed when selection handles are visible.
pub(crate) const HANDLE_OVERFLOW: f32 = HANDLE_RADIUS * 3.0;

/// Which end of a selection range a touch handle controls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HandleEnd {
    /// Start (earlier offset) of the selection.
    Start,
    /// End (later offset) of the selection.
    End,
}

/// An action chosen from the floating touch text-selection toolbar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TextToolbarAction {
    Cut,
    Copy,
    Paste,
    SelectAll,
}

/// Center of the painted teardrop bulb below `tip` (the bottom of the caret
/// edge for `end`).
pub(crate) fn handle_center(tip: Point, end: HandleEnd) -> Point {
    let shift = match end {
        HandleEnd::Start => -HANDLE_RADIUS * 0.6,
        HandleEnd::End => HANDLE_RADIUS * 0.6,
    };
    Point::new(tip.x + shift, tip.y + HANDLE_RADIUS + 2.0)
}

/// Hit-test `pos` against the `44 × 44` touch zones of `(start_tip, end_tip)`.
pub(crate) fn hit_handles(pos: Point, start_tip: Point, end_tip: Point) -> Option<HandleEnd> {
    let start_c = handle_center(start_tip, HandleEnd::Start);
    let end_c = handle_center(end_tip, HandleEnd::End);
    let hit =
        |c: Point| (pos.x - c.x).abs() <= HANDLE_HIT_HALF && (pos.y - c.y).abs() <= HANDLE_HIT_HALF;
    match (hit(start_c), hit(end_c)) {
        (true, false) => Some(HandleEnd::Start),
        (false, true) => Some(HandleEnd::End),
        (true, true) => {
            let ds = (pos.x - start_c.x) * (pos.x - start_c.x)
                + (pos.y - start_c.y) * (pos.y - start_c.y);
            let de = (pos.x - end_c.x) * (pos.x - end_c.x) + (pos.y - end_c.y) * (pos.y - end_c.y);
            if ds <= de {
                Some(HandleEnd::Start)
            } else {
                Some(HandleEnd::End)
            }
        }
        (false, false) => None,
    }
}

/// Paint one teardrop selection handle anchored at `tip` (bottom of the
/// selection edge).
pub(crate) fn paint_handle(canvas: &mut dyn Canvas, tip: Point, end: HandleEnd, color: Color) {
    let center = handle_center(tip, end);
    let r = HANDLE_RADIUS;
    // Thin stem linking the selection edge to the teardrop bulb.
    canvas.stroke_line(tip, center, 2.0, color);
    let bulb = Rect::new(center.x - r, center.y - r, r * 2.0, r * 2.0);
    let radii = match end {
        HandleEnd::Start => Radii {
            top_left: r,
            top_right: 2.0,
            bottom_right: r,
            bottom_left: r,
        },
        HandleEnd::End => Radii {
            top_left: 2.0,
            top_right: r,
            bottom_right: r,
            bottom_left: r,
        },
    };
    canvas.fill_round_rect(bulb, radii, &Paint::from(color));
}

/// Which actions should be shown in the floating selection bar.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ToolbarFlags {
    pub cut: bool,
    pub copy: bool,
    pub paste: bool,
    pub select_all: bool,
}

type ToolbarCallback = dyn Fn(TextToolbarAction, &EventCx<'_>);

/// Push a floating Cut/Copy/Paste/Select All toolbar above `anchor` (flips
/// below if near the top safe area).
pub(crate) fn push_toolbar(
    cx: &EventCx<'_>,
    anchor: Rect,
    flags: ToolbarFlags,
    on_action: impl Fn(TextToolbarAction, &EventCx<'_>) + 'static,
) {
    let cb: Rc<ToolbarCallback> = Rc::new(on_action);
    let mut buttons: Vec<alloc::boxed::Box<dyn crate::node::Node>> = Vec::new();
    let entries = [
        (flags.cut, "Cut", TextToolbarAction::Cut),
        (flags.copy, "Copy", TextToolbarAction::Copy),
        (flags.paste, "Paste", TextToolbarAction::Paste),
        (flags.select_all, "Select All", TextToolbarAction::SelectAll),
    ];
    for (enabled, label, action) in entries {
        if !enabled {
            continue;
        }
        let cb = Rc::clone(&cb);
        buttons.push(
            Button::new(label)
                .on_clicked_cx(move |cx, _| {
                    cx.pop_overlay();
                    cb(action, cx);
                })
                .into_node(),
        );
    }
    if buttons.is_empty() {
        return;
    }
    let row = FlexBox::row().hug().gap(4.0).with_children(buttons);
    let bar = Card::new(row).padding(4.0);
    cx.push_popup_at(anchor, Placement::Above, bar);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handle_hit_zones_cover_44px_target() {
        let start = Point::new(40.0, 60.0);
        let end = Point::new(140.0, 60.0);
        let sc = handle_center(start, HandleEnd::Start);
        assert_eq!(
            hit_handles(Point::new(sc.x - 20.0, sc.y + 20.0), start, end),
            Some(HandleEnd::Start)
        );
        let ec = handle_center(end, HandleEnd::End);
        assert_eq!(
            hit_handles(Point::new(ec.x + 20.0, ec.y - 20.0), start, end),
            Some(HandleEnd::End)
        );
        assert_eq!(hit_handles(Point::new(300.0, 300.0), start, end), None);
    }
}
