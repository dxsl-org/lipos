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
    let page = respond(&Content::Html(String::from("<b>x</b>")), "/", csp);
    assert_eq!(page.status(), 200);
    assert_eq!(page.headers()["content-security-policy"], csp);
    assert_eq!(&page.body()[..], b"<b>x</b>");
    let missing = respond(&Content::Dir(site("csp")), "/nope.js", csp);
    assert_eq!(missing.status(), 404);
    assert_eq!(missing.headers()["content-security-policy"], csp);
}
