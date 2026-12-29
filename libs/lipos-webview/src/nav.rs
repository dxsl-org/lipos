// SPDX-License-Identifier: MIT OR Apache-2.0
//! Where a webview may go: its own `lipos://` content and the origins the
//! app allowed; nothing else (no remote pages, no `file:`), and never a new
//! window.

/// The origin the content protocol is served from: WebView2 maps custom
/// schemes to `http://lipos.localhost`; WKWebView and WebKitGTK use the
/// scheme itself. Only that one (anything else under `lipos.localhost`
/// would reach a server on this machine, or the system's URL handlers).
#[cfg(windows)]
pub(crate) const OWN: &str = "http://lipos.localhost";
#[cfg(not(windows))]
pub(crate) const OWN: &str = "lipos://localhost";

/// Whether `origin` (`scheme://host[:port]`) is where `url` points.
fn same_origin(url: &str, origin: &str) -> bool {
    let origin = origin.trim_end_matches('/');
    url.as_bytes()
        .get(..origin.len())
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(origin.as_bytes()))
        && matches!(
            url.as_bytes().get(origin.len()),
            None | Some(b'/' | b'?' | b'#')
        )
}

/// Whether the webview may navigate to `url`, given the extra `allowed`
/// origins.
pub(crate) fn allowed(url: &str, allowed: &[String]) -> bool {
    url == "about:blank" || own(url) || allowed.iter().any(|o| same_origin(url, o))
}

/// Whether `url` is the window's own content (messages are taken only
/// from it).
pub(crate) fn own(url: &str) -> bool {
    same_origin(url, OWN)
}

#[cfg(test)]
mod tests {
    use super::allowed;

    #[test]
    fn nav_denies_https_external() {
        let extra = vec![String::from("https://docs.example.org")];
        let page = format!("{}/index.html", super::OWN);
        assert!(allowed(&page, &[]) && super::own(&page));
        assert!(
            !allowed("https://lipos.localhost/", &[]),
            "not served: a local server's"
        );
        assert!(!allowed("https://evil.example/", &[]));
        assert!(!allowed("file:///etc/passwd", &[]));
        assert!(!allowed(&format!("{}.evil.example/", super::OWN), &[]));
        assert!(!super::own("https://docs.example.org/"));
        assert!(!allowed("https://docs.example.org.evil/", &extra));
        assert!(allowed("https://docs.example.org/guide?x=1", &extra));
    }
}
