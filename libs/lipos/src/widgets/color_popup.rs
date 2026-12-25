// SPDX-License-Identifier: MIT OR Apache-2.0
//! Interactive HSV color picker popup used by [`ColorPicker`](super::ColorPicker).

extern crate alloc;
use alloc::{format, rc::Rc, vec::Vec};
use core::cell::{Cell, RefCell};

use super::{hsv_to_rgb, rgb_to_hsv, Shared};
use crate::canvas::{Bitmap, Color, Paint, Radii};
use crate::dirty::DirtyRegion;
use crate::event::{Event, EventCx, MouseButton};
use crate::layout::{Constraints, Point, Rect, Size};
use crate::node::Node;
use crate::render_ctx::RenderCtx;
use crate::signal::SubscriptionHandle;

const PAD: f32 = 10.0;
const SV_W: f32 = 160.0;
const SV_H: f32 = 112.0;
const BAR_H: f32 = 14.0;
const GAP: f32 = 8.0;
const SWATCH: f32 = 16.0;

const PRESETS: [Color; 8] = [
    Color::rgb(239, 68, 68),
    Color::rgb(245, 158, 11),
    Color::rgb(16, 185, 129),
    Color::rgb(59, 130, 246),
    Color::rgb(99, 102, 241),
    Color::rgb(236, 72, 153),
    Color::rgb(24, 24, 27),
    Color::rgb(244, 244, 245),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum DragPart {
    Sv,
    Hue,
    Alpha,
}

fn build_sv_bitmap(hue: f32) -> Option<Bitmap> {
    let w = SV_W as u32;
    let h = SV_H as u32;
    let mut bytes = Vec::with_capacity((w * h * 4) as usize);
    for py in 0..h {
        let v = 1.0 - py as f32 / (h - 1) as f32;
        for px in 0..w {
            let s = px as f32 / (w - 1) as f32;
            let (r, g, b) = hsv_to_rgb(hue, s, v);
            bytes.extend_from_slice(&[b, g, r, 255]);
        }
    }
    Bitmap::from_bgra(w, h, bytes)
}

fn build_hue_bitmap() -> Option<Bitmap> {
    let w = SV_W as u32;
    let h = 1u32;
    let mut bytes = Vec::with_capacity((w * h * 4) as usize);
    for px in 0..w {
        let hue = px as f32 / (w - 1) as f32 * 360.0;
        let (r, g, b) = hsv_to_rgb(hue, 1.0, 1.0);
        bytes.extend_from_slice(&[b, g, r, 255]);
    }
    Bitmap::from_bgra(w, h, bytes)
}

pub(super) struct ColorPopup {
    shared: Rc<Shared>,
    bounds: Rect,
    dragging: Cell<Option<DragPart>>,
    active_finger: Cell<Option<u64>>,
    sv_hue: Cell<i32>,
    sv_bmp: RefCell<Option<Bitmap>>,
    hue_bmp: Option<Bitmap>,
}

impl ColorPopup {
    pub(super) fn new(shared: Rc<Shared>) -> Self {
        let h = libm::roundf(*shared.hue.get()) as i32;
        Self {
            shared,
            bounds: Rect::ZERO,
            dragging: Cell::new(None),
            active_finger: Cell::new(None),
            sv_hue: Cell::new(h),
            sv_bmp: RefCell::new(build_sv_bitmap(h as f32)),
            hue_bmp: build_hue_bitmap(),
        }
    }

    fn sv_rect(&self) -> Rect {
        Rect::new(self.bounds.x + PAD, self.bounds.y + PAD, SV_W, SV_H)
    }

    fn hue_rect(&self) -> Rect {
        Rect::new(
            self.bounds.x + PAD,
            self.bounds.y + PAD + SV_H + GAP,
            SV_W,
            BAR_H,
        )
    }

    fn alpha_rect(&self) -> Option<Rect> {
        self.shared.show_alpha.get().then(|| {
            Rect::new(
                self.bounds.x + PAD,
                self.bounds.y + PAD + SV_H + GAP + BAR_H + GAP,
                SV_W,
                BAR_H,
            )
        })
    }

    fn presets_y(&self) -> f32 {
        let base = self.bounds.y + PAD + SV_H + GAP + BAR_H + GAP;
        if self.shared.show_alpha.get() {
            base + BAR_H + GAP
        } else {
            base
        }
    }

    fn preset_rect(&self, index: usize) -> Rect {
        let gap = (SV_W - PRESETS.len() as f32 * SWATCH) / (PRESETS.len() - 1) as f32;
        Rect::new(
            self.bounds.x + PAD + index as f32 * (SWATCH + gap),
            self.presets_y(),
            SWATCH,
            SWATCH,
        )
    }

    fn apply_drag(&self, part: DragPart, pos: Point) {
        match part {
            DragPart::Sv => {
                let r = self.sv_rect();
                let s = ((pos.x - r.x) / r.w).clamp(0.0, 1.0);
                let v = (1.0 - (pos.y - r.y) / r.h).clamp(0.0, 1.0);
                self.shared
                    .set_hsv(*self.shared.hue.get(), s, v, self.shared.value.get().a());
            }
            DragPart::Hue => {
                let r = self.hue_rect();
                let h = ((pos.x - r.x) / r.w).clamp(0.0, 1.0) * 360.0;
                self.shared.set_hsv(
                    h,
                    *self.shared.sat.get(),
                    *self.shared.val.get(),
                    self.shared.value.get().a(),
                );
            }
            DragPart::Alpha => {
                if let Some(r) = self.alpha_rect() {
                    let a = libm::roundf(((pos.x - r.x) / r.w).clamp(0.0, 1.0) * 255.0) as u8;
                    self.shared.set_hsv(
                        *self.shared.hue.get(),
                        *self.shared.sat.get(),
                        *self.shared.val.get(),
                        a,
                    );
                }
            }
        }
    }
}

impl Node for ColorPopup {
    fn layout(&mut self, constraints: Constraints, _cx: &mut crate::layout::LayoutCx<'_>) -> Size {
        let mut h = PAD + SV_H + GAP + BAR_H + GAP + SWATCH + GAP + 18.0 + PAD;
        if self.shared.show_alpha.get() {
            h += BAR_H + GAP;
        }
        let size = Size::new(SV_W + PAD * 2.0, h);
        self.bounds = Rect::from_origin_size(constraints.origin, size);
        size
    }

    fn bounds(&self) -> Rect {
        self.bounds
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let b = self.bounds;
        let theme = cx.theme;
        theme.look().popup(cx, b);

        let hue = *self.shared.hue.get();
        let hue_i = libm::roundf(hue) as i32;
        if self.sv_hue.get() != hue_i {
            self.sv_hue.set(hue_i);
            *self.sv_bmp.borrow_mut() = build_sv_bitmap(hue);
        }

        let sv = self.sv_rect();
        if let Some(bmp) = &*self.sv_bmp.borrow() {
            cx.canvas.draw_bitmap(sv, bmp);
        }
        cx.canvas
            .stroke_round_rect(sv, Radii::all(2.0), 1.0, &Paint::from(theme.border()));
        let rx = sv.x + *self.shared.sat.get() * sv.w;
        let ry = sv.y + (1.0 - *self.shared.val.get()) * sv.h;
        let reticle = Rect::new(rx - 5.0, ry - 5.0, 10.0, 10.0);
        cx.canvas
            .stroke_round_rect(reticle, Radii::all(5.0), 2.0, &Paint::from(Color::WHITE));
        cx.canvas.stroke_round_rect(
            reticle.inset(-1.0),
            Radii::all(6.0),
            1.0,
            &Paint::from(Color::BLACK),
        );

        let hr = self.hue_rect();
        if let Some(bmp) = &self.hue_bmp {
            cx.canvas.draw_bitmap(hr, bmp);
        }
        cx.canvas
            .stroke_round_rect(hr, Radii::all(3.0), 1.0, &Paint::from(theme.border()));
        let hx = hr.x + (hue / 360.0).clamp(0.0, 1.0) * hr.w;
        let h_knob = Rect::new(hx - 3.0, hr.y - 1.0, 6.0, hr.h + 2.0);
        cx.canvas
            .fill_round_rect(h_knob, Radii::all(3.0), &Paint::from(Color::WHITE));
        cx.canvas
            .stroke_round_rect(h_knob, Radii::all(3.0), 1.0, &Paint::from(Color::BLACK));

        let c = *self.shared.value.get();
        if let Some(ar) = self.alpha_rect() {
            let paint = Paint::linear(
                90.0,
                [
                    Color::rgba(c.r(), c.g(), c.b(), 0),
                    Color::rgba(c.r(), c.g(), c.b(), 255),
                ],
            );
            cx.canvas.fill_round_rect(ar, Radii::all(3.0), &paint);
            cx.canvas
                .stroke_round_rect(ar, Radii::all(3.0), 1.0, &Paint::from(theme.border()));
            let ax = ar.x + (f32::from(c.a()) / 255.0) * ar.w;
            let a_knob = Rect::new(ax - 3.0, ar.y - 1.0, 6.0, ar.h + 2.0);
            cx.canvas
                .fill_round_rect(a_knob, Radii::all(3.0), &Paint::from(Color::WHITE));
            cx.canvas
                .stroke_round_rect(a_knob, Radii::all(3.0), 1.0, &Paint::from(Color::BLACK));
        }

        for (i, &preset) in PRESETS.iter().enumerate() {
            let pr = self.preset_rect(i);
            cx.canvas
                .fill_round_rect(pr, Radii::all(3.0), &Paint::from(preset));
            cx.canvas
                .stroke_round_rect(pr, Radii::all(3.0), 1.0, &Paint::from(theme.border()));
        }

        let footer_y = self.presets_y() + SWATCH + GAP;
        let hex = if self.shared.show_alpha.get() {
            format!("#{:02X}{:02X}{:02X}{:02X}", c.r(), c.g(), c.b(), c.a())
        } else {
            format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b())
        };
        let preview = Rect::new(b.x + PAD, footer_y, 16.0, 16.0);
        cx.canvas
            .fill_round_rect(preview, Radii::all(3.0), &Paint::from(c));
        cx.canvas
            .stroke_round_rect(preview, Radii::all(3.0), 1.0, &Paint::from(theme.border()));
        cx.draw_text(
            Point::new(b.x + PAD + 24.0, footer_y),
            &hex,
            theme.text_primary(),
        );
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        let b = self.bounds;
        match event {
            Event::MousePress {
                pos,
                button: MouseButton::Left,
            } if b.contains(*pos) => {
                if self.sv_rect().contains(*pos) {
                    self.dragging.set(Some(DragPart::Sv));
                    self.apply_drag(DragPart::Sv, *pos);
                } else if self.hue_rect().contains(*pos) {
                    self.dragging.set(Some(DragPart::Hue));
                    self.apply_drag(DragPart::Hue, *pos);
                } else if self.alpha_rect().is_some_and(|r| r.contains(*pos)) {
                    self.dragging.set(Some(DragPart::Alpha));
                    self.apply_drag(DragPart::Alpha, *pos);
                } else if let Some(i) =
                    (0..PRESETS.len()).find(|&i| self.preset_rect(i).contains(*pos))
                {
                    let c = PRESETS[i];
                    let (h, s, v) = rgb_to_hsv(c.r(), c.g(), c.b());
                    self.shared.set_hsv(h, s, v, c.a());
                }
                cx.repaint(b);
                true
            }
            Event::MouseMove { pos } => {
                if let Some(part) = self.dragging.get() {
                    self.apply_drag(part, *pos);
                    cx.repaint(b);
                    return true;
                }
                false
            }
            Event::MouseRelease {
                button: MouseButton::Left,
                ..
            } => {
                self.dragging.set(None);
                false
            }
            Event::TouchBegin { finger_id, pos } if b.contains(*pos) => {
                self.active_finger.set(Some(*finger_id));
                if self.sv_rect().contains(*pos) {
                    self.dragging.set(Some(DragPart::Sv));
                    self.apply_drag(DragPart::Sv, *pos);
                } else if self.hue_rect().contains(*pos) {
                    self.dragging.set(Some(DragPart::Hue));
                    self.apply_drag(DragPart::Hue, *pos);
                } else if self.alpha_rect().is_some_and(|r| r.contains(*pos)) {
                    self.dragging.set(Some(DragPart::Alpha));
                    self.apply_drag(DragPart::Alpha, *pos);
                } else if let Some(i) =
                    (0..PRESETS.len()).find(|&i| self.preset_rect(i).contains(*pos))
                {
                    let c = PRESETS[i];
                    let (h, s, v) = rgb_to_hsv(c.r(), c.g(), c.b());
                    self.shared.set_hsv(h, s, v, c.a());
                }
                cx.repaint(b);
                true
            }
            Event::TouchMove { finger_id, pos } if self.active_finger.get() == Some(*finger_id) => {
                if let Some(part) = self.dragging.get() {
                    self.apply_drag(part, *pos);
                    cx.repaint(b);
                    return true;
                }
                false
            }
            Event::TouchEnd { finger_id, .. } | Event::TouchCancel { finger_id }
                if self.active_finger.get() == Some(*finger_id) =>
            {
                self.active_finger.set(None);
                self.dragging.set(None);
                true
            }
            Event::Blur => {
                self.active_finger.set(None);
                self.dragging.set(None);
                false
            }
            _ => false,
        }
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let b = self.bounds;
        alloc::vec![self
            .shared
            .value
            .subscribe(move || region.borrow_mut().mark(b))]
    }
}
