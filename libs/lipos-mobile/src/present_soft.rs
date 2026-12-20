// SPDX-License-Identifier: MIT OR Apache-2.0
//! Software presenter backed by `softbuffer` (`ANativeWindow` on Android,
//! `UIKit` layer on iOS).

use std::num::NonZeroU32;
use std::rc::Rc;

use lipos::render::{BufferTarget, PixelRect, SharedTarget};

use crate::present::{copy_bgra_to_0rgb, resize_back, MobilePresent, RawSurface};

/// Presents Lipos's CPU back buffer via `softbuffer`.
pub struct SoftPresenter {
    surface: softbuffer::Surface<Rc<RawSurface>, Rc<RawSurface>>,
    back: SharedTarget<BufferTarget>,
    size: (u32, u32),
    configured_size: (u32, u32),
}

impl SoftPresenter {
    /// Create a software surface bound to `raw`.
    pub fn new(raw: Rc<RawSurface>, back: SharedTarget<BufferTarget>) -> Result<Self, String> {
        let context = softbuffer::Context::new(raw.clone()).map_err(|e| e.to_string())?;
        let surface = softbuffer::Surface::new(&context, raw).map_err(|e| e.to_string())?;
        Ok(Self {
            surface,
            back,
            size: (0, 0),
            configured_size: (0, 0),
        })
    }

    fn copy_out(&mut self, damage: Option<&[PixelRect]>) -> Result<(), String> {
        let (width, height) = self.size;
        let (Some(w), Some(h)) = (NonZeroU32::new(width), NonZeroU32::new(height)) else {
            return Ok(());
        };
        if self.configured_size != (width, height) {
            self.surface.resize(w, h).map_err(|e| e.to_string())?;
            self.configured_size = (width, height);
        }
        let mut buffer = self.surface.buffer_mut().map_err(|e| e.to_string())?;
        let full = PixelRect {
            x: 0,
            y: 0,
            w: width,
            h: height,
        };
        let rects = match damage {
            Some(rects) if buffer.age() == 1 => rects,
            _ => core::slice::from_ref(&full),
        };
        let back = self.back.borrow();
        let mut shown = Vec::with_capacity(rects.len());
        for &rect in rects {
            let x0 = i64::from(rect.x).clamp(0, i64::from(width)) as u32;
            let y0 = i64::from(rect.y).clamp(0, i64::from(height)) as u32;
            let x1 = (i64::from(rect.x) + i64::from(rect.w)).clamp(0, i64::from(width)) as u32;
            let y1 = (i64::from(rect.y) + i64::from(rect.h)).clamp(0, i64::from(height)) as u32;
            let (Some(rw), Some(rh)) = (
                NonZeroU32::new(x1.saturating_sub(x0)),
                NonZeroU32::new(y1.saturating_sub(y0)),
            ) else {
                continue;
            };
            copy_bgra_to_0rgb(back.pixels(), &mut buffer, width, rect);
            shown.push(softbuffer::Rect {
                x: x0,
                y: y0,
                width: rw,
                height: rh,
            });
        }
        drop(back);
        if shown.is_empty() {
            return Ok(());
        }
        buffer
            .present_with_damage(&shown)
            .map_err(|e| e.to_string())
    }
}

impl MobilePresent for SoftPresenter {
    fn resize(&mut self, width: u32, height: u32) -> bool {
        resize_back(&self.back, &mut self.size, width, height)
    }

    fn present(&mut self) -> Result<bool, String> {
        let rects = self.back.borrow_mut().take_damage_rects();
        if rects.is_empty() {
            return Ok(false);
        }
        self.copy_out(Some(&rects))?;
        Ok(true)
    }

    fn present_all(&mut self) -> Result<bool, String> {
        self.back.borrow_mut().take_damage();
        self.copy_out(None)?;
        Ok(true)
    }
}
