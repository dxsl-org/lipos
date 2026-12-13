// SPDX-License-Identifier: MIT OR Apache-2.0
//! [`WebviewWindow`]: the builder, the window the host drives, and the
//! handle the app keeps.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Instant;

use lipos_winit::{HostWindow, WindowOpener};
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::ActiveEventLoop;
use winit::window::{Window, WindowId};
use wry::{NewWindowResponse, PageLoadEvent, PermissionResponse, WebView, WebViewBuilder};

use crate::bridge;
use crate::nav;
use crate::protocol::{self, Content};

/// Opens webview windows; see [`WebviewWindow::builder`].
pub struct WebviewWindow;

impl WebviewWindow {
    /// A builder for a webview window (an empty page until
    /// [`html`](WebviewBuilder::html) or [`dir`](WebviewBuilder::dir)).
    pub fn builder() -> WebviewBuilder {
        WebviewBuilder {
            title: String::from("Lipos"),
            size: (800, 600),
            content: Content::Html(String::new()),
            csp: String::from(crate::DEFAULT_CSP),
            allowed: Vec::new(),
            on_message: None,
        }
    }
}

type OnMessage = Rc<dyn Fn(String)>;

/// What a webview window shows and allows.
pub struct WebviewBuilder {
    title: String,
    size: (u32, u32),
    content: Content,
    csp: String,
    allowed: Vec<String>,
    on_message: Option<OnMessage>,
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

    /// Open the window on `opener`'s host (at the end of this turn of its
    /// loop). The returned handle posts to the page and closes the window;
    /// dropping every clone of it closes the window too.
    pub fn open(self, opener: &WindowOpener) -> WebviewHandle {
        let shared = Rc::new(Shared::default());
        let state = Rc::clone(&shared);
        opener.open_window(move |event_loop| Ok(create(event_loop, self, state)));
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
}

impl Shared {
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

    /// The page started or finished loading: scripts wait for it, then run.
    fn page_load(&self, event: PageLoadEvent) {
        self.loaded.set(matches!(event, PageLoadEvent::Finished));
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

    /// Close the window (at the end of this turn of the loop); before it
    /// exists, it is not made.
    pub fn close(&self) {
        if self.0.shared.closed.replace(true) {
            return;
        }
        if let Some(id) = self.0.shared.id.get() {
            self.0.opener.close(id);
        }
    }

    /// The window's id, once it exists.
    pub fn id(&self) -> Option<WindowId> {
        self.0.shared.id.get()
    }

    /// Whether the window has closed (or never opened).
    pub fn is_closed(&self) -> bool {
        self.0.shared.closed.get()
    }

    /// Why the webview could not be made (no WebView2 runtime, Wayland, …).
    pub fn error(&self) -> Option<String> {
        self.0.shared.error.borrow().clone()
    }
}

/// The window as the host drives it. Fields drop in order: the webview
/// before the window it lives in.
struct Live {
    shared: Rc<Shared>,
    window: Rc<Window>,
}

impl Drop for Live {
    fn drop(&mut self) {
        self.shared.closed.set(true);
        // The webview goes before the window, and GTK (Linux) finishes
        // tearing its widgets down while the window they sit in still exists.
        self.shared.webview.borrow_mut().take();
        self.shared.queued.borrow_mut().clear();
        platform::settle();
    }
}

impl HostWindow for Live {
    /// The webview fills the window and follows its size by itself.
    fn event(&mut self, event: &WindowEvent) -> bool {
        matches!(event, WindowEvent::CloseRequested) || self.shared.closed.get()
    }

    fn about_to_wait(&mut self) -> Option<Instant> {
        let _ = &self.window;
        platform::pump()
    }
}

/// Make the window and its webview; `None` when it was closed before it
/// was made, or could not be made (the reason goes to the handle, and the
/// host's loop goes on).
fn create(
    event_loop: &ActiveEventLoop,
    spec: WebviewBuilder,
    shared: Rc<Shared>,
) -> Option<(WindowId, Box<dyn HostWindow>)> {
    if shared.closed.get() {
        return None;
    }
    let fail = |error: String| {
        *shared.error.borrow_mut() = Some(error);
        shared.closed.set(true);
        None
    };
    let attributes = Window::default_attributes()
        .with_title(spec.title.clone())
        .with_inner_size(LogicalSize::new(spec.size.0, spec.size.1));
    let window = match event_loop.create_window(attributes) {
        Ok(window) => Rc::new(window),
        Err(e) => return fail(e.to_string()),
    };
    let id = window.id();
    match build(&window, spec, &shared) {
        Ok(webview) => *shared.webview.borrow_mut() = Some(Rc::new(webview)),
        Err(e) => return fail(e),
    }
    shared.id.set(Some(id));
    Some((id, Box::new(Live { shared, window })))
}

/// The webview inside `window`, locked down as the module docs say.
fn build(window: &Window, spec: WebviewBuilder, shared: &Rc<Shared>) -> Result<WebView, String> {
    platform::init(window)?;
    let WebviewBuilder {
        content,
        csp,
        allowed,
        on_message,
        ..
    } = spec;
    // A policy that is no valid header value would serve pages without one.
    http::HeaderValue::from_str(&csp)
        .map_err(|_| String::from("the CSP is not a valid header value"))?;
    let loads = Rc::downgrade(shared);
    let builder = WebViewBuilder::new()
        .with_custom_protocol(String::from("lipos"), move |_id, request| {
            protocol::respond(&content, request.uri().path(), &csp)
        })
        .with_url(platform::START_URL)
        .with_navigation_handler(move |url| nav::allowed(&url, &allowed))
        .with_new_window_req_handler(|_url, _features| NewWindowResponse::Deny)
        .with_download_started_handler(|_url, _path| false)
        .with_permission_handler(|_kind| PermissionResponse::Deny)
        .with_devtools(cfg!(debug_assertions))
        .with_on_page_load_handler(move |event, _url| {
            if let Some(shared) = loads.upgrade() {
                shared.page_load(event);
            }
        })
        .with_ipc_handler(move |request| {
            // Only the window's own content speaks to the app (not a page
            // an allowed origin led to).
            if !nav::own(&request.uri().to_string()) {
                return;
            }
            let text = request.into_body();
            if let (Some(f), true) = (&on_message, text.len() <= bridge::MAX_MESSAGE) {
                f(text);
            }
        });
    // A system webview that panics while starting (an odd display setup)
    // fails this window, not the app.
    let built = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| builder.build(window)));
    let webview = built
        .map_err(|_| String::from("the system webview could not start"))?
        .map_err(|e| e.to_string())?;
    Ok(webview)
}

/// What differs per system: the start URL, and GTK on Linux.
mod platform {
    use std::time::Instant;

    /// The content's start page as each system's webview names it.
    #[cfg(windows)]
    pub(super) const START_URL: &str = "http://lipos.localhost/";
    #[cfg(not(windows))]
    pub(super) const START_URL: &str = "lipos://localhost/";

    /// GTK, which WebKitGTK runs on, started on this (the loop's) thread,
    /// on X11 like the window (the webview is an X11 child window; Wayland
    /// windows are not supported yet).
    #[cfg(target_os = "linux")]
    pub(super) fn init(window: &winit::window::Window) -> Result<(), String> {
        use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let handle = window.window_handle().map_err(|e| e.to_string())?;
        if !matches!(handle.as_raw(), RawWindowHandle::Xlib(_)) {
            return Err(String::from(
                "webview windows need X11 (Wayland is not supported yet)",
            ));
        }
        if gtk::is_initialized_main_thread() {
            return Ok(());
        }
        gtk::gdk::set_allowed_backends("x11");
        gtk::init().map_err(|e| format!("GTK: {e}"))
    }

    #[cfg(not(target_os = "linux"))]
    pub(super) fn init(_window: &winit::window::Window) -> Result<(), String> {
        Ok(())
    }

    /// Advance GTK's loop (Linux) and wake again soon while a webview is
    /// open; elsewhere the system webview runs on the window's own events.
    #[cfg(target_os = "linux")]
    pub(super) fn pump() -> Option<Instant> {
        while gtk::events_pending() {
            gtk::main_iteration_do(false);
        }
        Some(Instant::now() + std::time::Duration::from_millis(16))
    }

    #[cfg(not(target_os = "linux"))]
    pub(super) fn pump() -> Option<Instant> {
        None
    }

    /// Run what GTK has pending now (Linux).
    pub(super) fn settle() {
        #[cfg(target_os = "linux")]
        while gtk::events_pending() {
            gtk::main_iteration_do(false);
        }
    }
}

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
    fn posts_wait_for_the_page_to_load() {
        let shared = Shared::default();
        shared.run(String::from("1"));
        shared.page_load(wry::PageLoadEvent::Started);
        assert_eq!(shared.queued.borrow().len(), 1, "kept while the page loads");
        shared.closed.set(true);
        shared.run(String::from("2"));
        assert_eq!(
            shared.queued.borrow().len(),
            1,
            "nothing queued once closed"
        );
    }
}
