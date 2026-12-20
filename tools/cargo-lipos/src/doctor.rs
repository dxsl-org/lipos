// SPDX-License-Identifier: MIT OR Apache-2.0
//! Environment diagnostics (`cargo lipos mobile doctor`) with an injectable
//! [`Probe`] trait so every check is unit-tested without real mobile SDKs.

use std::fmt;
use std::path::Path;
use std::process::Command;

/// Status of one prerequisite check.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckStatus {
    /// Prerequisite found and usable.
    Ok,
    /// Prerequisite missing (includes remediation advice).
    Missing,
    /// Informational note (e.g., iOS simulator requires macOS).
    Info,
}

/// One diagnostic line produced by [`run_doctor`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckItem {
    /// Short label (e.g. `rustup target aarch64-linux-android`).
    pub name: String,
    /// Outcome.
    pub status: CheckStatus,
    /// Observed path/version or reason.
    pub detail: String,
    /// Optional command or setup instruction when [`CheckStatus::Missing`].
    pub remediation: Option<String>,
}

/// Aggregated doctor report across Rust targets, Android, and iOS.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DoctorReport {
    /// Individual diagnostic items.
    pub items: Vec<CheckItem>,
}

impl DoctorReport {
    /// Count how many checks are [`CheckStatus::Missing`].
    pub fn missing_count(&self) -> usize {
        self.items
            .iter()
            .filter(|i| i.status == CheckStatus::Missing)
            .count()
    }
}

impl fmt::Display for DoctorReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "Lipos Mobile Doctor")?;
        writeln!(f, "===================")?;
        for item in &self.items {
            let tag = match item.status {
                CheckStatus::Ok => "[OK]  ",
                CheckStatus::Missing => "[MISS]",
                CheckStatus::Info => "[INFO]",
            };
            writeln!(f, "{tag} {}: {}", item.name, item.detail)?;
            if let Some(fix) = &item.remediation {
                writeln!(f, "       fix: {fix}")?;
            }
        }
        Ok(())
    }
}

/// Host environment probe abstracted for deterministic unit tests.
pub trait Probe {
    /// Read an environment variable.
    fn env(&self, key: &str) -> Option<String>;
    /// Return whether `path` exists as a directory.
    fn is_dir(&self, path: &Path) -> bool;
    /// Run `program` with `args` and return combined stdout/stderr on exit 0.
    fn run(&self, program: &str, args: &[&str]) -> Option<String>;
}

/// Real host [`Probe`] backed by `std::env` and `std::process::Command`.
pub struct SystemProbe;

impl Probe for SystemProbe {
    fn env(&self, key: &str) -> Option<String> {
        std::env::var(key).ok().filter(|v| !v.is_empty())
    }

    fn is_dir(&self, path: &Path) -> bool {
        path.is_dir()
    }

    fn run(&self, program: &str, args: &[&str]) -> Option<String> {
        let out = Command::new(program).args(args).output().ok()?;
        if !out.status.success() {
            return None;
        }
        let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !stdout.is_empty() {
            Some(stdout)
        } else {
            Some(String::from_utf8_lossy(&out.stderr).trim().to_string())
        }
    }
}

const REQUIRED_TARGETS: [(&str, &str); 4] = [
    ("aarch64-linux-android", "Android arm64 devices"),
    ("x86_64-linux-android", "Android x86_64 emulator"),
    ("aarch64-apple-ios", "iOS arm64 devices"),
    ("aarch64-apple-ios-sim", "iOS Apple Silicon simulator"),
];

/// Run all mobile toolchain checks using `probe` on `host_os` (`"linux"`, `"macos"`, `"windows"`).
pub fn run_doctor(probe: &dyn Probe, host_os: &str) -> DoctorReport {
    let mut items = Vec::new();

    // 1. Rustup mobile targets
    let installed_targets = probe
        .run("rustup", &["target", "list", "--installed"])
        .unwrap_or_default();
    let installed: Vec<&str> = installed_targets.lines().map(str::trim).collect();
    for (triple, purpose) in REQUIRED_TARGETS {
        if installed.contains(&triple) {
            items.push(CheckItem {
                name: format!("rustup target {triple}"),
                status: CheckStatus::Ok,
                detail: format!("installed ({purpose})"),
                remediation: None,
            });
        } else {
            items.push(CheckItem {
                name: format!("rustup target {triple}"),
                status: CheckStatus::Missing,
                detail: format!("not installed ({purpose})"),
                remediation: Some(format!("rustup target add {triple}")),
            });
        }
    }

    // 2. Android SDK & NDK
    let android_home = probe
        .env("ANDROID_HOME")
        .or_else(|| probe.env("ANDROID_SDK_ROOT"));
    match &android_home {
        Some(dir) if probe.is_dir(Path::new(dir)) => items.push(CheckItem {
            name: "Android SDK".into(),
            status: CheckStatus::Ok,
            detail: dir.clone(),
            remediation: None,
        }),
        _ => items.push(CheckItem {
            name: "Android SDK".into(),
            status: CheckStatus::Missing,
            detail: "ANDROID_HOME / ANDROID_SDK_ROOT not set to an existing directory".into(),
            remediation: Some(
                "Install Android SDK command-line tools and export ANDROID_HOME=<sdk-path>".into(),
            ),
        }),
    }

    let ndk_home = probe
        .env("ANDROID_NDK_HOME")
        .or_else(|| probe.env("ANDROID_NDK_ROOT"))
        .or_else(|| probe.env("ANDROID_NDK_LATEST_HOME"))
        .or_else(|| {
            android_home
                .as_ref()
                .map(|sdk| format!("{sdk}/ndk"))
                .filter(|p| probe.is_dir(Path::new(p)))
        });
    match ndk_home {
        Some(dir) if probe.is_dir(Path::new(&dir)) => items.push(CheckItem {
            name: "Android NDK".into(),
            status: CheckStatus::Ok,
            detail: dir,
            remediation: None,
        }),
        _ => items.push(CheckItem {
            name: "Android NDK".into(),
            status: CheckStatus::Missing,
            detail: "ANDROID_NDK_HOME not found".into(),
            remediation: Some(
                "sdkmanager \"ndk;27.2.12479018\" && export ANDROID_NDK_HOME=$ANDROID_HOME/ndk/27.2.12479018"
                    .into(),
            ),
        }),
    }

    check_tool(
        &mut items,
        probe,
        "cargo-ndk",
        "cargo",
        &["ndk", "--version"],
        "cargo install cargo-ndk",
    );
    check_tool(
        &mut items,
        probe,
        "Java (JDK 17+)",
        "java",
        &["-version"],
        "Install Temurin / OpenJDK 17+ and ensure `java` is on PATH",
    );
    check_tool(
        &mut items,
        probe,
        "Gradle",
        "gradle",
        &["--version"],
        "Install Gradle 8+ or provide `./gradlew` inside mobile/android/",
    );

    // 3. iOS toolchain
    if host_os == "macos" {
        check_tool(
            &mut items,
            probe,
            "Xcode (xcodebuild)",
            "xcodebuild",
            &["-version"],
            "Install Xcode from the App Store and run `sudo xcode-select -s /Applications/Xcode.app`",
        );
        check_tool(
            &mut items,
            probe,
            "XcodeGen",
            "xcodegen",
            &["--version"],
            "brew install xcodegen",
        );
        check_tool(
            &mut items,
            probe,
            "iOS Simulator (xcrun simctl)",
            "xcrun",
            &["simctl", "help"],
            "Install an iOS Simulator runtime in Xcode -> Settings -> Components",
        );
    } else {
        items.push(CheckItem {
            name: "iOS Simulator / Xcode".into(),
            status: CheckStatus::Info,
            detail: format!(
                "host is `{host_os}` — Xcode/simctl builds require macOS; Rust `cargo check --target aarch64-apple-ios` still works here"
            ),
            remediation: None,
        });
    }

    DoctorReport { items }
}

fn check_tool(
    items: &mut Vec<CheckItem>,
    probe: &dyn Probe,
    label: &str,
    program: &str,
    args: &[&str],
    fix: &str,
) {
    match probe.run(program, args) {
        Some(out) => {
            let first_line = out.lines().next().unwrap_or("found").trim().to_string();
            items.push(CheckItem {
                name: label.into(),
                status: CheckStatus::Ok,
                detail: first_line,
                remediation: None,
            });
        }
        None => items.push(CheckItem {
            name: label.into(),
            status: CheckStatus::Missing,
            detail: format!("`{label}` not found or unavailable"),
            remediation: Some(fix.into()),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    struct MockProbe {
        envs: HashMap<String, String>,
        dirs: Vec<String>,
        cmds: HashMap<String, String>,
    }

    impl Probe for MockProbe {
        fn env(&self, key: &str) -> Option<String> {
            self.envs.get(key).cloned()
        }
        fn is_dir(&self, path: &Path) -> bool {
            self.dirs.iter().any(|d| Path::new(d) == path)
        }
        fn run(&self, program: &str, args: &[&str]) -> Option<String> {
            let key = format!("{program} {}", args.join(" "));
            self.cmds.get(&key).cloned()
        }
    }

    #[test]
    fn doctor_reports_all_ok_when_macos_environment_is_complete() {
        let probe = MockProbe {
            envs: HashMap::from([
                ("ANDROID_HOME".into(), "/sdk".into()),
                ("ANDROID_NDK_HOME".into(), "/sdk/ndk/27".into()),
            ]),
            dirs: vec!["/sdk".into(), "/sdk/ndk/27".into()],
            cmds: HashMap::from([
                (
                    "rustup target list --installed".into(),
                    "aarch64-linux-android\nx86_64-linux-android\naarch64-apple-ios\naarch64-apple-ios-sim\n".into(),
                ),
                ("cargo ndk --version".into(), "cargo-ndk 3.5.4".into()),
                ("java -version".into(), "openjdk version \"17.0.12\"".into()),
                ("gradle --version".into(), "Gradle 8.9".into()),
                ("xcodebuild -version".into(), "Xcode 16.2".into()),
                ("xcodegen --version".into(), "Version: 2.42.0".into()),
                ("xcrun simctl help".into(), "usage: simctl".into()),
            ]),
        };
        let report = run_doctor(&probe, "macos");
        assert_eq!(report.missing_count(), 0);
        assert!(report.to_string().contains("Xcode 16.2"));
    }

    #[test]
    fn doctor_emits_remediation_commands_when_tools_are_missing() {
        let probe = MockProbe {
            envs: HashMap::new(),
            dirs: Vec::new(),
            cmds: HashMap::new(),
        };
        let report = run_doctor(&probe, "linux");
        assert!(report.missing_count() >= 9);
        let text = report.to_string();
        assert!(text.contains("rustup target add aarch64-linux-android"));
        assert!(text.contains("cargo install cargo-ndk"));
        assert!(text.contains("[INFO] iOS Simulator / Xcode"));
    }
}
