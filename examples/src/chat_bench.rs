// SPDX-License-Identifier: MIT OR Apache-2.0
//! A text-heavy chat for paint benchmarks (`frame_bench`): a `MessageList` of
//! Markdown replies with code, lists, tables, links, Vietnamese and emoji,
//! the scene a GPU canvas would have to beat the CPU on.

use lipos::prelude::widget::*;
use lipos::widgets::{KeyedProvider, Markdown, MessageList, MessageListHandle, ScrollAlign};

/// How many messages the chat holds: far more than a 4K window shows.
pub const CHAT_MESSAGES: usize = 200;

const PARAGRAPHS: &[&str] = &[
    "Đây là câu trả lời dài bằng tiếng Việt, có dấu đầy đủ: “Hôm nay trời đẹp, chúng ta cùng kiểm tra bộ phân tích cấu hình.” 🙂",
    "The parser reads the file line by line, skips comments, splits each line at `=` and keeps the **last** value of a key — see [the docs](https://doc.rust-lang.org).",
    "Kết quả: 3 lỗi được sửa ✅, 1 cảnh báo còn lại ⚠️, thời gian chạy giảm từ 120 ms xuống 45 ms 🚀.",
];

const CODE: &str = "```rust\nfn parse(text: &str) -> Vec<(String, String)> {\n    let mut pairs = Vec::new();\n    for line in text.lines() {\n        if let Some((k, v)) = line.split_once('=') {\n            pairs.push((k.trim().into(), v.trim().into()));\n        }\n    }\n    pairs\n}\n```\n";

const TABLE: &str =
    "| Khóa | Kiểu | Mặc định |\n|:--|:--:|--:|\n| `width` | integer | 1280 |\n| `tiêu_đề` | string | \"Lipos\" |\n";

/// Message `i`: a mix of paragraphs, a list, and every third one code or a
/// table, so rows differ in height as in a real conversation.
pub fn chat_message(i: usize) -> String {
    let mut text = format!("**Tin nhắn {i}** · trợ lý\n\n");
    for p in 0..1 + i % 3 {
        text.push_str(PARAGRAPHS[(i + p) % PARAGRAPHS.len()]);
        text.push_str("\n\n");
    }
    text.push_str("- bước một: đọc tệp\n- bước hai: tách từng dòng\n  - bỏ qua chú thích 💬\n- [x] kiểm thử dòng trống\n\n");
    match i % 3 {
        0 => text.push_str(CODE),
        1 => text.push_str(TABLE),
        _ => text.push_str("> **Ghi chú:** khóa trùng thì giá trị *cuối cùng* thắng.\n"),
    }
    text
}

struct Chat;

impl KeyedProvider for Chat {
    fn len(&self) -> usize {
        CHAT_MESSAGES
    }
    fn key(&self, index: usize) -> u64 {
        index as u64
    }
    fn build(&self, index: usize) -> Box<dyn Node> {
        Box::new(Markdown::new(chat_message(index)).highlighter(crate::highlight_rust))
    }
    fn estimate(&self, _index: usize) -> f32 {
        260.0
    }
}

/// The chat scrolled to its first message, and the handle that moves it.
pub fn chat_scene() -> (MessageList, MessageListHandle) {
    let list = MessageList::new(Chat);
    let handle = list.handle();
    handle.scroll_to_key(0, ScrollAlign::Start);
    (list, handle)
}
