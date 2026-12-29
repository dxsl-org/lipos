// SPDX-License-Identifier: MIT OR Apache-2.0
//! Project scaffolder (`cargo lipos mobile init`) writing `mobile/android/`
//! and `mobile/ios/` from embedded templates plus single-source-of-truth
//! Kotlin/Swift/C-ABI sources from `lipos-android` and `lipos-ios`.

use std::fs;
use std::path::{Path, PathBuf};

use crate::cli::InitOptions;
use crate::templates::{self, TemplateVars};

/// Metadata inferred from a crate's `Cargo.toml` when CLI flags are omitted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CrateMetadata {
    /// Rust library name (`[lib] name` or `[package] name` with `-` -> `_`).
    pub lib_name: String,
    /// Default display name derived from the crate name.
    pub app_name: String,
}

/// Infer default crate library and display names from `<dir>/Cargo.toml`.
pub fn infer_crate_metadata(dir: &Path) -> CrateMetadata {
    let manifest_path = dir.join("Cargo.toml");
    let content = fs::read_to_string(&manifest_path).unwrap_or_default();
    let mut section = "";
    let mut pkg_name: Option<String> = None;
    let mut lib_name: Option<String> = None;

    for raw_line in content.lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.starts_with('[') && line.ends_with(']') {
            section = line;
            continue;
        }
        if let Some((key, val)) = line.split_once('=') {
            if key.trim() == "name" {
                let value = val.trim().trim_matches('"').trim_matches('\'').to_string();
                if !value.is_empty() {
                    if section == "[package]" && pkg_name.is_none() {
                        pkg_name = Some(value);
                    } else if section == "[lib]" && lib_name.is_none() {
                        lib_name = Some(value);
                    }
                }
            }
        }
    }

    let resolved_lib = lib_name
        .or_else(|| pkg_name.as_ref().map(|p| p.replace('-', "_")))
        .unwrap_or_else(|| String::from("lipos_app"));
    let app_name = to_pascal_case(pkg_name.as_deref().unwrap_or(&resolved_lib));
    CrateMetadata {
        lib_name: resolved_lib,
        app_name,
    }
}

fn to_pascal_case(input: &str) -> String {
    let mut out = String::new();
    for part in input.split(['-', '_', ' ']) {
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            out.push(first.to_ascii_uppercase());
            out.push_str(chars.as_str());
        }
    }
    if out.is_empty() {
        String::from("LiposApp")
    } else {
        out
    }
}

/// Generate `mobile/android/` and `mobile/ios/` trees under `opts.dir`.
///
/// Refuses to overwrite existing files or follow symlinks unless `opts.force`
/// is `true` (and always refuses symlinks under `mobile/`).
pub fn scaffold_project(opts: &InitOptions) -> Result<Vec<PathBuf>, String> {
    if (opts.lib_name.is_none() || opts.name.is_none()) && !opts.dir.join("Cargo.toml").is_file() {
        return Err(format!(
            "{}/Cargo.toml not found — pass `--dir` pointing to a Cargo crate or specify both `--name` and `--lib-name`",
            opts.dir.display()
        ));
    }
    let meta = infer_crate_metadata(&opts.dir);
    let lib_name = opts.lib_name.as_deref().unwrap_or(&meta.lib_name);
    let app_name = opts.name.as_deref().unwrap_or(&meta.app_name);
    let default_id = format!(
        "dev.lipos.{}",
        templates::sanitize_default_app_id_segment(lib_name)
    );
    let app_id = opts.app_id.as_deref().unwrap_or(&default_id);
    let vars = TemplateVars::new(app_id, app_name, lib_name)?;

    let mobile_root = opts.dir.join("mobile");
    ensure_no_symlink(&mobile_root)?;
    let files: Vec<(PathBuf, String, bool)> = vec![
        (
            mobile_root.join("android/settings.gradle.kts"),
            vars.render(templates::ANDROID_SETTINGS_GRADLE)?,
            false,
        ),
        (
            mobile_root.join("android/gradle.properties"),
            templates::ANDROID_GRADLE_PROPERTIES.to_string(),
            false,
        ),
        (
            mobile_root.join("android/build.gradle.kts"),
            vars.render(templates::ANDROID_ROOT_BUILD_GRADLE)?,
            false,
        ),
        (
            mobile_root.join("android/app/build.gradle.kts"),
            vars.render(templates::ANDROID_APP_BUILD_GRADLE)?,
            false,
        ),
        (
            mobile_root.join("android/app/src/main/AndroidManifest.xml"),
            vars.render(templates::ANDROID_MANIFEST)?,
            false,
        ),
        (
            mobile_root.join("android/app/src/main/java/dev/lipos/LiposActivity.kt"),
            lipos_android::KOTLIN_ACTIVITY_SOURCE.to_string(),
            false,
        ),
        (
            mobile_root.join("ios/project.yml"),
            vars.render_yaml(templates::IOS_PROJECT_YML)?,
            false,
        ),
        (
            mobile_root.join("ios/Info.plist"),
            vars.render(templates::IOS_INFO_PLIST)?,
            false,
        ),
        (
            mobile_root.join("ios/Sources/LiposShell.swift"),
            lipos_ios::SWIFT_SHELL_SOURCE.to_string(),
            false,
        ),
        (
            mobile_root.join("ios/Sources/lipos_ios.h"),
            lipos_ios::C_HEADER_SOURCE.to_string(),
            false,
        ),
        (
            mobile_root.join("ios/Sources/Bridging-Header.h"),
            vars.render(templates::IOS_BRIDGING_HEADER)?,
            false,
        ),
        (
            mobile_root.join("ios/Sources/AppMain.swift"),
            vars.render(templates::IOS_APP_MAIN_SWIFT)?,
            false,
        ),
        (
            mobile_root.join("ios/scripts/build-rust.sh"),
            vars.render(templates::IOS_BUILD_RUST_SH)?,
            true,
        ),
    ];

    for (path, _, _) in &files {
        reject_symlink_chain(&mobile_root, path)?;
        if !opts.force && fs::symlink_metadata(path).is_ok() {
            return Err(format!(
                "refusing to overwrite existing file `{}` (pass `--force` to overwrite)",
                path.display()
            ));
        }
    }

    let mut written = Vec::with_capacity(files.len());
    for (path, content, executable) in files {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("failed to create {}: {e}", parent.display()))?;
        }
        reject_symlink_chain(&mobile_root, &path)?;
        if opts.force {
            fs::write(&path, &content)
                .map_err(|e| format!("failed to write {}: {e}", path.display()))?;
        } else {
            use std::io::Write;
            let mut f = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
                .map_err(|e| format!("failed to create {}: {e}", path.display()))?;
            f.write_all(content.as_bytes())
                .map_err(|e| format!("failed to write {}: {e}", path.display()))?;
        }
        #[cfg(unix)]
        if executable {
            use std::os::unix::fs::PermissionsExt;
            let perms = fs::Permissions::from_mode(0o755);
            fs::set_permissions(&path, perms)
                .map_err(|e| format!("failed to chmod {}: {e}", path.display()))?;
        }
        #[cfg(not(unix))]
        let _ = executable;
        written.push(path);
    }

    Ok(written)
}

fn ensure_no_symlink(path: &Path) -> Result<(), String> {
    if let Ok(meta) = fs::symlink_metadata(path) {
        if meta.file_type().is_symlink() {
            return Err(format!(
                "refusing to write through symlink `{}`",
                path.display()
            ));
        }
    }
    Ok(())
}

fn reject_symlink_chain(mobile_root: &Path, target: &Path) -> Result<(), String> {
    let mut cur = target;
    loop {
        ensure_no_symlink(cur)?;
        if cur == mobile_root {
            break;
        }
        let Some(parent) = cur.parent() else {
            break;
        };
        cur = parent;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("cargo-lipos-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn scaffold_generates_valid_android_and_ios_trees_without_drift() {
        let dir = scratch_dir("init-ok");
        fs::write(
            dir.join("Cargo.toml"),
            "[package]\nname = \"my-demo\"\n\n[lib]\nname = \"my_demo\"\n",
        )
        .unwrap();

        let opts = InitOptions {
            app_id: Some("dev.lipos.mydemo".into()),
            name: Some("My Demo".into()),
            lib_name: None,
            dir: dir.clone(),
            force: false,
        };
        let written = scaffold_project(&opts).unwrap();
        assert_eq!(written.len(), 13);
        assert!(
            fs::read_to_string(dir.join("mobile/android/gradle.properties"))
                .unwrap()
                .contains("android.useAndroidX=true")
        );
        assert!(fs::read_to_string(dir.join("mobile/ios/project.yml"))
            .unwrap()
            .contains("LiposSceneDelegate"));

        // Zero unresolved placeholders across every generated file.
        for path in &written {
            let text = fs::read_to_string(path).unwrap();
            assert!(
                !text.contains("{{") && !text.contains("}}"),
                "unresolved placeholder in {}",
                path.display()
            );
        }

        // Single source of truth against adapter crates.
        assert_eq!(
            fs::read_to_string(
                dir.join("mobile/android/app/src/main/java/dev/lipos/LiposActivity.kt")
            )
            .unwrap(),
            lipos_android::KOTLIN_ACTIVITY_SOURCE
        );
        assert_eq!(
            fs::read_to_string(dir.join("mobile/ios/Sources/LiposShell.swift")).unwrap(),
            lipos_ios::SWIFT_SHELL_SOURCE
        );
        assert_eq!(
            fs::read_to_string(dir.join("mobile/ios/Sources/lipos_ios.h")).unwrap(),
            lipos_ios::C_HEADER_SOURCE
        );

        let manifest =
            fs::read_to_string(dir.join("mobile/android/app/src/main/AndroidManifest.xml"))
                .unwrap();
        assert!(manifest.contains("android:enableOnBackInvokedCallback=\"true\""));
        assert!(manifest.contains("android:value=\"my_demo\""));

        let plist = fs::read_to_string(dir.join("mobile/ios/Info.plist")).unwrap();
        assert!(plist.contains("CADisableMinimumFrameDurationOnPhone"));
        assert!(plist.contains("LiposSceneDelegate"));

        // Re-running without --force refuses overwrite; with --force succeeds.
        assert!(scaffold_project(&opts).is_err());
        let forced = InitOptions {
            force: true,
            ..opts
        };
        assert!(scaffold_project(&forced).is_ok());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_invalid_app_identifiers_and_traversal() {
        let dir = scratch_dir("init-bad-id");
        for bad in [
            "../escape",
            "nodots",
            "dev.lipos/bad",
            "dev.lipos.my-app",
            "dev.lipos.class",
            "123.lipos.app",
            "",
        ] {
            let opts = InitOptions {
                app_id: Some(bad.into()),
                name: Some("Demo".into()),
                lib_name: Some("demo".into()),
                dir: dir.clone(),
                force: false,
            };
            assert!(
                scaffold_project(&opts).is_err(),
                "expected `{bad}` to be rejected"
            );
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn single_pass_templates_prevent_nested_expansion_and_empty_slug() {
        let empty_slug = TemplateVars::new("dev.lipos.app", "123", "___").unwrap();
        assert_eq!(empty_slug.project_slug, "LiposApp");
        let nested = TemplateVars::new("dev.lipos.app", "My {{lib_name}}", "demo").unwrap();
        let rendered = nested.render("<app name=\"{{app_name}}\"/>").unwrap();
        assert_eq!(rendered, "<app name=\"My {{lib_name}}\"/>");
    }

    #[test]
    fn escapes_xml_and_yaml_names_distinctly() {
        let dir = scratch_dir("init-escape");
        let opts = InitOptions {
            app_id: Some("dev.lipos.tj".into()),
            name: Some("Tom & Jerry".into()),
            lib_name: Some("tj".into()),
            dir: dir.clone(),
            force: false,
        };
        scaffold_project(&opts).unwrap();
        let manifest_xml =
            fs::read_to_string(dir.join("mobile/android/app/src/main/AndroidManifest.xml"))
                .unwrap();
        assert!(manifest_xml.contains("Tom &amp; Jerry"));
        let plist = fs::read_to_string(dir.join("mobile/ios/Info.plist")).unwrap();
        assert!(plist.contains("Tom &amp; Jerry"));
        let project_yml = fs::read_to_string(dir.join("mobile/ios/project.yml")).unwrap();
        assert!(
            !project_yml.contains("&amp;"),
            "project.yml must not contain XML entities: {project_yml}"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn refuses_to_overwrite_broken_symlink() {
        use std::os::unix::fs::symlink;
        let dir = scratch_dir("init-symlink");
        let target_dir = dir.join("mobile/android/app");
        fs::create_dir_all(&target_dir).unwrap();
        let outside = dir.join("outside.txt");
        symlink(&outside, target_dir.join("build.gradle.kts")).unwrap();
        let opts = InitOptions {
            app_id: Some("dev.lipos.demo".into()),
            name: Some("Demo".into()),
            lib_name: Some("demo".into()),
            dir: dir.clone(),
            force: false,
        };
        assert!(scaffold_project(&opts).is_err());
        assert!(!outside.exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
