// SPDX-License-Identifier: MIT OR Apache-2.0
//! Messages between Rust and the page: the page calls
//! `window.ipc.postMessage(text)`; Rust's `post(text)` reaches the page as a
//! `message` event whose `data` is the text.

/// Largest message taken from a page, in bytes (bigger ones are dropped).
pub(crate) const MAX_MESSAGE: usize = 1 << 20;

/// `text` as a JavaScript string literal (JSON rules, plus the two line
/// separators JavaScript does not allow raw in older engines).
pub(crate) fn js_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{2028}' => out.push_str("\\u2028"),
            '\u{2029}' => out.push_str("\\u2029"),
            '<' => out.push_str("\\u003c"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The script delivering `text` to the page.
pub(crate) fn post_script(text: &str) -> String {
    format!(
        "window.dispatchEvent(new MessageEvent('message', {{ data: {} }}));",
        js_string(text)
    )
}

#[cfg(test)]
mod tests {
    use super::{js_string, post_script};

    #[test]
    fn post_escapes_quotes_and_newlines() {
        assert_eq!(
            js_string("a\"b\\c\nd</script>\u{2028}"),
            r#""a\"b\\c\nd\u003c/script>\u2028""#
        );
        assert_eq!(js_string("\u{1}"), r#""\u0001""#);
        assert!(post_script("x").contains(r#"data: "x""#));
    }
}
