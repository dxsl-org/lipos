// SPDX-License-Identifier: MIT OR Apache-2.0
use super::{resolve, respond, Content};
use std::path::PathBuf;

/// A fresh folder `name` under the temporary directory with `index.html`
/// and `sub/a.js`, and a file next to it that must stay unreadable.
fn site(name: &str) -> PathBuf {
    let base = std::env::temp_dir().join(format!("lipos-webview-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("site");
    std::fs::create_dir_all(root.join("sub")).unwrap();
    std::fs::write(root.join("index.html"), "<p>hi</p>").unwrap();
    std::fs::write(root.join("sub/a.js"), "1").unwrap();
    std::fs::write(base.join("secret.txt"), "no").unwrap();
    root
}

#[test]
fn protocol_rejects_parent_traversal() {
    let root = site("traversal");
    assert!(resolve(&root, "/").is_some_and(|p| p.ends_with("index.html")));
    assert!(resolve(&root, "/sub/a.js").is_some());
    for bad in [
        "/../secret.txt",
        "/sub/../../secret.txt",
        "/%2e%2e/secret.txt",
        "/%2E%2E%2Fsecret.txt",
        "/a%00b",
        "/%zz",
    ] {
        assert!(resolve(&root, bad).is_none(), "{bad}");
    }
}

#[cfg(unix)]
#[test]
fn protocol_rejects_symlink_escape() {
    let root = site("symlink");
    std::os::unix::fs::symlink(
        root.parent().unwrap().join("secret.txt"),
        root.join("leak.txt"),
    )
    .unwrap();
    assert!(resolve(&root, "/leak.txt").is_none());
}

#[test]
fn protocol_sets_csp_header() {
    let csp = "default-src 'self'";
    let page = respond(&Content::Html(String::from("<b>x</b>")), "/", csp, None);
    assert_eq!(page.status(), 200);
    assert_eq!(page.headers()["content-security-policy"], csp);
    assert_eq!(page.headers()["x-content-type-options"], "nosniff");
    assert_eq!(&page.body()[..], b"<b>x</b>");
    let missing = respond(&Content::Dir(site("csp")), "/nope.js", csp, None);
    assert_eq!(missing.status(), 404);
    assert_eq!(missing.headers()["content-security-policy"], csp);
}

#[test]
fn on_request_serves_virtual_assets_with_csp_and_rejects_traversal() {
    use super::OnRequest;
    use crate::window::AssetResponse;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    let calls = Arc::new(AtomicUsize::new(0));
    let calls_cb = Arc::clone(&calls);
    let handler: OnRequest = Arc::new(move |path| {
        calls_cb.fetch_add(1, Ordering::SeqCst);
        match path {
            "/bridge.js" => Some(AssetResponse::new(
                "text/javascript; charset=utf-8",
                b"window.haily = {};".to_vec(),
            )),
            "/bad-mime" => Some(AssetResponse::new("text/plain\r\nEvil: 1", b"ok".to_vec())),
            _ => None,
        }
    });

    let csp = "default-src 'self'";
    let html = Content::Html(String::from("<script src='/bridge.js'></script>"));

    // Primary HTML at `/` still takes precedence without calling `on_request`.
    let root = respond(&html, "/", csp, Some(&handler));
    assert_eq!(root.status(), 200);
    assert_eq!(calls.load(Ordering::SeqCst), 0);

    // Virtual asset served with CSP + nosniff.
    let js = respond(&html, "/bridge.js", csp, Some(&handler));
    assert_eq!(js.status(), 200);
    assert_eq!(
        js.headers()["content-type"],
        "text/javascript; charset=utf-8"
    );
    assert_eq!(js.headers()["content-security-policy"], csp);
    assert_eq!(js.headers()["x-content-type-options"], "nosniff");
    assert_eq!(&js.body()[..], b"window.haily = {};");
    assert_eq!(calls.load(Ordering::SeqCst), 1);

    // Invalid MIME header from caller falls back safely without losing CSP.
    let bad_mime = respond(&html, "/bad-mime", csp, Some(&handler));
    assert_eq!(bad_mime.status(), 200);
    assert_eq!(
        bad_mime.headers()["content-type"],
        "application/octet-stream"
    );
    assert_eq!(bad_mime.headers()["content-security-policy"], csp);
    assert_eq!(calls.load(Ordering::SeqCst), 2);

    // Traversal and malformed paths are rejected BEFORE `on_request` is invoked.
    for bad in [
        "/../secret.txt",
        "/sub/../../secret.txt",
        "/%2e%2e/secret.txt",
        "/%2e%2e%5csecret.txt",
        "/a%00b",
        "/%zz",
    ] {
        let res = respond(&html, bad, csp, Some(&handler));
        assert_eq!(res.status(), 404, "{bad}");
        assert_eq!(res.headers()["content-security-policy"], csp, "{bad}");
    }
    assert_eq!(
        calls.load(Ordering::SeqCst),
        2,
        "traversal paths must never invoke on_request"
    );
}
