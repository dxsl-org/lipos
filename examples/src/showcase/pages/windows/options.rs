// SPDX-License-Identifier: MIT OR Apache-2.0
//! Every `lipos_winit::Window` builder option and presenter backend, each in
//! a window of its own.

use lipos::prelude::*;
use lipos_winit::{Backend, Window};

use super::{apps, opens};
use crate::showcase::{sample, Env};

/// A sample whose button opens the window `make` builds, saying `about`.
fn window(env: &Env, call: &str, make: fn() -> Window, about: &'static str) -> impl IntoNode {
    let body = opens(env, "Open", move |o| {
        o.open_app(make(), move |r| {
            apps::closable(r, |close| apps::info(about.into(), close), |_| {})
        });
    });
    sample(call, body)
}

pub fn options(env: &Env) -> impl IntoNode {
    lipos::column![
        window(
            env,
            ".min_size((320, 200)).max_size((640, 400))",
            || {
                Window::new("min & max size", (400, 260))
                    .min_size((320, 200))
                    .max_size((640, 400))
            },
            "Resize me: I stop at 320×200 and at 640×400."
        ),
        window(
            env,
            ".resizable(false)",
            || { Window::new("Fixed size", (360, 180)).resizable(false) },
            "The user cannot resize this window."
        ),
        window(
            env,
            ".centered(true)",
            || { Window::new("Centred", (360, 180)).centered(true) },
            "Centred on its monitor after its first frame (not on Wayland)."
        ),
        window(
            env,
            ".position((80, 80))",
            || { Window::new("Placed", (360, 180)).position((80, 80)) },
            "Outer top-left corner at (80, 80) physical pixels (not on Wayland)."
        ),
        window(
            env,
            ".maximized(true)",
            || { Window::new("Maximised", (360, 180)).maximized(true) },
            "Opened maximised."
        ),
        window(
            env,
            ".decorations(false).shadow(false)",
            || {
                Window::new("No frame, no shadow", (360, 180))
                    .decorations(false)
                    .shadow(false)
            },
            "No system frame and no system shadow (Windows); close with the button."
        ),
        window(
            env,
            ".transparent_titlebar(true)",
            || { Window::new("Transparent title bar", (360, 180)).transparent_titlebar(true) },
            "macOS: content runs under a transparent title bar; elsewhere nothing changes."
        ),
        sample(
            ".system_font(false) with opener.open",
            opens(env, "Open", |o| {
                o.host.open(
                    Window::new("Bundled Inter", (360, 140)).system_font(false),
                    || Text::new("opener.open(..) draws with Inter instead of the OS UI font; such windows keep the default design."),
                );
            })
        ),
    ]
    .gap(8.0)
}

pub fn backends(env: &Env) -> impl IntoNode {
    let row = |b: Backend| {
        let about = match b {
            Backend::Cpu => "Backend::Cpu: frames copied through the CPU (softbuffer).",
            Backend::Gpu => "Backend::Gpu: a GPU texture (feature gpu; else falls back to the CPU and says why).",
            _ => "Backend::Auto: the CPU presenter for now. LIPOS_BACKEND=cpu|gpu overrides.",
        };
        let body = opens(env, "Open", move |o| {
            o.open_app(
                Window::new(format!("{b:?}"), (420, 160)).backend(b),
                move |r| apps::closable(r, |close| apps::info(about.into(), close), |_| {}),
            );
        });
        sample(&format!(".backend(Backend::{b:?})"), body)
    };
    lipos::column![row(Backend::Auto), row(Backend::Cpu), row(Backend::Gpu)].gap(8.0)
}
