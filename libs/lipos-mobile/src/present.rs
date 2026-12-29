// SPDX-License-Identifier: MIT OR Apache-2.0
//! Presentation contract for mobile surfaces: [`MobilePresent`], [`Backend`],
//! [`RawSurface`], and [`HeadlessPresenter`] for deterministic host testing.

use lipos::render::{BufferTarget, PixelRect, SharedTarget};
use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawDisplayHandle,
    RawWindowHandle, WindowHandle,
};

#[cfg(target_endian = "big")]
compile_error!("lipos-mobile converts BGRA bytes as little-endian 0RGB words");

/// Presentation backend preference for a mobile surface.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Backend {
    /// Prefer hardware GPU presentation (`wgpu`) when enabled and available,
    /// falling back to CPU presentation (`softbuffer`).
    #[default]
    Auto,
    /// Present through `softbuffer` (`ANativeWindow` on Android, `UIKit` on iOS).
    Cpu,
    /// Present through `wgpu` (Vulkan on Android, Metal on iOS).
    Gpu,
}

/// Shows Lipos's CPU back buffer on a native mobile surface.
pub trait MobilePresent {
    /// Match the native surface's physical size in pixels. Returns `true` when
    /// the size changed and a full relayout/repaint is needed.
    fn resize(&mut self, width: u32, height: u32) -> bool;

    /// Present only regions damaged since the previous present. Returns `true`
    /// when a frame went to the screen.
    fn present(&mut self) -> Result<bool, String>;

    /// Present the entire back buffer (e.g. freshly attached or recreated surface).
    fn present_all(&mut self) -> Result<bool, String>;

    /// Whether this presenter supports a `width` × `height` surface.
    fn fits(&self, _width: u32, _height: u32) -> bool {
        true
    }

    /// Whether a previous presentation failed transiently and still needs a retry.
    fn is_stale(&self) -> bool {
        false
    }
}

/// Raw native window + display handles supplied by Android (`ANativeWindow`)
/// or iOS (`UIView`).
///
/// # Safety contract
/// The caller MUST call [`MobileSession::detach_surface`](crate::MobileSession::detach_surface)
/// before the underlying `ANativeWindow` or `UIView` is destroyed by the OS.
#[derive(Clone, Copy, Debug)]
pub struct RawSurface {
    window: RawWindowHandle,
    display: RawDisplayHandle,
}

impl RawSurface {
    /// Wrap validated raw native handles.
    ///
    /// # Safety
    /// `window` and `display` must remain valid until the presenter using this
    /// `RawSurface` is dropped (e.g. via `MobileSession::detach_surface`).
    pub unsafe fn from_raw(window: RawWindowHandle, display: RawDisplayHandle) -> Self {
        Self { window, display }
    }

    /// Raw window handle.
    pub fn window_handle_raw(&self) -> RawWindowHandle {
        self.window
    }

    /// Raw display handle.
    pub fn display_handle_raw(&self) -> RawDisplayHandle {
        self.display
    }
}

impl HasWindowHandle for RawSurface {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        // SAFETY: Caller upholds the handle lifetime invariant on `from_raw`.
        Ok(unsafe { WindowHandle::borrow_raw(self.window) })
    }
}

impl HasDisplayHandle for RawSurface {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        // SAFETY: Caller upholds the handle lifetime invariant on `from_raw`.
        Ok(unsafe { DisplayHandle::borrow_raw(self.display) })
    }
}

/// Resize `back` to at least `1 × 1` when dimensions change.
pub fn resize_back(
    back: &SharedTarget<BufferTarget>,
    size: &mut (u32, u32),
    width: u32,
    height: u32,
) -> bool {
    let new = (width.max(1), height.max(1));
    if new == *size {
        return false;
    }
    *size = new;
    *back.borrow_mut() = BufferTarget::new(new.0, new.1);
    true
}

/// Copy `rect` from packed BGRA8888 `src` into `0RGB` `u32` words in `dst`.
pub fn copy_bgra_to_0rgb(src: &[u8], dst: &mut [u32], width: u32, rect: PixelRect) {
    let width = width as usize;
    if width == 0 {
        return;
    }
    let max_pixels = dst.len().min(src.len() / 4);
    let height = max_pixels / width;
    let span = |start: i32, len: u32, end: usize| {
        let clamp = |v: i64| v.clamp(0, end as i64) as usize;
        (
            clamp(i64::from(start)),
            clamp(i64::from(start) + i64::from(len)),
        )
    };
    let (x0, x1) = span(rect.x, rect.w, width);
    let (y0, y1) = span(rect.y, rect.h, height);
    for y in y0..y1 {
        let row = y * width;
        let from = &src[(row + x0) * 4..(row + x1) * 4];
        for (o, px) in dst[row + x0..row + x1]
            .iter_mut()
            .zip(from.as_chunks::<4>().0)
        {
            *o = u32::from_le_bytes([px[0], px[1], px[2], 0]);
        }
    }
}

/// In-memory presenter used for headless host tests and CI verification.
pub struct HeadlessPresenter {
    back: SharedTarget<BufferTarget>,
    size: (u32, u32),
    presents: u64,
}

impl HeadlessPresenter {
    /// Attach to `back`.
    pub fn new(back: SharedTarget<BufferTarget>) -> Self {
        Self {
            back,
            size: (0, 0),
            presents: 0,
        }
    }

    /// Number of non-empty frames presented.
    pub fn presents(&self) -> u64 {
        self.presents
    }
}

impl MobilePresent for HeadlessPresenter {
    fn resize(&mut self, width: u32, height: u32) -> bool {
        resize_back(&self.back, &mut self.size, width, height)
    }

    fn present(&mut self) -> Result<bool, String> {
        let rects = self.back.borrow_mut().take_damage_rects();
        if rects.is_empty() {
            return Ok(false);
        }
        self.presents += 1;
        Ok(true)
    }

    fn present_all(&mut self) -> Result<bool, String> {
        self.back.borrow_mut().take_damage();
        self.presents += 1;
        Ok(true)
    }
}
