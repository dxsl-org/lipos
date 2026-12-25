// SPDX-License-Identifier: MIT OR Apache-2.0
#![doc = include_str!("../README.md")]
#![deny(missing_docs)]

#[doc(hidden)]
pub mod protocol;

#[cfg(target_os = "android")]
mod jni_bridge;
#[cfg(target_os = "android")]
mod platform;
#[cfg(target_os = "android")]
mod runner;

pub use lipos_mobile::Backend;

#[cfg(target_os = "android")]
pub use android_activity::AndroidApp;

/// Thin Kotlin bridge source embedded in `lipos-android` so tooling (`cargo-lipos`)
/// and Gradle templates always stay in sync with the JNI signatures.
pub const KOTLIN_ACTIVITY_SOURCE: &str = include_str!("../kotlin/dev/lipos/LiposActivity.kt");

/// Run a Lipos UI on Android starting from `android_main(app: AndroidApp)`.
#[cfg(target_os = "android")]
pub fn run<F, N>(app: AndroidApp, make_root: F)
where
    F: FnOnce() -> N + 'static,
    N: lipos::IntoNode,
{
    runner::run(app, Backend::Auto, make_root);
}

/// Run a Lipos UI on Android with an explicit presentation [`Backend`].
#[cfg(target_os = "android")]
pub fn run_with_backend<F, N>(app: AndroidApp, backend: Backend, make_root: F)
where
    F: FnOnce() -> N + 'static,
    N: lipos::IntoNode,
{
    runner::run(app, backend, make_root);
}

/// Run a custom-configured [`lipos::App`] (e.g. `follow_design` / `follow_palette`)
/// on Android starting from `android_main(app: AndroidApp)`.
#[cfg(target_os = "android")]
pub fn run_app<F>(app: AndroidApp, backend: Backend, make_app: F)
where
    F: FnOnce(Box<dyn lipos::render::Renderer>) -> lipos::App + 'static,
{
    runner::run_app(app, backend, make_app);
}

/// Export the `android_main` entrypoint for a Lipos Android `cdylib` crate.
///
/// Supports either `export_main!(build_ui)` (taking a root widget closure) or
/// `export_main!(app: build_app)` (taking a custom `App` builder receiving
/// `Box<dyn lipos::render::Renderer>`). On non-Android targets this macro
/// expands to nothing so shared mobile/desktop crates compile cleanly on every host.
#[macro_export]
macro_rules! export_main {
    (app: $make_app:expr) => {
        #[cfg(target_os = "android")]
        #[allow(missing_docs)]
        #[no_mangle]
        pub fn android_main(app: $crate::AndroidApp) {
            $crate::run_app(app, $crate::Backend::Auto, $make_app);
        }
    };
    ($make_root:expr) => {
        #[cfg(target_os = "android")]
        #[allow(missing_docs)]
        #[no_mangle]
        pub fn android_main(app: $crate::AndroidApp) {
            $crate::run(app, $make_root);
        }
    };
}
