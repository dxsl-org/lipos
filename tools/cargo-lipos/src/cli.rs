// SPDX-License-Identifier: MIT OR Apache-2.0
//! Zero-dependency argument parser for `cargo lipos mobile <doctor|init|build|dev>`.

use std::path::PathBuf;

/// CLI usage text printed for `--help` / `-h`.
pub const USAGE: &str = "\
cargo lipos mobile <COMMAND> [OPTIONS]

COMMANDS:
  doctor    Verify Rust targets, Android SDK/NDK, cargo-ndk, JDK, Xcode, and XcodeGen
  init      Scaffold mobile/android (Gradle + LiposActivity.kt) and mobile/ios (XcodeGen + LiposShell.swift)
  build     Build Android APK or iOS .app bundle
  dev       Build, install, launch, and stream logs on an emulator, simulator, or device

INIT OPTIONS:
  --app-id <id>       Reverse-DNS application/bundle ID (default: dev.lipos.<lib>)
  --name <name>       Human-readable application name (inferred from Cargo.toml if omitted)
  --lib-name <name>   Rust cdylib/staticlib crate name (inferred from Cargo.toml if omitted)
  --dir <path>        Project directory containing Cargo.toml (default: .)
  --force             Overwrite existing files under mobile/

BUILD / DEV OPTIONS:
  --platform <android|ios>   Target mobile platform (required)
  --release                  Build in release profile
  --sim                      Target iOS Simulator (aarch64-apple-ios-sim)
  --dir <path>               Project directory containing Cargo.toml (default: .)
";

/// Target mobile platform.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    /// Android (`cdylib` via `cargo-ndk` + Gradle).
    Android,
    /// iOS (`staticlib` + `XcodeGen` + `xcodebuild`).
    Ios,
}

/// Options for `cargo lipos mobile init`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InitOptions {
    /// Optional reverse-DNS app/bundle identifier.
    pub app_id: Option<String>,
    /// Optional human-readable display name.
    pub name: Option<String>,
    /// Optional Rust library target name (`lib<lib_name>.so` / `lib<lib_name>.a`).
    pub lib_name: Option<String>,
    /// Project directory containing `Cargo.toml`.
    pub dir: PathBuf,
    /// Whether to overwrite existing files under `mobile/`.
    pub force: bool,
}

/// Options for `cargo lipos mobile build` and `cargo lipos mobile dev`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildOptions {
    /// Target mobile platform (`android` or `ios`).
    pub platform: Platform,
    /// Build in release mode instead of debug.
    pub release: bool,
    /// Build for iOS Simulator (`aarch64-apple-ios-sim`).
    pub sim: bool,
    /// Project directory containing `Cargo.toml`.
    pub dir: PathBuf,
}

/// Parsed CLI command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CommandKind {
    /// Print help text.
    Help,
    /// Run environment checks.
    Doctor,
    /// Scaffold Android + iOS project directories.
    Init(InitOptions),
    /// Build a mobile artifact.
    Build(BuildOptions),
    /// Build, install, launch, and stream device/simulator logs.
    Dev(BuildOptions),
}

/// Parse raw `std::env::args()` slice (including `argv[0]`).
///
/// Accepts both `cargo lipos mobile ...` (where Cargo inserts `"lipos"` at
/// `argv[1]`) and direct `cargo-lipos mobile ...`.
pub fn parse_args(args: &[String]) -> Result<CommandKind, String> {
    let mut iter = args.iter().skip(1).map(String::as_str).peekable();
    if iter.peek() == Some(&"lipos") {
        iter.next();
    }
    let Some(first) = iter.next() else {
        return Ok(CommandKind::Help);
    };
    if matches!(first, "-h" | "--help" | "help") {
        return Ok(CommandKind::Help);
    }
    if first != "mobile" {
        return Err(format!(
            "expected subcommand `mobile`, got `{first}` (try `--help`)"
        ));
    }
    let Some(sub) = iter.next() else {
        return Ok(CommandKind::Help);
    };
    if matches!(sub, "-h" | "--help" | "help") {
        return Ok(CommandKind::Help);
    }
    let rest: Vec<&str> = iter.collect();
    match sub {
        "doctor" => {
            if rest.iter().any(|a| matches!(*a, "-h" | "--help")) {
                return Ok(CommandKind::Help);
            }
            if let Some(extra) = rest.first() {
                return Err(format!("unexpected argument `{extra}` for `mobile doctor`"));
            }
            Ok(CommandKind::Doctor)
        }
        "init" => parse_init(&rest),
        "build" => parse_build(&rest, false).map(|opt| match opt {
            Some(b) => CommandKind::Build(b),
            None => CommandKind::Help,
        }),
        "dev" => parse_build(&rest, true).map(|opt| match opt {
            Some(b) => CommandKind::Dev(b),
            None => CommandKind::Help,
        }),
        other => Err(format!(
            "unknown `mobile` subcommand `{other}` (expected doctor, init, build, or dev)"
        )),
    }
}

fn parse_init(args: &[&str]) -> Result<CommandKind, String> {
    let mut opts = InitOptions {
        app_id: None,
        name: None,
        lib_name: None,
        dir: PathBuf::from("."),
        force: false,
    };
    let mut i = 0;
    while i < args.len() {
        match args[i] {
            "-h" | "--help" => return Ok(CommandKind::Help),
            "--force" => {
                opts.force = true;
                i += 1;
            }
            flag @ ("--app-id" | "--name" | "--lib-name" | "--dir") => {
                let val = args
                    .get(i + 1)
                    .ok_or_else(|| format!("missing value after `{flag}`"))?;
                match flag {
                    "--app-id" => opts.app_id = Some((*val).to_string()),
                    "--name" => opts.name = Some((*val).to_string()),
                    "--lib-name" => opts.lib_name = Some((*val).to_string()),
                    "--dir" => opts.dir = PathBuf::from(val),
                    _ => unreachable!(),
                }
                i += 2;
            }
            other => return Err(format!("unknown option `{other}` for `mobile init`")),
        }
    }
    Ok(CommandKind::Init(opts))
}

fn parse_build(args: &[&str], default_sim: bool) -> Result<Option<BuildOptions>, String> {
    let mut platform: Option<Platform> = None;
    let mut release = false;
    let mut sim = default_sim;
    let mut dir = PathBuf::from(".");
    let mut i = 0;
    while i < args.len() {
        match args[i] {
            "-h" | "--help" => return Ok(None),
            "--release" => {
                release = true;
                i += 1;
            }
            "--sim" => {
                sim = true;
                i += 1;
            }
            "--device" => {
                sim = false;
                i += 1;
            }
            "--platform" => {
                let val = args
                    .get(i + 1)
                    .ok_or_else(|| String::from("missing value after `--platform`"))?;
                platform = Some(match *val {
                    "android" => Platform::Android,
                    "ios" => Platform::Ios,
                    other => {
                        return Err(format!(
                            "unsupported platform `{other}` (expected `android` or `ios`)"
                        ));
                    }
                });
                i += 2;
            }
            "--dir" => {
                let val = args
                    .get(i + 1)
                    .ok_or_else(|| String::from("missing value after `--dir`"))?;
                dir = PathBuf::from(val);
                i += 2;
            }
            other => return Err(format!("unknown option `{other}`")),
        }
    }
    let platform =
        platform.ok_or_else(|| String::from("missing required `--platform <android|ios>` flag"))?;
    Ok(Some(BuildOptions {
        platform,
        release,
        sim,
        dir,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(items: &[&str]) -> Vec<String> {
        items.iter().map(|v| (*v).to_string()).collect()
    }

    #[test]
    fn parses_cargo_subcommand_and_direct_invocations() {
        assert_eq!(
            parse_args(&s(&["cargo-lipos", "lipos", "mobile", "doctor"])).unwrap(),
            CommandKind::Doctor
        );
        assert_eq!(
            parse_args(&s(&["cargo-lipos", "mobile", "doctor"])).unwrap(),
            CommandKind::Doctor
        );
        assert_eq!(
            parse_args(&s(&[
                "cargo-lipos",
                "mobile",
                "init",
                "--app-id",
                "dev.lipos.demo",
                "--name",
                "Demo",
                "--lib-name",
                "demo_app",
                "--dir",
                "examples/demo",
                "--force",
            ]))
            .unwrap(),
            CommandKind::Init(InitOptions {
                app_id: Some("dev.lipos.demo".into()),
                name: Some("Demo".into()),
                lib_name: Some("demo_app".into()),
                dir: PathBuf::from("examples/demo"),
                force: true,
            })
        );
        assert_eq!(
            parse_args(&s(&[
                "cargo-lipos",
                "lipos",
                "mobile",
                "build",
                "--platform",
                "ios",
                "--sim",
                "--release",
            ]))
            .unwrap(),
            CommandKind::Build(BuildOptions {
                platform: Platform::Ios,
                release: true,
                sim: true,
                dir: PathBuf::from("."),
            })
        );
    }

    #[test]
    fn rejects_missing_or_bad_platform() {
        assert!(parse_args(&s(&["cargo-lipos", "mobile", "build"])).is_err());
        assert!(parse_args(&s(&["cargo-lipos", "mobile", "build", "--platform", "web"])).is_err());
    }
}
