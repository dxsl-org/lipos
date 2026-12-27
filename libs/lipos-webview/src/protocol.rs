// SPDX-License-Identifier: MIT OR Apache-2.0
//! The `lipos://` protocol a webview's content is served from: an HTML
//! string at `/`, or the files of one folder, every response carrying the
//! window's Content-Security-Policy. Requests are untrusted: a path leaving
//! the folder (`..`, a symbolic link pointing out) is refused.

use std::borrow::Cow;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use http::{header, Response, StatusCode};

use crate::window::AssetResponse;

/// Custom in-memory asset handler for the `lipos://` protocol.
pub(crate) type OnRequest = Arc<dyn Fn(&str) -> Option<AssetResponse> + Send + Sync>;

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

/// Normalize and validate an untrusted request path for [`OnRequest`].
///
/// Rejects invalid `%XX` escapes, non-UTF-8 bytes, NUL bytes, backslashes,
/// parent directory (`..`), and root/prefix components. Returns `"/"` for the
/// root path or a canonical `"/a/b"` forward-slash path.
pub(crate) fn sanitize_request_path(path: &str) -> Option<String> {
    let decoded = percent_decode(path)?;
    if decoded.contains('\\') {
        return None;
    }
    let mut parts = Vec::new();
    for part in Path::new(decoded.trim_start_matches('/')).components() {
        match part {
            Component::Normal(p) => parts.push(p.to_str()?),
            Component::CurDir => {}
            _ => return None,
        }
    }
    if parts.is_empty() {
        Some(String::from("/"))
    } else {
        Some(format!("/{}", parts.join("/")))
    }
}

/// The response to a request for `path`, with `csp` as its policy.
pub(crate) fn respond(
    content: &Content,
    path: &str,
    csp: &str,
    on_request: Option<&OnRequest>,
) -> Response<Cow<'static, [u8]>> {
    let clean = sanitize_request_path(path);
    let mut found: Option<(Cow<'static, str>, Vec<u8>)> = match content {
        Content::Html(html) if clean.as_deref() == Some("/") => Some((
            Cow::Borrowed("text/html; charset=utf-8"),
            html.clone().into_bytes(),
        )),
        Content::Html(_) => None,
        Content::Dir(root) => resolve(root, path).and_then(|file| {
            let bytes = std::fs::read(&file).ok()?;
            Some((Cow::Borrowed(mime(&file)), bytes))
        }),
    };
    if found.is_none() {
        if let (Some(handler), Some(clean_path)) = (on_request, clean.as_deref()) {
            if let Some(asset) = handler(clean_path) {
                let kind = if http::HeaderValue::from_str(&asset.mime).is_ok() {
                    Cow::Owned(asset.mime)
                } else {
                    Cow::Borrowed("application/octet-stream")
                };
                found = Some((kind, asset.body));
            }
        }
    }
    let (status, kind, body) = match found {
        Some((kind, body)) => (StatusCode::OK, kind, body),
        None => (
            StatusCode::NOT_FOUND,
            Cow::Borrowed("text/plain; charset=utf-8"),
            b"not found".to_vec(),
        ),
    };
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, kind.as_ref())
        .header(header::CONTENT_SECURITY_POLICY, csp)
        .header("X-Content-Type-Options", "nosniff")
        .body(Cow::<'static, [u8]>::Owned(body))
        .unwrap_or_else(|_| Response::new(Cow::Borrowed(&[][..])))
}

#[cfg(test)]
#[path = "protocol_tests.rs"]
mod tests;
