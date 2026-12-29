// SPDX-License-Identifier: MIT OR Apache-2.0
//! `android-activity` (`GameActivity`) event loop driving [`MobileSession`].

use std::ptr::NonNull;
use std::sync::Arc;
use std::time::Duration;

use android_activity::input::{InputEvent, MotionAction};
use android_activity::{AndroidApp, MainEvent, PollEvent};
use lipos::event::Event;
use lipos::layout::Point;
use lipos::render::Renderer;
use lipos::{App, IntoNode};
use lipos_mobile::{Backend, MobileSession, RawSurface};
use raw_window_handle::{
    AndroidDisplayHandle, AndroidNdkWindowHandle, RawDisplayHandle, RawWindowHandle,
};

use crate::jni_bridge::{self, BridgeMessage};
use crate::platform::AndroidPlatform;
use crate::protocol::decode_insets;

pub(crate) fn run<F, N>(app: AndroidApp, backend: Backend, make_root: F)
where
    F: FnOnce() -> N + 'static,
    N: IntoNode,
{
    run_session(app, backend, MobileSession::new(make_root));
}

pub(crate) fn run_app<F>(app: AndroidApp, backend: Backend, make_app: F)
where
    F: FnOnce(Box<dyn Renderer>) -> App + 'static,
{
    run_session(app, backend, MobileSession::from_app(make_app));
}

fn run_session(app: AndroidApp, backend: Backend, mut session: MobileSession) {
    load_system_fonts(&mut session);

    let android_platform = build_platform(&app);
    if let Some(platform) = android_platform.clone() {
        let (files_dir, cache_dir) = platform.app_dirs();
        let data_dir = files_dir.or_else(|| app.internal_data_path());
        lipos_mobile::services::set_android_app_dirs(data_dir, cache_dir);
        let log_platform = platform.clone();
        session.set_log_sink(move |msg| log_platform.log(msg));
        session.set_platform(Box::new(platform));
    } else if let Some(data_dir) = app.internal_data_path() {
        lipos_mobile::services::set_android_app_dirs(Some(data_dir), None);
    }

    let session_id = jni_bridge::register_session();
    let waker = app.create_waker();
    session.set_waker({
        let waker = waker.clone();
        move || waker.wake()
    });
    jni_bridge::set_waker(move || waker.wake());

    let mut scale = display_scale(&app);
    let mut last_raw_insets: Option<(i32, i32, i32, i32, i32)> = None;
    #[cfg(feature = "accesskit")]
    let mut access_tree = lipos_mobile::access::ConsumerTree::default();
    let mut running = true;
    let mut next_timeout: Option<Duration> = Some(Duration::from_millis(0));

    let log_err = |msg: &str| {
        eprintln!("{msg}");
        if let Some(p) = &android_platform {
            p.log(msg);
        }
    };

    while running {
        app.poll_events(next_timeout, |event| match event {
            PollEvent::Main(main) => match main {
                MainEvent::InitWindow { .. } => {
                    scale = display_scale(&app);
                    if let Some((t, r, b, l, ime)) = last_raw_insets {
                        let (safe, kbd) = decode_insets(t, r, b, l, ime, scale);
                        session.set_insets(safe, kbd);
                    }
                    if let Some(win) = app.native_window() {
                        let w = win.width().max(1) as u32;
                        let h = win.height().max(1) as u32;
                        if let Some(ptr) = NonNull::new(win.ptr().as_ptr().cast()) {
                            let wh = RawWindowHandle::AndroidNdk(AndroidNdkWindowHandle::new(ptr));
                            let dh = RawDisplayHandle::Android(AndroidDisplayHandle::new());
                            // SAFETY: `detach_surface()` runs on `TerminateWindow` before OS destroys window.
                            let raw = unsafe { RawSurface::from_raw(wh, dh) };
                            if let Err(err) = session.attach_surface(raw, w, h, scale, backend) {
                                log_err(&format!("lipos-android: attach_surface failed: {err}"));
                            } else {
                                session.set_suspended(false);
                            }
                        }
                    }
                }
                MainEvent::TerminateWindow { .. } => {
                    session.detach_surface();
                }
                MainEvent::WindowResized { .. } => {
                    scale = display_scale(&app);
                    if let Some((t, r, b, l, ime)) = last_raw_insets {
                        let (safe, kbd) = decode_insets(t, r, b, l, ime, scale);
                        session.set_insets(safe, kbd);
                    }
                    if let Some(win) = app.native_window() {
                        session.resize_surface(
                            win.width().max(1) as u32,
                            win.height().max(1) as u32,
                            scale,
                        );
                    }
                }
                MainEvent::Pause | MainEvent::Stop => {
                    session.set_suspended(true);
                }
                MainEvent::Resume { .. } => {
                    session.set_suspended(false);
                }
                MainEvent::LowMemory => {
                    session.memory_warning();
                }
                MainEvent::Destroy => {
                    session.detach_surface();
                    jni_bridge::teardown();
                    running = false;
                }
                MainEvent::InputAvailable => {
                    if let Ok(mut iter) = app.input_events_iter() {
                        while iter.next(|ev| {
                            if let InputEvent::MotionEvent(me) = ev {
                                forward_motion(&me, &mut session);
                                android_activity::InputStatus::Handled
                            } else {
                                android_activity::InputStatus::Unhandled
                            }
                        }) {}
                    }
                }
                _ => {}
            },
            PollEvent::Wake | PollEvent::Timeout => {}
            _ => {}
        });

        for msg in jni_bridge::drain() {
            match msg {
                BridgeMessage::Insets {
                    top,
                    right,
                    bottom,
                    left,
                    ime_bottom,
                } => {
                    last_raw_insets = Some((top, right, bottom, left, ime_bottom));
                    let (safe, kbd) = decode_insets(top, right, bottom, left, ime_bottom, scale);
                    session.set_insets(safe, kbd);
                }
                BridgeMessage::Event(ev) => session.push_event(ev),
                BridgeMessage::BackRequested(reply) => {
                    let consumed = session.back_requested();
                    let (lock, cvar) = &*reply;
                    if let Ok(mut guard) = lock.lock() {
                        *guard = Some(consumed);
                        cvar.notify_all();
                    }
                }
                BridgeMessage::Smoke(ms) => {
                    session.set_smoke_ms(Some(ms));
                }
                #[cfg(feature = "accesskit")]
                BridgeMessage::AccessEnabled(on) => {
                    if on {
                        if !access_tree.is_active() {
                            access_tree.activate(session.app_mut());
                        }
                        jni_bridge::publish_access_snapshot(access_tree.snapshot_all());
                        if let Some(p) = &android_platform {
                            p.notify_accessibility_changed();
                        }
                    } else {
                        access_tree.deactivate(session.app_mut());
                        jni_bridge::publish_access_snapshot(None);
                    }
                }
                #[cfg(feature = "accesskit")]
                BridgeMessage::AccessAction { target, action } => {
                    session.app_mut().access_action(target, action);
                }
            }
        }

        match session.tick_frame() {
            Ok(outcome) => {
                #[cfg(feature = "accesskit")]
                if access_tree.is_active() && access_tree.sync_after_frame(session.app_mut()) {
                    jni_bridge::publish_access_snapshot(access_tree.snapshot_all());
                    if let Some(p) = &android_platform {
                        p.notify_accessibility_changed();
                    }
                }
                if outcome.should_close {
                    running = false;
                }
                next_timeout = outcome
                    .next_deadline_ms
                    .map(|ms| Duration::from_millis(u64::from(ms)));
            }
            Err(err) => {
                log_err(&format!("lipos-android: tick_frame failed: {err}"));
                next_timeout = Some(Duration::from_millis(32));
            }
        }
    }
    jni_bridge::teardown(session_id);
}

fn forward_motion(me: &android_activity::input::MotionEvent<'_>, session: &mut MobileSession) {
    match me.action() {
        MotionAction::Down | MotionAction::PointerDown => {
            let p = me.pointer_at_index(me.pointer_index());
            session.push_event(Event::TouchBegin {
                pos: Point::new(p.x(), p.y()),
                finger_id: u64::try_from(p.pointer_id()).unwrap_or(0),
            });
        }
        MotionAction::Move => {
            for p in me.pointers() {
                session.push_event(Event::TouchMove {
                    pos: Point::new(p.x(), p.y()),
                    finger_id: u64::try_from(p.pointer_id()).unwrap_or(0),
                });
            }
        }
        MotionAction::Up | MotionAction::PointerUp => {
            let p = me.pointer_at_index(me.pointer_index());
            session.push_event(Event::TouchEnd {
                pos: Point::new(p.x(), p.y()),
                finger_id: u64::try_from(p.pointer_id()).unwrap_or(0),
            });
        }
        MotionAction::Cancel => {
            for p in me.pointers() {
                session.push_event(Event::TouchCancel {
                    finger_id: u64::try_from(p.pointer_id()).unwrap_or(0),
                });
            }
        }
        _ => {}
    }
}

fn display_scale(app: &AndroidApp) -> f32 {
    let dpi = app.config().density().unwrap_or(160);
    (dpi as f32 / 160.0).max(1.0)
}

fn load_system_fonts(session: &mut MobileSession) {
    for (name, path) in [
        ("android-roboto", "/system/fonts/Roboto-Regular.ttf"),
        ("android-emoji", "/system/fonts/NotoColorEmoji.ttf"),
        ("android-cjk", "/system/fonts/NotoSansCJK-Regular.ttc"),
    ] {
        if let Ok(bytes) = std::fs::read(path) {
            let inner = session.app_mut();
            if let Some(id) = inner.register_font(name, &bytes) {
                inner.add_fallback_font(id);
            }
        }
    }
}

fn build_platform(app: &AndroidApp) -> Option<AndroidPlatform> {
    // SAFETY: `AndroidApp` guarantees valid `JavaVM` and `Activity` pointers for its lifetime.
    let vm = unsafe { jni::JavaVM::from_raw(app.vm_as_ptr().cast()).ok()? };
    let global = {
        let env = vm.attach_current_thread().ok()?;
        let obj = unsafe { jni::objects::JObject::from_raw(app.activity_as_ptr().cast()) };
        env.new_global_ref(obj).ok()?
    };
    Some(AndroidPlatform::new(Arc::new(vm), global))
}
