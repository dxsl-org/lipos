# Platform matrix

Where Lipos's desktop (`lipos-winit`) and mobile (`lipos-mobile`, `lipos-android`,
`lipos-ios`) adapters are checked, and how.

## Automated (CI: pull requests and pushes to `main`)

| Target | Runner | What runs |
|---|---|---|
| Windows Server 2025 x64 | `windows-latest` | smoke, two_windows, composer, tokio_events, screencast, skill_ui (+ WebView2 process gate), GPU present (WARP, forced), screen reader over UI Automation |
| macOS Apple silicon | `macos-latest` | the same, GPU present on Metal |
| macOS Intel | `macos-15-intel` | the same (paravirtual Metal GPU) |
| Linux X11 | `ubuntu-24.04`, Xvfb | the same, GPU present on lavapipe (forced), self-drawn frame dragged and resized under openbox (`scripts/x11-frame.sh`) |
| Linux Wayland | `ubuntu-24.04`, headless sway | smoke, two_windows, composer (data-control clipboard), tokio_events, screencast, skill_ui |
| Android API 34 (`arm64-v8a`, `x86_64`) | `ubuntu-24.04` | `cargo check` on every PR (`aarch64-linux-android`, `x86_64-linux-android`); `mobile-android-smoke` builds `examples/mobile-showcase` via `cargo-lipos` (`cargo-ndk` + Gradle) and runs headless API 34 x86_64 emulator `LIPOS_SMOKE=4000` when `/dev/kvm` is present |
| iOS 17+ Simulator (`arm64`) | `macos-latest` | `cargo check` on every PR (`aarch64-apple-ios`, `aarch64-apple-ios-sim`); `mobile-ios-smoke` builds `examples/mobile-showcase` via `cargo-lipos` (`XcodeGen` + `xcodebuild`), launches iPhone Simulator with `SIMCTL_CHILD_LIPOS_SMOKE=4000`, verifies `smoke: painted` + `smoke: closing`, and uploads `ios-smoke.png` |

## Windows 11 desktop (2026-12-15, RTX 4070, 4K at 60 Hz)

Release builds on a real desktop, driven through UI Automation where a
button had to be pressed:

| What | Result |
|---|---|
| Self-drawn frame: snap layouts flyout, title bar size (`two_windows`) | OK (PR #28, #29) |
| Mica window backdrop, light and dark (`fluent`) | OK (PR #34) |
| Message box (`MessageDialog`, Yes/No/Cancel) | OK, answer arrives |
| Webview window (`skill_ui`): page shown, `--smoke 5` echo round trips | OK |
| Clipboard image paste (`composer`, Paste image) | OK, image shown |
| Open dialog (`composer`, Attach…): title and Images filter | OK |
| Drop files from Explorer onto the composer | OK |
| GPU presenter, 4K (`bench_present --backend both`) | CPU 113.8 fps, GPU 58.8 fps (vsync); idle 0 frames |
| Screen reader tree and actions (`scripts/a11y-uia.ps1`) | OK |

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
| Android 14+ | Gboard (Telex / VNI) | not run yet (covered by `InputConnection` `setComposingText` / `deleteSurroundingText` / `commitText` unit & integration tests) |
| Android 14+ | Laban Key (Telex) | not run yet |
| iOS 17+ | Vietnamese – Telex | not run yet (covered by `lipos_ios_ime_preedit` / `lipos_ios_ime_delete_surrounding` / `lipos_ios_ime_commit` C-ABI tests) |

Record "OK", or what arrived instead with the `LIPOS_LOG_INPUT` lines and an
issue link.

## Screen readers

Automated: `scripts/a11y-atspi.sh` drives the `a11y` example over AT-SPI
(what Orca uses) on Linux, under X11 (Xvfb) and Wayland (sway) in CI: it
reads the messages, list items, the field's placeholder and the Send
button, moves the focus to the field and clicks Send. On Windows
`scripts/a11y-uia.ps1` does the same over UI Automation (what Narrator and
NVDA read); it passes in CI and on a Windows 11 desktop (focus included:
the field's placeholder is its help text, a message its group's name). On
macOS CI only checks the adapter starts (`a11y --smoke`).

Manual (the `a11y` example: read the last message, the field and the
button, focus the field, press Send):

| System | Screen reader | Result |
|---|---|---|
| Windows 11 | Narrator | not run yet |
| Windows 11 | NVDA | not run yet |
| macOS | VoiceOver | not run yet |
| Ubuntu 24.04 (X11, Wayland) | Orca | not run yet |
| Android 14+ | TalkBack | not run yet (`lipos-mobile::access::ConsumerTree` unit-tested on host) |
| iOS 17+ | VoiceOver | not run yet (`accesskit_ios::SubclassingAdapter` attached in `lipos-ios`) |

## Mobile 120 Hz & `frame_bench` gate

Physical ARM device checklist comparing `SoftPresenter` (`LIPOS_BACKEND=cpu`)
and dirty-row `GpuPresenter` (`LIPOS_BACKEND=gpu`) against the 120 Hz half-frame
budget (`4.2 ms` p95; see [docs/canvas-gpu-mapping.md](canvas-gpu-mapping.md)):

| Device | Refresh / Scale | Presenter | Chat full p95 | Chat scroll p95 | Idle draws |
|---|---|---|---|---|---|
| Android mid-range (API 34, Vulkan) | 120 Hz, 3× | Soft / GPU | not run yet | not run yet | 0 |
| iPhone ProMotion (iOS 17+, Metal) | 120 Hz, 3× | Soft / GPU | not run yet | not run yet | 0 |
