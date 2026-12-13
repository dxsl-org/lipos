// SPDX-License-Identifier: MIT OR Apache-2.0
//! The `lipos://` protocol a webview's content is served from: an HTML
//! string at `/`, or the files of one folder, every response carrying the
//! window's Content-Security-Policy. Requests are untrusted: a path leaving
//! the folder (`..`, a symbolic link pointing out) is refused.

use std::borrow::Cow;
use std::path::{Component, Path, PathBuf};

use http::{header, Response, StatusCode};

/// What a webview window shows.
#[derive(Clone, Debug)]
pub(crate) enum Content {
    /// This page at `/`.
    Html(String),
    /// The files under this folder (`/` is `index.html`).
    Dir(PathBuf),
}

/// The file under `root` for the request path `path` (percent-decoded,
/// `/` → `index.html`); `None` when it would leave `root` or does not exist.
pub(crate) fn resolve(root: &Path, path: &str) -> Option<PathBuf> {
    let decoded = percent_decode(path)?;
    let relative = decoded.trim_start_matches('/');
    let relative = if relative.is_empty() {
        "index.html"
    } else {
        relative
    };
    let mut joined = PathBuf::new();
    for part in Path::new(relative).components() {
        match part {
            Component::Normal(p) => joined.push(p),
            Component::CurDir => {}
            // `..`, a drive or a root: out of bounds.
            _ => return None,
        }
    }
    let root = root.canonicalize().ok()?;
    // Following symbolic links, the file must still be inside the folder.
    let file = root.join(joined).canonicalize().ok()?;
    (file.starts_with(&root) && file.is_file()).then_some(file)
}

/// `%XX` escapes decoded; `None` for a broken escape or bytes that are not
/// UTF-8 (or a NUL).
fn percent_decode(path: &str) -> Option<String> {
    let bytes = path.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    let s = String::from_utf8(out).ok()?;
    (!s.contains('\0')).then_some(s)
}

/// The MIME type for a file's extension.
fn mime(path: &Path) -> &'static str {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "woff2" => "font/woff2",
        "wasm" => "application/wasm",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

/// The response to a request for `path`, with `csp` as its policy.
pub(crate) fn respond(content: &Content, path: &str, csp: &str) -> Response<Cow<'static, [u8]>> {
    let found = match content {
        Content::Html(html) if path == "/" || path.is_empty() => {
            Some(("text/html; charset=utf-8", html.clone().into_bytes()))
        }
        Content::Html(_) => None,
        Content::Dir(root) => resolve(root, path).and_then(|file| {
            let bytes = std::fs::read(&file).ok()?;
            Some((mime(&file), bytes))
        }),
    };
    let (status, kind, body) = match found {
        Some((kind, body)) => (StatusCode::OK, kind, body),
        None => (
            StatusCode::NOT_FOUND,
            "text/plain; charset=utf-8",
            b"not found".to_vec(),
        ),
    };
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, kind)
        .header(header::CONTENT_SECURITY_POLICY, csp)
        .header("X-Content-Type-Options", "nosniff")
        .body(Cow::<'static, [u8]>::Owned(body))
        .unwrap_or_else(|_| Response::new(Cow::Borrowed(&[][..])))
}

#[cfg(test)]
#[path = "protocol_tests.rs"]
mod tests;
