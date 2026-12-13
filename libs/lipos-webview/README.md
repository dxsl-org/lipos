# lipos-webview

Webview windows beside Lipos windows: a top-level window showing web
content through the system webview (WebView2, WKWebView, WebKitGTK, via
[wry](https://crates.io/crates/wry)), opened on a `lipos_winit::Host` when
needed and released whole when closed.

Content is treated as untrusted: it is served from its own origin with a
Content-Security-Policy, its page cannot navigate elsewhere unless an origin
is allowed, it cannot open windows, download files or ask for device
permissions, and it talks to the app only through messages
(`window.ipc.postMessage(text)`, from its own origin only, and
`WebviewHandle::post`, delivered once the page has loaded).

Linux needs WebKitGTK 4.1 (`libwebkit2gtk-4.1-dev` to build); the webview
gets a GTK window (X11 or Wayland). Windows needs the WebView2 runtime. When the webview cannot be
made, the window closes and `WebviewHandle::error` says why.

See `examples/skill_ui.rs`.
