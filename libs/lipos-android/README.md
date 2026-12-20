# lipos-android

Native Android platform adapter for Lipos built on `android-activity` (`GameActivity`), `lipos-mobile`, and a thin Kotlin bridge (`kotlin/dev/lipos/LiposActivity.kt`).

- Edge-to-edge `WindowInsetsAnimationCompat` safe-area & animated soft-keyboard insets
- `BaseInputConnection` IME integration (`setComposingText`, `commitText`, `deleteSurroundingText`) for Vietnamese Telex/VNI and CJK keyboards
- Predictive Back (`OnBackPressedCallback` -> `App::back_requested`)
- Material You dynamic accent, dark/light mode, `fontScale`, reduced motion, clipboard, haptics, file picker, and TalkBack (`AccessibilityNodeProvider`)
