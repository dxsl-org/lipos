# cargo-lipos

Cargo subcommand for Lipos native Android and iOS workflows (`cargo lipos mobile ...`).

## Commands

```sh
# Check Rust targets, Android SDK/NDK, cargo-ndk, JDK/Gradle, and Xcode/XcodeGen
cargo run -p cargo-lipos -- mobile doctor

# Scaffold mobile/android (Gradle + LiposActivity.kt) and mobile/ios (XcodeGen + LiposShell.swift)
cargo run -p cargo-lipos -- mobile init \
  --app-id dev.lipos.showcase \
  --name MobileShowcase \
  --lib-name lipos_mobile_showcase \
  --dir examples/mobile-showcase

# Build Android debug APK or iOS Simulator .app
cargo run -p cargo-lipos -- mobile build --platform android --dir examples/mobile-showcase
cargo run -p cargo-lipos -- mobile build --platform ios --sim --dir examples/mobile-showcase

# Build, install, launch, and stream logs on a connected device/emulator/simulator
cargo run -p cargo-lipos -- mobile dev --platform android --dir examples/mobile-showcase
cargo run -p cargo-lipos -- mobile dev --platform ios --sim --dir examples/mobile-showcase
```

`LiposActivity.kt`, `LiposShell.swift`, and `lipos_ios.h` are embedded directly from
`lipos-android` and `lipos-ios`, so generated projects never drift from the Rust JNI/C-ABI.
