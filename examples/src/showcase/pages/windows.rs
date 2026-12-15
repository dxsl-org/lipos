// SPDX-License-Identifier: MIT OR Apache-2.0
//! Windows: more windows on the same host (each with its own App), a
//! self-drawn frame, every `lipos_winit::Window` option, the presenter
//! backend, the window's state, native file dialogs and message boxes, and
//! the live window backdrop. Windows open only when a button is clicked.

mod apps;
mod messages;
mod options;

use lipos::node::Node;
use lipos::prelude::*;
use lipos::render::Renderer;
use lipos::theme::{Design, SystemPalette};
use lipos::widgets::TitleBarButtons;
use lipos_winit::{Window, WindowOpener};

use crate::showcase::{note, sample, section, Env};

/// The host's opener; the Apps it opens take the showcase's design and
/// follow its Dark switch.
struct Opener {
    host: WindowOpener,
    design: Option<&'static dyn Design>,
    dark: Option<Signal<bool>>,
}

impl Opener {
    fn open_app(&self, window: Window, make: impl FnOnce(Box<dyn Renderer>) -> App + 'static) {
        self.open_in(self.design, window, make);
    }

    /// [`open_app`](Self::open_app) in `design` rather than the showcase's.
    fn open_in(
        &self,
        design: Option<&'static dyn Design>,
        window: Window,
        make: impl FnOnce(Box<dyn Renderer>) -> App + 'static,
    ) {
        let dark = self.dark.clone();
        self.host.open_app(window, move |r| {
            let mut app = make(r);
            if let Some(d) = design {
                app.set_design(d);
            }
            if let Some(dark) = dark {
                app.follow_palette(dark.map(|d| {
                    if *d {
                        SystemPalette::Dark
                    } else {
                        SystemPalette::Light
                    }
                }));
            }
            app
        });
    }
}

/// A button running `open` with the host's opener; headless, a note instead.
fn opens(env: &Env, label: &str, open: impl Fn(&Opener) + 'static) -> Box<dyn Node> {
    match env.opener.clone() {
        Some(host) => {
            let opener = Opener {
                host,
                design: env.design,
                dark: env.dark.clone(),
            };
            Button::new(String::from(label))
                .on_clicked(move || open(&opener))
                .into_node()
        }
        None => note("No desktop host here (headless): windows cannot open.").into_node(),
    }
}

fn second_windows(env: &Env) -> impl IntoNode {
    let opened = Signal::new(0u32);
    let count = opened.clone();
    let open = opens(env, "Open another window", move |o| {
        count.update(|n| *n += 1);
        let n = count.value();
        o.open_app(
            Window::new(format!("Cửa sổ {n}"), (360, 180)),
            move |r| {
                let text = format!("Window {n}: its own App, its own tree and state.");
                apps::closable(r, move |close| apps::info(text, close), |_| {})
            },
        );
    });
    lipos::column![
        sample("opener.open_app(Window::new(..), make)", open),
        Text::new(opened.map(|n| format!("Opened so far: {n}"))),
    ]
    .gap(8.0)
}

fn frameless(env: &Env) -> impl IntoNode {
    let bar = |height: f32| {
        move |o: &Opener| {
            o.open_app(
                Window::new("Frameless", (480, 260)).decorations(false),
                move |r| apps::closable(r, move |close| apps::frameless(height, close), |_| {}),
            );
        }
    };
    lipos::column![
        sample(
            "TitleBarButtons::HEIGHT",
            opens(env, "Open (32 px title bar)", bar(TitleBarButtons::HEIGHT))
        ),
        sample(
            "TitleBarButtons::HEIGHT_TALL",
            opens(
                env,
                "Open (48 px title bar)",
                bar(TitleBarButtons::HEIGHT_TALL)
            )
        ),
    ]
    .gap(8.0)
}

/// The page.
pub fn page(env: &Env) -> Box<dyn Node> {
    lipos::column![
        section(
            "More windows",
            "One Host runs many windows; each opened window gets its own App and closes on its own.",
            second_windows(env)
        ),
        section(
            "Self-drawn title bar",
            "Window::decorations(false) with DragRegion, TitleBarButtons (.height()) and ResizeBorder: a Fluent frame on any OS.",
            frameless(env)
        ),
        section(
            "Window options",
            "Each lipos_winit::Window builder option in a window of its own.",
            options::options(env)
        ),
        section(
            "Presenter backend",
            "How frames reach the screen: Window::backend(..).",
            options::backends(env)
        ),
        section(
            "Window state",
            "Platform::set_window_state minimises, maximises and restores; App::window_state() reports it.",
            sample(
                "platform.set_window_state(..)",
                opens(env, "Open", |o| {
                    o.open_app(Window::new("Window state", (360, 240)), apps::state);
                })
            )
        ),
        section(
            "File dialogs",
            "lipos_winit::dialog::FileDialog: native, on a thread of its own, answering through App::channel.",
            sample(
                "FileDialog::new().open_file / open_files / pick_folder / save_file",
                opens(env, "Open", |o| {
                    o.open_app(Window::new("File dialogs", (480, 320)), apps::dialogs);
                })
            )
        ),
        section(
            "Message boxes",
            "lipos_winit::dialog::MessageDialog: the system's message box (MessageBox, a macOS system alert, zenity), answering through App::channel.",
            sample(
                "MessageDialog::new().level(..).buttons(..).show(to)",
                opens(env, "Open", |o| {
                    o.open_app(Window::new("Message boxes", (420, 340)), messages::messages);
                })
            )
        ),
        section(
            "Window backdrop",
            "Theme::window_backdrop(): Fluent asks for Mica. On Windows 11 the system draws it wherever the frame still shows the window fill (Backdrop::solid); elsewhere, and with the GPU presenter, that solid colour stays.",
            sample(
                "Backdrop::Mica (the Fluent design)",
                opens(env, "Open a Mica window", |o| {
                    let text = String::from(
                        "Fluent's window fill lets Mica show through: the desktop \
                         wallpaper, blurred and tinted. Buttons stay opaque.",
                    );
                    o.open_in(Some(&lipos_designs::FLUENT), Window::new("Mica", (420, 220)), |r| {
                        apps::closable(r, move |close| apps::info(text, close), |_| {})
                    });
                })
            )
        ),
    ]
    .gap(24.0)
    .into_node()
}
