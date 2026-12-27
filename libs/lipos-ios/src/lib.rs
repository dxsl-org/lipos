// SPDX-License-Identifier: MIT OR Apache-2.0
#![doc = include_str!("../README.md")]
#![deny(missing_docs)]

#[doc(hidden)]
pub mod ffi;
#[doc(hidden)]
pub mod platform;
#[doc(hidden)]
pub mod protocol;

pub use ffi::LiposIosApp;
pub use lipos_mobile::Backend;
pub use platform::LiposIosCallbacks;

/// C bridging header embedded in `lipos-ios` so `cargo-lipos` templates stay
/// byte-identical to the Rust C-ABI.
pub const C_HEADER_SOURCE: &str = include_str!("../include/lipos_ios.h");

/// Thin Swift shell source embedded in `lipos-ios` so `cargo-lipos` templates
/// stay byte-identical to the Rust C-ABI.
pub const SWIFT_SHELL_SOURCE: &str = include_str!("../swift/LiposShell.swift");

/// Export `lipos_ios_app_create` for an iOS `staticlib` crate called by
/// `LiposShell.swift`.
///
/// Supports either `export_main!(build_ui)` (root widget closure) or
/// `export_main!(app: build_app)` (custom [`lipos::App`] builder). Expands on
/// `target_os = "ios"` only so shared mobile/desktop crates compile cleanly on
/// every host.
#[macro_export]
macro_rules! export_main {
    (app: $make_app:expr) => {
        #[cfg(target_os = "ios")]
        #[allow(missing_docs)]
        #[no_mangle]
        pub extern "C" fn lipos_ios_app_create(
            callbacks: $crate::LiposIosCallbacks,
        ) -> *mut $crate::LiposIosApp {
            $crate::LiposIosApp::from_app($make_app, callbacks)
        }
    };
    ($make_root:expr) => {
        #[cfg(target_os = "ios")]
        #[allow(missing_docs)]
        #[no_mangle]
        pub extern "C" fn lipos_ios_app_create(
            callbacks: $crate::LiposIosCallbacks,
        ) -> *mut $crate::LiposIosApp {
            $crate::LiposIosApp::new($make_root, callbacks)
        }
    };
}
