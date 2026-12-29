// SPDX-License-Identifier: MIT OR Apache-2.0
//! [`MobileSession`]: owns a [`lipos::App`] across mobile surface attach,
//! detach, suspend, resume, and memory-warning lifecycles.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

use lipos::event::Event;
use lipos::insets::EdgeInsets;
use lipos::render::{BufferTarget, Renderer, SharedTarget, TargetRenderer};
use lipos::{App, IntoNode, Platform};

use crate::present::{Backend, MobilePresent, RawSurface};
#[cfg(feature = "gpu")]
use crate::present_gpu::GpuPresenter;
use crate::present_soft::SoftPresenter;

/// Default native design for mobile targets (Material 3 on Android, Cupertino
/// on iOS, OS-native design on host).
pub fn default_mobile_design() -> &'static dyn lipos::theme::Design {
    if cfg!(target_os = "android") {
        &lipos_designs::MATERIAL
    } else if cfg!(target_os = "ios") {
        &lipos_designs::CUPERTINO
    } else {
        lipos_designs::native_design()
    }
}

/// Result of one [`MobileSession::tick_frame`] call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct FrameOutcome {
    /// `true` when a frame was presented to the surface.
    pub presented: bool,
    /// Milliseconds until the next animation/timer deadline (`None`: sleep at 0 FPS).
    pub next_deadline_ms: Option<u32>,
    /// `true` when UI code or `LIPOS_SMOKE` asked to exit cleanly.
    pub should_close: bool,
}

impl FrameOutcome {
    /// Create a frame outcome.
    pub const fn new(presented: bool, next_deadline_ms: Option<u32>, should_close: bool) -> Self {
        Self {
            presented,
            next_deadline_ms,
            should_close,
        }
    }

    /// Idle outcome when suspended or detached (zero GPU/surface activity).
    pub const SUSPENDED: Self = Self {
        presented: false,
        next_deadline_ms: None,
        should_close: false,
    };
}

const MAX_PENDING_EVENTS: usize = 1024;
type LogSink = Box<dyn Fn(&str)>;

/// Shared mobile runtime owning [`App`] while allowing native surfaces to be
/// detached on `Suspended` / `TermWindow` and re-attached on `Resumed`.
pub struct MobileSession {
    app: App,
    back: SharedTarget<BufferTarget>,
    presenter: Option<Box<dyn MobilePresent>>,
    raw_surface: Option<Rc<RawSurface>>,
    backend: Backend,
    pending: Vec<Event>,
    active_fingers: Vec<u64>,
    suspended: bool,
    needs_full_present: bool,
    size: (u32, u32),
    scale: f32,
    last_frame: Instant,
    presented_frames: u64,
    smoke_ms: Option<u64>,
    smoke_painted: bool,
    smoke_start: Instant,
    log_sink: Option<LogSink>,
}

impl MobileSession {
    /// Build a session from a root widget closure, installing bundled Inter at
    /// 16 px and the native mobile design system (Material 3 on Android,
    /// Cupertino on iOS).
    pub fn new<F, N>(make_root: F) -> Self
    where
        F: FnOnce() -> N,
        N: IntoNode,
    {
        Self::from_app(move |renderer| {
            let mut app =
                App::new(make_root(), renderer).with_font(lipos_fonts::INTER_REGULAR, 16.0);
            app.set_design(default_mobile_design());
            app
        })
    }

    /// Build a session from a custom [`App`] constructor receiving Lipos's
    /// target renderer.
    pub fn from_app(make_app: impl FnOnce(Box<dyn Renderer>) -> App) -> Self {
        let back: SharedTarget<BufferTarget> = Rc::new(RefCell::new(BufferTarget::new(1, 1)));
        let renderer: Box<dyn Renderer> = Box::new(TargetRenderer::from_shared(back.clone()));
        let app = make_app(renderer);
        let smoke_ms = std::env::var("LIPOS_SMOKE")
            .ok()
            .and_then(|v| v.parse::<u64>().ok());
        let now = Instant::now();
        Self {
            app,
            back,
            presenter: None,
            raw_surface: None,
            backend: Backend::Cpu,
            pending: Vec::new(),
            active_fingers: Vec::new(),
            suspended: false,
            needs_full_present: true,
            size: (1, 1),
            scale: 1.0,
            last_frame: now,
            presented_frames: 0,
            smoke_ms,
            smoke_painted: false,
            smoke_start: now,
            log_sink: None,
        }
    }

    /// Override `LIPOS_SMOKE` auto-close duration in milliseconds (e.g. from an
    /// Android Intent extra or system property).
    pub fn set_smoke_ms(&mut self, ms: Option<u64>) {
        self.smoke_ms = ms;
        self.smoke_painted = false;
        self.smoke_start = Instant::now();
    }

    /// Install a log sink (e.g. Android `logcat`) receiving runtime diagnostics
    /// and `smoke: painted` / `smoke: closing` markers.
    pub fn set_log_sink(&mut self, sink: impl Fn(&str) + 'static) {
        self.log_sink = Some(Box::new(sink));
    }

    fn emit_log(&self, msg: &str) {
        eprintln!("{msg}");
        if let Some(sink) = &self.log_sink {
            sink(msg);
        }
    }

    /// Access the underlying [`App`].
    pub fn app(&self) -> &App {
        &self.app
    }

    /// Mutably access the underlying [`App`].
    pub fn app_mut(&mut self) -> &mut App {
        &mut self.app
    }

    /// Install a mobile [`Platform`] adapter (clipboard, IME, haptics, open_url).
    pub fn set_platform(&mut self, platform: Box<dyn Platform>) {
        self.app.set_platform(platform);
    }

    /// Install a cross-thread waker called when `App::channel` delivers data.
    pub fn set_waker(&mut self, wake: impl Fn() + Send + Sync + 'static) {
        self.app.set_waker(wake);
    }

    /// Shared CPU pixel target backing this session (for custom presenters).
    pub fn back_buffer(&self) -> SharedTarget<BufferTarget> {
        self.back.clone()
    }

    /// Attach a native Android (`ANativeWindow`) or iOS (`UIView`) surface.
    pub fn attach_surface(
        &mut self,
        raw: RawSurface,
        width: u32,
        height: u32,
        scale: f32,
        choice: Backend,
    ) -> Result<Backend, String> {
        self.detach_surface();
        let raw = Rc::new(raw);
        let forced_gpu = std::env::var("LIPOS_BACKEND")
            .ok()
            .is_some_and(|v| v.eq_ignore_ascii_case("gpu"));
        let choice = if forced_gpu { Backend::Gpu } else { choice };
        let (presenter, active): (Box<dyn MobilePresent>, Backend) = match choice {
            Backend::Cpu => (
                Box::new(SoftPresenter::new(raw.clone(), self.back.clone())?),
                Backend::Cpu,
            ),
            #[cfg(feature = "gpu")]
            Backend::Gpu => {
                let gpu = GpuPresenter::new(raw.clone(), self.back.clone(), forced_gpu)?;
                if !gpu.fits(width, height) {
                    return Err(format!(
                        "surface {width}x{height} exceeds GPU max texture dimension"
                    ));
                }
                (Box::new(gpu), Backend::Gpu)
            }
            #[cfg(feature = "gpu")]
            Backend::Auto => {
                // Apple's iOS Simulator paravirtual Metal device (`MTLSimDevice`)
                // aborts inside wgpu-hal's Metal capability probe
                // (`newIndirectCommandBufferWithDescriptor: 'not supported in the simulator'`).
                // Use the CoreGraphics `SoftPresenter` on Simulator while keeping
                // Metal `GpuPresenter` on physical iOS devices (`aarch64-apple-ios`).
                if cfg!(all(target_os = "ios", target_abi = "sim")) {
                    self.emit_log(
                        "lipos-mobile: iOS Simulator detected; using CPU presenter to avoid MTLSimDevice abort",
                    );
                    (
                        Box::new(SoftPresenter::new(raw.clone(), self.back.clone())?),
                        Backend::Cpu,
                    )
                } else {
                    match GpuPresenter::new(raw.clone(), self.back.clone(), false) {
                        Ok(gpu) if gpu.fits(width, height) => (Box::new(gpu), Backend::Gpu),
                        Ok(_) => {
                            self.emit_log(&format!(
                                "lipos-mobile: surface {width}x{height} exceeds GPU texture limit; falling back to CPU"
                            ));
                            (
                                Box::new(SoftPresenter::new(raw.clone(), self.back.clone())?),
                                Backend::Cpu,
                            )
                        }
                        Err(reason) => {
                            self.emit_log(&format!(
                                "lipos-mobile: GPU presenter unavailable ({reason}); falling back to CPU"
                            ));
                            (
                                Box::new(SoftPresenter::new(raw.clone(), self.back.clone())?),
                                Backend::Cpu,
                            )
                        }
                    }
                }
            }
            #[cfg(not(feature = "gpu"))]
            Backend::Gpu | Backend::Auto => (
                Box::new(SoftPresenter::new(raw.clone(), self.back.clone())?),
                Backend::Cpu,
            ),
        };
        self.backend = active;
        self.attach_presenter(presenter, width, height, scale);
        self.raw_surface = Some(raw);
        Ok(active)
    }

    /// Attach a custom [`MobilePresent`] (such as [`crate::HeadlessPresenter`]
    /// in host tests).
    pub fn attach_presenter(
        &mut self,
        mut presenter: Box<dyn MobilePresent>,
        width: u32,
        height: u32,
        scale: f32,
    ) {
        let width = width.max(1);
        let height = height.max(1);
        let scale = if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        };
        presenter.resize(width, height);
        self.presenter = Some(presenter);
        self.raw_surface = None;
        self.size = (width, height);
        self.scale = scale;
        self.app.set_scale(scale);
        self.app.mark_dirty();
        self.needs_full_present = true;
        self.last_frame = Instant::now();
    }

    /// Resize the attached surface and scale factor.
    pub fn resize_surface(&mut self, width: u32, height: u32, scale: f32) {
        let width = width.max(1);
        let height = height.max(1);
        let scale = if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            self.scale
        };
        let mut changed = false;
        let needs_cpu_fallback = self.backend == Backend::Gpu
            && self
                .presenter
                .as_ref()
                .is_some_and(|p| !p.fits(width, height));
        if needs_cpu_fallback {
            if let Some(raw) = self.raw_surface.clone() {
                self.emit_log(&format!(
                    "lipos-mobile: surface {width}x{height} exceeds GPU texture limit; falling back to CPU"
                ));
                // Drop the GPU presenter first so any VkSurfaceKHR / CAMetalLayer
                // is released before attaching SoftPresenter.
                self.presenter = None;
                if let Ok(soft) = SoftPresenter::new(raw, self.back.clone()) {
                    self.presenter = Some(Box::new(soft));
                    self.backend = Backend::Cpu;
                    changed = true;
                }
            }
        }
        if let Some(p) = self.presenter.as_mut() {
            changed |= p.resize(width, height);
        }
        if (scale - self.scale).abs() > f32::EPSILON {
            self.scale = scale;
            self.app.set_scale(scale);
            changed = true;
        }
        if changed {
            self.size = (width, height);
            self.app.mark_dirty();
            self.needs_full_present = true;
        }
    }

    /// Drop the active presenter immediately without losing [`App`] state.
    pub fn detach_surface(&mut self) {
        self.presenter = None;
        self.raw_surface = None;
        self.needs_full_present = true;
    }

    /// Suspend or resume presentation. While suspended, [`Self::tick_frame`] performs
    /// zero GPU/surface calls (mandatory on iOS backgrounding and Android pause).
    ///
    /// Transitioning to `suspended = true` cancels all active touch fingers and
    /// enqueues [`Event::Blur`] so interrupted touches never leak `App::active_touches`.
    pub fn set_suspended(&mut self, suspended: bool) {
        let was_suspended = self.suspended;
        self.suspended = suspended;
        if suspended && !was_suspended {
            let fingers = std::mem::take(&mut self.active_fingers);
            for finger_id in fingers {
                self.push_bounded(Event::TouchCancel { finger_id });
            }
            self.push_bounded(Event::Blur);
        } else if !suspended {
            self.last_frame = Instant::now();
            self.needs_full_present = true;
        }
    }

    /// Whether presentation is currently suspended.
    pub fn is_suspended(&self) -> bool {
        self.suspended
    }

    /// Whether a surface presenter is currently attached.
    pub fn has_surface(&self) -> bool {
        self.presenter.is_some()
    }

    /// Active presentation backend.
    pub fn backend(&self) -> Backend {
        self.backend
    }

    /// Total frames presented so far.
    pub fn presented_frames(&self) -> u64 {
        self.presented_frames
    }

    /// Update safe-area and virtual keyboard insets (logical pixels).
    pub fn set_insets(&mut self, safe_area: EdgeInsets, keyboard: EdgeInsets) {
        self.app.set_safe_area(safe_area);
        self.app.set_keyboard_insets(keyboard);
    }

    fn push_bounded(&mut self, event: Event) {
        if self.pending.len() >= MAX_PENDING_EVENTS {
            let overflow = self.pending.len() + 1 - MAX_PENDING_EVENTS;
            self.pending.drain(..overflow);
        }
        self.pending.push(event);
    }

    /// Enqueue an input event (physical pixels for pointer/touch positions).
    /// Converts `TouchEnd` into `TouchCancel` while suspended so lifted fingers
    /// never leak `App::active_touches`, drops non-release events while suspended,
    /// and bounds queue depth.
    pub fn push_event(&mut self, event: Event) {
        let event = if self.suspended {
            match event {
                Event::TouchEnd { finger_id, .. } => Event::TouchCancel { finger_id },
                Event::TouchCancel { .. } | Event::Blur => event,
                _ => return,
            }
        } else {
            event
        };
        match event {
            Event::TouchBegin { finger_id, .. } => {
                if !self.active_fingers.contains(&finger_id) {
                    self.active_fingers.push(finger_id);
                }
            }
            Event::TouchEnd { finger_id, .. } | Event::TouchCancel { finger_id } => {
                self.active_fingers.retain(|id| *id != finger_id);
            }
            Event::Blur => {
                self.active_fingers.clear();
            }
            _ => {}
        }
        self.push_bounded(event);
    }

    /// Handle a system back gesture or Android Back button.
    pub fn back_requested(&mut self) -> bool {
        self.app.back_requested()
    }

    /// Respond to an OS low-memory warning by purging glyph and run caches.
    pub fn memory_warning(&mut self) {
        self.app.on_memory_warning();
    }

    /// Advance one frame, presenting damaged pixels if attached and active.
    pub fn tick_frame(&mut self) -> Result<FrameOutcome, String> {
        if self.suspended || self.presenter.is_none() {
            return Ok(FrameOutcome::SUSPENDED);
        }
        let now = Instant::now();
        let dt = now.duration_since(self.last_frame).as_millis();
        self.last_frame = now;
        let events = std::mem::take(&mut self.pending);
        let rendered = self
            .app
            .tick_with_dt(&events, u32::try_from(dt).unwrap_or(u32::MAX));
        let full = std::mem::take(&mut self.needs_full_present);
        let (present_res, still_stale) = if let Some(presenter) = self.presenter.as_mut() {
            let res = if full {
                presenter.present_all()
            } else if rendered || presenter.is_stale() {
                presenter.present()
            } else {
                Ok(false)
            };
            (res, presenter.is_stale())
        } else {
            (Ok(false), false)
        };
        let presented = match present_res {
            Ok(v) => v,
            Err(err) => {
                // Preserve full repaint requirement on transient presentation failure.
                self.needs_full_present = true;
                return Err(err);
            }
        };
        if presented {
            self.presented_frames += 1;
            if self.smoke_ms.is_some() && !self.smoke_painted {
                self.smoke_painted = true;
                self.emit_log("smoke: painted");
            }
        }
        let mut should_close = self.app.take_close_request();
        let mut next_deadline_ms = self.app.next_deadline();
        if still_stale {
            next_deadline_ms = Some(next_deadline_ms.map_or(16, |d| d.min(16)));
        }
        if let Some(limit) = self.smoke_ms {
            let elapsed = now.duration_since(self.smoke_start).as_millis() as u64;
            if elapsed >= limit {
                if !should_close {
                    self.emit_log("smoke: closing");
                }
                should_close = true;
            } else {
                let rem = u32::try_from(limit - elapsed).unwrap_or(u32::MAX);
                next_deadline_ms = Some(next_deadline_ms.map_or(rem, |d| d.min(rem)));
            }
        }
        Ok(FrameOutcome {
            presented,
            next_deadline_ms,
            should_close,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::present::HeadlessPresenter;
    use lipos::prelude::*;

    #[test]
    fn suspend_and_surface_detach_preserve_state_with_zero_background_draws() {
        let count = Signal::new(0_u32);
        let c = count.clone();
        let mut session = MobileSession::new(move || {
            Button::new("Tap").on_clicked(move || c.update(|n| *n += 1))
        });

        // Cold (no surface): tick is a strict no-op.
        assert_eq!(session.tick_frame().unwrap(), FrameOutcome::SUSPENDED);

        // Attach headless surface -> first frame paints.
        let p1 = Box::new(HeadlessPresenter::new(session.back_buffer()));
        session.attach_presenter(p1, 300, 200, 2.0);
        let f1 = session.tick_frame().unwrap();
        assert!(f1.presented);
        assert_eq!(f1.next_deadline_ms, None);
        assert_eq!(session.presented_frames(), 1);

        // Idle frame presents nothing.
        let f2 = session.tick_frame().unwrap();
        assert!(!f2.presented);
        assert_eq!(session.presented_frames(), 1);

        // Tap button -> state increments.
        session.push_event(Event::TouchBegin {
            pos: lipos::layout::Point::new(20.0, 20.0),
            finger_id: 77,
        });
        session.push_event(Event::TouchEnd {
            pos: lipos::layout::Point::new(20.0, 20.0),
            finger_id: 77,
        });
        let _ = session.tick_frame().unwrap();
        assert_eq!(*count.get(), 1);

        // Suspend -> zero presents even with pending events.
        session.set_suspended(true);
        session.push_event(Event::TouchBegin {
            pos: lipos::layout::Point::new(20.0, 20.0),
            finger_id: 78,
        });
        assert_eq!(session.tick_frame().unwrap(), FrameOutcome::SUSPENDED);
        let before = session.presented_frames();

        // Detach + memory warning + re-attach preserves Signal state.
        session.detach_surface();
        session.memory_warning();
        session.set_suspended(false);
        let p2 = Box::new(HeadlessPresenter::new(session.back_buffer()));
        session.attach_presenter(p2, 300, 200, 2.0);
        let resumed = session.tick_frame().unwrap();
        assert!(resumed.presented);
        assert_eq!(session.presented_frames(), before + 1);
        assert_eq!(*count.get(), 1);
    }

    #[cfg(feature = "accesskit")]
    #[test]
    fn consumer_tree_queries_and_clicks_button() {
        let clicked = Signal::new(false);
        let c = clicked.clone();
        let mut session =
            MobileSession::new(move || Button::new("Submit").on_clicked(move || c.set(true)));
        let p = Box::new(HeadlessPresenter::new(session.back_buffer()));
        session.attach_presenter(p, 240, 120, 1.0);
        session.tick_frame().unwrap();

        let mut tree = crate::access::ConsumerTree::default();
        tree.activate(session.app_mut());
        let root = tree.query_node(None).expect("root node");
        let btn_id = *root.children.first().expect("button child");
        let btn = tree.query_node(Some(btn_id)).expect("button snapshot");
        assert_eq!(btn.role, accesskit::Role::Button);
        assert_eq!(btn.text, "Submit");
        assert!(btn.clickable);

        let req = accesskit::ActionRequest {
            action: accesskit::Action::Click,
            target_tree: accesskit::TreeId::ROOT,
            target_node: accesskit::NodeId(btn_id),
            data: None,
        };
        assert!(tree.perform_action(session.app_mut(), &req));
        session.tick_frame().unwrap();
        assert!(*clicked.get());
    }

    #[test]
    fn transient_present_error_preserves_full_present_for_retry() {
        struct FlakyPresenter {
            fail_once: bool,
            full_presents: u32,
        }
        impl MobilePresent for FlakyPresenter {
            fn resize(&mut self, _w: u32, _h: u32) -> bool {
                true
            }
            fn present(&mut self) -> Result<bool, String> {
                Ok(false)
            }
            fn present_all(&mut self) -> Result<bool, String> {
                if self.fail_once {
                    self.fail_once = false;
                    return Err(String::from("transient surface busy"));
                }
                self.full_presents += 1;
                Ok(true)
            }
        }
        let mut session = MobileSession::new(|| Text::new("Retry"));
        session.attach_presenter(
            Box::new(FlakyPresenter {
                fail_once: true,
                full_presents: 0,
            }),
            200,
            100,
            1.0,
        );
        assert!(session.tick_frame().is_err());
        let retry = session.tick_frame().unwrap();
        assert!(retry.presented, "retry must still perform full present");
    }

    #[test]
    fn suspend_mid_touch_cancels_active_finger_and_preserves_future_tap_focus() {
        let text = Signal::new(String::from("hello"));
        let sig = text.clone();
        let mut session = MobileSession::new(move || lipos::widgets::TextEdit::new(&sig));
        let p = Box::new(HeadlessPresenter::new(session.back_buffer()));
        session.attach_presenter(p, 240, 80, 1.0);
        session.tick_frame().unwrap();

        // Start a touch, then suspend before release (e.g. Control Center / app switch).
        session.push_event(Event::TouchBegin {
            pos: lipos::layout::Point::new(20.0, 20.0),
            finger_id: 7,
        });
        session.tick_frame().unwrap();
        session.set_suspended(true);
        // Release arrives while suspended: must cancel cleanly instead of leaking finger 7.
        session.push_event(Event::TouchEnd {
            pos: lipos::layout::Point::new(20.0, 20.0),
            finger_id: 7,
        });
        session.set_suspended(false);
        session.tick_frame().unwrap();

        // A fresh single-finger tap must still focus the TextEdit and accept text input.
        session.push_event(Event::TouchBegin {
            pos: lipos::layout::Point::new(20.0, 20.0),
            finger_id: 8,
        });
        session.push_event(Event::TouchEnd {
            pos: lipos::layout::Point::new(20.0, 20.0),
            finger_id: 8,
        });
        session.push_event(Event::Char('!'));
        session.tick_frame().unwrap();
        assert!(
            text.get().contains('!'),
            "tap-focus after mid-touch suspend must still work"
        );
    }
}
