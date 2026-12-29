// SPDX-License-Identifier: MIT OR Apache-2.0
//! Android `Platform` implementation forwarding clipboard, IME, haptics,
//! external URLs, and `logcat` diagnostics to `LiposActivity` over JNI
//! (always inside a bounded local reference frame).

use std::path::PathBuf;
use std::sync::Arc;

use jni::objects::{JObject, JValue};
use jni::JavaVM;
use lipos::layout::Rect;
use lipos::platform::{HapticKind, Platform, TextInputConfig};

use crate::protocol::editor_info_bits;

#[derive(Clone)]
pub(crate) struct AndroidPlatform {
    vm: Arc<JavaVM>,
    activity: Arc<jni::objects::GlobalRef>,
}

impl AndroidPlatform {
    pub(crate) fn new(vm: Arc<JavaVM>, activity: jni::objects::GlobalRef) -> Self {
        Self {
            vm,
            activity: Arc::new(activity),
        }
    }

    pub(crate) fn log(&self, msg: &str) {
        let _ = self.with_env(|env, act| {
            let jmsg = env.new_string(msg).ok()?;
            let _ = env.call_method(
                act,
                "liposLog",
                "(Ljava/lang/String;)V",
                &[JValue::Object(&*jmsg)],
            );
            Some(())
        });
    }

    pub(crate) fn app_dirs(&self) -> (Option<PathBuf>, Option<PathBuf>) {
        let query = |method: &str| -> Option<PathBuf> {
            self.with_env(|env, act| {
                let obj = env
                    .call_method(act, method, "()Ljava/lang/String;", &[])
                    .ok()?
                    .l()
                    .ok()?;
                if obj.is_null() {
                    return None;
                }
                let jstr = jni::objects::JString::from(obj);
                let s: String = env.get_string(&jstr).ok()?.into();
                (!s.is_empty()).then(|| PathBuf::from(s))
            })
        };
        (query("liposGetFilesDir"), query("liposGetCacheDir"))
    }

    pub(crate) fn notify_accessibility_changed(&self) {
        let _ = self.with_env(|env, act| {
            let _ = env.call_method(act, "liposNotifyAccessibilityChanged", "()V", &[]);
            Some(())
        });
    }

    fn with_env<T>(
        &self,
        f: impl FnOnce(&mut jni::JNIEnv<'_>, &JObject<'_>) -> Option<T>,
    ) -> Option<T> {
        let mut env = self.vm.attach_current_thread().ok()?;
        let out = env
            .with_local_frame(32, |env| -> jni::errors::Result<Option<T>> {
                let res = f(env, self.activity.as_obj());
                if env.exception_check().unwrap_or(false) {
                    let _ = env.exception_describe();
                    let _ = env.exception_clear();
                    return Ok(None);
                }
                Ok(res)
            })
            .ok()
            .flatten();
        out
    }
}

impl Platform for AndroidPlatform {
    fn clipboard_text(&self) -> Option<String> {
        self.with_env(|env, act| {
            let obj = env
                .call_method(act, "liposGetClipboardText", "()Ljava/lang/String;", &[])
                .ok()?
                .l()
                .ok()?;
            if obj.is_null() {
                return None;
            }
            let jstr = jni::objects::JString::from(obj);
            env.get_string(&jstr).ok().map(|s| s.into())
        })
    }

    fn set_clipboard_text(&self, text: &str) {
        let _ = self.with_env(|env, act| {
            let jtext = env.new_string(text).ok()?;
            let _ = env.call_method(
                act,
                "liposSetClipboardText",
                "(Ljava/lang/String;)V",
                &[JValue::Object(&*jtext)],
            );
            Some(())
        });
    }

    fn set_text_input(&self, area: Option<Rect>) {
        let cfg = area.map(TextInputConfig::from_area);
        self.set_text_input_config(cfg.as_ref());
    }

    fn set_text_input_config(&self, config: Option<&TextInputConfig>) {
        let _ = self.with_env(|env, act| {
            let Some(cfg) = config else {
                let _ = env.call_method(act, "liposHideIme", "()V", &[]);
                return Some(());
            };
            let (input_type, ime_options) = editor_info_bits(cfg);
            let surrounding = env.new_string(&cfg.surrounding_text).ok()?;
            let sel_start = cfg
                .surrounding_text
                .get(..cfg.selection_utf8.0)
                .map_or(0, |s| s.encode_utf16().count()) as i32;
            let sel_end = cfg
                .surrounding_text
                .get(..cfg.selection_utf8.1)
                .map_or(sel_start as usize, |s| s.encode_utf16().count())
                as i32;
            let _ = env.call_method(
                act,
                "liposShowIme",
                "(IILjava/lang/String;IIFFFFJ)V",
                &[
                    JValue::Int(input_type),
                    JValue::Int(ime_options),
                    JValue::Object(&*surrounding),
                    JValue::Int(sel_start),
                    JValue::Int(sel_end),
                    JValue::Float(cfg.area.x),
                    JValue::Float(cfg.area.y),
                    JValue::Float(cfg.area.w),
                    JValue::Float(cfg.area.h),
                    JValue::Long(cfg.field_id as i64),
                ],
            );
            Some(())
        });
    }

    fn haptic(&self, kind: HapticKind) {
        let code: i32 = match kind {
            HapticKind::Selection => 0,
            HapticKind::Light => 1,
            HapticKind::Medium => 2,
            HapticKind::Heavy => 3,
            HapticKind::Success => 4,
            HapticKind::Warning => 5,
            HapticKind::Error => 6,
            _ => 0,
        };
        let _ = self.with_env(|env, act| {
            let _ = env.call_method(act, "liposHaptic", "(I)V", &[JValue::Int(code)]);
            Some(())
        });
    }

    fn open_url(&self, url: &str) -> bool {
        let Some(valid) = lipos_mobile::services::validate_external_url(url) else {
            return false;
        };
        self.with_env(|env, act| {
            let jurl = env.new_string(valid).ok()?;
            env.call_method(
                act,
                "liposOpenUrl",
                "(Ljava/lang/String;)Z",
                &[JValue::Object(&*jurl)],
            )
            .ok()?
            .z()
            .ok()
        })
        .unwrap_or(false)
    }
}
