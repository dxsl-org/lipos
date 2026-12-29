// SPDX-License-Identifier: MIT OR Apache-2.0
//! Embedded Android Gradle & iOS XcodeGen templates plus strict identifier
//! validation and single-source-of-truth Kotlin/Swift/C-header constants.

/// Android `settings.gradle.kts` template.
pub const ANDROID_SETTINGS_GRADLE: &str = include_str!("../templates/android/settings.gradle.kts");
/// Android `gradle.properties` template (enables AndroidX for AGP 8.x).
pub const ANDROID_GRADLE_PROPERTIES: &str = include_str!("../templates/android/gradle.properties");
/// Android root `build.gradle.kts` template.
pub const ANDROID_ROOT_BUILD_GRADLE: &str = include_str!("../templates/android/build.gradle.kts");
/// Android `:app` module `build.gradle.kts` template.
pub const ANDROID_APP_BUILD_GRADLE: &str =
    include_str!("../templates/android/app_build.gradle.kts");
/// Android `AndroidManifest.xml` template.
pub const ANDROID_MANIFEST: &str = include_str!("../templates/android/AndroidManifest.xml");

/// iOS `XcodeGen` `project.yml` template.
pub const IOS_PROJECT_YML: &str = include_str!("../templates/ios/project.yml");
/// iOS `Info.plist` template.
pub const IOS_INFO_PLIST: &str = include_str!("../templates/ios/Info.plist");
/// iOS `@main` `UIApplicationDelegate` Swift entrypoint template.
pub const IOS_APP_MAIN_SWIFT: &str = include_str!("../templates/ios/AppMain.swift");
/// iOS Objective-C bridging header template.
pub const IOS_BRIDGING_HEADER: &str = include_str!("../templates/ios/Bridging-Header.h");
/// iOS Cargo staticlib build script template.
pub const IOS_BUILD_RUST_SH: &str = include_str!("../templates/ios/build-rust.sh");

/// Validated template substitution parameters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TemplateVars {
    /// Reverse-DNS identifier (e.g. `dev.lipos.showcase`).
    pub app_id: String,
    /// Prefix of `app_id` before the last `.` (e.g. `dev.lipos`).
    pub bundle_prefix: String,
    /// Human-readable display name (XML-escaped when rendered).
    pub app_name: String,
    /// ASCII identifier safe for Xcode/Gradle project names (e.g. `MobileShowcase`).
    pub project_slug: String,
    /// Rust library name (`lib<lib_name>.so` / `lib<lib_name>.a`).
    pub lib_name: String,
}

impl TemplateVars {
    /// Validate `app_id`, `app_name`, and `lib_name` and build [`TemplateVars`].
    pub fn new(app_id: &str, app_name: &str, lib_name: &str) -> Result<Self, String> {
        let app_id = validate_app_id(app_id)?;
        let lib_name = validate_lib_name(lib_name)?;
        let app_name = validate_app_name(app_name)?;
        let bundle_prefix = app_id
            .rsplit_once('.')
            .map(|(prefix, _)| prefix.to_string())
            .unwrap_or_else(|| app_id.clone());
        let project_slug = slugify_project(&app_name, &lib_name);
        Ok(Self {
            app_id,
            bundle_prefix,
            app_name,
            project_slug,
            lib_name,
        })
    }

    /// Substitute all `{{...}}` placeholders in `template` in a single pass
    /// (preventing second-order expansion from user values) and assert none remain,
    /// using XML escaping for `app_name`.
    pub fn render(&self, template: &str) -> Result<String, String> {
        self.render_with_name(template, &xml_escape(&self.app_name))
    }

    /// Substitute all `{{...}}` placeholders in a YAML template (`project.yml`),
    /// escaping `app_name` for YAML double-quoted strings rather than XML entities.
    pub fn render_yaml(&self, template: &str) -> Result<String, String> {
        self.render_with_name(template, &yaml_double_quoted_escape(&self.app_name))
    }

    fn render_with_name(&self, template: &str, escaped_name: &str) -> Result<String, String> {
        let mut out = String::with_capacity(template.len() + 64);
        let mut rest = template;
        while let Some(start) = rest.find("{{") {
            out.push_str(&rest[..start]);
            let after_open = &rest[start + 2..];
            let Some(end) = after_open.find("}}") else {
                return Err(String::from(
                    "unterminated `{{` template placeholder in template",
                ));
            };
            let key = &after_open[..end];
            let val = match key {
                "app_id" => self.app_id.as_str(),
                "bundle_prefix" => self.bundle_prefix.as_str(),
                "app_name" => escaped_name,
                "project_slug" => self.project_slug.as_str(),
                "lib_name" => self.lib_name.as_str(),
                other => {
                    return Err(format!("unknown template placeholder `{{{{{other}}}}}`"));
                }
            };
            out.push_str(val);
            rest = &after_open[end + 2..];
        }
        if rest.contains("}}") {
            return Err(String::from("stray `}}` template token in template"));
        }
        out.push_str(rest);
        Ok(out)
    }
}

const JAVA_KEYWORDS: &[&str] = &[
    "abstract",
    "assert",
    "boolean",
    "break",
    "byte",
    "case",
    "catch",
    "char",
    "class",
    "const",
    "continue",
    "default",
    "do",
    "double",
    "else",
    "enum",
    "extends",
    "final",
    "finally",
    "float",
    "for",
    "goto",
    "if",
    "implements",
    "import",
    "instanceof",
    "int",
    "interface",
    "long",
    "native",
    "new",
    "package",
    "private",
    "protected",
    "public",
    "return",
    "short",
    "static",
    "strictfp",
    "super",
    "switch",
    "synchronized",
    "this",
    "throw",
    "throws",
    "transient",
    "try",
    "void",
    "volatile",
    "while",
];

/// Validate a reverse-DNS application/bundle ID safe for both Android Gradle
/// `namespace` and iOS `CFBundleIdentifier` (e.g. `dev.lipos.showcase`).
pub fn validate_app_id(raw: &str) -> Result<String, String> {
    let id = raw.trim();
    if id.is_empty() || id.contains("..") || id.contains('/') || id.contains('\\') {
        return Err(format!(
            "invalid app id `{raw}`: contains forbidden path tokens"
        ));
    }
    let parts: Vec<&str> = id.split('.').collect();
    if parts.len() < 2 {
        return Err(format!(
            "invalid app id `{raw}`: expected reverse-DNS with at least two dot-separated segments"
        ));
    }
    for seg in &parts {
        let mut chars = seg.chars();
        let Some(first) = chars.next() else {
            return Err(format!("invalid app id `{raw}`: empty segment"));
        };
        if !first.is_ascii_alphabetic() {
            return Err(format!(
                "invalid app id `{raw}`: segment `{seg}` must start with an ASCII letter"
            ));
        }
        if !chars.all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return Err(format!(
                "invalid app id `{raw}`: segment `{seg}` must contain only ASCII letters, digits, or `_`"
            ));
        }
        if JAVA_KEYWORDS.contains(seg) {
            return Err(format!(
                "invalid app id `{raw}`: segment `{seg}` is a reserved Java/Kotlin keyword"
            ));
        }
    }
    Ok(id.to_string())
}

/// Validate a Rust `cdylib`/`staticlib` library name (`[A-Za-z_][A-Za-z0-9_]*`).
pub fn validate_lib_name(raw: &str) -> Result<String, String> {
    let name = raw.trim();
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return Err(String::from("invalid lib name: must not be empty"));
    };
    if !(first.is_ascii_alphabetic() || first == '_')
        || !chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return Err(format!(
            "invalid lib name `{raw}`: must match [A-Za-z_][A-Za-z0-9_]*"
        ));
    }
    Ok(name.to_string())
}

/// Validate an Xcode/Gradle project slug (`[A-Za-z][A-Za-z0-9_-]*`) safe for
/// file paths and subprocess flags (rejecting leading `-`, `/`, `\`, `..`).
pub fn validate_project_slug(raw: &str) -> Result<String, String> {
    let slug = raw.trim();
    let mut chars = slug.chars();
    let Some(first) = chars.next() else {
        return Err(String::from("invalid project slug: must not be empty"));
    };
    if !first.is_ascii_alphabetic()
        || !chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
    {
        return Err(format!(
            "invalid project slug `{raw}`: must match [A-Za-z][A-Za-z0-9_-]*"
        ));
    }
    Ok(slug.to_string())
}

fn validate_app_name(raw: &str) -> Result<String, String> {
    let name = raw.trim();
    if name.is_empty() || name.chars().any(|c| c.is_control()) {
        return Err(format!(
            "invalid app name `{raw}`: must be non-empty without control characters"
        ));
    }
    Ok(name.to_string())
}

fn slugify_project(app_name: &str, fallback: &str) -> String {
    let clean = |s: &str| -> String {
        s.chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .skip_while(|c| !c.is_ascii_alphabetic())
            .collect()
    };
    let primary = clean(app_name);
    if !primary.is_empty() {
        return primary;
    }
    let secondary = clean(fallback);
    if !secondary.is_empty() {
        return secondary;
    }
    String::from("LiposApp")
}

fn xml_escape(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn yaml_double_quoted_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            c => out.push(c),
        }
    }
    out
}

/// Sanitize a crate `lib_name` into a valid Java/Android package segment
/// (non-empty, ASCII lowercase alphanumeric, not starting with a digit, not a Java keyword).
pub(crate) fn sanitize_default_app_id_segment(lib_name: &str) -> String {
    let mut seg: String = lib_name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    if seg.is_empty()
        || !seg.as_bytes()[0].is_ascii_alphabetic()
        || JAVA_KEYWORDS.contains(&seg.as_str())
    {
        seg = format!("app{seg}");
    }
    seg
}
