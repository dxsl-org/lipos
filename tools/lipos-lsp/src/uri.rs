// SPDX-License-Identifier: MIT OR Apache-2.0
//! Cross-platform conversion between LSP `file://` [`lsp_types::Url`]s and [`PathBuf`].

use std::path::{Path, PathBuf};

use lsp_types::Url;

/// Convert a `file://` URL to a local filesystem [`PathBuf`].
pub(crate) fn url_to_path(url: &Url) -> Option<PathBuf> {
    if url.scheme() != "file" {
        return None;
    }
    if let Ok(path) = url.to_file_path() {
        return Some(path);
    }
    // Fallback for synthetic URIs in tests (e.g. `file:///virtual/app.lipos`).
    let decoded = percent_decode(url.path());
    if decoded.is_empty() {
        None
    } else {
        Some(PathBuf::from(decoded))
    }
}

/// Convert a local filesystem [`Path`] to a `file://` [`Url`].
pub(crate) fn path_to_url(path: &Path) -> Option<Url> {
    if let Ok(url) = Url::from_file_path(path) {
        return Some(url);
    }
    // Fallback for relative or virtual paths.
    let s = path.to_string_lossy().replace('\\', "/");
    let encoded = percent_encode_path(&s);
    let prefix = if encoded.starts_with('/') {
        "file://"
    } else {
        "file:///"
    };
    Url::parse(&format!("{prefix}{encoded}")).ok()
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn percent_encode_path(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'_' | b'.' | b'~' | b':') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_unix_paths_including_spaces() {
        let path = PathBuf::from("/tmp/my project/ui/app.lipos");
        let url = path_to_url(&path).expect("path_to_url");
        let back = url_to_path(&url).expect("url_to_path");
        assert_eq!(back, path);
    }

    #[test]
    fn decodes_percent_encoded_file_urls() {
        let url = Url::parse("file:///tmp/xin%20ch%C3%A0o/app.lipos").unwrap();
        let path = url_to_path(&url).unwrap();
        assert_eq!(path, PathBuf::from("/tmp/xin chào/app.lipos"));
    }
}
