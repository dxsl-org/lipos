# Code Standards

Repository engineering standards distilled from recurring code-review findings (`hc-review` flywheel). Each rule cites concrete historical instances and carries a stable `playbook-id` anchor so future reviews reinforce or refine entries in place rather than duplicating them.

## Touch Interaction (`libs/`)

- Container hit-testing must expand `Event::press_pos()` checks by `tree::paint_overflow(child)`, active selection handle drags must capture touch so parent `TouchScroller`s yield, non-blocking selection toolbars must not steal focus on tap, and `MobileSession::set_suspended(true)` / `Event::Blur` must cancel active touches (`2026-12-20`: `libs/lipos/src/node.rs`, `libs/lipos/src/widgets/text_edit_keys.rs`, `libs/lipos-mobile/src/session.rs`). <!-- playbook-id: touch-interaction__libs__active-app-blur-breaking-cleanup-dropping-focus seen:7 -->

## Rendering & Surface Lifecycle (`libs/`)

- Presenters must check GPU texture limits before resize, resize backing surfaces only when `(width, height)` changes, preserve damage across transient present failures, sleep `CADisplayLink` via a cancellable timer on positive deadlines (`next > 0`), and tear down static JNI wakers/inboxes on Activity destroy (`2026-12-20`: `libs/lipos-mobile/src/present_gpu.rs`, `libs/lipos-mobile/src/present_soft.rs`, `libs/lipos-ios/swift/LiposShell.swift`). <!-- playbook-id: rendering-lifecycle__libs__damage-errors-loses-mobilesession-present-pushes seen:7 -->

## IME & Text Encoding (`libs/`)

- Mask Android `InputType` with `TYPE_MASK_CLASS` before applying text-class flags, preserve active UTF-16 composing spans across `updateSelection`, commit active composition in `finishComposingText`, align UTF-16 surrogate pairs to Unicode scalar boundaries before slicing UTF-8 preedit offsets, and route Backspace via `KeyCode::Backspace` for grapheme-aware deletion (`2026-12-20`: `libs/lipos-android/src/protocol.rs`, `libs/lipos-android/kotlin/dev/lipos/LiposActivity.kt`, `libs/lipos-ios/swift/LiposShell.swift`). <!-- playbook-id: ime-encoding__libs__can-desync-from-imecommit-input-inserts-line-look seen:6 -->

## Runtime Security (`libs/`)

- Ignore and mask `Event::ImePreedit` on password and `read_only` text fields, gate exported test/smoke Intent hooks on `ApplicationInfo.FLAG_DEBUGGABLE`, and strictly validate external URLs by rejecting HTTP(S) userinfo (`@`), malformed IPv6 brackets/ports, and percent-encoded `mailto:` `attach` query parameters (`2026-12-20`: `libs/lipos/src/widgets/text_edit_keys.rs`, `libs/lipos-android/kotlin/dev/lipos/LiposActivity.kt`, `libs/lipos-mobile/src/services.rs`). <!-- playbook-id: security__libs__check-creating-debuggable-exported-external-extra seen:5 -->

## FFI & Thread-Ownership Safety (`libs/`)

- Wrap every `extern "C"` and JNI entry point in `catch_unwind` and never promote weak `UIView` proxies to strong references off the iOS main thread (`2026-12-20`: `libs/lipos-ios/swift/LiposShell.swift`, `libs/lipos-ios/src/ffi.rs`, `libs/lipos-android/src/jni_bridge.rs`). <!-- playbook-id: ffi-safety__libs__calls-deinit-ffi-frame-liposview-main-off seen:3 -->

## CLI & Build Tooling Security (`tools/`)

- Validate all identifiers parsed from `build.gradle.kts` and `project.yml` (`app_id`, `lib_name`, `project_slug`) before constructing `fs::copy` paths or subprocess argument vectors (`adb`, `xcodebuild`, `xcrun`) (`2026-12-20`: `tools/cargo-lipos/src/android.rs`, `tools/cargo-lipos/src/init.rs`, `tools/cargo-lipos/src/ios.rs`). <!-- playbook-id: security__tools__allow-bundle-copy-flag-from-fs-id-injection-ios seen:3 -->
