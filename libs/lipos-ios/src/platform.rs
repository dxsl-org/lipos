// SPDX-License-Identifier: MIT OR Apache-2.0
//! C-ABI callback table and `IosPlatform` implementation bridging Lipos's
//! `Platform` trait to `LiposShell.swift` with ref-counted `user_data` ownership.

use std::ffi::c_void;
use std::sync::Arc;

use lipos::layout::Rect;
use lipos::platform::{HapticKind, Platform, TextInputConfig, TextInputKind};

use crate::protocol::{haptic_code, keyboard_type_code, return_key_code};

/// Function-pointer table supplied by `LiposShell.swift` (matches `LiposIosCallbacks`
/// in `include/lipos_ios.h`).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct LiposIosCallbacks {
    /// Opaque Swift proxy pointer passed back into every callback.
    pub user_data: *mut c_void,
    /// Optional destructor called once when the last Rust owner (including any
    /// background `App::channel` waker clones) releases `user_data`.
    pub release_user_data: Option<unsafe extern "C" fn(*mut c_void)>,
    /// Copy UTF-8 bytes onto `UIPasteboard.general`.
    pub set_clipboard_utf8: Option<unsafe extern "C" fn(*mut c_void, *const u8, usize)>,
    /// Read UTF-8 bytes from `UIPasteboard.general` into `out_buf` (returns byte length).
    pub get_clipboard_utf8: Option<unsafe extern "C" fn(*mut c_void, *mut u8, usize) -> usize>,
    /// Show/update or hide the iOS virtual keyboard on `LiposView`.
    pub update_ime: Option<
        unsafe extern "C" fn(*mut c_void, bool, i32, i32, bool, bool, f32, f32, f32, f32, u64),
    >,
    /// Trigger UIKit haptic feedback.
    pub haptic: Option<unsafe extern "C" fn(*mut c_void, i32)>,
    /// Open a validated external URL via `UIApplication.shared.open`.
    pub open_url_utf8: Option<unsafe extern "C" fn(*mut c_void, *const u8, usize) -> bool>,
    /// Wake `CADisplayLink` when a background `App::channel` delivers data.
    pub request_frame: Option<unsafe extern "C" fn(*mut c_void)>,
}

// SAFETY: Swift callbacks dispatch UIKit work to `DispatchQueue.main` internally
// and `CallbackOwner` keeps `user_data` alive across threads until the last Arc drops.
unsafe impl Send for LiposIosCallbacks {}
unsafe impl Sync for LiposIosCallbacks {}

impl Default for LiposIosCallbacks {
    fn default() -> Self {
        Self {
            user_data: std::ptr::null_mut(),
            release_user_data: None,
            set_clipboard_utf8: None,
            get_clipboard_utf8: None,
            update_ime: None,
            haptic: None,
            open_url_utf8: None,
            request_frame: None,
        }
    }
}

/// Ref-counted owner ensuring `callbacks.user_data` remains valid for every
/// background waker clone until the very last Rust handle drops.
pub(crate) struct CallbackOwner {
    callbacks: LiposIosCallbacks,
}

// SAFETY: `user_data` points to Swift's thread-safe `LiposWeakProxy` retained
// until `release_user_data` runs on `Drop`.
unsafe impl Send for CallbackOwner {}
unsafe impl Sync for CallbackOwner {}

impl CallbackOwner {
    pub(crate) fn new(callbacks: LiposIosCallbacks) -> Arc<Self> {
        Arc::new(Self { callbacks })
    }

    pub(crate) fn callbacks(&self) -> LiposIosCallbacks {
        self.callbacks
    }

    pub(crate) fn request_frame(&self) {
        if let Some(wake) = self.callbacks.request_frame {
            // SAFETY: `self` guarantees `user_data` has not yet been released.
            unsafe { wake(self.callbacks.user_data) };
        }
    }
}

impl Drop for CallbackOwner {
    fn drop(&mut self) {
        if let Some(release) = self.callbacks.release_user_data {
            if !self.callbacks.user_data.is_null() {
                // SAFETY: Called once when the last `Arc<CallbackOwner>` drops.
                unsafe { release(self.callbacks.user_data) };
            }
        }
    }
}

pub(crate) struct IosPlatform {
    owner: Arc<CallbackOwner>,
}

impl IosPlatform {
    pub(crate) fn new(owner: Arc<CallbackOwner>) -> Self {
        Self { owner }
    }
}

impl Platform for IosPlatform {
    fn clipboard_text(&self) -> Option<String> {
        let cb = self.owner.callbacks();
        let f = cb.get_clipboard_utf8?;
        // SAFETY: Swift callback caches UTF-8 bytes on `(null, 0)` size query
        // and copies bounded bytes on the follow-up call.
        let len = unsafe { f(cb.user_data, std::ptr::null_mut(), 0) };
        if len == 0 {
            return None;
        }
        if len > 4 * 1024 * 1024 {
            // Drain any cached buffer on the Swift side so oversized clipboards
            // are never retained after rejection.
            let mut scratch = [0u8; 1];
            let _ = unsafe { f(cb.user_data, scratch.as_mut_ptr(), 1) };
            return None;
        }
        let mut buf = vec![0u8; len];
        let written = unsafe { f(cb.user_data, buf.as_mut_ptr(), buf.len()) };
        buf.truncate(written.min(buf.len()));
        String::from_utf8(buf).ok()
    }

    fn set_clipboard_text(&self, text: &str) {
        let cb = self.owner.callbacks();
        if let Some(f) = cb.set_clipboard_utf8 {
            // SAFETY: Valid UTF-8 slice passed for duration of call.
            unsafe { f(cb.user_data, text.as_ptr(), text.len()) };
        }
    }

    fn set_text_input(&self, area: Option<Rect>) {
        let cfg = area.map(TextInputConfig::from_area);
        self.set_text_input_config(cfg.as_ref());
    }

    fn set_text_input_config(&self, config: Option<&TextInputConfig>) {
        let cb = self.owner.callbacks();
        let Some(f) = cb.update_ime else {
            return;
        };
        match config {
            None => unsafe {
                f(
                    cb.user_data,
                    false,
                    0,
                    0,
                    false,
                    false,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0,
                );
            },
            Some(c) => {
                let secure = c.kind == TextInputKind::Password;
                unsafe {
                    f(
                        cb.user_data,
                        true,
                        keyboard_type_code(c.kind),
                        return_key_code(c.action),
                        !secure && c.autocorrect,
                        secure,
                        c.area.x,
                        c.area.y,
                        c.area.w,
                        c.area.h,
                        c.field_id,
                    );
                }
            }
        }
    }

    fn haptic(&self, kind: HapticKind) {
        let cb = self.owner.callbacks();
        if let Some(f) = cb.haptic {
            unsafe { f(cb.user_data, haptic_code(kind)) };
        }
    }

    fn open_url(&self, url: &str) -> bool {
        let Some(valid) = lipos_mobile::services::validate_external_url(url) else {
            return false;
        };
        let cb = self.owner.callbacks();
        if let Some(f) = cb.open_url_utf8 {
            unsafe { f(cb.user_data, valid.as_ptr(), valid.len()) }
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn oversized_clipboard_drains_cached_buffer_and_returns_none() {
        static CALLS: AtomicUsize = AtomicUsize::new(0);
        unsafe extern "C" fn fake_get(_ctx: *mut c_void, out: *mut u8, cap: usize) -> usize {
            let n = CALLS.fetch_add(1, Ordering::SeqCst);
            if out.is_null() || cap == 0 {
                assert_eq!(n, 0);
                5 * 1024 * 1024
            } else {
                0
            }
        }
        let cbs = LiposIosCallbacks {
            get_clipboard_utf8: Some(fake_get),
            ..LiposIosCallbacks::default()
        };
        let owner = CallbackOwner::new(cbs);
        let platform = IosPlatform::new(owner);
        assert_eq!(platform.clipboard_text(), None);
        assert_eq!(CALLS.load(Ordering::SeqCst), 2);
    }
}
