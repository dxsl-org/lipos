// SPDX-License-Identifier: MIT OR Apache-2.0
//! Thread-safe inbox receiving JNI callbacks from `LiposActivity.kt` (insets,
//! IME composition/commit/delete, synchronous Predictive Back handshake,
//! system appearance, smoke config, and panic-safe FFI boundaries).

use std::collections::HashMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{
    atomic::{AtomicBool, AtomicU32, Ordering},
    Arc, Condvar, Mutex, OnceLock,
};
use std::time::Duration;

#[cfg(feature = "accesskit")]
use lipos::access::AccessAction;
use lipos::event::{Event, KeyCode, Modifiers};

use crate::protocol::{decode_access_action, decode_appearance};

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
    #[cfg(feature = "accesskit")]
    AccessEnabled(bool),
    #[cfg(feature = "accesskit")]
    AccessAction {
        target: u64,
        action: AccessAction,
    },
}

static INBOX: OnceLock<Mutex<Vec<BridgeMessage>>> = OnceLock::new();
static WAKE: OnceLock<Mutex<Option<Box<dyn Fn() + Send + Sync>>>> = OnceLock::new();
static APPEARANCE_SERIAL: AtomicU32 = AtomicU32::new(1);
static ACCESS_ENABLED: AtomicBool = AtomicBool::new(false);
static ACCESS_CACHE: OnceLock<Mutex<Option<(u64, HashMap<u64, String>)>>> = OnceLock::new();

fn access_cache() -> &'static Mutex<Option<(u64, HashMap<u64, String>)>> {
    ACCESS_CACHE.get_or_init(|| Mutex::new(None))
}

#[cfg(feature = "accesskit")]
pub(crate) fn publish_access_snapshot(
    snapshot: Option<(u64, Vec<lipos_mobile::access::NodeSnapshot>)>,
    scale: f32,
) {
    let encoded = snapshot.map(|(root, nodes)| {
        let map = nodes
            .iter()
            .map(|n| (n.id, crate::protocol::encode_access_node(n, scale)))
            .collect();
        (root, map)
    });
    if let Ok(mut guard) = access_cache().lock() {
        *guard = encoded;
    }
}

fn query_access_payload(virtual_id: i64) -> Option<String> {
    #[cfg(feature = "accesskit")]
    if !ACCESS_ENABLED.swap(true, Ordering::AcqRel) {
        push(BridgeMessage::AccessEnabled(true));
    }
    let guard = access_cache().lock().ok()?;
    let (root_id, map) = guard.as_ref()?;
    let target = if virtual_id < 0 {
        *root_id
    } else {
        virtual_id as u64
    };
    map.get(&target).cloned()
}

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
    ACCESS_ENABLED.store(false, Ordering::Release);
    if let Ok(mut guard) = access_cache().lock() {
        *guard = None;
    }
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

#[no_mangle]
pub extern "system" fn Java_dev_lipos_LiposActivity_nativeSetAccessibilityEnabled(
    _env: jni::JNIEnv<'_>,
    _this: jni::objects::JObject<'_>,
    enabled: jni::sys::jboolean,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let on = enabled != 0;
        ACCESS_ENABLED.store(on, Ordering::Release);
        if !on {
            if let Ok(mut guard) = access_cache().lock() {
                *guard = None;
            }
        }
        #[cfg(feature = "accesskit")]
        push(BridgeMessage::AccessEnabled(on));
    }));
}

#[no_mangle]
pub extern "system" fn Java_dev_lipos_LiposActivity_nativeQueryAccessibilityNode(
    env: jni::JNIEnv<'_>,
    _this: jni::objects::JObject<'_>,
    virtual_id: jni::sys::jlong,
) -> jni::sys::jstring {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(payload) = query_access_payload(virtual_id) else {
            return std::ptr::null_mut();
        };
        env.new_string(payload)
            .map(|s| s.into_raw())
            .unwrap_or(std::ptr::null_mut())
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub extern "system" fn Java_dev_lipos_LiposActivity_nativePerformAccessibilityAction(
    mut env: jni::JNIEnv<'_>,
    _this: jni::objects::JObject<'_>,
    virtual_id: jni::sys::jlong,
    action_code: jni::sys::jint,
    text: jni::objects::JString<'_>,
) -> jni::sys::jboolean {
    catch_unwind(AssertUnwindSafe(|| {
        if virtual_id < 0 {
            return 0;
        }
        let text_opt = if text.is_null() {
            None
        } else {
            env.get_string(&text).ok().map(Into::into)
        };
        let Some(action) = decode_access_action(action_code, text_opt) else {
            return 0;
        };
        #[cfg(feature = "accesskit")]
        {
            push(BridgeMessage::AccessAction {
                target: virtual_id as u64,
                action,
            });
            1
        }
        #[cfg(not(feature = "accesskit"))]
        {
            let _ = action;
            0
        }
    }))
    .unwrap_or(0)
}
