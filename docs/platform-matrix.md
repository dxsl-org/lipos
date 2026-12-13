# Platform matrix

Where Lipos's desktop adapter (`lipos-winit`) is checked, and how.

## Automated (CI: pull requests and pushes to `main`)

| Target | Runner | What runs |
|---|---|---|
| Windows Server 2025 x64 | `windows-latest` | smoke, two_windows, composer, tokio_events, screencast, skill_ui (+ WebView2 process gate), GPU present (WARP, forced) |
| macOS Apple silicon | `macos-latest` | the same, GPU present on Metal |
| macOS Intel | `macos-15-intel` | the same (paravirtual Metal GPU) |
| Linux X11 | `ubuntu-24.04`, Xvfb | the same, GPU present on lavapipe (forced) |
| Linux Wayland | `ubuntu-24.04`, headless sway | smoke, two_windows, composer (data-control clipboard), tokio_events, screencast, skill_ui |

## Typing Vietnamese (manual)

Type `Đã xong` into a `TextEdit` (e.g. `cargo run -p lipos-winit --example
composer`). Run with `LIPOS_LOG_INPUT=1` (debug builds) to see the key and
input-method events a tool sends.

Rule the adapter follows (`libs/lipos-winit/src/ime_gate.rs`): key text is
dropped only while a composition is open (a non-empty preedit); commits are
always delivered (winit never sends one keystroke as both).

| System | Tool | Result |
|---|---|---|
| Windows 11 | Unikey (Telex) | not run yet |
| Windows 11 | EVKey (Telex) | not run yet |
| Windows 11 | Microsoft Vietnamese Telex | not run yet |
| macOS | Vietnamese – Telex | not run yet |
| Linux X11 | IBus-Bamboo | not run yet |
| Linux X11 | fcitx5-unikey | not run yet |
| Linux Wayland | IBus-Bamboo | not run yet |
| Linux Wayland | fcitx5-unikey | not run yet |

Record "OK", or what arrived instead with the `LIPOS_LOG_INPUT` lines and an
issue link.
