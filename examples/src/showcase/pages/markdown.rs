// SPDX-License-Identifier: MIT OR Apache-2.0
//! Markdown page: every GFM block, the hooks (highlighter, images, links,
//! code copy), font scale, live sources and streaming via `MarkdownSource`.

mod docs;

use std::cell::Cell;
use std::rc::Rc;

use lipos::node::Node;
use lipos::prelude::*;

use crate::showcase::kit::{note, sample, section};
use crate::showcase::Env;
use crate::{gradient, highlight_rust, TRANSCRIPT};

fn s(text: &str) -> String {
    String::from(text)
}

fn images(src: &str) -> Value<Option<Bitmap>> {
    Value::constant(if src == "gradient" { gradient() } else { None })
}

/// The page.
pub fn page(_env: &Env) -> Box<dyn Node> {
    lipos::column![gfm(), hooks(), scale(), stream()]
        .gap(24.0)
        .into_node()
}

fn gfm() -> impl IntoNode {
    let mut col = lipos::column![].gap(12.0);
    for (label, src) in docs::GFM {
        col = col.child(sample(
            label,
            Markdown::new(*src)
                .highlighter(highlight_rust)
                .image_resolver(images),
        ));
    }
    section(
        "GitHub-flavoured Markdown",
        "Markdown::new(source) renders every GFM block; the design draws it.",
        col,
    )
}

fn hooks() -> impl IntoNode {
    let event = Signal::new(s("Click a link or a code block's copy button."));
    let (on_link, on_copy) = (event.clone(), event.clone());
    let code = "```rust\nfn parse(text: &str) -> Option<i32> {\n    // trims, then parses\n    text.trim().parse().ok()\n}\n```";
    section(
        "Hooks",
        "Highlighting, images, link clicks and code copying are app-supplied.",
        lipos::column![
            sample("no .highlighter", Markdown::new(code)),
            sample(
                ".highlighter(|lang, code| ranges of CodeStyle)",
                Markdown::new(code).highlighter(highlight_rust)
            ),
            sample(
                "no .image_resolver: alt box",
                Markdown::new("![a gradient](gradient)")
            ),
            sample(
                ".image_resolver(|src| Value<Option<Bitmap>>)",
                Markdown::new("![a gradient](gradient)").image_resolver(images)
            ),
            sample(
                ".on_link(|url| ..)",
                Markdown::new(
                    "Mở [trang chủ](https://example.com) or [docs](lipos://docs), \
                     or a footnote[^1].\n\n[^1]: Its number reports `#fn-1`, ↩ `#fnref-1`."
                )
                .on_link(move |url| on_link.set(format!("on_link: {url}")))
            ),
            sample(
                ".on_code_copy(|code| ..)",
                Markdown::new(code)
                    .highlighter(highlight_rust)
                    .on_code_copy(move |c| on_copy.set(format!("on_code_copy: {} bytes", c.len())))
            ),
            sample("last event", Text::new(event)),
            sample(
                "inside SelectableArea",
                SelectableArea::new(Markdown::new(
                    "Select **this** paragraph; Ctrl+C copies text, `CopiedText::source` holds the Markdown."
                ))
            ),
        ]
        .gap(12.0),
    )
}

fn scale() -> impl IntoNode {
    let factor = Signal::new(1.0f32);
    let (up, down) = (factor.clone(), factor.clone());
    let label = factor.map(|f| format!("font_scale = {f:.1}"));
    let source = Signal::new(s("**Live source:** 0 edits"));
    let edits = Rc::new(Cell::new(0u32));
    let src = source.clone();
    section(
        "Scale and live source",
        "font_scale and the source accept constants or signals.",
        lipos::column![
            sample(
                ".font_scale(signal)",
                lipos::row![
                    Button::new(s("A−"))
                        .on_clicked(move || down.update(|f| *f = (*f - 0.1).max(0.6))),
                    Button::new(s("A+"))
                        .on_clicked(move || up.update(|f| *f = (*f + 0.1).min(2.0))),
                    Text::new(label),
                ]
                .gap(8.0)
                .align_items(AlignItems::Center)
            ),
            Markdown::new("## Cỡ chữ\nBody text and *headings* scale together.").font_scale(factor),
            sample(
                "Markdown::new(signal)",
                lipos::row![
                    Button::new(s("Edit")).on_clicked(move || {
                        edits.set(edits.get() + 1);
                        src.set(format!(
                            "**Live source:** {} edits\n\n- item\n",
                            edits.get()
                        ));
                    }),
                    Markdown::new(source),
                ]
                .gap(8.0)
                .align_items(AlignItems::Center)
            ),
        ]
        .gap(12.0),
    )
}

fn stream() -> impl IntoNode {
    let source = MarkdownSource::new("");
    let running = Signal::new(false);
    let at = Rc::new(Cell::new(0usize));
    let (feed, run, pos) = (source.clone(), running.clone(), at.clone());
    let tick = Timer::new(16).running(&running).on_triggered(move || {
        let start = pos.get();
        if start >= TRANSCRIPT.len() {
            run.set(false);
            return;
        }
        let mut end = (start + 6).min(TRANSCRIPT.len());
        while !TRANSCRIPT.is_char_boundary(end) {
            end += 1;
        }
        feed.append(&TRANSCRIPT[start..end]);
        pos.set(end);
    });
    let (start, reset_src, stop) = (running.clone(), source.clone(), running.clone());
    let label = running.map(|r| s(if *r { "streaming…" } else { "idle" }));
    section(
        "Streaming",
        "MarkdownSource::append re-parses only the open tail; a Timer feeds a reply a few bytes at a time.",
        lipos::column![
            tick,
            sample(
                "Markdown::from_source(&src)",
                lipos::row![
                    Button::new(s("Stream reply")).on_clicked(move || {
                        if at.get() >= TRANSCRIPT.len() {
                            reset_src.set("");
                            at.set(0);
                        }
                        start.set(true);
                    }),
                    Button::new(s("Pause")).on_clicked(move || stop.set(false)),
                    Text::new(label),
                ]
                .gap(8.0)
.align_items(AlignItems::Center)
            ),
            note(".set(\"\") clears the source; .text(), .version(), .blocks() read it."),
            Markdown::from_source(&source)
                .highlighter(highlight_rust)
                .image_resolver(images),
        ]
        .gap(12.0),
    )
}
