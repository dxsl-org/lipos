// SPDX-License-Identifier: MIT OR Apache-2.0
//! The winit `ApplicationHandler` that drives one Lipos `App` in one window.
//!
//! Frame contract:
//! - input is buffered as Lipos events and `about_to_wait` asks for a redraw;
//! - `RedrawRequested` ticks the app and presents what it damaged; a redraw we
//!   did not ask for (the window system lost the contents) presents the whole
//!   frame;
//! - while the app has timers (animations, toasts) ticks continue every
//!   `FRAME`; otherwise the loop sleeps until the next input.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use lipos::event::{Event, Modifiers};
use lipos::layout::Point;
use lipos::render::BufferTarget;
use lipos::render::{Renderer, TargetRenderer};
use lipos::theme::SystemPalette;
use lipos::App;
use winit::application::ApplicationHandler;
use winit::event::{Ime, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoopProxy};
use winit::window::{Theme, Window, WindowAttributes, WindowId};

use crate::input;
use crate::platform::WinitPlatform;
use crate::present::Presenter;
use crate::Error;

/// Tick period while the app has running timers.
const FRAME: Duration = Duration::from_millis(16);

pub type MakeApp = dyn FnOnce(Box<dyn Renderer>, f32) -> App;

/// Follow a DPI change from `old` to `new`: the default text keeps its size
/// in logical pixels, whatever font and base size the app chose.
pub(crate) fn rescale(app: &mut App, old: f32, new: f32) {
    if old > 0.0 && new > 0.0 && old != new {
        app.set_font_size(app.font_size() * new / old);
    }
}

pub struct Handler {
    attributes: WindowAttributes,
    make: Option<Box<MakeApp>>,
    /// Wakes the loop when another thread sends the app a value.
    proxy: EventLoopProxy<()>,
    running: Option<Running>,
    pub error: Option<Error>,
}

struct Running {
    window: Rc<Window>,
    app: App,
    presenter: Presenter,
    pending: Vec<Event>,
    cursor: Point,
    mods: Modifiers,
    /// An input method is composing for us: typed text arrives as its commits.
    ime: bool,
    last_frame: Instant,
    /// The window's DPI scale the app's text is sized for.
    scale: f32,
    theme_serial: u32,
    /// We asked for the next `RedrawRequested` (input, resize, timers).
    requested: bool,
}

impl Handler {
    pub fn new(
        attributes: WindowAttributes,
        make: Box<MakeApp>,
        proxy: EventLoopProxy<()>,
    ) -> Self {
        Self {
            attributes,
            make: Some(make),
            proxy,
            running: None,
            error: None,
        }
    }

    fn start(&mut self, event_loop: &ActiveEventLoop) -> Result<(), Error> {
        let Some(make) = self.make.take() else {
            return Ok(());
        };
        let window = event_loop
            .create_window(self.attributes.clone())
            .map_err(|e| Error::Window(e.to_string()))?;
        let window = Rc::new(window);
        let back = Rc::new(RefCell::new(BufferTarget::new(1, 1)));
        let mut presenter = Presenter::new(window.clone(), back.clone())
            .map_err(|e| Error::Surface(e.to_string()))?;
        let size = window.inner_size();
        presenter.resize(size.width, size.height);
        let renderer = Box::new(TargetRenderer::from_shared(back));
        let mut running = Running {
            scale: window.scale_factor() as f32,
            app: make(renderer, window.scale_factor() as f32),
            window,
            presenter,
            pending: Vec::new(),
            cursor: Point::new(0.0, 0.0),
            mods: Modifiers::default(),
            ime: false,
            last_frame: Instant::now(),
            theme_serial: 0,
            requested: false,
        };
        running
            .app
            .set_platform(Box::new(WinitPlatform::new(running.window.clone())));
        let proxy = self.proxy.clone();
        running.app.set_waker(move || {
            let _ = proxy.send_event(());
        });
        running.set_theme(running.window.theme());
        running.redraw();
        self.running = Some(running);
        Ok(())
    }

    fn fail(&mut self, event_loop: &ActiveEventLoop, error: Error) {
        self.error = Some(error);
        event_loop.exit();
    }
}

impl Running {
    fn redraw(&mut self) {
        self.requested = true;
        self.window.request_redraw();
    }

    /// Linux reports no window theme (X11) or only an app-chosen one
    /// (Wayland), so it stays Light there.
    fn set_theme(&mut self, theme: Option<Theme>) {
        let palette = match theme {
            Some(Theme::Dark) => SystemPalette::Dark,
            _ => SystemPalette::Light,
        };
        self.theme_serial = self.theme_serial.wrapping_add(1);
        lipos::theme::set_system(palette, self.theme_serial);
    }

    fn frame(&mut self) -> Result<(), softbuffer::SoftBufferError> {
        let asked = std::mem::take(&mut self.requested);
        let now = Instant::now();
        let dt = now.duration_since(self.last_frame).as_millis();
        self.last_frame = now;
        let events = std::mem::take(&mut self.pending);
        let rendered = self
            .app
            .tick_with_dt(&events, u32::try_from(dt).unwrap_or(u32::MAX));
        self.window.pre_present_notify();
        if rendered {
            self.presenter.present()
        } else if !asked {
            self.presenter.present_all()
        } else {
            Ok(())
        }
    }
}

impl ApplicationHandler for Handler {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if let Err(error) = self.start(event_loop) {
            self.fail(event_loop, error);
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(run) = self.running.as_mut() else {
            return;
        };
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if run.presenter.resize(size.width, size.height) {
                    run.app.mark_dirty();
                    run.redraw();
                }
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                let new = scale_factor as f32;
                rescale(&mut run.app, run.scale, new);
                run.scale = new;
                run.redraw();
            }
            WindowEvent::ThemeChanged(theme) => {
                run.set_theme(Some(theme));
                run.redraw();
            }
            WindowEvent::ModifiersChanged(m) => run.mods = input::modifiers(m.state()),
            WindowEvent::CursorMoved { position, .. } => {
                run.cursor = Point::new(position.x as f32, position.y as f32);
                run.pending.push(Event::MouseMove { pos: run.cursor });
            }
            WindowEvent::CursorLeft { .. } => {
                // Off every widget, so hover ends.
                run.cursor = Point::new(-1.0, -1.0);
                run.pending.push(Event::MouseMove { pos: run.cursor });
            }
            WindowEvent::MouseInput { state, button, .. } => {
                run.pending.extend(input::button(button, state, run.cursor));
            }
            WindowEvent::MouseWheel { delta, .. } => {
                run.pending.push(input::scroll(delta, run.cursor));
            }
            WindowEvent::KeyboardInput { event, .. } => {
                // With an input method on, text comes as `Ime::Commit`, not here.
                let text = event.text.as_deref().filter(|_| !run.ime);
                let mods = run.mods;
                run.pending
                    .extend(input::key(&event.logical_key, event.state, text, mods));
            }
            WindowEvent::Ime(ime) => {
                run.ime = !matches!(ime, Ime::Disabled);
                run.pending.extend(input::ime(ime));
            }
            WindowEvent::RedrawRequested => {
                if let Err(e) = run.frame() {
                    self.fail(event_loop, Error::Present(e.to_string()));
                }
            }
            _ => {}
        }
    }

    fn user_event(&mut self, _: &ActiveEventLoop, (): ()) {
        // A value arrived from another thread: tick to run its receiver.
        if let Some(run) = self.running.as_mut() {
            run.redraw();
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let Some(run) = self.running.as_mut() else {
            return;
        };
        if !run.pending.is_empty() {
            run.redraw();
        }
        match run.app.next_deadline() {
            Some(ms) => {
                // Animations tick every frame; timers sleep until they are due.
                let wait = Duration::from_millis(u64::from(ms)).max(FRAME);
                let next = run.last_frame + wait;
                if Instant::now() >= next {
                    run.redraw();
                }
                event_loop.set_control_flow(ControlFlow::WaitUntil(next));
            }
            None => event_loop.set_control_flow(ControlFlow::Wait),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lipos::prelude::*;

    fn app(size_px: f32) -> App {
        let back = Rc::new(RefCell::new(BufferTarget::new(10, 10)));
        App::new(
            Text::new("a").into_node(),
            Box::new(TargetRenderer::from_shared(back)),
        )
        .with_font(lipos_fonts::INTER_REGULAR, size_px)
    }

    #[test]
    fn a_scale_change_keeps_the_apps_own_text_size_in_logical_pixels() {
        // An app (run_app) chose 20 px at scale 1.5: 13.3 logical px.
        let mut a = app(20.0);
        rescale(&mut a, 1.5, 1.0);
        assert!((a.font_size() - 20.0 / 1.5).abs() < 1e-4);
        rescale(&mut a, 1.0, 2.0);
        assert!((a.font_size() - 40.0 / 1.5).abs() < 1e-4);
        rescale(&mut a, 2.0, 2.0);
        assert!(
            (a.font_size() - 40.0 / 1.5).abs() < 1e-4,
            "no change, no rescale"
        );
    }
}
