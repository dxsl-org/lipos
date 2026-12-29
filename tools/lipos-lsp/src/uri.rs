// SPDX-License-Identifier: MIT OR Apache-2.0
//! Cross-platform conversion between LSP `file://` [`lsp_types::Url`]s and [`PathBuf`].

use std::path::{Component, Path, PathBuf};

use lsp_types::Url;

/// Lexically normalize a filesystem path without touching the disk:
/// - strips Windows verbatim prefixes (`\\?\` and `\\?\UNC\` -> `\\`),
/// - uppercases an ASCII Windows drive letter (`c:` -> `C:`),
/// - collapses `.` and `..` components.
pub(crate) fn normalize_fs_path(path: &Path) -> PathBuf {
    let cleaned_owned: Option<PathBuf> = path.to_str().and_then(|s| {
        let stripped = if let Some(unc) = s.strip_prefix(r"\\?\UNC\") {
            Some(format!(r"\\{unc}"))
        } else {
            s.strip_prefix(r"\\?\").map(str::to_string)
        };
        let work = stripped.as_deref().unwrap_or(s);
        let bytes = work.as_bytes();
        if bytes.len() >= 2
            && bytes[0].is_ascii_lowercase()
            && bytes[1] == b':'
            && (bytes.len() == 2 || bytes[2] == b'/' || bytes[2] == b'\\')
        {
            let mut upper = String::with_capacity(work.len());
            upper.push(bytes[0].to_ascii_uppercase() as char);
            upper.push_str(&work[1..]);
            return Some(PathBuf::from(upper));
        }
        stripped.map(PathBuf::from)
    });
    let input = cleaned_owned.as_deref().unwrap_or(path);

    let mut out = PathBuf::new();
    let mut has_root_or_prefix = false;
    for comp in input.components() {
        match comp {
            Component::Prefix(p) => {
                has_root_or_prefix = true;
                out.push(p.as_os_str());
            }
            Component::RootDir => {
                has_root_or_prefix = true;
                out.push(comp.as_os_str());
            }
            Component::CurDir => {}
            Component::ParentDir => {
                let can_pop = matches!(out.components().next_back(), Some(Component::Normal(_)));
                if can_pop {
                    out.pop();
                } else if !has_root_or_prefix {
                    out.push(comp.as_os_str());
                }
            }
            Component::Normal(seg) => out.push(seg),
        }
    }
    if out.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        out
    }
}

/// Convert a `file://` URL to a normalized local filesystem [`PathBuf`].
pub(crate) fn url_to_path(url: &Url) -> Option<PathBuf> {
    if url.scheme() != "file" {
        return None;
    }
    if let Ok(path) = url.to_file_path() {
        return Some(normalize_fs_path(&path));
    }
    // Fallback for synthetic URIs in tests (e.g. `file:///virtual/app.lipos`).
    let decoded = percent_decode(url.path());
    if decoded.is_empty() {
        return None;
    }
    #[cfg(windows)]
    let decoded = {
        let b = decoded.as_bytes();
        if b.len() >= 3 && b[0] == b'/' && b[1].is_ascii_alphabetic() && b[2] == b':' {
            decoded[1..].to_string()
        } else {
            decoded
        }
    };
    Some(normalize_fs_path(Path::new(&decoded)))
}

/// Convert a local filesystem [`Path`] to a `file://` [`Url`].
pub(crate) fn path_to_url(path: &Path) -> Option<Url> {
    let norm = normalize_fs_path(path);
    if let Ok(url) = Url::from_file_path(&norm) {
        return Some(url);
    }
    // Fallback for relative or virtual paths.
    let s = norm.to_string_lossy().replace('\\', "/");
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
        let url = Url::parse("file:///tmp/xin%20ch%C3%A0o/./sub/../app.lipos").unwrap();
        let path = url_to_path(&url).unwrap();
        assert_eq!(path, PathBuf::from("/tmp/xin chào/app.lipos"));

        let encoded_dash = Url::parse("file:///tmp/my%2Dproj/app.lipos").unwrap();
        let plain_dash = Url::parse("file:///tmp/my-proj/app.lipos").unwrap();
        assert_ne!(encoded_dash, plain_dash);
        assert_eq!(url_to_path(&encoded_dash), url_to_path(&plain_dash));
    }

    #[test]
    fn normalizes_windows_verbatim_prefix_drive_letter_and_dot_segments() {
        assert_eq!(
            normalize_fs_path(Path::new("/tmp/a/./b/../ui/app.lipos")),
            PathBuf::from("/tmp/a/ui/app.lipos")
        );
        assert_eq!(
            normalize_fs_path(Path::new(r"\\?\c:\Users\dev\app.lipos")),
            PathBuf::from(r"C:\Users\dev\app.lipos")
        );
        assert_eq!(
            normalize_fs_path(Path::new(r"\\?\UNC\server\share\ui\app.lipos")),
            PathBuf::from(r"\\server\share\ui\app.lipos")
        );
        assert_eq!(
            normalize_fs_path(Path::new("c:/Users/dev/./sub/../app.lipos")),
            PathBuf::from("C:/Users/dev/app.lipos")
        );

        let win_url = Url::parse("file:///c%3A/Users/dev/app.lipos").unwrap();
        let parsed = url_to_path(&win_url).unwrap();
        #[cfg(windows)]
        {
            let upper_url = Url::parse("file:///C:/Users/dev/app.lipos").unwrap();
            assert_eq!(parsed, PathBuf::from(r"C:\Users\dev\app.lipos"));
            assert_eq!(Some(parsed), url_to_path(&upper_url));
        }
        #[cfg(not(windows))]
        {
            assert_eq!(parsed, PathBuf::from("/c:/Users/dev/app.lipos"));
        }
    }
}
