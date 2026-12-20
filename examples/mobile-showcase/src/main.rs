// SPDX-License-Identifier: MIT OR Apache-2.0
//! Desktop preview runner for `lipos-mobile-showcase` (390×844 portrait).

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn main() -> Result<(), lipos_winit::Error> {
    use std::cell::Cell;

    use lipos::prelude::*;

    let auto_close: Option<i32> = std::env::var("LIPOS_SMOKE")
        .ok()
        .map(|v| v.parse().unwrap_or(1000));

    lipos_winit::Window::new("Lipos Mobile Showcase", (390, 844))
        .min_size((320, 568))
        .centered(true)
        .run_app(move |renderer| {
            let close: Callback<()> = Callback::new();
            let (root, handles) = lipos_mobile_showcase::build_showcase();
            let reported = Cell::new(false);
            let probe = Drawing::new(move |cx, _| {
                if !reported.replace(true) {
                    let (w, h) = (cx.canvas.width(), cx.canvas.height());
                    println!("smoke: painted {w}x{h} logical");
                }
            })
            .width(1.0)
            .height(1.0);
            let on_timer = close.clone();
            let wrapped = lipos::column![
                root,
                probe,
                Timer::new(auto_close.unwrap_or(1000))
                    .repeat(false)
                    .running(auto_close.is_some())
                    .on_triggered(move || {
                        println!("smoke: closing");
                        on_timer.call(());
                    }),
            ]
            .width(Length::Fill)
            .height(Length::Fill);

            let fonts = lipos_winit::system_fonts();
            let mut app = App::with_fonts(wrapped, renderer, fonts);
            app.follow_design(handles.design_value());
            app.follow_palette(handles.palette_value());
            let handle = app.close_handle();
            close.set(move |()| handle.close());
            app
        })
}

#[cfg(any(target_os = "android", target_os = "ios"))]
fn main() {}
