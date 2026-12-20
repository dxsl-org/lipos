# lipos-ios

Native iOS platform adapter for Lipos driving [`lipos-mobile`](../lipos-mobile) from a thin Swift `UISceneDelegate` + `CAMetalLayer`-backed `LiposView` (`swift/LiposShell.swift`, `include/lipos_ios.h`).

- Direct `RawWindowHandle::UiKit` presentation via Metal (`wgpu`) or `softbuffer` (zero `winit` iOS IME/redraw workarounds)
- Native `UITextInput` + `UIKeyInput` conformance for iOS Vietnamese Telex & CJK `markedText` composition
- Idle-pausing ProMotion 60–120 Hz `CADisplayLink` (0 FPS when idle, synchronous suspend before backgrounding to prevent Metal `SIGKILL`)
- `safeAreaInsets` + `UIKeyboardWillChangeFrameNotification`, Dynamic Type, Dark Mode, `UIPasteboard`, `UIImpactFeedbackGenerator`, and VoiceOver (`accesskit_ios`)
