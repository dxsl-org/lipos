// SPDX-License-Identifier: MIT OR Apache-2.0
//! Helpers of the OS services: which URLs may be opened, clipboard images
//! between RGBA (the system) and BGRA (Lipos bitmaps).

use lipos::render::Bitmap;

/// Largest clipboard image side handed to the app, pixels (the system
/// clipboard has decoded it already; a bigger one is dropped).
pub(crate) const MAX_IMAGE_SIDE: usize = 8192;

/// `http`, `https`, and `mailto` URLs only: never `file:`, custom scheme
/// handlers, `javascript:`, control characters, HTTP userinfo, or `mailto:`
/// `attach` parameters.
pub(crate) fn allowed_url(url: &str) -> bool {
    let url = url.trim();
    if url.is_empty()
        || url.chars().any(|c| {
            c.is_control() || c.is_whitespace() || matches!(c, '\\' | '"' | '\'' | '<' | '>' | '`')
        })
    {
        return false;
    }
    let lower = url.to_ascii_lowercase();
    if let Some(rest) = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"))
    {
        let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
        if authority.is_empty() || authority.contains('@') || authority.starts_with(':') {
            return false;
        }
        let valid_port = |port: &str| !port.is_empty() && port.parse::<u16>().is_ok_and(|p| p > 0);
        if let Some(bracketed) = authority.strip_prefix('[') {
            let Some((ipv6, after)) = bracketed.split_once(']') else {
                return false;
            };
            if ipv6.is_empty()
                || !ipv6.contains(':')
                || !ipv6.chars().all(|c| c.is_ascii_hexdigit() || c == ':')
            {
                return false;
            }
            if !after.is_empty() {
                let Some(port) = after.strip_prefix(':') else {
                    return false;
                };
                if !valid_port(port) {
                    return false;
                }
            }
            return true;
        }
        let host = match authority.split_once(':') {
            Some((h, port)) => {
                if !valid_port(port) {
                    return false;
                }
                h
            }
            None => authority,
        };
        return !host.is_empty()
            && host
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'));
    }
    if let Some(rest) = lower.strip_prefix("mailto:") {
        let (addr, query) = rest.split_once('?').unwrap_or((rest, ""));
        let Some((local, domain)) = addr.split_once('@') else {
            return false;
        };
        if local.is_empty() || domain.is_empty() || !domain.contains('.') {
            return false;
        }
        if !query.is_empty() {
            for kv in query.split('&') {
                let raw_key = kv.split('=').next().unwrap_or("");
                let Some(decoded_key) = percent_decode_ascii_lower(raw_key) else {
                    return false;
                };
                if decoded_key == "attach" || decoded_key.starts_with("attach") {
                    return false;
                }
            }
        }
        return true;
    }
    false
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
            let hex = core::str::from_utf8(&bytes[i + 1..i + 3]).ok()?;
            let val = u8::from_str_radix(hex, 16).ok()?;
            if val == 0 || !val.is_ascii() {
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

/// RGBA ⇄ BGRA in place.
fn swap_red_blue(pixels: &mut [u8]) {
    for px in pixels.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
    }
}

/// A Lipos bitmap of `width × height` RGBA `bytes`; `None` if they do not
/// match or the image is too large.
pub(crate) fn bitmap_from_rgba(width: usize, height: usize, mut bytes: Vec<u8>) -> Option<Bitmap> {
    if width > MAX_IMAGE_SIDE || height > MAX_IMAGE_SIDE || bytes.len() != width * height * 4 {
        return None;
    }
    let mut bgra = core::mem::take(&mut bytes);
    swap_red_blue(&mut bgra);
    Bitmap::from_bgra(width as u32, height as u32, bgra)
}

/// `bitmap` as `(width, height, RGBA bytes)`.
pub(crate) fn rgba_from_bitmap(bitmap: &Bitmap) -> (usize, usize, Vec<u8>) {
    let mut rgba = bitmap.pixels().to_vec();
    swap_red_blue(&mut rgba);
    (bitmap.width() as usize, bitmap.height() as usize, rgba)
}

#[cfg(test)]
mod tests {
    use super::{allowed_url, bitmap_from_rgba, rgba_from_bitmap};

    #[test]
    fn open_url_rejects_unknown_scheme() {
        for ok in ["https://lipos.dev", "HTTP://x.org", "mailto:a@b.c"] {
            assert!(allowed_url(ok), "{ok}");
        }
        for bad in [
            "file:///tmp/a.txt",
            "file://attacker.example/share/payload.exe",
            "https://user:pass@evil.example/",
            "mailto:a@b.c?attach=/etc/passwd",
            "mailto:a@b.c?%61ttach=/etc/passwd",
            "javascript:alert(1)",
            "vscode://x",
            "ms-settings:",
            "/etc/passwd",
            "",
        ] {
            assert!(!allowed_url(bad), "{bad}");
        }
    }

    #[test]
    fn clipboard_image_roundtrip_bgra() {
        let rgba = [255u8, 0, 0, 255, 0, 0, 255, 128]; // red, half blue
        let bitmap = bitmap_from_rgba(2, 1, rgba.to_vec()).expect("a bitmap");
        assert_eq!(&bitmap.pixels()[..4], &[0, 0, 255, 255], "BGRA red");
        assert_eq!(rgba_from_bitmap(&bitmap).2, rgba);
        assert!(
            bitmap_from_rgba(2, 2, rgba.to_vec()).is_none(),
            "wrong length"
        );
        assert!(
            bitmap_from_rgba(9000, 1, vec![0; 9000 * 4]).is_none(),
            "too large"
        );
    }
}
