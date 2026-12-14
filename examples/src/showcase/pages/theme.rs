// SPDX-License-Identifier: MIT OR Apache-2.0
//! Theme: what the current design provides, read from the theme while
//! painting, so it follows the design and the Dark switch.

mod live;
mod tables;

use lipos::node::Node;
use lipos::prelude::widget::*;
use lipos::theme::{ControlKind, Elevation};

use crate::showcase::{section, Env};
use live::{boxes, swatches, tokens};
use tables::{BADGES, CONTROLS, METRICS, RING, SHAPE, SPACING, SURFACES, SYSTEM};

fn solid(cx: &mut RenderCtx<'_>, r: Rect, radius: f32, fill: Color) {
    cx.canvas
        .fill_round_rect(r, Radii::all(radius), &Paint::Solid(fill));
}

fn shapes() -> Drawing {
    boxes(&["control radius", "panel radius"], 120.0, |cx, r, i| {
        let t = cx.theme;
        let s = t.shape();
        let radius = [s.control_radius, s.panel_radius][i];
        solid(cx, r, radius, t.surface());
        cx.canvas.stroke_round_rect(
            r,
            Radii::all(radius),
            s.border_width,
            &Paint::Solid(t.border()),
        );
    })
}

fn state_layers() -> Drawing {
    boxes(&["rest", "hover", "pressed"], 96.0, |cx, r, i| {
        let t = cx.theme;
        let radius = t.shape().control_radius;
        solid(cx, r, radius, t.surface());
        let layer = t.state_layer();
        let alpha = [0, layer.hover, layer.pressed][i];
        solid(cx, r, radius, t.text_primary().with_alpha(alpha));
    })
}

fn looks() -> Drawing {
    let names = &["button", "hovered", "pressed", "field focused"];
    boxes(names, 110.0, |cx, r, i| {
        let look = cx.theme.look();
        let r = Rect::new(r.x, r.y + 12.0, r.w, 32.0);
        let kind = match i {
            3 => {
                look.text_field(cx, r, true);
                ControlKind::Field
            }
            _ => {
                look.button(cx, r, i == 1, i == 2);
                ControlKind::Button
            }
        };
        if i != 1 && i != 2 {
            look.focus_ring(cx, r, kind);
        }
    })
}

fn elevations() -> Drawing {
    boxes(
        &["Elevation::Popup", "Elevation::Dialog"],
        140.0,
        |cx, r, i| {
            let t = cx.theme;
            let radius = t.shape().panel_radius;
            let level = [Elevation::Popup, Elevation::Dialog][i];
            if let Some(shadow) = t.elevation(level) {
                cx.canvas.draw_shadow(r, Radii::all(radius), &shadow);
            }
            solid(cx, r, radius, t.surface());
        },
    )
}

/// The page.
pub fn page(_env: &Env) -> Box<dyn Node> {
    lipos::column![
        section(
            "Surfaces & text",
            "Theme colour roles for the window, panels, text and links (theme.bg(), .surface(), …).",
            swatches(SURFACES)
        ),
        section(
            "Controls",
            "Roles the standard controls paint with: button states, fields, marks, lists.",
            swatches(CONTROLS)
        ),
        section(
            "Badges",
            "Status colours for tabs, icons and lists.",
            swatches(BADGES)
        ),
        section(
            "Shape",
            "theme.shape(): corner radii and border width.",
            lipos::column![tokens(SHAPE), shapes()]
        ),
        section(
            "Metrics",
            "theme.metrics(): the sizes and paddings of controls.",
            tokens(METRICS)
        ),
        section(
            "Spacing, type & timing",
            "Paddings, font sizes, tooltip delay, overlay transition, window backdrop.",
            tokens(SPACING)
        ),
        section(
            "Focus ring & state layer",
            "theme.focus_ring() and theme.state_layer(); look().button/text_field/focus_ring draw them.",
            lipos::column![tokens(RING), state_layers(), looks()]
        ),
        section(
            "Elevation",
            "theme.elevation(level): the shadow under popups and dialogs (none in flat designs).",
            elevations()
        ),
        section(
            "System appearance",
            "lipos::theme::system_appearance(): what the OS reports (set by the platform adapter).",
            tokens(SYSTEM)
        ),
    ]
    .gap(24.0)
    .into_node()
}
