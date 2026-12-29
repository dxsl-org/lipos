// SPDX-License-Identifier: MIT OR Apache-2.0
//! iOS build and Simulator launch command plans (`cargo`, `xcodegen`, `xcodebuild`, `xcrun simctl`).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::cli::BuildOptions;
use crate::init::infer_crate_metadata;
use crate::{execute_plan, CommandSpec};

/// Target Rust triple for iOS builds.
pub fn ios_target(sim: bool) -> &'static str {
    if sim {
        "aarch64-apple-ios-sim"
    } else {
        "aarch64-apple-ios"
    }
}

/// Build the subprocess plan for `cargo lipos mobile build --platform ios`.
pub fn plan_ios_build(opts: &BuildOptions) -> Result<Vec<CommandSpec>, String> {
    let ios_dir = opts.dir.join("mobile/ios");
    if !ios_dir.is_dir() {
        return Err(format!(
            "{} not found — run `cargo lipos mobile init --dir {}` first",
            ios_dir.display(),
            opts.dir.display()
        ));
    }
    let target = ios_target(opts.sim);
    let mut cargo_args = vec![
        "build".to_string(),
        "--lib".to_string(),
        "--target".to_string(),
        target.to_string(),
    ];
    if opts.release {
        cargo_args.push("--release".to_string());
    }

    let project_slug = read_ios_project_slug(&ios_dir)?;
    let config = if opts.release { "Release" } else { "Debug" };
    let sdk = if opts.sim {
        "iphonesimulator"
    } else {
        "iphoneos"
    };

    let mut plan = vec![CommandSpec::new("cargo", cargo_args, opts.dir.clone())];
    if ios_dir.join("project.yml").is_file() {
        plan.push(CommandSpec::new(
            "xcodegen",
            vec!["generate".to_string()],
            ios_dir.clone(),
        ));
    }
    plan.push(CommandSpec::new(
        "xcodebuild",
        vec![
            "-project".into(),
            format!("{project_slug}.xcodeproj"),
            "-scheme".into(),
            project_slug,
            "-configuration".into(),
            config.into(),
            "-sdk".into(),
            sdk.into(),
            "-derivedDataPath".into(),
            "build".into(),
            "ARCHS=arm64".into(),
            "CODE_SIGNING_ALLOWED=NO".into(),
            "build".into(),
        ],
        ios_dir,
    ));
    Ok(plan)
}

/// Build the subprocess plan for `cargo lipos mobile dev --platform ios`.
pub fn plan_ios_dev(opts: &BuildOptions) -> Result<Vec<CommandSpec>, String> {
    if !opts.sim {
        return Err(String::from(
            "`cargo lipos mobile dev --platform ios --device` requires Xcode code signing and `xcrun devicectl`; omit `--device` to run on Simulator or open `mobile/ios/*.xcodeproj` in Xcode",
        ));
    }
    let mut plan = plan_ios_build(opts)?;
    let ios_dir = opts.dir.join("mobile/ios");
    let project_slug = read_ios_project_slug(&ios_dir)?;
    let app_id = read_ios_bundle_id(&ios_dir)?;
    let config = if opts.release { "Release" } else { "Debug" };
    let sdk = if opts.sim {
        "iphonesimulator"
    } else {
        "iphoneos"
    };
    // `xcrun simctl install` runs with `cwd = opts.dir`, so pass a path relative
    // to `opts.dir` (avoiding doubled relative `--dir` prefixes).
    let app_bundle = format!("mobile/ios/build/Build/Products/{config}-{sdk}/{project_slug}.app");

    plan.push(CommandSpec::new(
        "xcrun",
        vec![
            "simctl".into(),
            "install".into(),
            "booted".into(),
            app_bundle,
        ],
        opts.dir.clone(),
    ));
    plan.push(CommandSpec::new(
        "xcrun",
        vec![
            "simctl".into(),
            "launch".into(),
            "--console-pty".into(),
            "booted".into(),
            app_id,
        ],
        opts.dir.clone(),
    ));
    Ok(plan)
}

/// Synchronize the engine-owned `LiposShell.swift` and `lipos_ios.h` bridges
/// in an existing `mobile/ios` tree without touching user-owned `project.yml` or `Info.plist`.
pub fn sync_ios_bridges(dir: &Path) -> Result<(), String> {
    for (rel, expected) in [
        (
            "mobile/ios/Sources/LiposShell.swift",
            lipos_ios::SWIFT_SHELL_SOURCE,
        ),
        ("mobile/ios/Sources/lipos_ios.h", lipos_ios::C_HEADER_SOURCE),
    ] {
        let target = dir.join(rel);
        if target.is_file() {
            let cur = fs::read_to_string(&target).unwrap_or_default();
            if cur != expected {
                fs::write(&target, expected)
                    .map_err(|e| format!("failed to sync {}: {e}", target.display()))?;
            }
        }
    }
    Ok(())
}

/// Execute an iOS build, staging `lib<crate>.a` into `mobile/ios/libs/` between
/// `cargo build` and `xcodebuild`.
pub fn run_ios_build(opts: &BuildOptions) -> Result<(), String> {
    sync_ios_bridges(&opts.dir)?;
    let plan = plan_ios_build(opts)?;
    execute_plan(&plan[..1])?;
    stage_ios_staticlib(opts)?;
    execute_plan(&plan[1..])
}

/// Execute an iOS dev build + simulator install & launch.
pub fn run_ios_dev(opts: &BuildOptions) -> Result<(), String> {
    sync_ios_bridges(&opts.dir)?;
    let plan = plan_ios_dev(opts)?;
    execute_plan(&plan[..1])?;
    stage_ios_staticlib(opts)?;
    execute_plan(&plan[1..])
}

fn stage_ios_staticlib(opts: &BuildOptions) -> Result<(), String> {
    let ios_dir = opts.dir.join("mobile/ios");
    let raw_lib_name = match read_ios_lib_name(&ios_dir)? {
        Some(name) => name,
        None => infer_crate_metadata(&opts.dir).lib_name,
    };
    let lib_name = crate::templates::validate_lib_name(&raw_lib_name)?;
    let target = ios_target(opts.sim);
    let profile = if opts.release { "release" } else { "debug" };
    let target_dir = resolve_cargo_target_dir(&opts.dir)?;
    let lib_file = format!("lib{lib_name}.a");
    let src = target_dir.join(target).join(profile).join(&lib_file);
    let libs_dir = ios_dir.join("libs");
    fs::create_dir_all(&libs_dir)
        .map_err(|e| format!("failed to create {}: {e}", libs_dir.display()))?;
    let dst = libs_dir.join(&lib_file);
    fs::copy(&src, &dst)
        .map_err(|e| format!("failed to copy {} -> {}: {e}", src.display(), dst.display()))?;
    Ok(())
}

fn read_ios_lib_name(ios_dir: &Path) -> Result<Option<String>, String> {
    let Ok(yml) = fs::read_to_string(ios_dir.join("project.yml")) else {
        return Ok(None);
    };
    for line in yml.lines() {
        let trimmed = line.trim().trim_start_matches('-').trim().trim_matches('"');
        if let Some(name) = trimmed.strip_prefix("-l") {
            if !name.is_empty() {
                return crate::templates::validate_lib_name(name).map(Some);
            }
        }
    }
    Ok(None)
}

fn resolve_cargo_target_dir(dir: &Path) -> Result<PathBuf, String> {
    if let Ok(explicit) = std::env::var("CARGO_TARGET_DIR") {
        if !explicit.is_empty() {
            let p = PathBuf::from(explicit);
            return Ok(if p.is_absolute() { p } else { dir.join(p) });
        }
    }
    let out = Command::new("cargo")
        .args(["metadata", "--format-version", "1", "--no-deps"])
        .current_dir(dir)
        .output()
        .map_err(|e| format!("failed to run `cargo metadata`: {e}"))?;
    if !out.status.success() {
        return Err(String::from("`cargo metadata` failed"));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    extract_json_string_field(&text, "target_directory").map(PathBuf::from)
}

fn extract_json_string_field(json: &str, key: &str) -> Result<String, String> {
    let marker = format!("\"{key}\":\"");
    let start = json
        .find(&marker)
        .ok_or_else(|| format!("could not find `{key}` in `cargo metadata`"))?
        + marker.len();
    let mut out = String::new();
    let mut chars = json[start..].chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Ok(out),
            '\\' => match chars.next() {
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some('/') => out.push('/'),
                Some(other) => out.push(other),
                None => break,
            },
            other => out.push(other),
        }
    }
    Err(format!("unterminated `{key}` string in `cargo metadata`"))
}

fn read_ios_project_slug(ios_dir: &Path) -> Result<String, String> {
    let yml = fs::read_to_string(ios_dir.join("project.yml"))
        .map_err(|e| format!("failed to read mobile/ios/project.yml: {e}"))?;
    for line in yml.lines() {
        if let Some(rest) = line.trim().strip_prefix("name:") {
            let slug = rest.trim().trim_matches('"').trim_matches('\'');
            if !slug.is_empty() {
                return crate::templates::validate_project_slug(slug);
            }
        }
    }
    Err(String::from(
        "could not determine `name` in mobile/ios/project.yml",
    ))
}

fn read_ios_bundle_id(ios_dir: &Path) -> Result<String, String> {
    let yml = fs::read_to_string(ios_dir.join("project.yml"))
        .map_err(|e| format!("failed to read mobile/ios/project.yml: {e}"))?;
    for line in yml.lines() {
        if let Some(rest) = line.trim().strip_prefix("PRODUCT_BUNDLE_IDENTIFIER:") {
            let id = rest.trim().trim_matches('"').trim_matches('\'');
            if !id.is_empty() {
                return crate::templates::validate_app_id(id);
            }
        }
    }
    Err(String::from(
        "could not determine `PRODUCT_BUNDLE_IDENTIFIER` in mobile/ios/project.yml",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::{InitOptions, Platform};
    use crate::init::scaffold_project;

    #[test]
    fn ios_build_and_dev_plans_target_simulator_and_device_cleanly() {
        let dir = std::env::temp_dir().join(format!("cargo-lipos-ios-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        scaffold_project(&InitOptions {
            app_id: Some("dev.lipos.showcase".into()),
            name: Some("Mobile Showcase".into()),
            lib_name: Some("lipos_mobile_showcase".into()),
            dir: dir.clone(),
            force: true,
        })
        .unwrap();

        let sim_opts = BuildOptions {
            platform: Platform::Ios,
            release: false,
            sim: true,
            dir: dir.clone(),
        };
        let plan = plan_ios_build(&sim_opts).unwrap();
        assert_eq!(plan.len(), 3);
        assert_eq!(plan[0].program, "cargo");
        assert!(plan[0].args.contains(&"aarch64-apple-ios-sim".to_string()));
        assert_eq!(plan[1].program, "xcodegen");
        assert_eq!(plan[2].program, "xcodebuild");
        assert!(plan[2].args.contains(&"iphonesimulator".to_string()));
        assert!(plan[2]
            .args
            .contains(&"MobileShowcase.xcodeproj".to_string()));

        let dev = plan_ios_dev(&sim_opts).unwrap();
        assert_eq!(dev.len(), 5);
        assert_eq!(dev[3].program, "xcrun");
        assert!(dev[4].args.contains(&"dev.lipos.showcase".to_string()));

        let device_opts = BuildOptions {
            sim: false,
            ..sim_opts
        };
        assert!(plan_ios_dev(&device_opts).is_err());

        assert_eq!(
            extract_json_string_field(
                r#"{"target_directory":"C:\\work\\target"}"#,
                "target_directory"
            )
            .unwrap(),
            r"C:\work\target"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn relative_dir_and_malicious_project_yml_are_handled_safely() {
        let base = std::env::current_dir().unwrap();
        let rel = std::path::PathBuf::from(format!(
            "target/tmp-cargo-lipos-rel-ios-{}",
            std::process::id()
        ));
        let abs = base.join(&rel);
        let _ = fs::remove_dir_all(&abs);
        fs::create_dir_all(&abs).unwrap();
        scaffold_project(&InitOptions {
            app_id: Some("dev.lipos.reltest".into()),
            name: Some("RelTest".into()),
            lib_name: Some("rel_test".into()),
            dir: abs.clone(),
            force: true,
        })
        .unwrap();

        let sim_opts = BuildOptions {
            platform: Platform::Ios,
            release: false,
            sim: true,
            dir: rel.clone(),
        };
        let dev = plan_ios_dev(&sim_opts).unwrap();
        assert_eq!(dev[3].cwd, rel);
        assert!(dev[3].args.contains(
            &"mobile/ios/build/Build/Products/Debug-iphonesimulator/RelTest.app".to_string()
        ));
        assert!(!dev[3]
            .args
            .iter()
            .any(|a| a.contains("tmp-cargo-lipos-rel-ios")));

        // Malicious `-l../../pwn` in project.yml must be rejected.
        let ios_dir = abs.join("mobile/ios");
        fs::write(
            ios_dir.join("project.yml"),
            "name: RelTest\nPRODUCT_BUNDLE_IDENTIFIER: dev.lipos.reltest\n- \"-l../../pwn\"\n",
        )
        .unwrap();
        assert!(read_ios_lib_name(&ios_dir).is_err());

        // Leading-dash flag injection in project slug must be rejected.
        fs::write(
            ios_dir.join("project.yml"),
            "name: --evil-flag\nPRODUCT_BUNDLE_IDENTIFIER: dev.lipos.reltest\n",
        )
        .unwrap();
        assert!(read_ios_project_slug(&ios_dir).is_err());

        // Path traversal / flag injection in bundle id must be rejected.
        fs::write(
            ios_dir.join("project.yml"),
            "name: RelTest\nPRODUCT_BUNDLE_IDENTIFIER: ../evil\n",
        )
        .unwrap();
        assert!(read_ios_bundle_id(&ios_dir).is_err());

        let _ = fs::remove_dir_all(&abs);
    }
}
