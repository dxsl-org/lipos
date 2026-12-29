// SPDX-License-Identifier: MIT OR Apache-2.0
//! Finding the end of a `rust { .. }` escape: the brace that closes it, read
//! the way rustc reads Rust, so braces in strings, chars and comments do not
//! count.

use crate::diagnostic::Diagnostic;

/// Index of the `}` matching the `{` at `open`.
pub(crate) fn rust_block_end(src: &str, open: usize, end: usize) -> Result<usize, Diagnostic> {
    let bytes = src.as_bytes();
    let unclosed = || Diagnostic::new(src, open..open + 1, "this `rust {` block is never closed");
    let mut depth = 0usize;
    let mut i = open;
    while i < end {
        let rest = &src[i..end];
        match bytes[i] {
            b'{' => (depth, i) = (depth + 1, i + 1),
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Ok(i);
                }
                i += 1;
            }
            b'"' => i = quoted_end(bytes, i + 1, end).ok_or_else(unclosed)?,
            b'\'' => i = char_or_lifetime_end(src, bytes, i, end),
            b'/' if rest.starts_with("//") => i = rest.find('\n').map_or(end, |n| i + n),
            b'/' if rest.starts_with("/*") => {
                i = block_comment_end(bytes, i, end).ok_or_else(unclosed)?
            }
            b'r' | b'b' | b'c' if raw_string_hashes(rest).is_some() => {
                let (prefix, hashes) = raw_string_hashes(rest).unwrap_or_default();
                let close = format!("\"{}", "#".repeat(hashes));
                let body = i + prefix;
                i = src[body..end].find(&close).ok_or_else(unclosed)? + body + close.len();
            }
            c if c.is_ascii_alphanumeric() || c == b'_' => {
                // A whole identifier, so `br"` inside `abr"` is not a string.
                while i < end && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                    i += 1;
                }
            }
            _ => i += rest.chars().next().map_or(1, char::len_utf8),
        }
    }
    Err(unclosed())
}

/// Past the closing `"` of a string whose body starts at `i`.
fn quoted_end(bytes: &[u8], mut i: usize, end: usize) -> Option<usize> {
    while i < end {
        match bytes[i] {
            b'\\' => i += 2,
            b'"' => return Some(i + 1),
            _ => i += 1,
        }
    }
    None
}

/// Past a char literal (`'x'`, `'\n'`, `'\''`, `'\x7f'`, `'\u{1234}'`, `'{'`)
/// or a lifetime (`'a`).
fn char_or_lifetime_end(src: &str, bytes: &[u8], i: usize, end: usize) -> usize {
    if bytes.get(i + 1) == Some(&b'\\') {
        let j = i + 2;
        if j >= end {
            return i + 1;
        }
        if bytes[j] == b'x' {
            if j + 3 < end
                && bytes[j + 1].is_ascii_hexdigit()
                && bytes[j + 2].is_ascii_hexdigit()
                && bytes[j + 3] == b'\''
            {
                return j + 4;
            }
            return i + 1;
        }
        if bytes[j] == b'u' && bytes.get(j + 1) == Some(&b'{') {
            let mut k = j + 2;
            let mut hex = 0usize;
            while k < end && (bytes[k].is_ascii_hexdigit() || bytes[k] == b'_') {
                if bytes[k].is_ascii_hexdigit() {
                    hex += 1;
                }
                k += 1;
            }
            if (1..=6).contains(&hex)
                && bytes.get(k) == Some(&b'}')
                && bytes.get(k + 1) == Some(&b'\'')
            {
                return k + 2;
            }
            return i + 1;
        }
        if j + 1 < end && bytes[j].is_ascii() && bytes[j + 1] == b'\'' {
            return j + 2;
        }
        return i + 1;
    }
    // One (possibly multi-byte) character, then the closing quote.
    if i + 1 < end && bytes[i + 1] != b'\'' {
        let width = src[i + 1..end].chars().next().map_or(1, char::len_utf8);
        if i + 1 + width < end && bytes[i + 1 + width] == b'\'' {
            return i + 2 + width;
        }
    }
    i + 1
}

/// Past the `*/` closing the (possibly nested) comment at `i`.
fn block_comment_end(bytes: &[u8], mut i: usize, end: usize) -> Option<usize> {
    let mut depth = 0usize;
    while i < end {
        if i + 1 < end && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            depth += 1;
            i += 2;
        } else if i + 1 < end && bytes[i] == b'*' && bytes[i + 1] == b'/' {
            depth -= 1;
            i += 2;
            if depth == 0 {
                return Some(i);
            }
        } else {
            i += 1;
        }
    }
    None
}

/// For a raw string start (`r"`, `r#"`, `br#"`, `cr"`, `cr#"`): bytes up to
/// and including the opening quote, and the number of `#`.
fn raw_string_hashes(rest: &str) -> Option<(usize, usize)> {
    let after_prefix = rest
        .strip_prefix('b')
        .or_else(|| rest.strip_prefix('c'))
        .unwrap_or(rest);
    let after_r = after_prefix.strip_prefix('r')?;
    let hashes = after_r.bytes().take_while(|&b| b == b'#').count();
    (after_r.as_bytes().get(hashes) == Some(&b'"'))
        .then_some((rest.len() - after_r.len() + hashes + 1, hashes))
}

#[cfg(test)]
mod tests {
    use super::rust_block_end;

    #[test]
    fn handles_utf8_escaped_chars_and_raw_c_strings() {
        let src = r##"rust { /* Tiếng Việt */ let α = '\''; let c = cr#"a } b"#; match α { '\''|'{' => {} _ => {} } }"##;
        let open = src.find('{').unwrap();
        let close = rust_block_end(src, open, src.len()).expect("valid rust block");
        assert_eq!(close, src.len() - 1);
    }

    #[test]
    fn handles_all_char_escapes_lifetimes_and_nested_utf8_comments() {
        let src = concat!(
            "{ /* outer /* Tiếng Việt */ still } */ ",
            r##"let a: &'static str = r#"}""#; "##,
            r#"let b = br"}"; let c = cr"}"; "#,
            r#"let d = ('\n', '\\', '\'', '\x7f', '\u{1234}', 'λ', '{', '}'); "#,
            "fn f<'a>(x: &'a str) -> &'a str { x } }"
        );
        let close = rust_block_end(src, 0, src.len()).expect("valid rust block");
        assert_eq!(close, src.len() - 1);
    }

    #[test]
    fn unclosed_escape_falls_back_to_lifetime_without_eating_brace() {
        let src = r#"{ /* '\ */ let x = 1; }"#;
        let close = rust_block_end(src, 0, src.len()).expect("valid rust block");
        assert_eq!(close, src.len() - 1);

        // Even an invalid/unclosed `'\` outside comments does not panic or skip `}`.
        let odd = r#"{ let x = '\x1; }"#;
        let close2 = rust_block_end(odd, 0, odd.len()).expect("finds closing brace");
        assert_eq!(close2, odd.len() - 1);
    }
}
