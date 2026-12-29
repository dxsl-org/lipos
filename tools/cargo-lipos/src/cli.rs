// SPDX-License-Identifier: MIT OR Apache-2.0
//! Zero-dependency argument parser for `cargo lipos <fmt|preview|mobile>`.

use std::path::PathBuf;

/// CLI usage text printed for `--help` / `-h`.
pub const USAGE: &str = "\
cargo lipos <COMMAND> [OPTIONS]

COMMANDS:
  fmt [OPTIONS] [PATH...]            Format .lipos files (or verify with --check)
  preview <file.lipos> [OPTIONS]     Live hot-reload preview window (or --png headless render)
  mobile <doctor|init|build|dev>     Native Android & iOS toolchain, scaffolding, and builds

FMT OPTIONS:
  --check                            Exit non-zero if any .lipos file is not formatted

PREVIEW OPTIONS:
  --component <Name>                 Component to preview (default: App or last component)
  --design <name>                    fluent | material | cupertino | cellos | classic | paper
  --dark                             Use dark palette
  --scale <factor>                   Display scale factor (default: 1.0)
  --size <WxH>                       Viewport logical size (default: 800x600)
  --png <out.png>                    Render headlessly to a PNG file and exit

MOBILE INIT OPTIONS:
  --app-id <id>       Reverse-DNS application/bundle ID (default: dev.lipos.<lib>)
  --name <name>       Human-readable application name (inferred from Cargo.toml if omitted)
  --lib-name <name>   Rust cdylib/staticlib crate name (inferred from Cargo.toml if omitted)
  --dir <path>        Project directory containing Cargo.toml (default: .)
  --force             Overwrite existing files under mobile/

MOBILE BUILD / DEV OPTIONS:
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

/// Options for `cargo lipos fmt`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FmtOptions {
    /// Only check whether files are formatted without modifying them.
    pub check: bool,
    /// Files or directories to format (defaults to `.` when empty).
    pub paths: Vec<PathBuf>,
}

/// Options for `cargo lipos preview`.
#[derive(Clone, Debug, PartialEq)]
pub struct PreviewOptions {
    /// Entry `.lipos` file path.
    pub file: PathBuf,
    /// Optional component name inside `file`.
    pub component: Option<String>,
    /// Built-in design system name (`fluent`, `material`, `cupertino`, `cellos`, `classic`, `paper`).
    pub design: String,
    /// Use dark palette instead of light.
    pub dark: bool,
    /// Logical-to-physical display scale factor.
    pub scale: f32,
    /// Logical viewport size `(width, height)`.
    pub size: (u32, u32),
    /// Optional headless PNG output path.
    pub png: Option<PathBuf>,
}

/// Parsed CLI command.
#[derive(Clone, Debug, PartialEq)]
pub enum CommandKind {
    /// Print help text.
    Help,
    /// Format `.lipos` files.
    Fmt(FmtOptions),
    /// Live preview or headless PNG render of a `.lipos` file.
    Preview(PreviewOptions),
    /// Run mobile environment checks.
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
    if first == "fmt" {
        let rest: Vec<&str> = iter.collect();
        return parse_fmt(&rest);
    }
    if first == "preview" {
        let rest: Vec<&str> = iter.collect();
        return parse_preview(&rest);
    }
    if first != "mobile" {
        return Err(format!(
            "expected subcommand `mobile`, `fmt`, or `preview`, got `{first}` (try `--help`)"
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

fn parse_fmt(args: &[&str]) -> Result<CommandKind, String> {
    let mut check = false;
    let mut paths = Vec::new();
    for &arg in args {
        match arg {
            "-h" | "--help" => return Ok(CommandKind::Help),
            "--check" => check = true,
            other if other.starts_with('-') => {
                return Err(format!("unknown option `{other}` for `fmt`"));
            }
            path => paths.push(PathBuf::from(path)),
        }
    }
    Ok(CommandKind::Fmt(FmtOptions { check, paths }))
}

fn parse_preview(args: &[&str]) -> Result<CommandKind, String> {
    let mut file: Option<PathBuf> = None;
    let mut component: Option<String> = None;
    let mut design = String::from("fluent");
    let mut dark = false;
    let mut scale = 1.0f32;
    let mut size = (800u32, 600u32);
    let mut png: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i] {
            "-h" | "--help" => return Ok(CommandKind::Help),
            "--dark" => {
                dark = true;
                i += 1;
            }
            flag @ ("--component" | "--design" | "--scale" | "--size" | "--png") => {
                let val = args
                    .get(i + 1)
                    .ok_or_else(|| format!("missing value after `{flag}`"))?;
                match flag {
                    "--component" => component = Some((*val).to_string()),
                    "--design" => design = (*val).to_string(),
                    "--scale" => {
                        scale = val
                            .parse::<f32>()
                            .map_err(|_| format!("invalid `--scale` value `{val}`"))?;
                    }
                    "--size" => {
                        let (w, h) = val
                            .split_once('x')
                            .or_else(|| val.split_once('X'))
                            .ok_or_else(|| format!("expected `--size WxH`, got `{val}`"))?;
                        let w = w
                            .parse::<u32>()
                            .map_err(|_| format!("invalid width in `--size {val}`"))?;
                        let h = h
                            .parse::<u32>()
                            .map_err(|_| format!("invalid height in `--size {val}`"))?;
                        if w == 0 || h == 0 || w > 4096 || h > 4096 {
                            return Err(format!(
                                "`--size` dimensions must be within 1..=4096, got `{val}`"
                            ));
                        }
                        size = (w, h);
                    }
                    "--png" => png = Some(PathBuf::from(val)),
                    _ => unreachable!(),
                }
                i += 2;
            }
            other if other.starts_with('-') => {
                return Err(format!("unknown option `{other}` for `preview`"));
            }
            path if file.is_none() => {
                file = Some(PathBuf::from(path));
                i += 1;
            }
            extra => {
                return Err(format!("unexpected argument `{extra}` for `preview`"));
            }
        }
    }
    let file = file.ok_or_else(|| String::from("missing `.lipos` file path for `preview`"))?;
    Ok(CommandKind::Preview(PreviewOptions {
        file,
        component,
        design,
        dark,
        scale,
        size,
        png,
    }))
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

    #[test]
    fn parses_fmt_and_preview_commands() {
        assert_eq!(
            parse_args(&s(&[
                "cargo-lipos",
                "lipos",
                "fmt",
                "--check",
                "examples/ui"
            ]))
            .unwrap(),
            CommandKind::Fmt(FmtOptions {
                check: true,
                paths: vec![PathBuf::from("examples/ui")],
            })
        );
        assert_eq!(
            parse_args(&s(&[
                "cargo-lipos",
                "preview",
                "ui/app.lipos",
                "--component",
                "Main",
                "--design",
                "paper",
                "--dark",
                "--scale",
                "2.0",
                "--size",
                "720x520",
                "--png",
                "out.png",
            ]))
            .unwrap(),
            CommandKind::Preview(PreviewOptions {
                file: PathBuf::from("ui/app.lipos"),
                component: Some(String::from("Main")),
                design: String::from("paper"),
                dark: true,
                scale: 2.0,
                size: (720, 520),
                png: Some(PathBuf::from("out.png")),
            })
        );
    }

    #[test]
    fn rejects_invalid_fmt_and_preview_options() {
        assert!(parse_args(&s(&["cargo-lipos", "fmt", "--unknown"])).is_err());
        assert!(parse_args(&s(&["cargo-lipos", "preview"])).is_err());
        assert!(parse_args(&s(&["cargo-lipos", "preview", "a.lipos", "--size", "bad"])).is_err());
        assert!(parse_args(&s(&["cargo-lipos", "preview", "a.lipos", "--bogus"])).is_err());
    }
}
