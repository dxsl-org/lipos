// SPDX-License-Identifier: MIT OR Apache-2.0
//! A chat reply with every GFM block, shown whole (`chat_transcript`) or
//! streamed a few bytes at a time (`markdown_stream`), with a small Rust
//! highlighter and a generated image.

use std::ops::Range;

use lipos::prelude::widget::*;
use lipos::widgets::{CodeStyle, Markdown, MarkdownSource, ScrollArea, SelectableArea, Timer};

/// The reply the demos render.
pub const TRANSCRIPT: &str = r#"## Parsing a config file

Here is the plan — **three steps**, each with a `Result`, and a [link to the docs](https://doc.rust-lang.org) ~~old link~~.

1. Read the file
2. Parse each line
   - skip comments
   - split at `=`
3. Collect the pairs

- [x] tests for empty lines
- [ ] tests for unicode keys: tiếng Việt, Ελληνικά

> **Note:** a key may appear twice; the *last* one wins.

| Key | Type | Default |
|:----|:----:|--------:|
| `width` | integer | 1280 |
| `title` | string | "Lipos" |
| `dark_mode_follows_the_system_setting` | bool | true |

```rust
fn parse(text: &str) -> Vec<(String, String)> {
    let mut pairs = Vec::new();
    for line in text.lines() {
        if let Some((k, v)) = line.split_once('=') { pairs.push((k.trim().into(), v.trim().into())); } // a long line scrolls sideways
    }
    pairs
}
```

![a gradient](gradient)

---

That's all.
"#;

const KEYWORDS: &[&str] = &[
    "fn", "let", "mut", "for", "in", "if", "else", "match", "return", "pub", "use", "struct",
    "impl", "Some", "None",
];

/// Colours Rust keywords, string literals and `//` comments.
pub fn highlight_rust(lang: &str, code: &str) -> Vec<(Range<usize>, CodeStyle)> {
    let mut out = Vec::new();
    if lang != "rust" {
        return out;
    }
    let style = |r, g, b| CodeStyle {
        color: Some(Color::rgb(r, g, b)),
        ..CodeStyle::default()
    };
    let bytes = code.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        if code[i..].starts_with("//") {
            let end = code[i..].find('\n').map_or(code.len(), |n| i + n);
            out.push((i..end, style(110, 120, 130)));
            i = end;
        } else if c == b'"' || c == b'\'' {
            let end = code[i + 1..]
                .find(c as char)
                .map_or(code.len(), |n| i + n + 2);
            out.push((i..end, style(40, 140, 60)));
            i = end;
        } else if c.is_ascii_alphabetic() {
            let end = code[i..]
                .find(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
                .map_or(code.len(), |n| i + n);
            if KEYWORDS.contains(&&code[i..end]) {
                out.push((
                    i..end,
                    CodeStyle {
                        bold: true,
                        ..style(170, 50, 160)
                    },
                ));
            }
            i = end;
        } else {
            i += code[i..].chars().next().map_or(1, char::len_utf8);
        }
    }
    out
}

/// A 240×60 blue-to-orange gradient for the `gradient` image source.
pub fn gradient() -> Option<Bitmap> {
    let (w, h) = (240u32, 60u32);
    let mut px = Vec::with_capacity((w * h * 4) as usize);
    for _ in 0..h {
        for x in 0..w {
            let t = x as f32 / (w - 1) as f32;
            let lerp = |a: f32, b: f32| (a + (b - a) * t) as u8;
            px.extend_from_slice(&[
                lerp(230.0, 40.0),
                lerp(120.0, 150.0),
                lerp(40.0, 240.0),
                255,
            ]);
        }
    }
    Bitmap::from_bgra(w, h, px)
}

fn markdown(md: Markdown) -> Markdown {
    md.highlighter(highlight_rust)
        .image_resolver(|src| Value::constant(if src == "gradient" { gradient() } else { None }))
        .on_code_copy(|code| println!("copied {} bytes", code.len()))
        .on_link(|url| println!("link: {url}"))
}

/// The whole reply in a scroll area; drag, double or triple click selects,
/// Ctrl+C copies.
pub fn chat_transcript() -> impl IntoNode {
    ScrollArea::new(SelectableArea::new(markdown(Markdown::new(TRANSCRIPT))))
}

/// The reply arriving a few bytes every 16 ms, then starting over.
pub fn markdown_stream() -> impl IntoNode {
    let source = MarkdownSource::new("");
    let at = std::rc::Rc::new(std::cell::Cell::new(0usize));
    let feed = source.clone();
    let tick = Timer::new(16).on_triggered(move || {
        let start = at.get();
        if start >= TRANSCRIPT.len() {
            feed.set("");
            at.set(0);
            return;
        }
        let mut end = (start + 6).min(TRANSCRIPT.len());
        while !TRANSCRIPT.is_char_boundary(end) {
            end += 1;
        }
        feed.append(&TRANSCRIPT[start..end]);
        at.set(end);
    });
    lipos::column![
        tick,
        ScrollArea::new(markdown(Markdown::from_source(&source)))
    ]
}
