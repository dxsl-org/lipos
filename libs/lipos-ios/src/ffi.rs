// SPDX-License-Identifier: MIT OR Apache-2.0
//! C-ABI entrypoint implementation backing `include/lipos_ios.h`. Compiled and
//! unit-tested on all hosts (with `UiKitWindowHandle` + `accesskit_ios` active
//! on `target_os = "ios"` and `HeadlessPresenter` on host tests).

use std::ffi::c_void;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use lipos::event::{Event, KeyCode, Modifiers};
use lipos::insets::EdgeInsets;
use lipos::render::Renderer;
use lipos::{App, IntoNode};
use lipos_mobile::{Backend, MobileSession};

use crate::platform::{CallbackOwner, IosPlatform, LiposIosCallbacks};
use crate::protocol::{decode_appearance, decode_touch, lifecycle};

static APPEARANCE_SERIAL: AtomicU32 = AtomicU32::new(1);

#[cfg(all(target_os = "ios", feature = "accesskit"))]
struct IosAccessState {
    activated: std::sync::atomic::AtomicBool,
    deactivated: std::sync::atomic::AtomicBool,
    actions: std::sync::Mutex<Vec<accesskit::ActionRequest>>,
    owner: Arc<CallbackOwner>,
}

#[cfg(all(target_os = "ios", feature = "accesskit"))]
#[derive(Clone)]
struct IosAccessHandler(Arc<IosAccessState>);

#[cfg(all(target_os = "ios", feature = "accesskit"))]
impl accesskit::ActivationHandler for IosAccessHandler {
    fn request_initial_tree(&mut self) -> Option<accesskit::TreeUpdate> {
        self.0.activated.store(true, Ordering::Release);
        self.0.deactivated.store(false, Ordering::Release);
        self.0.owner.request_frame();
        None
    }
}

#[cfg(all(target_os = "ios", feature = "accesskit"))]
impl accesskit::ActionHandler for IosAccessHandler {
    fn do_action(&mut self, request: accesskit::ActionRequest) {
        if let Ok(mut q) = self.0.actions.lock() {
            if q.len() < 128 {
                q.push(request);
            }
        }
        self.0.owner.request_frame();
    }
}

#[cfg(all(target_os = "ios", feature = "accesskit"))]
impl accesskit::DeactivationHandler for IosAccessHandler {
    fn deactivate_accessibility(&mut self) {
        self.0.activated.store(false, Ordering::Release);
        self.0.deactivated.store(true, Ordering::Release);
        self.0.owner.request_frame();
    }
}

/// Opaque handle owned by `LiposShell.swift` for the lifetime of `LiposView`.
pub struct LiposIosApp {
    session: MobileSession,
    backend: Backend,
    owner: Arc<CallbackOwner>,
    #[cfg(all(target_os = "ios", feature = "accesskit"))]
    access: Option<(accesskit_ios::SubclassingAdapter, Arc<IosAccessState>)>,
}

impl LiposIosApp {
    /// Construct a boxed handle from a root widget closure and Swift callbacks.
    ///
    /// Panic-safe across `extern "C"`: returns null on panic and releases
    /// `callbacks.user_data` cleanly.
    pub fn new<F, N>(make_root: F, callbacks: LiposIosCallbacks) -> *mut Self
    where
        F: FnOnce() -> N,
        N: IntoNode,
    {
        Self::build(move || MobileSession::new(make_root), callbacks)
    }

    /// Construct a boxed handle from a custom [`App`] builder and Swift callbacks.
    pub fn from_app<F>(make_app: F, callbacks: LiposIosCallbacks) -> *mut Self
    where
        F: FnOnce(Box<dyn Renderer>) -> App,
    {
        Self::build(move || MobileSession::from_app(make_app), callbacks)
    }

    fn build(
        make_session: impl FnOnce() -> MobileSession,
        callbacks: LiposIosCallbacks,
    ) -> *mut Self {
        let owner = CallbackOwner::new(callbacks);
        match catch_unwind(AssertUnwindSafe(|| {
            let mut session = make_session();
            session.set_platform(Box::new(IosPlatform::new(Arc::clone(&owner))));
            let wake_owner = Arc::clone(&owner);
            session.set_waker(move || wake_owner.request_frame());
            Box::into_raw(Box::new(Self {
                session,
                backend: Backend::Auto,
                owner,
                #[cfg(all(target_os = "ios", feature = "accesskit"))]
                access: None,
            }))
        })) {
            Ok(ptr) => ptr,
            Err(_) => {
                eprintln!("lipos-ios: panic caught in lipos_ios_app_create");
                std::ptr::null_mut()
            }
        }
    }
}

fn with_app<R: Default>(app: *mut LiposIosApp, f: impl FnOnce(&mut LiposIosApp) -> R) -> R {
    if app.is_null() {
        return R::default();
    }
    match catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: Non-null handle created by `LiposIosApp::new` and used on main thread.
        let app = unsafe { &mut *app };
        f(app)
    })) {
        Ok(val) => val,
        Err(_) => {
            eprintln!("lipos-ios: panic caught at C-ABI boundary");
            R::default()
        }
    }
}

unsafe fn utf8_from_raw<'a>(ptr: *const u8, len: usize) -> Option<&'a str> {
    if ptr.is_null() || len == 0 {
        return Some("");
    }
    let slice = unsafe { std::slice::from_raw_parts(ptr, len) };
    std::str::from_utf8(slice).ok()
}

/// Attach a `UIView` (on iOS) or headless presenter (on host tests) to `app`.
///
/// # Safety
/// `app` must be null or a valid main-thread handle returned by [`LiposIosApp::new`];
/// on iOS, `ui_view` must remain valid until [`lipos_ios_detach_view`] is called.
#[no_mangle]
pub unsafe extern "C" fn lipos_ios_attach_view(
    app: *mut LiposIosApp,
    ui_view: *mut c_void,
    width_px: u32,
    height_px: u32,
    scale: f32,
) -> bool {
    with_app(app, |app| {
        #[cfg(target_os = "ios")]
        {
            use raw_window_handle::{
                RawDisplayHandle, RawWindowHandle, UiKitDisplayHandle, UiKitWindowHandle,
            };
            let Some(view) = std::ptr::NonNull::new(ui_view) else {
                return false;
            };
            let wh = RawWindowHandle::UiKit(UiKitWindowHandle::new(view));
            let dh = RawDisplayHandle::UiKit(UiKitDisplayHandle::new());
            // SAFETY: `LiposView` calls `lipos_ios_detach_view` before deinit/removal.
            let raw = unsafe { lipos_mobile::RawSurface::from_raw(wh, dh) };
            let ok = match app
                .session
                .attach_surface(raw, width_px, height_px, scale, app.backend)
            {
                Ok(_) => true,
                Err(err) => {
                    eprintln!("lipos-ios: attach_surface failed: {err}");
                    false
                }
            };
            #[cfg(feature = "accesskit")]
            if ok && app.access.is_none() {
                let state = Arc::new(IosAccessState {
                    activated: std::sync::atomic::AtomicBool::new(false),
                    deactivated: std::sync::atomic::AtomicBool::new(false),
                    actions: std::sync::Mutex::new(Vec::new()),
                    owner: Arc::clone(&app.owner),
                });
                let handler = IosAccessHandler(Arc::clone(&state));
                // SAFETY: `ui_view` is a live `UIView` pointer on the main thread.
                let adapter = unsafe {
                    accesskit_ios::SubclassingAdapter::new(
                        ui_view,
                        handler.clone(),
                        handler.clone(),
                        handler,
                    )
                };
                app.access = Some((adapter, state));
            }
            ok
        }
        #[cfg(not(target_os = "ios"))]
        {
            let _ = (ui_view, app.backend, &app.owner);
            let p = Box::new(lipos_mobile::HeadlessPresenter::new(
                app.session.back_buffer(),
            ));
            app.session.attach_presenter(p, width_px, height_px, scale);
            true
        }
    })
}

/// Resize the attached view surface.
///
/// # Safety
/// `app` must be null or a valid main-thread handle returned by [`LiposIosApp::new`].
#[no_mangle]
pub unsafe extern "C" fn lipos_ios_resize(
    app: *mut LiposIosApp,
    width_px: u32,
    height_px: u32,
    scale: f32,
) {
    with_app(app, |app| {
        app.session.resize_surface(width_px, height_px, scale)
    });
}

/// Detach the native view surface immediately (preserving `App` state).
///
/// # Safety
/// `app` must be null or a valid main-thread handle returned by [`LiposIosApp::new`].
#[no_mangle]
pub unsafe extern "C" fn lipos_ios_detach_view(app: *mut LiposIosApp) {
    with_app(app, |app| {
        app.session.detach_surface();
        #[cfg(all(target_os = "ios", feature = "accesskit"))]
        {
            app.access = None;
        }
    });
}

/// Deliver a lifecycle transition (`0` = Resumed, `1` = Suspended, `2` = MemoryWarning).
///
/// # Safety
/// `app` must be null or a valid main-thread handle returned by [`LiposIosApp::new`].
#[no_mangle]
pub unsafe extern "C" fn lipos_ios_lifecycle(app: *mut LiposIosApp, phase: i32) {
    with_app(app, |app| match phase {
        lifecycle::RESUMED => app.session.set_suspended(false),
        lifecycle::SUSPENDED => app.session.set_suspended(true),
        lifecycle::MEMORY_WARNING => app.session.memory_warning(),
        _ => {}
    });
}

/// Deliver logical-pixel safe-area and bottom virtual-keyboard insets.
///
/// # Safety
/// `app` must be null or a valid main-thread handle returned by [`LiposIosApp::new`].
#[no_mangle]
pub unsafe extern "C" fn lipos_ios_insets(
    app: *mut LiposIosApp,
    safe_top: f32,
    safe_right: f32,
    safe_bottom: f32,
    safe_left: f32,
    keyboard_bottom: f32,
) {
    with_app(app, |app| {
        app.session.set_insets(
            EdgeInsets::new(safe_top, safe_right, safe_bottom, safe_left),
            EdgeInsets::new(0.0, 0.0, keyboard_bottom, 0.0),
        );
    });
}

/// Deliver one multi-touch contact event (`finger_id` is a stable `u64`).
///
/// # Safety
/// `app` must be null or a valid main-thread handle returned by [`LiposIosApp::new`].
#[no_mangle]
pub unsafe extern "C" fn lipos_ios_touch(
    app: *mut LiposIosApp,
    phase: i32,
    finger_id: u64,
    x_px: f32,
    y_px: f32,
) {
    with_app(app, |app| {
        if let Some(ev) = decode_touch(phase, finger_id, x_px, y_px) {
            app.session.push_event(ev);
        }
    });
}

/// Deliver an IME preedit (`markedText`) update.
///
/// # Safety
/// `app` must be null or a valid main-thread handle; if `len > 0`, `utf8` must point to
/// `len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn lipos_ios_ime_preedit(
    app: *mut LiposIosApp,
    utf8: *const u8,
    len: usize,
    cursor_start: i32,
    cursor_end: i32,
) {
    with_app(app, |app| {
        if let Some(s) = unsafe { utf8_from_raw(utf8, len) } {
            let cursor = if cursor_start >= 0 && cursor_end >= cursor_start {
                Some((cursor_start as usize, cursor_end as usize))
            } else {
                None
            };
            app.session.push_event(Event::ImePreedit {
                text: String::from(s),
                cursor,
            });
        }
    });
}

/// Deliver committed IME text (`insertText`).
///
/// # Safety
/// `app` must be null or a valid main-thread handle; if `len > 0`, `utf8` must point to
/// `len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn lipos_ios_ime_commit(app: *mut LiposIosApp, utf8: *const u8, len: usize) {
    with_app(app, |app| {
        if let Some(s) = unsafe { utf8_from_raw(utf8, len) } {
            if !s.is_empty() {
                app.session.push_event(Event::ImeCommit(String::from(s)));
            }
        }
    });
}

/// Deliver a native Backspace key press/release (`UIKeyInput.deleteBackward`),
/// cleanly deleting active selections and multi-codepoint graphemes.
///
/// # Safety
/// `app` must be null or a valid main-thread handle returned by [`LiposIosApp::new`].
#[no_mangle]
pub unsafe extern "C" fn lipos_ios_ime_backspace(app: *mut LiposIosApp) {
    with_app(app, |app| {
        app.session.push_event(Event::KeyPress {
            key: KeyCode::Backspace,
            modifiers: Modifiers::NONE,
        });
        app.session.push_event(Event::KeyRelease {
            key: KeyCode::Backspace,
        });
    });
}

/// Deliver a surrounding-text deletion request.
///
/// # Safety
/// `app` must be null or a valid main-thread handle returned by [`LiposIosApp::new`].
#[no_mangle]
pub unsafe extern "C" fn lipos_ios_ime_delete_surrounding(
    app: *mut LiposIosApp,
    before_bytes: usize,
    after_bytes: usize,
) {
    with_app(app, |app| {
        app.session.push_event(Event::ImeDeleteSurrounding {
            before_bytes,
            after_bytes,
        });
    });
}

/// Update `SystemAppearance` from `UITraitCollection` & Dynamic Type.
///
/// # Safety
/// `app` must be null or a valid main-thread handle returned by [`LiposIosApp::new`].
#[no_mangle]
pub unsafe extern "C" fn lipos_ios_appearance(
    app: *mut LiposIosApp,
    dark: bool,
    tint_rgba: u32,
    high_contrast: bool,
    reduced_motion: bool,
    text_scale: f32,
) {
    with_app(app, |app| {
        let appearance =
            decode_appearance(dark, tint_rgba, high_contrast, reduced_motion, text_scale);
        let serial = APPEARANCE_SERIAL.fetch_add(1, Ordering::Relaxed);
        lipos::theme::set_system_appearance(&appearance, serial);
        app.session.app_mut().mark_dirty();
    });
}

/// Register a system fallback font (TTF/OTF bytes supplied by Swift/CoreText).
///
/// # Safety
/// `app` must be null or a valid main-thread handle; if `len > 0`, `bytes` must point to
/// `len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn lipos_ios_register_font(
    app: *mut LiposIosApp,
    bytes: *const u8,
    len: usize,
) {
    with_app(app, |app| {
        if !bytes.is_null() && len > 0 && len <= 64 * 1024 * 1024 {
            let slice = unsafe { std::slice::from_raw_parts(bytes, len) };
            let inner = app.session.app_mut();
            if let Some(id) = inner.register_font("ios-system-fallback", slice) {
                inner.add_fallback_font(id);
            }
        }
    });
}

/// Trigger back navigation (`true` if Lipos popped an overlay or `StackNavigator`).
///
/// # Safety
/// `app` must be null or a valid main-thread handle returned by [`LiposIosApp::new`].
#[no_mangle]
pub unsafe extern "C" fn lipos_ios_back_requested(app: *mut LiposIosApp) -> bool {
    with_app(app, |app| app.session.back_requested())
}

/// Tick one frame. Returns `-2` when close is requested (`LIPOS_SMOKE` done),
/// `-1` when idle (Swift pauses `CADisplayLink` at 0 FPS), `0` for immediate
/// next vsync, or positive ms until next timer (or transient retry backoff).
///
/// # Safety
/// `app` must be null or a valid main-thread handle returned by [`LiposIosApp::new`].
#[no_mangle]
pub unsafe extern "C" fn lipos_ios_tick(app: *mut LiposIosApp) -> i32 {
    with_app(app, |app| {
        #[cfg(all(target_os = "ios", feature = "accesskit"))]
        if let Some((_, state)) = &app.access {
            if state.deactivated.swap(false, Ordering::AcqRel) {
                app.session.app_mut().access_deactivate();
            }
            let queued: Vec<_> = state
                .actions
                .lock()
                .map(|mut q| std::mem::take(&mut *q))
                .unwrap_or_default();
            for req in queued {
                if let Some(action) = lipos_mobile::access::to_accesskit_action(&req) {
                    app.session
                        .app_mut()
                        .access_action(req.target_node.0, action);
                }
            }
        }

        match app.session.tick_frame() {
            Ok(outcome) => {
                #[cfg(all(target_os = "ios", feature = "accesskit"))]
                if let Some((access, state)) = &app.access {
                    if state.activated.swap(false, Ordering::AcqRel) {
                        let initial = app.session.app_mut().access_tree();
                        if let Some(events) = access.update_if_active(|| {
                            lipos_mobile::access::to_tree_update(initial, true)
                        }) {
                            events.raise();
                        }
                    } else if let Some(update) = app.session.app_mut().access_update() {
                        if let Some(events) = access.update_if_active(|| {
                            lipos_mobile::access::to_tree_update(update, false)
                        }) {
                            events.raise();
                        }
                    }
                }
                if outcome.should_close {
                    return -2;
                }
                match outcome.next_deadline_ms {
                    None => -1,
                    Some(ms) => i32::try_from(ms).unwrap_or(i32::MAX),
                }
            }
            Err(err) => {
                eprintln!("lipos-ios: tick_frame failed: {err}");
                32
            }
        }
    })
}

/// Free the handle created by `LiposIosApp::new`.
///
/// # Safety
/// `app` must be null or a handle returned by [`LiposIosApp::new`] that will not be
/// used again after this call.
#[no_mangle]
pub unsafe extern "C" fn lipos_ios_destroy(app: *mut LiposIosApp) {
    if !app.is_null() {
        let _ = catch_unwind(AssertUnwindSafe(|| {
            // SAFETY: Caller transfers sole ownership back to Rust.
            drop(unsafe { Box::from_raw(app) });
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lipos::prelude::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn c_abi_lifecycle_touch_ime_and_idle_pause() {
        let text = Signal::new(String::new());
        let t = text.clone();
        let app = LiposIosApp::new(
            move || SafeArea::new(TextEdit::new(&t).height(40.0)),
            LiposIosCallbacks::default(),
        );
        unsafe {
            assert!(lipos_ios_attach_view(
                app,
                std::ptr::null_mut(),
                390,
                844,
                3.0
            ));
            lipos_ios_insets(app, 59.0, 0.0, 34.0, 0.0, 0.0);
            assert_eq!(lipos_ios_tick(app), -1, "idle frame pauses CADisplayLink");

            // Tap field (inside safe area top 59pt * 3 = 177px -> y=220px).
            lipos_ios_touch(app, 0, 0xDEAD_BEEF, 120.0, 220.0);
            lipos_ios_touch(app, 2, 0xDEAD_BEEF, 120.0, 220.0);
            let _ = lipos_ios_tick(app);

            // Vietnamese IME commit + Backspace deletes last char cleanly.
            let msg = "Xin chào";
            lipos_ios_ime_commit(app, msg.as_ptr(), msg.len());
            let _ = lipos_ios_tick(app);
            assert_eq!(*text.get(), "Xin chào");

            lipos_ios_ime_backspace(app);
            let _ = lipos_ios_tick(app);
            assert_eq!(*text.get(), "Xin chà");

            // Suspend -> idle -1 & zero draws; resume + destroy cleanly.
            lipos_ios_lifecycle(app, lifecycle::SUSPENDED);
            assert_eq!(lipos_ios_tick(app), -1);
            lipos_ios_lifecycle(app, lifecycle::MEMORY_WARNING);
            lipos_ios_lifecycle(app, lifecycle::RESUMED);
            lipos_ios_detach_view(app);
            lipos_ios_destroy(app);
        }
    }

    #[test]
    fn panic_in_app_create_returns_null_and_releases_user_data_once() {
        static RELEASED: AtomicUsize = AtomicUsize::new(0);
        unsafe extern "C" fn on_release(_ptr: *mut c_void) {
            RELEASED.fetch_add(1, Ordering::SeqCst);
        }
        RELEASED.store(0, Ordering::SeqCst);
        let cbs = LiposIosCallbacks {
            user_data: 0x1234 as *mut c_void,
            release_user_data: Some(on_release),
            ..Default::default()
        };
        let ptr = LiposIosApp::new(|| -> Text { panic!("simulated root panic") }, cbs);
        assert!(ptr.is_null());
        assert_eq!(RELEASED.load(Ordering::SeqCst), 1);
    }
}
