// SPDX-License-Identifier: MIT OR Apache-2.0
//! A plugin's UI in a sandboxed webview, opened from a Lipos window: the
//! page says `ready`, the app posts `ping`, the page echoes it back.
//! `cargo run -p lipos-webview --example skill_ui`
//!
//! `--smoke N` opens and closes the webview N times unattended, printing
//! `skill_ui: echo ok` each time, then `skill_ui: cycles done`; with
//! `--linger S` it then waits S seconds (with no webview open) before
//! exiting, so a test can count the webview processes left behind.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use lipos::prelude::*;
use lipos_webview::{WebviewHandle, WebviewWindow};
use lipos_winit::{Host, WindowOpener};

const PAGE: &str = r#"<!doctype html><meta charset="utf-8"><title>Skill</title>
<body style="font: 16px sans-serif"><p>A skill's UI, sandboxed.</p><script>
window.addEventListener('message', e => window.ipc.postMessage('echo:' + e.data));
window.ipc.postMessage('ready');
</script>"#;

/// The open/close cycles: the page, the cycles left, and what to tell.
struct Cycles {
    opener: WindowOpener,
    page: RefCell<Option<WebviewHandle>>,
    left: Cell<u32>,
    status: Signal<String>,
    done: Signal<bool>,
    /// Unattended: close after each echo and open again.
    smoke: bool,
}

impl Cycles {
    /// Open the skill's page; its messages drive the next steps.
    fn open(self: &Rc<Self>) {
        let me = Rc::clone(self);
        let page = WebviewWindow::builder()
            .title("Skill")
            .size(480, 320)
            .html(PAGE)
            .on_message(move |text| me.message(&text))
            .open(&self.opener);
        *self.page.borrow_mut() = Some(page);
        self.status.set(String::from("Skill open"));
    }

    /// A webview that could not be made: say why (a smoke run fails).
    fn check(&self) {
        let error = self.page.borrow().as_ref().and_then(|p| p.error());
        if let Some(error) = error {
            eprintln!("skill_ui: webview unavailable: {error}");
            std::process::exit(2);
        }
    }

    fn message(self: &Rc<Self>, text: &str) {
        let page = self.page.borrow().clone();
        match (text, page) {
            ("ready", Some(page)) => page.post("ping"),
            ("echo:ping", Some(_)) if !self.smoke => println!("skill_ui: echo ok"),
            ("echo:ping", Some(page)) => {
                println!("skill_ui: echo ok");
                page.close();
                self.page.borrow_mut().take();
                self.status.set(String::from("Skill closed"));
                let left = self.left.get().saturating_sub(1);
                self.left.set(left);
                if left > 0 {
                    self.open();
                } else {
                    println!("skill_ui: cycles done");
                    self.done.set(true);
                }
            }
            _ => {}
        }
    }
}

fn arg(name: &str) -> Option<u32> {
    let args: Vec<String> = std::env::args().collect();
    let at = args.iter().position(|a| a == name)?;
    args.get(at + 1)?.parse().ok()
}

fn main() -> Result<(), lipos_winit::Error> {
    let (smoke, linger) = (arg("--smoke"), arg("--linger").unwrap_or(0));
    let host = Host::new();
    let opener = host.opener();
    let cycles = Rc::new(Cycles {
        opener: opener.clone(),
        page: RefCell::new(None),
        left: Cell::new(smoke.unwrap_or(1)),
        status: Signal::new(String::from("No skill open")),
        done: Signal::new(false),
        smoke: smoke.is_some(),
    });
    if smoke.is_some() {
        cycles.open();
    }
    let window = lipos_winit::Window::new("Lipos: skills", (360, 160));
    host.opener().open(window, move || {
        let open = Rc::clone(&cycles);
        let finish = opener;
        lipos::column![
            Text::new(&cycles.status),
            Button::new("&Open skill").on_clicked(move || open.open()),
            // After the last cycle: linger, then exit.
            Timer::new(linger.max(1) as i32 * 1000)
                .repeat(false)
                .running(cycles.done.map(move |d| *d && smoke.is_some()))
                .on_triggered(move || finish.exit()),
            // A webview that could not be made ends a smoke run.
            Timer::new(500).running(smoke.is_some()).on_triggered({
                let cycles = Rc::clone(&cycles);
                move || cycles.check()
            }),
            // A smoke run that never finishes fails.
            Timer::new(90_000)
                .repeat(false)
                .running(smoke.is_some())
                .on_triggered(move || {
                    eprintln!("skill_ui: timed out");
                    std::process::exit(1);
                }),
        ]
        .padding(16.0)
        .gap(10.0)
    });
    host.run()
}
