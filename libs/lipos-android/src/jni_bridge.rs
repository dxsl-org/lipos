// SPDX-License-Identifier: MIT OR Apache-2.0
//! Thread-safe inbox receiving JNI callbacks from `LiposActivity.kt` (insets,
//! IME composition/commit/delete, synchronous Predictive Back handshake,
//! system appearance, smoke config, and panic-safe FFI boundaries).

use std::collections::HashMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{
    atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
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

#[derive(Default)]
struct AccessCacheState {
    u64_to_v32: HashMap<u64, i32>,
    v32_to_u64: HashMap<i32, u64>,
    next_v32: i32,
    root_v32: Option<i32>,
    focused_v32: Option<i32>,
    payloads: HashMap<i32, String>,
    /// Post-order (deepest child first) `(virtual_id, (l, t, r, b))` for Explore-by-Touch.
    hit_boxes: Vec<(i32, (i32, i32, i32, i32))>,
}

impl AccessCacheState {
    fn intern(&mut self, id: u64, is_root: bool) -> i32 {
        if is_root {
            self.u64_to_v32.insert(id, 1);
            self.v32_to_u64.insert(1, id);
            if self.next_v32 < 2 {
                self.next_v32 = 2;
            }
            return 1;
        }
        if let Some(&existing) = self.u64_to_v32.get(&id) {
            return existing;
        }
        if self.next_v32 < 2 {
            self.next_v32 = 2;
        }
        let v32 = self.next_v32;
        self.next_v32 = if v32 == i32::MAX { 2 } else { v32 + 1 };
        if let Some(old_u64) = self.v32_to_u64.insert(v32, id) {
            if self.u64_to_v32.get(&old_u64) == Some(&v32) {
                self.u64_to_v32.remove(&old_u64);
            }
        }
        self.u64_to_v32.insert(id, v32);
        v32
    }

    fn clear_snapshot(&mut self) {
        self.root_v32 = None;
        self.focused_v32 = None;
        self.payloads.clear();
        self.hit_boxes.clear();
    }
}

static INBOX: OnceLock<Mutex<Vec<BridgeMessage>>> = OnceLock::new();
static WAKE: OnceLock<Mutex<Option<Box<dyn Fn() + Send + Sync>>>> = OnceLock::new();
static APPEARANCE_SERIAL: AtomicU32 = AtomicU32::new(1);
static ACCESS_ENABLED: AtomicBool = AtomicBool::new(false);
static ACCESS_CACHE: OnceLock<Mutex<AccessCacheState>> = OnceLock::new();
static SESSION_SEQ: AtomicU64 = AtomicU64::new(1);
static ACTIVE_SESSION: AtomicU64 = AtomicU64::new(0);

fn access_cache() -> &'static Mutex<AccessCacheState> {
    ACCESS_CACHE.get_or_init(|| Mutex::new(AccessCacheState::default()))
}

pub(crate) fn register_session() -> u64 {
    let id = SESSION_SEQ.fetch_add(1, Ordering::AcqRel);
    ACTIVE_SESSION.store(id, Ordering::Release);
    id
}

#[cfg(feature = "accesskit")]
pub(crate) fn publish_access_snapshot(
    snapshot: Option<(u64, Vec<lipos_mobile::access::NodeSnapshot>)>,
) {
    let Ok(mut state) = access_cache().lock() else {
        return;
    };
    state.clear_snapshot();
    let Some((root_id, nodes)) = snapshot else {
        return;
    };
    let root_v32 = state.intern(root_id, true);
    state.root_v32 = Some(root_v32);

    // Map every node to a positive 32-bit virtual view ID and record parents.
    let mut parent_of: HashMap<u64, i32> = HashMap::new();
    for n in &nodes {
        let vid = state.intern(n.id, n.id == root_id);
        for &child_u64 in &n.children {
            let _ = state.intern(child_u64, child_u64 == root_id);
            parent_of.insert(child_u64, vid);
        }
    }

    let mut by_u64: HashMap<u64, &lipos_mobile::access::NodeSnapshot> = HashMap::new();
    for n in &nodes {
        by_u64.insert(n.id, n);
        let vid = state.intern(n.id, n.id == root_id);
        let pvid = if n.id == root_id {
            -1
        } else {
            parent_of.get(&n.id).copied().unwrap_or(root_v32)
        };
        if n.focused {
            state.focused_v32 = Some(vid);
        }
        let child_v32s: Vec<i32> = n
            .children
            .iter()
            .filter_map(|cid| state.u64_to_v32.get(cid).copied())
            .collect();
        let payload = crate::protocol::encode_access_node_v32(n, vid, pvid, &child_v32s);
        state.payloads.insert(vid, payload);
    }

    // Build post-order hit boxes (deepest descendant first, excluding root).
    fn collect_hits(
        id: u64,
        root_id: u64,
        by_u64: &HashMap<u64, &lipos_mobile::access::NodeSnapshot>,
        u64_to_v32: &HashMap<u64, i32>,
        out: &mut Vec<(i32, (i32, i32, i32, i32))>,
    ) {
        let Some(node) = by_u64.get(&id) else {
            return;
        };
        for &child in node.children.iter().rev() {
            collect_hits(child, root_id, by_u64, u64_to_v32, out);
        }
        if id != root_id {
            if let Some(&vid) = u64_to_v32.get(&id) {
                let l = node.bounds.0.round() as i32;
                let t = node.bounds.1.round() as i32;
                let r = node.bounds.2.round() as i32;
                let b = node.bounds.3.round() as i32;
                if r > l && b > t {
                    out.push((vid, (l, t, r, b)));
                }
            }
        }
    }
    let mut hits = Vec::new();
    collect_hits(root_id, root_id, &by_u64, &state.u64_to_v32, &mut hits);
    state.hit_boxes = hits;
}

fn query_access_payload(virtual_id: i64) -> Option<String> {
    #[cfg(feature = "accesskit")]
    if !ACCESS_ENABLED.swap(true, Ordering::AcqRel) {
        push(BridgeMessage::AccessEnabled(true));
    }
    let guard = access_cache().lock().ok()?;
    let target = if virtual_id < 0 {
        guard.root_v32?
    } else if virtual_id == i64::from(i32::MAX) + 1 {
        guard.focused_v32?
    } else {
        i32::try_from(virtual_id).ok()?
    };
    guard.payloads.get(&target).cloned()
}

fn hit_test_access_node(x_px: f32, y_px: f32) -> i32 {
    let Ok(guard) = access_cache().lock() else {
        return -1;
    };
    let x = x_px.round() as i32;
    let y = y_px.round() as i32;
    for &(vid, (l, t, r, b)) in &guard.hit_boxes {
        if x >= l && x < r && y >= t && y < b {
            return vid;
        }
    }
    -1
}

fn resolve_virtual_to_u64(virtual_id: i64) -> Option<u64> {
    let vid = i32::try_from(virtual_id).ok()?;
    if vid < 1 {
        return None;
    }
    let guard = access_cache().lock().ok()?;
    guard.v32_to_u64.get(&vid).copied()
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

pub(crate) fn teardown(session_id: u64) {
    if ACTIVE_SESSION.load(Ordering::Acquire) != session_id {
        // A newer Activity instance is already active in this process: do not
        // clobber its waker, inbox, or accessibility snapshot.
        return;
    }
    ACCESS_ENABLED.store(false, Ordering::Release);
    if let Ok(mut guard) = access_cache().lock() {
        guard.clear_snapshot();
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
                guard.clear_snapshot();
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
pub extern "system" fn Java_dev_lipos_LiposActivity_nativeHitTestAccessibilityNode(
    _env: jni::JNIEnv<'_>,
    _this: jni::objects::JObject<'_>,
    x_px: jni::sys::jfloat,
    y_px: jni::sys::jfloat,
) -> jni::sys::jint {
    catch_unwind(AssertUnwindSafe(|| hit_test_access_node(x_px, y_px))).unwrap_or(-1)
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
        let Some(target) = resolve_virtual_to_u64(virtual_id) else {
            return 0;
        };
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
            push(BridgeMessage::AccessAction { target, action });
            1
        }
        #[cfg(not(feature = "accesskit"))]
        {
            let _ = (target, action);
            0
        }
    }))
    .unwrap_or(0)
}
