// SPDX-License-Identifier: MIT OR Apache-2.0
//! Webview windows beside Lipos windows: a top-level window showing web
//! content (the system webview through wry: WebView2, WKWebView,
//! WebKitGTK), opened on a [`lipos_winit::Host`] when needed and released
//! whole when closed.
//!
//! The content is untrusted (a plugin's UI): it is served from its own
//! origin (`lipos://localhost/`, `http://lipos.localhost/` on Windows)
//! with a Content-Security-Policy; its top-level page may not navigate
//! anywhere else unless an origin is allowed; it may not open windows,
//! download files or get camera, microphone or location permissions; and it
//! talks to the app only through messages (`window.ipc.postMessage(text)`
//! one way, taken only from its own origin; [`WebviewHandle::post`] the
//! other, received as a `message` event once the page has loaded). Frames
//! and fetches are limited by the policy (keep `default-src` or
//! `frame-src` restrictive in a custom one); WebRTC is not governed by it.
//!
//! ```no_run
//! use lipos_webview::WebviewWindow;
//!
//! let host = lipos_winit::Host::new();
//! let page = WebviewWindow::builder()
//!     .title("Skill")
//!     .html("<script>window.ipc.postMessage('hello')</script>")
//!     .on_message(|text| println!("page says {text}"))
//!     .open(&host.opener());
//! page.post("welcome");
//! host.run().unwrap();
//! ```
//!
//! On Linux the webview sits in a GTK window of its own (X11 or Wayland, as
//! GTK runs), and the host's loop advances GTK while a webview is open.

mod bridge;
mod nav;
mod protocol;
mod window;

pub use window::{AssetResponse, WebviewBuilder, WebviewHandle, WebviewTheme, WebviewWindow};

/// The policy content gets unless [`WebviewBuilder::csp`] sets another:
/// everything (frames and fetches too) from its own origin only, inline
/// scripts and styles allowed, images also from `data:` URLs.
pub const DEFAULT_CSP: &str =
    "default-src 'self'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; img-src 'self' data:";
