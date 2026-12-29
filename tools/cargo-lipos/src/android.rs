// SPDX-License-Identifier: MIT OR Apache-2.0
//! Android build and device/emulator launch command plans (`cargo-ndk`, Gradle, `adb`).

use std::fs;
use std::path::Path;

use crate::cli::BuildOptions;
use crate::CommandSpec;

/// Build the subprocess plan for `cargo lipos mobile build --platform android`.
pub fn plan_android_build(opts: &BuildOptions) -> Result<Vec<CommandSpec>, String> {
    let android_dir = opts.dir.join("mobile/android");
    if !android_dir.is_dir() {
        return Err(format!(
            "{} not found — run `cargo lipos mobile init --dir {}` first",
            android_dir.display(),
            opts.dir.display()
        ));
    }
    // `cargo ndk` runs with `cwd = opts.dir`, so `-o` must be relative to `opts.dir`
    // (avoiding doubled relative `--dir` prefixes).
    let mut ndk_args = vec![
        "ndk".to_string(),
        "-t".to_string(),
        "arm64-v8a".to_string(),
        "-t".to_string(),
        "x86_64".to_string(),
        "-o".to_string(),
        "mobile/android/app/src/main/jniLibs".to_string(),
        "build".to_string(),
    ];
    if opts.release {
        ndk_args.push("--release".to_string());
    }

    let gradle_program = select_gradle_program(&android_dir);
    let task = if opts.release {
        "assembleRelease"
    } else {
        "assembleDebug"
    };
    let gradle_args = vec!["-PliposSkipCargoNdk=true".to_string(), task.to_string()];

    Ok(vec![
        CommandSpec::new("cargo", ndk_args, opts.dir.clone()),
        CommandSpec::new(gradle_program, gradle_args, android_dir),
    ])
}

/// Synchronize the engine-owned `LiposActivity.kt` bridge in an existing
/// `mobile/android` tree without modifying user-owned manifests or Gradle files.
pub fn sync_android_bridge(dir: &Path) -> Result<(), String> {
    let target = dir.join("mobile/android/app/src/main/java/dev/lipos/LiposActivity.kt");
    if target.is_file() {
        let cur = fs::read_to_string(&target).unwrap_or_default();
        if cur != lipos_android::KOTLIN_ACTIVITY_SOURCE {
            fs::write(&target, lipos_android::KOTLIN_ACTIVITY_SOURCE)
                .map_err(|e| format!("failed to sync {}: {e}", target.display()))?;
        }
    }
    Ok(())
}

/// Build the subprocess plan for `cargo lipos mobile dev --platform android`.
pub fn plan_android_dev(opts: &BuildOptions) -> Result<Vec<CommandSpec>, String> {
    let mut plan = plan_android_build(opts)?;
    let android_dir = opts.dir.join("mobile/android");
    let app_id = read_android_app_id(&android_dir)?;
    let apk_rel = if opts.release {
        let signed = android_dir.join("app/build/outputs/apk/release/app-release.apk");
        let gradle =
            fs::read_to_string(android_dir.join("app/build.gradle.kts")).unwrap_or_default();
        if !signed.is_file() && !gradle.contains("signingConfig") {
            return Err(String::from(
                "`cargo lipos mobile dev --platform android --release` requires a signed release APK (`signingConfig` in mobile/android/app/build.gradle.kts); omit `--release` for debug `mobile dev`",
            ));
        }
        "mobile/android/app/build/outputs/apk/release/app-release.apk"
    } else {
        "mobile/android/app/build/outputs/apk/debug/app-debug.apk"
    };

    plan.push(CommandSpec::new(
        "adb",
        vec!["install".into(), "-r".into(), apk_rel.into()],
        opts.dir.clone(),
    ));
    plan.push(CommandSpec::new(
        "adb",
        vec![
            "shell".into(),
            "am".into(),
            "start".into(),
            "-n".into(),
            format!("{app_id}/dev.lipos.LiposActivity"),
        ],
        opts.dir.clone(),
    ));
    plan.push(CommandSpec::new(
        "adb",
        vec![
            "logcat".into(),
            "-v".into(),
            "time".into(),
            "RustStdoutStderr:V".into(),
            "Lipos:V".into(),
            "*:S".into(),
        ],
        opts.dir.clone(),
    ));
    Ok(plan)
}

fn select_gradle_program(android_dir: &Path) -> String {
    if cfg!(windows) && android_dir.join("gradlew.bat").is_file() {
        ".\\gradlew.bat".to_string()
    } else if android_dir.join("gradlew").is_file() {
        "./gradlew".to_string()
    } else {
        "gradle".to_string()
    }
}

fn read_android_app_id(android_dir: &Path) -> Result<String, String> {
    let gradle = fs::read_to_string(android_dir.join("app/build.gradle.kts"))
        .map_err(|e| format!("failed to read app/build.gradle.kts: {e}"))?;
    for line in gradle.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("applicationId") {
            if let Some((_, val)) = rest.split_once('=') {
                let id = val.trim().trim_matches('"');
                if !id.is_empty() {
                    return crate::templates::validate_app_id(id);
                }
            }
        }
    }
    Err(String::from(
        "could not determine `applicationId` from mobile/android/app/build.gradle.kts",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::{InitOptions, Platform};
    use crate::init::scaffold_project;

    #[test]
    fn android_build_and_dev_plans_use_safe_argument_vectors() {
        let dir = std::env::temp_dir().join(format!("cargo-lipos-android-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        scaffold_project(&InitOptions {
            app_id: Some("dev.lipos.testapp".into()),
            name: Some("TestApp".into()),
            lib_name: Some("test_app".into()),
            dir: dir.clone(),
            force: true,
        })
        .unwrap();

        let opts = BuildOptions {
            platform: Platform::Android,
            release: false,
            sim: false,
            dir: dir.clone(),
        };
        let build = plan_android_build(&opts).unwrap();
        assert_eq!(build.len(), 2);
        assert_eq!(build[0].program, "cargo");
        assert!(build[0].args.contains(&"arm64-v8a".to_string()));
        assert!(build[0].args.contains(&"x86_64".to_string()));
        assert_eq!(build[1].program, "gradle");
        assert!(build[1].args.contains(&"assembleDebug".to_string()));

        let dev = plan_android_dev(&opts).unwrap();
        assert_eq!(dev.len(), 5);
        assert_eq!(dev[2].program, "adb");
        assert!(dev[3]
            .args
            .contains(&"dev.lipos.testapp/dev.lipos.LiposActivity".to_string()));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_shell_injection_in_gradle_application_id() {
        let dir =
            std::env::temp_dir().join(format!("cargo-lipos-android-inj-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let app_dir = dir.join("mobile/android/app");
        fs::create_dir_all(&app_dir).unwrap();
        fs::write(
            app_dir.join("build.gradle.kts"),
            "android { defaultConfig { applicationId = \"dev.lipos.x; id > /tmp/pwn #\" } }\n",
        )
        .unwrap();
        let opts = BuildOptions {
            platform: Platform::Android,
            release: false,
            sim: false,
            dir: dir.clone(),
        };
        assert!(plan_android_dev(&opts).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn relative_dir_does_not_double_prefix_in_android_plan() {
        let base = std::env::current_dir().unwrap();
        let rel = std::path::PathBuf::from(format!(
            "target/tmp-cargo-lipos-rel-android-{}",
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

        let opts = BuildOptions {
            platform: Platform::Android,
            release: false,
            sim: false,
            dir: rel.clone(),
        };
        let dev = plan_android_dev(&opts).unwrap();
        assert_eq!(dev[0].cwd, rel);
        assert!(dev[0]
            .args
            .contains(&"mobile/android/app/src/main/jniLibs".to_string()));
        assert!(!dev[0]
            .args
            .iter()
            .any(|a| a.contains("tmp-cargo-lipos-rel-android")));
        assert_eq!(dev[2].cwd, rel);
        assert!(dev[2]
            .args
            .contains(&"mobile/android/app/build/outputs/apk/debug/app-debug.apk".to_string()));
        assert!(!dev[2]
            .args
            .iter()
            .any(|a| a.contains("tmp-cargo-lipos-rel-android")));

        let _ = fs::remove_dir_all(&abs);
    }

    #[test]
    fn rejects_unsigned_release_apk_in_android_dev() {
        let dir =
            std::env::temp_dir().join(format!("cargo-lipos-android-rel-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        scaffold_project(&InitOptions {
            app_id: Some("dev.lipos.relfail".into()),
            name: Some("RelFail".into()),
            lib_name: Some("rel_fail".into()),
            dir: dir.clone(),
            force: true,
        })
        .unwrap();

        let opts = BuildOptions {
            platform: Platform::Android,
            release: true,
            sim: false,
            dir: dir.clone(),
        };
        let err = plan_android_dev(&opts).unwrap_err();
        assert!(
            err.contains("signed release APK"),
            "unexpected error: {err}"
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
