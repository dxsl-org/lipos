// SPDX-License-Identifier: MIT OR Apache-2.0
//! Shortcuts, clipboard, `open_url`, cursors and `When`.

use lipos::prelude::*;
use lipos::shortcuts::KeyCombo;

use crate::showcase::{note, sample, section};

pub fn sections() -> impl IntoNode {
    lipos::column![shortcuts(), clipboard(), open_url(), cursors(), when()].gap(24.0)
}

fn shortcuts() -> impl IntoNode {
    let parsed = |text: &str| match KeyCombo::parse(text) {
        Some(c) => format!("{text} → {c:?}"),
        None => format!("{text} → None (not a combo)"),
    };
    section(
        "Shortcuts",
        "lipos::shortcuts: a window's Shortcuts (App::shortcuts().add(KeyCombo, action)) run before the focused widget; MenuItem::shortcut registers through the MenuBar (see Menus & overlays).",
        lipos::column![
            sample("ShortcutArea::new(child).shortcut(..)", page_keys()),
            sample("KeyCombo::parse(\"Ctrl+S\")", Text::new(parsed("Ctrl+S"))),
            sample("Cmd = logo on macOS, Ctrl elsewhere", Text::new(parsed("Cmd+Shift+K"))),
            sample("Named keys", Text::new(parsed("Shift+F5"))),
            sample("Rejected", Text::new(parsed("Ctrl+Nope"))),
            note("ShortcutPolicy::Always runs even while typing; UnlessTextFocused (the default for keys without Ctrl/Alt/logo) leaves them to the text field. add_when(combo, when, action) applies only while when is true."),
        ]
        .gap(8.0),
    )
}

/// This page's own keys: bound while the page is shown, gone when another
/// page is picked.
fn page_keys() -> impl IntoNode {
    let count = Signal::new(0u32);
    let bump = |by: i32| {
        let count = count.clone();
        move || count.update(|n| *n = n.saturating_add_signed(by))
    };
    ShortcutArea::new(Text::new(count.map(|n| {
        format!("Ctrl+Shift+Up / Down on this page: {n} (Ctrl+Shift+R resets)")
    })))
    .shortcut(KeyCombo::parse("Ctrl+Shift+Up").unwrap(), bump(1))
    .shortcut(KeyCombo::parse("Ctrl+Shift+Down").unwrap(), bump(-1))
    .shortcut(KeyCombo::parse("Ctrl+Shift+R").unwrap(), {
        let count = count.clone();
        move || count.set(0)
    })
}

/// A 64 × 64 BGRA gradient to copy as an image.
fn gradient() -> Option<Bitmap> {
    let mut px = Vec::with_capacity(64 * 64 * 4);
    for y in 0..64u8 {
        for x in 0..64u8 {
            px.extend_from_slice(&[x * 4, 128, y * 4, 255]);
        }
    }
    Bitmap::from_bgra(64, 64, px)
}

fn clipboard() -> impl IntoNode {
    let text = Signal::new(String::from("Xin chào, Lipos!"));
    let status = Signal::new(String::from("—"));
    let image = Signal::new(None::<Bitmap>);
    let copy = Button::new("Copy text").on_clicked_cx({
        let (text, status) = (text.clone(), status.clone());
        move |cx, _| {
            cx.platform().set_clipboard_text(&text.get());
            status.set(String::from("Text copied."));
        }
    });
    let paste = Button::new("Paste text").on_clicked_cx({
        let (text, status) = (text.clone(), status.clone());
        move |cx, _| match cx.platform().clipboard_text() {
            Some(t) => text.set(t),
            None => status.set(String::from("The clipboard holds no text.")),
        }
    });
    let copy_image = Button::new("Copy image").on_clicked_cx({
        let status = status.clone();
        move |cx, _| {
            if let Some(b) = gradient() {
                cx.platform().set_clipboard_image(&b);
                status.set(String::from("64 × 64 gradient copied."));
            }
        }
    });
    let paste_image = Button::new("Paste image").on_clicked_cx({
        let (image, status) = (image.clone(), status.clone());
        move |cx, _| match cx.platform().clipboard_image() {
            Some(b) => {
                status.set(format!("Pasted a {} × {} image.", b.width(), b.height()));
                image.set(Some(b));
            }
            None => status.set(String::from("The clipboard holds no image.")),
        }
    });
    section(
        "Clipboard",
        "Through EventCx::platform() in an event handler: clipboard_text / set_clipboard_text and clipboard_image / set_clipboard_image (Bitmap).",
        lipos::column![
            sample("Text", TextEdit::new(text)),
            sample("set_clipboard_text / clipboard_text", lipos::row![copy, paste].gap(8.0).align_items(AlignItems::Center)),
            sample("set_clipboard_image / clipboard_image", lipos::row![copy_image, paste_image].gap(8.0).align_items(AlignItems::Center)),
            sample("Result", Text::new(status)),
            sample("Pasted image", Image::new(image)),
        ]
        .gap(8.0),
    )
}

fn open_url() -> impl IntoNode {
    let result = Signal::new(String::from("—"));
    let open = Button::new("Open github.com").on_clicked_cx({
        let result = result.clone();
        move |cx, _| {
            let asked = cx.platform().open_url("https://github.com/");
            result.set(String::from(if asked {
                "The browser was asked."
            } else {
                "No handler (headless or unsupported)."
            }));
        }
    });
    section(
        "open_url",
        "Platform::open_url hands an http, https or mailto URL to the system's handler (never file:); true if one was asked.",
        lipos::column![sample("platform().open_url(\"https://…\")", open), sample("Result", Text::new(result))].gap(8.0),
    )
}

fn cursors() -> impl IntoNode {
    let cursor = |name: &str, icon: CursorIcon| {
        TouchArea::new(Card::new(Text::new(String::from(name))).padding(8.0)).mouse_cursor(icon)
    };
    section(
        "Cursor icons",
        "TouchArea::mouse_cursor (or EventCx::set_cursor on MouseMove) shows a CursorIcon while the pointer is over it; hover each.",
        FlexBox::row()
            .gap(8.0)
            .wrap(FlexWrap::Wrap)
            .child(cursor("Default", CursorIcon::Default))
            .child(cursor("Pointer", CursorIcon::Pointer))
            .child(cursor("Text", CursorIcon::Text))
            .child(cursor("Move", CursorIcon::Move))
            .child(cursor("NotAllowed", CursorIcon::NotAllowed))
            .child(cursor("ResizeHorizontal", CursorIcon::ResizeHorizontal))
            .child(cursor("ResizeVertical", CursorIcon::ResizeVertical))
            .child(cursor("ResizeNwse", CursorIcon::ResizeNwse))
            .child(cursor("ResizeNesw", CursorIcon::ResizeNesw)),
    )
}

fn when() -> impl IntoNode {
    let shown = Signal::new(true);
    let advanced = Signal::new(false);
    section(
        "When",
        "Conditional content from a Signal<bool>: then while true, otherwise (or nothing, collapsing its slot and gap) while false.",
        lipos::column![
            sample("Condition", Switch::new(shown.clone()).label("Show details")),
            sample("When::new(cond, then)", When::new(shown, Text::new("Chi tiết: 3 tệp, 1,2 MB."))),
            sample("Condition", Switch::new(advanced.clone()).label("Advanced")),
            sample(
                ".otherwise(node)",
                When::new(advanced, Text::new("Advanced options: proxy, cache, logs."))
                    .otherwise(Text::new("Basic mode."))
            ),
        ]
        .gap(8.0),
    )
}
