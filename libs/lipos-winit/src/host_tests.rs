// SPDX-License-Identifier: MIT OR Apache-2.0
//! The host's open/close/exit rules, with fake windows (no display).

use std::time::Instant;

use winit::event::WindowEvent;
use winit::window::WindowId;

use super::{Host, WindowOpener};
use crate::host_windows::{Slot, Windows};
use crate::{Error, Window};

/// A window that closes when asked to.
struct Fake {
    focused: u32,
}

impl Slot for Fake {
    fn event(&mut self, event: &WindowEvent) -> Result<bool, Error> {
        Ok(matches!(event, WindowEvent::CloseRequested))
    }
    fn wake(&mut self) {}
    fn focus(&mut self) {
        self.focused += 1;
    }
    fn about_to_wait(&mut self) -> Option<Instant> {
        None
    }
}

fn open(opener: &WindowOpener, title: &str) -> super::WindowHandle {
    opener.open_app(Window::new(title, (10, 10)), |_| unreachable!())
}

/// Creates every queued window with ids 1, 2, ….
fn create(windows: &mut Windows<Fake>, next: &mut u64) {
    windows
        .open_pending(|_| {
            *next += 1;
            Ok(Some((WindowId::from(*next), Fake { focused: 0 })))
        })
        .unwrap();
}

fn host_with(n: usize) -> (Host, Windows<Fake>) {
    let host = Host::new();
    for i in 0..n {
        open(&host.opener(), &i.to_string());
    }
    let mut windows = Windows::new(host.shared.clone());
    create(&mut windows, &mut 0);
    (host, windows)
}

#[test]
fn host_exits_after_last_window() {
    let (_host, mut windows) = host_with(1);
    assert!(!windows.finished());
    windows
        .event(WindowId::from(1), &WindowEvent::CloseRequested)
        .unwrap();
    assert!(windows.finished());
}

#[test]
fn host_close_one_keeps_other() {
    let (_host, mut windows) = host_with(2);
    windows
        .event(WindowId::from(1), &WindowEvent::CloseRequested)
        .unwrap();
    assert_eq!(windows.len(), 1);
    assert!(!windows.finished());
}

#[test]
fn host_exit_ends_with_windows_open() {
    let (host, windows) = host_with(2);
    host.opener().exit();
    assert!(windows.finished());
}

#[test]
fn host_opener_queues_and_creates_on_next_turn() {
    let (host, mut windows) = host_with(1);
    let handle = open(&host.opener(), "later");
    assert_eq!(handle.id(), None, "created only at the end of the turn");
    assert!(!windows.finished(), "a queued window keeps the loop alive");
    let mut next = 1;
    create(&mut windows, &mut next);
    assert_eq!(handle.id(), Some(WindowId::from(2)));
    assert_eq!(windows.len(), 2);
}

#[test]
fn host_close_by_id_drops_the_window() {
    let (host, mut windows) = host_with(2);
    host.opener().close(WindowId::from(1));
    windows.close_requested();
    assert_eq!(windows.len(), 1);
    assert!(!windows.finished());
}

#[test]
fn host_focus_by_id_raises_the_target_window() {
    let (host, mut windows) = host_with(2);
    host.opener().focus(WindowId::from(2));
    windows.focus_requested();
    assert_eq!(windows.len(), 2);
}

#[cfg(target_os = "linux")]
#[test]
fn x11_fallback_probes_wayland_socket_reachability() {
    use std::ffi::OsStr;
    use std::os::fd::AsRawFd;
    use std::os::unix::net::UnixListener;

    let s = OsStr::new;
    let dir = std::env::temp_dir().join(format!("lipos-wayland-probe-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let sock_path = dir.join("wayland-live");
    let listener = UnixListener::bind(&sock_path).unwrap();

    // Live Wayland socket (relative via XDG_RUNTIME_DIR or absolute) must NOT fall back.
    assert!(!super::should_fallback_to_x11(
        Some(s("wayland-live")),
        None,
        Some(dir.as_os_str()),
        Some(s(":0")),
    ));
    assert!(!super::should_fallback_to_x11(
        Some(sock_path.as_os_str()),
        None,
        None,
        Some(s(":0")),
    ));

    // Stale / missing Wayland socket or non-absolute XDG_RUNTIME_DIR falls back when DISPLAY is set.
    assert!(super::should_fallback_to_x11(
        Some(s("wayland-missing")),
        None,
        Some(dir.as_os_str()),
        Some(s(":0")),
    ));
    assert!(super::should_fallback_to_x11(
        Some(s("wayland-live")),
        None,
        Some(s("relative/runtime")),
        Some(s(":0")),
    ));
    assert!(super::should_fallback_to_x11(
        Some(s("wayland-live")),
        None,
        None,
        Some(s(":0")),
    ));

    // Without a non-empty DISPLAY, never force X11.
    assert!(!super::should_fallback_to_x11(
        Some(s("wayland-missing")),
        None,
        Some(dir.as_os_str()),
        None,
    ));
    assert!(!super::should_fallback_to_x11(
        Some(s("wayland-missing")),
        None,
        Some(dir.as_os_str()),
        Some(s("")),
    ));

    // Neither WAYLAND_DISPLAY nor WAYLAND_SOCKET set -> winit already picks X11.
    assert!(!super::should_fallback_to_x11(
        None,
        None,
        Some(dir.as_os_str()),
        Some(s(":0")),
    ));
    assert!(!super::should_fallback_to_x11(
        Some(s("")),
        Some(s("")),
        Some(dir.as_os_str()),
        Some(s(":0")),
    ));

    // Open WAYLAND_SOCKET fd stays on Wayland; invalid or empty WAYLAND_SOCKET falls back.
    let live_fd = listener.as_raw_fd().to_string();
    assert!(!super::should_fallback_to_x11(
        None,
        Some(s(&live_fd)),
        None,
        Some(s(":0")),
    ));
    assert!(super::should_fallback_to_x11(
        None,
        Some(s("99999")),
        None,
        Some(s(":0")),
    ));
    assert!(super::should_fallback_to_x11(
        Some(s("wayland-live")),
        Some(s("")),
        Some(dir.as_os_str()),
        Some(s(":0")),
    ));

    drop(listener);
    let _ = std::fs::remove_dir_all(&dir);
}
