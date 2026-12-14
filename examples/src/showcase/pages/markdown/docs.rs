// SPDX-License-Identifier: MIT OR Apache-2.0
//! Markdown sources for each GFM feature shown on the Markdown page.

/// (caption, source) pairs, one per block type.
pub const GFM: &[(&str, &str)] = &[
    (
        "Headings # … ######",
        "# Tiêu đề 1\n## Heading 2\n### Heading 3\n#### Heading 4\n##### Heading 5\n###### Heading 6",
    ),
    (
        "Emphasis, code, ~~strike~~",
        "Văn bản *nghiêng*, **đậm**, ***cả hai***, `inline code`, ~~gạch ngang~~ and a hard  \nline break.",
    ),
    (
        "Links (autolink too)",
        "[Lipos docs](https://example.com/lipos) · <https://example.com> · https://www.rust-lang.org",
    ),
    (
        "Ordered, nested and bullet lists",
        "1. Mở tệp / open the file\n2. Parse each line\n   - skip comments\n   - split at `=`\n3. Done\n\n* bullet\n* another",
    ),
    (
        "Task lists - [x]",
        "- [x] Viết trang Text\n- [x] Write the Markdown page\n- [ ] Ship it",
    ),
    (
        "Tables with column alignment",
        "| Left | Center | Right |\n|:-----|:------:|------:|\n| Hà Nội | 8.4 M | 3 359 km² |\n| `width` | integer | 1280 |",
    ),
    (
        "Block quotes, nested",
        "> **Lưu ý:** the last key wins.\n>\n> > Nested quote with *emphasis*.",
    ),
    (
        "Fenced code, language rust",
        "```rust\nfn main() {\n    let greeting = \"Xin chào\"; // a comment\n    println!(\"{greeting}\");\n}\n```",
    ),
    (
        "Fence without language, indented code",
        "```\nplain fenced block\n```\n\n    indented code block",
    ),
    ("Images ![alt](src)", "![a gradient](gradient)\n\n![missing image](nowhere.png)"),
    ("Thematic break ---", "Above the rule\n\n---\n\nBelow the rule"),
    (
        "HTML blocks",
        "<div align=\"center\">\n  <b>raw HTML</b> is shown as written\n</div>",
    ),
    (
        "Footnotes [^label] and [^label]: note",
        "Phở is a Vietnamese soup[^pho] with a long history[^History].\n\n\
         [^pho]: Usually beef (*phở bò*) or chicken (*phở gà*).\n\n\
         \x20   A second paragraph stays in the note.\n\
         [^history]: Labels match ignoring case.\n\
         [^unused]: Never cited, so not shown.",
    ),
];
