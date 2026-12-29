# cargo-lipos

Cargo subcommand for [Lipos](https://github.com/dxsl-org/lipos) formatting, live
`.lipos` hot-reload previews, and native Android/iOS workflows (`cargo lipos fmt | preview | mobile ...`).

## Installation

```sh
cargo install cargo-lipos
```

## Commands

```sh
# Format `.lipos` files in place (or verify formatting in CI)
cargo lipos fmt
cargo lipos fmt --check examples/ui

# Open a live hot-reload preview window (or export a headless PNG)
cargo lipos preview examples/ui/counter.lipos --design paper --dark
cargo lipos preview examples/ui/counter.lipos --design fluent --png preview.png

# Check Rust targets, Android SDK/NDK, cargo-ndk, JDK/Gradle, and Xcode/XcodeGen
cargo lipos mobile doctor

# Scaffold mobile/android (Gradle + LiposActivity.kt) and mobile/ios (XcodeGen + LiposShell.swift)
cargo lipos mobile init \
  --app-id dev.lipos.showcase \
  --name MobileShowcase \
  --lib-name lipos_mobile_showcase \
  --dir .

# Build Android debug APK or iOS Simulator .app
cargo lipos mobile build --platform android --dir .
cargo lipos mobile build --platform ios --sim --dir .

# Build, install, launch, and stream logs on a connected device/emulator/simulator
cargo lipos mobile dev --platform android --dir .
cargo lipos mobile dev --platform ios --sim --dir .
```

`LiposActivity.kt`, `LiposShell.swift`, and `lipos_ios.h` are embedded directly from
`lipos-android` and `lipos-ios`, so generated projects never drift from the Rust JNI/C-ABI.
