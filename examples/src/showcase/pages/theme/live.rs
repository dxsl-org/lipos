// SPDX-License-Identifier: MIT OR Apache-2.0
//! Drawings that read the theme while painting, so what they show follows the
//! design and the Dark switch.

use lipos::prelude::widget::*;
use lipos::theme::Theme;

/// A named colour role of the theme.
pub type Role = (&'static str, fn(&dyn Theme) -> Color);

/// A named value the theme gives, as text.
pub type Token = (&'static str, fn(&dyn Theme) -> String);

const ROW: f32 = 28.0;

/// `#RRGGBB`, with the alpha when not opaque.
pub fn hex(c: Color) -> String {
    let rgb = format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b());
    if c.a() == 255 {
        rgb
    } else {
        format!("{rgb} α{}", c.a())
    }
}

fn pt(x: f32, y: f32) -> Point {
    Point { x, y }
}

/// Text at `x`, centred in a `ROW`-tall row starting at `y`.
fn label(cx: &mut RenderCtx<'_>, x: f32, y: f32, text: &str, color: Color) {
    let top = y + (ROW - cx.line_height()) / 2.0;
    cx.draw_text(pt(x, top), text, color);
}

/// A swatch, the role's name and its colour per row.
pub fn swatches(roles: &'static [Role]) -> Drawing {
    Drawing::new(move |cx, b| {
        let t = cx.theme;
        for (i, (name, color)) in roles.iter().enumerate() {
            let y = b.y + i as f32 * ROW;
            let c = color(t);
            let sw = Rect::new(b.x, y + 4.0, 48.0, ROW - 8.0);
            cx.canvas
                .fill_round_rect(sw, Radii::all(4.0), &Paint::Solid(c));
            cx.canvas
                .stroke_round_rect(sw, Radii::all(4.0), 1.0, &Paint::Solid(t.border()));
            label(cx, b.x + 60.0, y, name, t.text_primary());
            label(cx, b.x + 260.0, y, &hex(c), t.text_secondary());
        }
    })
    .height(roles.len() as f32 * ROW)
}

/// The token's name and value per row.
pub fn tokens(rows: &'static [Token]) -> Drawing {
    Drawing::new(move |cx, b| {
        let t = cx.theme;
        for (i, (name, value)) in rows.iter().enumerate() {
            let y = b.y + i as f32 * ROW;
            label(cx, b.x, y, name, t.text_primary());
            label(cx, b.x + 220.0, y, &value(t), t.text_secondary());
        }
    })
    .height(rows.len() as f32 * ROW)
}

/// Boxes `w` wide in a row, each painted by `paint(cx, box, index)` and
/// captioned below with `names[index]`.
pub fn boxes(
    names: &'static [&'static str],
    w: f32,
    paint: impl Fn(&mut RenderCtx<'_>, Rect, usize) + 'static,
) -> Drawing {
    let h = 56.0;
    Drawing::new(move |cx, b| {
        for (i, name) in names.iter().enumerate() {
            let r = Rect::new(b.x + 16.0 + i as f32 * (w + 32.0), b.y + 16.0, w, h);
            paint(cx, r, i);
            let color = cx.theme.text_secondary();
            label(cx, r.x, r.y + h + 8.0, name, color);
        }
    })
    .height(h + 16.0 + 8.0 + ROW + 8.0)
}
