// SPDX-License-Identifier: MIT OR Apache-2.0
//! Shared mobile OS service helpers: strict external-URL validation and
//! standard application data/cache directories.

use std::path::PathBuf;

/// Validate `url` for opening with an external OS handler.
///
/// Allows only `http://`, `https://`, and `mailto:` (ASCII case-insensitive),
/// rejecting control characters, whitespace, backslashes, quotes, authority-less
/// HTTP URLs, `mailto:` attachment queries, `file:`, `javascript:`, and `intent:` URIs.
pub fn validate_external_url(url: &str) -> Option<&str> {
    let url = url.trim();
    if url.is_empty()
        || url.chars().any(|c| {
            c.is_control() || c.is_whitespace() || matches!(c, '\\' | '"' | '\'' | '<' | '>' | '`')
        })
    {
        return None;
    }
    let lower = url.to_ascii_lowercase();
    if let Some(rest) = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"))
    {
        let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
        if authority.is_empty() || authority.contains('@') || authority.starts_with(':') {
            return None;
        }
        let valid_port = |port: &str| !port.is_empty() && port.parse::<u16>().is_ok_and(|p| p > 0);
        if let Some(bracketed) = authority.strip_prefix('[') {
            let (ipv6, after) = bracketed.split_once(']')?;
            if ipv6.is_empty()
                || !ipv6.contains(':')
                || !ipv6.chars().all(|c| c.is_ascii_hexdigit() || c == ':')
            {
                return None;
            }
            if !after.is_empty() {
                let port = after.strip_prefix(':')?;
                if !valid_port(port) {
                    return None;
                }
            }
        } else {
            let host = match authority.split_once(':') {
                Some((h, port)) => {
                    if !valid_port(port) {
                        return None;
                    }
                    h
                }
                None => authority,
            };
            if host.is_empty()
                || !host
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'))
            {
                return None;
            }
        }
        return Some(url);
    }
    if let Some(rest) = lower.strip_prefix("mailto:") {
        let (addr, query) = rest.split_once('?').unwrap_or((rest, ""));
        let (local, domain) = addr.split_once('@')?;
        if local.is_empty() || domain.is_empty() || !domain.contains('.') {
            return None;
        }
        if !query.is_empty() {
            for kv in query.split('&') {
                let raw_key = kv.split('=').next().unwrap_or("");
                let decoded_key = percent_decode_ascii_lower(raw_key)?;
                if decoded_key == "attach" || decoded_key.starts_with("attach") {
                    return None;
                }
            }
        }
        return Some(url);
    }
    None
}

fn percent_decode_ascii_lower(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return None;
            }
            let hi = (bytes[i + 1] as char).to_digit(16)?;
            let lo = (bytes[i + 2] as char).to_digit(16)?;
            let val = ((hi << 4) | lo) as u8;
            if val.is_ascii_control() {
                return None;
            }
            out.push((val as char).to_ascii_lowercase());
            i += 3;
        } else {
            out.push((bytes[i] as char).to_ascii_lowercase());
            i += 1;
        }
    }
    Some(out)
}

/// Open `url` with the host OS handler when running on desktop/host.
/// Mobile adapters (`lipos-android`, `lipos-ios`) validate with
/// [`validate_external_url`] and dispatch to native `Intent` / `UIApplication`.
pub fn open_external_url(url: &str) -> bool {
    let Some(url) = validate_external_url(url) else {
        return false;
    };
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        open::that_detached(url).is_ok()
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = url;
        false
    }
}

/// Standard local data directory for `app_id` on non-Android platforms
/// (Android adapters obtain `Context.getFilesDir()` via JNI).
pub fn app_data_dir(app_id: &str) -> Option<PathBuf> {
    let id = sanitize_app_id(app_id)?;
    #[cfg(not(target_os = "android"))]
    {
        dirs::data_local_dir().map(|base| base.join(id))
    }
    #[cfg(target_os = "android")]
    {
        let _ = id;
        None
    }
}

/// Standard cache directory for `app_id` on non-Android platforms
/// (Android adapters obtain `Context.getCacheDir()` via JNI).
pub fn app_cache_dir(app_id: &str) -> Option<PathBuf> {
    let id = sanitize_app_id(app_id)?;
    #[cfg(not(target_os = "android"))]
    {
        dirs::cache_dir().map(|base| base.join(id))
    }
    #[cfg(target_os = "android")]
    {
        let _ = id;
        None
    }
}

fn sanitize_app_id(id: &str) -> Option<&str> {
    let id = id.trim();
    if id.is_empty()
        || id == "."
        || id.starts_with('.')
        || id.ends_with('.')
        || id.contains("..")
        || id.contains('/')
        || id.contains('\\')
        || !id.chars().any(|c| c.is_ascii_alphanumeric())
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
    {
        return None;
    }
    Some(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_validation_allows_http_https_mailto_and_blocks_unsafe_schemes() {
        assert_eq!(
            validate_external_url("https://example.com/a"),
            Some("https://example.com/a")
        );
        assert_eq!(
            validate_external_url("  HTTP://lipos.dev "),
            Some("HTTP://lipos.dev")
        );
        assert_eq!(
            validate_external_url("mailto:hi@lipos.dev"),
            Some("mailto:hi@lipos.dev")
        );
        assert_eq!(validate_external_url("file:///etc/passwd"), None);
        assert_eq!(validate_external_url("javascript:alert(1)"), None);
        assert_eq!(validate_external_url("intent://scan/#Intent;end"), None);
        assert_eq!(validate_external_url("https://bad\nurl"), None);
        assert_eq!(validate_external_url("https://"), None);
        assert_eq!(validate_external_url("https://?x=1"), None);
        assert_eq!(validate_external_url("https://@evil.com"), None);
        assert_eq!(validate_external_url("http://\\evil.com"), None);
        assert_eq!(validate_external_url("https://example.com/a b"), None);
        assert_eq!(validate_external_url("mailto:?attach=/etc/passwd"), None);
        assert_eq!(
            validate_external_url("mailto:a@b.com?%61ttach=/etc/passwd"),
            None
        );
        assert_eq!(
            validate_external_url("mailto:a@b.com?subject=hello"),
            Some("mailto:a@b.com?subject=hello")
        );
        assert_eq!(validate_external_url("https://user@evil.com"), None);
        assert_eq!(validate_external_url("https://[::1"), None);
        assert_eq!(validate_external_url("https://[::1]evil"), None);
        assert_eq!(validate_external_url("https://example.com:abc"), None);
        assert_eq!(validate_external_url("https://example.com:0"), None);
        assert_eq!(
            validate_external_url("https://[2001:db8::1]:8443/ok"),
            Some("https://[2001:db8::1]:8443/ok")
        );
    }

    #[test]
    fn app_dir_rejects_traversal() {
        assert!(app_data_dir("../escape").is_none());
        assert!(app_data_dir(".").is_none());
        assert!(app_data_dir(".hidden").is_none());
        assert!(app_data_dir("dev.lipos.showcase").is_some());
    }
}
