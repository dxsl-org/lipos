// SPDX-License-Identifier: MIT OR Apache-2.0
//! The apps the page's buttons open in windows of their own.

use lipos::platform::WindowState;
use lipos::prelude::*;
use lipos::widgets::{DragRegion, ResizeBorder, TitleBarButtons};
use lipos_winit::dialog::FileDialog;

/// An `App` showing `ui`, which gets the `Callback` closing its window;
/// `setup` then runs with the app (channels, platform, window state).
pub fn closable<N: IntoNode>(
    renderer: Box<dyn lipos::render::Renderer>,
    ui: impl FnOnce(Callback<()>) -> N,
    setup: impl FnOnce(&mut App),
) -> App {
    let close: Callback<()> = Callback::new();
    let mut app = App::with_fonts(ui(close.clone()), renderer, lipos_winit::system_fonts());
    app.set_font_size(14.0);
    let handle = app.close_handle();
    close.set(move |()| handle.close());
    setup(&mut app);
    app
}

pub fn close_button(close: Callback<()>) -> Button {
    Button::new("Close").on_clicked(move || close.call(()))
}

/// A window saying what it shows, with a Close button.
pub fn info(text: String, close: Callback<()>) -> impl IntoNode {
    lipos::column![
        Text::new(text).wrap(TextWrap::WordWrap),
        close_button(close)
    ]
    .padding(16.0)
    .gap(12.0)
}

/// A frameless window drawing a Fluent title bar `bar_height` tall
/// (`TitleBarButtons::HEIGHT` or `HEIGHT_TALL`): drag it by the title,
/// resize it by its edges.
pub fn frameless(bar_height: f32, close: Callback<()>) -> impl IntoNode {
    let title = FlexBox::row()
        .height(bar_height)
        .align_items(AlignItems::Center)
        .child(FlexBox::row().width(16.0))
        .child(Text::new("Cửa sổ tự vẽ — self-drawn frame").font_size(12.0));
    let bar_close = close.clone();
    let bar = FlexBox::row()
        .height(bar_height)
        .align_items(AlignItems::Stretch)
        .item(FlexItem::grow(DragRegion::new(title), 1.0))
        .child(
            TitleBarButtons::new()
                .height(bar_height)
                .on_close(move || bar_close.call(())),
        );
    let body = info(
        format!(
            "Window::decorations(false); DragRegion moves it, TitleBarButtons \
             (.height({bar_height})) minimise, maximise and close it, \
             ResizeBorder resizes it from its edges."
        ),
        close,
    );
    ResizeBorder::new(lipos::column![bar, body])
}

/// Minimise / maximise / restore through the platform; the state the
/// adapter reports shows live.
pub fn state(renderer: Box<dyn lipos::render::Renderer>) -> App {
    let shown = Signal::new(WindowState::Restored);
    let set: Callback<WindowState> = Callback::new();
    let ui = {
        let (shown, set) = (shown.clone(), set.clone());
        move |close| {
            let to = |label: &str, s: WindowState| {
                let set = set.clone();
                Button::new(String::from(label)).on_clicked(move || set.call(s))
            };
            lipos::column![
                Text::new(shown.map(|s| format!("App::window_state(): {s:?}"))),
                to("Minimise", WindowState::Minimized),
                to("Maximise", WindowState::Maximized),
                to("Restore", WindowState::Restored),
                close_button(close),
            ]
            .padding(16.0)
            .gap(8.0)
        }
    };
    closable(renderer, ui, move |app| {
        shown.bind(&app.window_state());
        let platform = app.platform();
        set.set(move |s| platform.set_window_state(s));
    })
}

/// File dialogs on their own threads, the answer shown when it arrives.
pub fn dialogs(renderer: Box<dyn lipos::render::Renderer>) -> App {
    let result = Signal::new(String::from("Nothing picked yet."));
    let open: Callback<()> = Callback::new();
    let many: Callback<()> = Callback::new();
    let folder: Callback<()> = Callback::new();
    let save: Callback<()> = Callback::new();
    let ui = {
        let (result, open, many, folder, save) = (
            result.clone(),
            open.clone(),
            many.clone(),
            folder.clone(),
            save.clone(),
        );
        move |close| {
            let ask = |label: &str, c: Callback<()>| {
                Button::new(String::from(label)).on_clicked(move || c.call(()))
            };
            lipos::column![
                ask("open_file (Images filter)…", open),
                ask("open_files…", many),
                ask("pick_folder…", folder),
                ask("save_file (bao-cao.txt)…", save),
                Text::new(result).wrap(TextWrap::WordWrap),
                close_button(close),
            ]
            .padding(16.0)
            .gap(8.0)
        }
    };
    closable(renderer, ui, move |app| {
        let one = {
            let result = result.clone();
            app.channel(move |p: Option<String>| {
                result.set(p.unwrap_or_else(|| String::from("Cancelled.")));
            })
        };
        let all = app.channel(move |ps: Vec<String>| {
            result.set(match ps.len() {
                0 => String::from("Cancelled."),
                n => format!("{n} files: {}", ps.join(", ")),
            });
        });
        let to = one.clone();
        open.set(move |()| {
            FileDialog::new()
                .title("Chọn ảnh — pick an image")
                .filter("Images", &["png", "jpg", "webp"])
                .open_file(to.clone());
        });
        many.set(move |()| {
            FileDialog::new()
                .title("Pick files")
                .open_files(all.clone())
        });
        let to = one.clone();
        folder.set(move |()| FileDialog::new().pick_folder(to.clone()));
        save.set(move |()| {
            FileDialog::new()
                .file_name("bao-cao.txt")
                .filter("Text", &["txt"])
                .save_file(one.clone());
        });
    })
}
