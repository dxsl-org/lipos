// SPDX-License-Identifier: MIT OR Apache-2.0
//! Thread-safe inbox receiving JNI callbacks from `LiposActivity.kt` (insets,
//! IME composition/commit/delete, synchronous Predictive Back handshake,
//! system appearance, smoke config, and panic-safe FFI boundaries).

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{
    atomic::{AtomicU32, Ordering},
    Arc, Condvar, Mutex, OnceLock,
};
use std::time::Duration;

use lipos::event::{Event, KeyCode, Modifiers};

use crate::protocol::decode_appearance;

const MAX_INBOX_LEN: usize = 1024;
const BACK_HANDSHAKE_TIMEOUT: Duration = Duration::from_millis(150);

pub(crate) type BackReply = Arc<(Mutex<Option<bool>>, Condvar)>;

pub(crate) enum BridgeMessage {
    Insets {
        top: i32,
        right: i32,
        bottom: i32,
        left: i32,
        ime_bottom: i32,
    },
    Event(Event),
    BackRequested(BackReply),
    Smoke(u64),
}

static INBOX: OnceLock<Mutex<Vec<BridgeMessage>>> = OnceLock::new();
static WAKE: OnceLock<Mutex<Option<Box<dyn Fn() + Send + Sync>>>> = OnceLock::new();
static APPEARANCE_SERIAL: AtomicU32 = AtomicU32::new(1);

fn inbox() -> &'static Mutex<Vec<BridgeMessage>> {
    INBOX.get_or_init(|| Mutex::new(Vec::new()))
}

pub(crate) fn set_waker(wake: impl Fn() + Send + Sync + 'static) {
    let slot = WAKE.get_or_init(|| Mutex::new(None));
    if let Ok(mut guard) = slot.lock() {
        *guard = Some(Box::new(wake));
    }
}

fn wake_native_loop() {
    if let Some(slot) = WAKE.get() {
        if let Ok(guard) = slot.lock() {
            if let Some(w) = guard.as_ref() {
                w();
            }
        }
    }
}

fn cancel_if_back(msg: BridgeMessage) {
    if let BridgeMessage::BackRequested(reply) = msg {
        let (lock, cvar) = &*reply;
        if let Ok(mut guard) = lock.lock() {
            *guard = Some(false);
            cvar.notify_all();
        }
    }
}

pub(crate) fn teardown() {
    if let Some(slot) = WAKE.get() {
        if let Ok(mut guard) = slot.lock() {
            *guard = None;
        }
    }
    if let Ok(mut q) = inbox().lock() {
        for msg in q.drain(..) {
            cancel_if_back(msg);
        }
    }
}

pub(crate) fn push(msg: BridgeMessage) {
    if let Ok(mut q) = inbox().lock() {
        if let BridgeMessage::Insets { .. } = msg {
            // Coalesce rapid WindowInsetsAnimation frames to the latest insets only.
            if let Some(slot) = q
                .iter_mut()
                .rev()
                .find(|m| matches!(m, BridgeMessage::Insets { .. }))
            {
                *slot = msg;
                drop(q);
                wake_native_loop();
                return;
            }
        }
        if q.len() >= MAX_INBOX_LEN {
            let overflow = q.len() + 1 - MAX_INBOX_LEN;
            for evicted in q.drain(..overflow) {
                cancel_if_back(evicted);
            }
        }
        q.push(msg);
    }
    wake_native_loop();
}

pub(crate) fn drain() -> Vec<BridgeMessage> {
    inbox()
        .lock()
        .map(|mut q| std::mem::take(&mut *q))
        .unwrap_or_default()
}

#[no_mangle]
pub extern "system" fn Java_dev_lipos_LiposActivity_nativeOnInsetsChanged(
    _env: jni::JNIEnv<'_>,
    _this: jni::objects::JObject<'_>,
    top: jni::sys::jint,
    right: jni::sys::jint,
    bottom: jni::sys::jint,
    left: jni::sys::jint,
    ime_bottom: jni::sys::jint,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        push(BridgeMessage::Insets {
            top,
            right,
            bottom,
            left,
            ime_bottom,
        });
    }));
}

#[no_mangle]
pub extern "system" fn Java_dev_lipos_LiposActivity_nativeOnImePreedit(
    mut env: jni::JNIEnv<'_>,
    _this: jni::objects::JObject<'_>,
    text: jni::objects::JString<'_>,
    cursor_start: jni::sys::jint,
    cursor_end: jni::sys::jint,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let text: String = env.get_string(&text).map(Into::into).unwrap_or_default();
        let cursor = if cursor_start >= 0 && cursor_end >= cursor_start {
            Some((cursor_start as usize, cursor_end as usize))
        } else {
            None
        };
        push(BridgeMessage::Event(Event::ImePreedit { text, cursor }));
    }));
}

#[no_mangle]
pub extern "system" fn Java_dev_lipos_LiposActivity_nativeOnImeCommit(
    mut env: jni::JNIEnv<'_>,
    _this: jni::objects::JObject<'_>,
    text: jni::objects::JString<'_>,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Ok(s) = env.get_string(&text) {
            push(BridgeMessage::Event(Event::ImeCommit(s.into())));
        }
    }));
}

#[no_mangle]
pub extern "system" fn Java_dev_lipos_LiposActivity_nativeOnImeDeleteSurrounding(
    _env: jni::JNIEnv<'_>,
    _this: jni::objects::JObject<'_>,
    before_utf16: jni::sys::jint,
    after_utf16: jni::sys::jint,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        push(BridgeMessage::Event(Event::ImeDeleteSurroundingUtf16 {
            before_utf16: before_utf16.max(0) as usize,
            after_utf16: after_utf16.max(0) as usize,
        }));
    }));
}

#[no_mangle]
pub extern "system" fn Java_dev_lipos_LiposActivity_nativeOnImeBackspace(
    _env: jni::JNIEnv<'_>,
    _this: jni::objects::JObject<'_>,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        push(BridgeMessage::Event(Event::KeyPress {
            key: KeyCode::Backspace,
            modifiers: Modifiers::NONE,
        }));
        push(BridgeMessage::Event(Event::KeyRelease {
            key: KeyCode::Backspace,
        }));
    }));
}

#[no_mangle]
pub extern "system" fn Java_dev_lipos_LiposActivity_nativeOnBackPressed(
    _env: jni::JNIEnv<'_>,
    _this: jni::objects::JObject<'_>,
) -> jni::sys::jboolean {
    catch_unwind(AssertUnwindSafe(|| {
        let reply: BackReply = Arc::new((Mutex::new(None), Condvar::new()));
        push(BridgeMessage::BackRequested(Arc::clone(&reply)));
        let (lock, cvar) = &*reply;
        let Ok(guard) = lock.lock() else {
            return 0;
        };
        let Ok((guard, _)) =
            cvar.wait_timeout_while(guard, BACK_HANDSHAKE_TIMEOUT, |r| r.is_none())
        else {
            return 0;
        };
        u8::from(guard.unwrap_or(false))
    }))
    .unwrap_or(0)
}

#[no_mangle]
pub extern "system" fn Java_dev_lipos_LiposActivity_nativeOnAppearanceChanged(
    _env: jni::JNIEnv<'_>,
    _this: jni::objects::JObject<'_>,
    dark: jni::sys::jboolean,
    accent_argb: jni::sys::jint,
    high_contrast: jni::sys::jboolean,
    reduced_motion: jni::sys::jboolean,
    font_scale: jni::sys::jfloat,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let appearance = decode_appearance(
            dark != 0,
            accent_argb as u32,
            high_contrast != 0,
            reduced_motion != 0,
            font_scale,
        );
        let serial = APPEARANCE_SERIAL.fetch_add(1, Ordering::Relaxed);
        lipos::theme::set_system_appearance(&appearance, serial);
        wake_native_loop();
    }));
}

#[no_mangle]
pub extern "system" fn Java_dev_lipos_LiposActivity_nativeOnSmokeConfigured(
    _env: jni::JNIEnv<'_>,
    _this: jni::objects::JObject<'_>,
    smoke_ms: jni::sys::jlong,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if smoke_ms > 0 {
            push(BridgeMessage::Smoke(smoke_ms as u64));
        }
    }));
}
