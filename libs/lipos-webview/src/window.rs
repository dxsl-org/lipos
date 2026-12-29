// SPDX-License-Identifier: MIT OR Apache-2.0
//! [`WebviewWindow`]: the builder, the window the host drives, and the
//! handle the app keeps.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use lipos_winit::{HostWindow, WindowOpener};
use winit::event_loop::ActiveEventLoop;
use winit::window::WindowId;
use wry::{NewWindowResponse, PageLoadEvent, PermissionResponse, WebView, WebViewBuilder};

use crate::bridge;
use crate::nav;
use crate::protocol::{self, Content, OnRequest};

/// Color-scheme preference for a [`WebviewWindow`].
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum WebviewTheme {
    /// Follow the operating system's theme.
    #[default]
    System,
    /// Dark window chrome and dark initial webview background.
    Dark,
    /// Light window chrome and light initial webview background.
    Light,
}

/// In-memory asset returned by [`WebviewBuilder::on_request`] for the window's
/// custom `lipos://` protocol.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssetResponse {
    /// `Content-Type` header value (falls back to `application/octet-stream`
    /// if not a valid HTTP header value).
    pub mime: String,
    /// Raw response body bytes.
    pub body: Vec<u8>,
}

impl AssetResponse {
    /// An in-memory response with `mime` (`Content-Type`) and `body`.
    pub fn new(mime: impl Into<String>, body: impl Into<Vec<u8>>) -> Self {
        Self {
            mime: mime.into(),
            body: body.into(),
        }
    }
}

/// Opens webview windows; see [`WebviewWindow::builder`].
pub struct WebviewWindow;

impl WebviewWindow {
    /// A builder for a webview window (an empty page until
    /// [`html`](WebviewBuilder::html) or [`dir`](WebviewBuilder::dir)).
    pub fn builder() -> WebviewBuilder {
        WebviewBuilder {
            title: String::from("Lipos"),
            size: (800, 600),
            min_size: None,
            theme: WebviewTheme::System,
            background_color: None,
            content: Content::Html(String::new()),
            csp: String::from(crate::DEFAULT_CSP),
            allowed: Vec::new(),
            on_message: None,
            on_request: None,
            on_closed: None,
        }
    }
}

type OnMessage = Rc<dyn Fn(String)>;
type OnClosed = Box<dyn FnOnce()>;

/// What a webview window shows and allows.
pub struct WebviewBuilder {
    title: String,
    size: (u32, u32),
    min_size: Option<(u32, u32)>,
    theme: WebviewTheme,
    background_color: Option<(u8, u8, u8, u8)>,
    content: Content,
    csp: String,
    allowed: Vec<String>,
    on_message: Option<OnMessage>,
    on_request: Option<OnRequest>,
    on_closed: Option<OnClosed>,
}

impl WebviewBuilder {
    /// The window title.
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    /// The window's inner size in logical pixels.
    pub fn size(mut self, width: u32, height: u32) -> Self {
        self.size = (width, height);
        self
    }

    /// The window's minimum inner size in logical pixels.
    pub fn min_size(mut self, width: u32, height: u32) -> Self {
        self.min_size = Some((width, height));
        self
    }

    /// Preferred window chrome theme (`System`, `Dark`, or `Light`). Unless
    /// overridden by [`background_color`](Self::background_color), `Dark` and
    /// `Light` also set a matching initial webview background to prevent a
    /// white flash while the page loads.
    pub fn theme(mut self, theme: WebviewTheme) -> Self {
        self.theme = theme;
        self
    }

    /// Explicit initial RGBA background color `(r, g, b, a)` for the webview
    /// surface before the page paints.
    pub fn background_color(mut self, rgba: (u8, u8, u8, u8)) -> Self {
        self.background_color = Some(rgba);
        self
    }

    /// Show this page (served at `lipos://localhost/`).
    pub fn html(mut self, html: impl Into<String>) -> Self {
        self.content = Content::Html(html.into());
        self
    }

    /// Show the files of `dir`, starting at its `index.html`; nothing
    /// outside it can be read.
    pub fn dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.content = Content::Dir(dir.into());
        self
    }

    /// The Content-Security-Policy of every response (default
    /// [`DEFAULT_CSP`](crate::DEFAULT_CSP)).
    pub fn csp(mut self, policy: impl Into<String>) -> Self {
        self.csp = policy.into();
        self
    }

    /// Let the page navigate to `origin` (`https://docs.example.org`) too.
    pub fn allow_origin(mut self, origin: impl Into<String>) -> Self {
        self.allowed.push(origin.into());
        self
    }

    /// Run `f` with each message the page posts (`window.ipc.postMessage`),
    /// on the UI thread. Messages are untrusted text: check them. Ones over
    /// 1 MiB are dropped.
    pub fn on_message(mut self, f: impl Fn(String) + 'static) -> Self {
        self.on_message = Some(Rc::new(f));
        self
    }

    /// Serve additional in-memory assets on the window's `lipos://` custom
    /// protocol when the primary [`html`](Self::html) or [`dir`](Self::dir)
    /// content does not match.
    ///
    /// Request paths are percent-decoded and validated against traversal (`..`,
    /// backslashes, NUL bytes) before `f` is invoked, and every returned
    /// [`AssetResponse`] automatically receives the window's CSP and
    /// `X-Content-Type-Options: nosniff` headers.
    pub fn on_request(
        mut self,
        f: impl Fn(&str) -> Option<AssetResponse> + Send + Sync + 'static,
    ) -> Self {
        self.on_request = Some(Arc::new(f));
        self
    }

    /// Run `f` at most once when this webview window closes (user close button,
    /// [`WebviewHandle::close`], dropping the last handle, or startup failure).
    pub fn on_closed(mut self, f: impl FnOnce() + 'static) -> Self {
        self.on_closed = Some(Box::new(f));
        self
    }

    /// Open the window on `opener`'s host (at the end of this turn of its
    /// loop). The returned handle posts to the page and closes the window;
    /// dropping every clone of it closes the window too.
    pub fn open(mut self, opener: &WindowOpener) -> WebviewHandle {
        let shared = Rc::new(Shared {
            on_closed: RefCell::new(self.on_closed.take()),
            ..Shared::default()
        });
        let state = Rc::clone(&shared);
        opener.open_window(move |event_loop, opener| {
            Ok(create(event_loop, self, state, opener.clone()))
        });
        WebviewHandle(Rc::new(Owner {
            shared,
            opener: opener.clone(),
        }))
    }
}

/// What the window and its handles share.
#[derive(Default)]
struct Shared {
    id: Cell<Option<WindowId>>,
    /// The webview while the window is open.
    webview: RefCell<Option<Rc<WebView>>>,
    /// Scripts to run once the page has loaded (posts made before it).
    queued: RefCell<Vec<String>>,
    /// The page finished loading (its message listeners exist).
    loaded: Cell<bool>,
    /// Why the webview could not be made, if it could not.
    error: RefCell<Option<String>>,
    closed: Cell<bool>,
    /// Fired at most once when the window closes.
    on_closed: RefCell<Option<OnClosed>>,
}

impl Shared {
    pub(super) fn notify_closed(&self) {
        self.closed.set(true);
        if let Some(cb) = self.on_closed.borrow_mut().take() {
            cb();
        }
    }

    fn run(&self, script: String) {
        if self.closed.get() {
            return;
        }
        match (&*self.webview.borrow(), self.loaded.get()) {
            (Some(webview), true) => {
                let _ = webview.evaluate_script(&script);
            }
            _ => self.queued.borrow_mut().push(script),
        }
    }

    /// The page started or finished loading: scripts wait for our own origin, then run.
    fn page_load(&self, event: PageLoadEvent, url: &str) {
        self.loaded
            .set(matches!(event, PageLoadEvent::Finished) && nav::own(url));
        if !self.loaded.get() {
            return;
        }
        let queued: Vec<String> = self.queued.borrow_mut().drain(..).collect();
        if let Some(webview) = &*self.webview.borrow() {
            for script in queued {
                let _ = webview.evaluate_script(&script);
            }
        }
    }
}

/// Closes the window when the last handle goes.
struct Owner {
    shared: Rc<Shared>,
    opener: WindowOpener,
}

impl Drop for Owner {
    fn drop(&mut self) {
        // Before the window exists, this stops it from being made at all.
        let was_open = !self.shared.closed.replace(true);
        if let (true, Some(id)) = (was_open, self.shared.id.get()) {
            self.opener.close(id);
        }
        self.shared.notify_closed();
    }
}

/// An open (or opening) webview window. Cloning shares it; dropping every
/// clone closes it.
#[derive(Clone)]
pub struct WebviewHandle(Rc<Owner>);

impl WebviewHandle {
    /// Send `text` to the page as a `message` event (`event.data`).
    pub fn post(&self, text: &str) {
        self.0.shared.run(bridge::post_script(text));
    }

    /// Run `script` in the page.
    pub fn eval(&self, script: &str) {
        self.0.shared.run(script.to_owned());
    }

    /// Restore (unminimize) and bring this webview window to the foreground if
    /// it is currently open.
    pub fn focus(&self) {
        if !self.is_closed() {
            if let Some(id) = self.0.shared.id.get() {
                self.0.opener.focus(id);
            }
        }
    }

    /// Close the window (at the end of this turn of the loop); before it
    /// exists, it is not made.
    pub fn close(&self) {
        if self.0.shared.closed.replace(true) {
            return;
        }
        if let Some(id) = self.0.shared.id.get() {
            self.0.opener.close(id);
        }
        self.0.shared.notify_closed();
    }

    /// The window's id, once it exists.
    pub fn id(&self) -> Option<WindowId> {
        self.0.shared.id.get()
    }

    /// Whether the window has closed (or never opened).
    pub fn is_closed(&self) -> bool {
        self.0.shared.closed.get()
    }

    /// Why the webview could not be made (no WebView2 runtime, no display, …).
    pub fn error(&self) -> Option<String> {
        self.0.shared.error.borrow().clone()
    }
}

/// Make the window and its webview; `None` when it was closed before it
/// was made, or could not be made (the reason goes to the handle, and the
/// host's loop goes on).
fn create(
    event_loop: &ActiveEventLoop,
    spec: WebviewBuilder,
    shared: Rc<Shared>,
    opener: WindowOpener,
) -> Option<(WindowId, Box<dyn HostWindow>)> {
    if shared.closed.get() {
        return None;
    }
    match native::open(event_loop, spec, &shared, opener) {
        Ok(opened) => Some(opened),
        Err(error) => {
            *shared.error.borrow_mut() = Some(error);
            shared.notify_closed();
            None
        }
    }
}

/// The webview's builder, locked down as the module docs say.
fn configure(spec: WebviewBuilder, shared: &Rc<Shared>) -> Result<WebViewBuilder<'static>, String> {
    let WebviewBuilder {
        theme,
        background_color,
        content,
        csp,
        allowed,
        on_message,
        on_request,
        ..
    } = spec;
    // A policy that is no valid header value would serve pages without one.
    http::HeaderValue::from_str(&csp)
        .map_err(|_| String::from("the CSP is not a valid header value"))?;
    let bg = background_color.or(match theme {
        WebviewTheme::Dark => Some((20, 20, 22, 255)),
        WebviewTheme::Light => Some((255, 255, 255, 255)),
        WebviewTheme::System => None,
    });
    let loads = Rc::downgrade(shared);
    let mut builder = WebViewBuilder::new()
        .with_custom_protocol(String::from("lipos"), move |_id, request| {
            protocol::respond(&content, request.uri().path(), &csp, on_request.as_ref())
        })
        .with_url(START_URL)
        .with_navigation_handler(move |url| {
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                nav::allowed(&url, &allowed)
            }))
            .unwrap_or(false)
        })
        .with_new_window_req_handler(|_url, _features| NewWindowResponse::Deny)
        .with_download_started_handler(|_url, _path| false)
        .with_permission_handler(|_kind| PermissionResponse::Deny)
        .with_devtools(cfg!(debug_assertions))
        .with_on_page_load_handler(move |event, url| {
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                if let Some(shared) = loads.upgrade() {
                    shared.page_load(event, &url);
                }
            }));
        })
        .with_ipc_handler(move |request| {
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                // Only the window's own content speaks to the app (not a page
                // an allowed origin led to).
                if !nav::own(&request.uri().to_string()) {
                    return;
                }
                let text = request.into_body();
                if let (Some(f), true) = (&on_message, text.len() <= bridge::MAX_MESSAGE) {
                    f(text);
                }
            }));
        });
    if let Some(rgba) = bg {
        builder = builder.with_background_color(rgba);
    }
    Ok(builder)
}

/// Build with `build`, turning a panic of the system webview while it
/// starts (an odd display setup) into an error for this window only.
fn guarded(build: impl FnOnce() -> wry::Result<WebView>) -> Result<WebView, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(build))
        .map_err(|_| String::from("the system webview could not start"))?
        .map_err(|e| e.to_string())
}

/// The content's start page as each system's webview names it.
#[cfg(windows)]
const START_URL: &str = "http://lipos.localhost/";
#[cfg(not(windows))]
const START_URL: &str = "lipos://localhost/";

/// The window itself: winit's on Windows and macOS; on Linux a GTK window,
/// which WebKitGTK needs and which works on X11 and Wayland alike.
#[cfg(not(target_os = "linux"))]
#[path = "native_winit.rs"]
mod native;
#[cfg(target_os = "linux")]
#[path = "native_gtk.rs"]
mod native;

#[cfg(test)]
mod tests {
    use super::{Shared, WebviewWindow};
    use std::rc::Rc;

    #[test]
    fn a_handle_dropped_before_its_window_exists_cancels_it() {
        let host = lipos_winit::Host::new();
        let page = WebviewWindow::builder()
            .html("<p>x</p>")
            .open(&host.opener());
        let shared = Rc::clone(&page.0.shared);
        drop(page);
        assert!(shared.closed.get(), "the window will not be made");
    }

    #[test]
    fn a_window_never_made_frees_its_callbacks_with_the_host() {
        let held = Rc::new(());
        let kept = Rc::clone(&held);
        let host = lipos_winit::Host::new();
        let page = WebviewWindow::builder()
            .html("<p>x</p>")
            .on_message(move |_| {
                let _ = &kept;
            })
            .open(&host.opener());
        drop(page);
        drop(host);
        assert_eq!(
            Rc::strong_count(&held),
            1,
            "nothing keeps the queued window alive"
        );
    }

    #[test]
    fn posts_wait_for_the_page_to_load() {
        let shared = Shared::default();
        shared.run(String::from("1"));
        shared.page_load(wry::PageLoadEvent::Started, super::START_URL);
        assert_eq!(shared.queued.borrow().len(), 1, "kept while the page loads");
        shared.page_load(wry::PageLoadEvent::Finished, "https://docs.example.org/");
        assert!(
            !shared.loaded.get(),
            "external allow_origin pages must never receive host post/eval scripts"
        );
        shared.closed.set(true);
        shared.run(String::from("2"));
        assert_eq!(
            shared.queued.borrow().len(),
            1,
            "nothing queued once closed"
        );
    }

    #[test]
    fn on_closed_fires_at_most_once_and_releases_captured_state() {
        use super::WebviewTheme;
        use std::cell::Cell;

        let count = Rc::new(Cell::new(0usize));
        let held = Rc::new(());
        let c = Rc::clone(&count);
        let h = Rc::clone(&held);

        let host = lipos_winit::Host::new();
        let page = WebviewWindow::builder()
            .title("Skill UI")
            .size(900, 640)
            .min_size(480, 320)
            .theme(WebviewTheme::Dark)
            .background_color((24, 24, 28, 255))
            .html("<p>ok</p>")
            .on_closed(move || {
                let _ = &h;
                c.set(c.get() + 1);
            })
            .open(&host.opener());

        // Safe no-op before open.
        page.focus();

        let shared = Rc::clone(&page.0.shared);
        page.close();
        page.close();
        page.focus(); // Safe no-op after close.
        drop(page);
        shared.notify_closed();

        assert_eq!(count.get(), 1, "on_closed must fire at most once");
        assert_eq!(
            Rc::strong_count(&held),
            1,
            "on_closed closure is dropped after firing"
        );
    }
}
