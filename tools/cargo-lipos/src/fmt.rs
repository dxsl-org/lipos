// SPDX-License-Identifier: MIT OR Apache-2.0
//! `cargo lipos fmt [--check] [PATH...]`: format `.lipos` UI files in place or verify formatting.

use std::fs;
use std::path::{Path, PathBuf};

use crate::cli::FmtOptions;

/// Collect all `.lipos` files under `paths` (recursing into directories, skipping `target`/`.git`/`node_modules`).
pub fn collect_lipos_files(paths: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut out = Vec::new();
    let roots: Vec<PathBuf> = if paths.is_empty() {
        vec![PathBuf::from(".")]
    } else {
        paths.to_vec()
    };
    for root in &roots {
        if root.is_file() {
            out.push(root.clone());
        } else if root.is_dir() {
            walk_dir(root, &mut out)?;
        } else {
            return Err(format!("path `{}` does not exist", root.display()));
        }
    }
    out.sort();
    out.dedup();
    Ok(out)
}

fn walk_dir(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = fs::read_dir(dir)
        .map_err(|e| format!("failed to read directory {}: {e}", dir.display()))?;
    for entry in entries {
        let entry = entry
            .map_err(|e| format!("failed to read directory entry in {}: {e}", dir.display()))?;
        let ft = entry
            .file_type()
            .map_err(|e| format!("failed to inspect {}: {e}", entry.path().display()))?;
        if ft.is_symlink() {
            continue;
        }
        let path = entry.path();
        if ft.is_dir() {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if matches!(name, "target" | ".git" | "node_modules" | "build") {
                continue;
            }
            walk_dir(&path, out)?;
        } else if ft.is_file() && path.extension().and_then(|e| e.to_str()) == Some("lipos") {
            out.push(path);
        }
    }
    Ok(())
}

/// Run `cargo lipos fmt`. Returns `(checked_count, changed_files)`.
pub fn run_fmt(opts: &FmtOptions) -> Result<(usize, Vec<PathBuf>), String> {
    let files = collect_lipos_files(&opts.paths)?;
    let mut planned: Vec<(PathBuf, String)> = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    for file in &files {
        let src = match fs::read_to_string(file) {
            Ok(s) => s,
            Err(e) => {
                errors.push(format!("failed to read {}: {e}", file.display()));
                continue;
            }
        };
        let formatted = match lipos_compiler::format::format_source(&src) {
            Ok(f) => f,
            Err(d) => {
                errors.push(format!("{}: {d}", file.display()));
                continue;
            }
        };
        let normalized_src = src.replace("\r\n", "\n");
        if formatted != normalized_src {
            planned.push((file.clone(), formatted));
        }
    }
    if !errors.is_empty() {
        return Err(errors.join("\n"));
    }
    let changed: Vec<PathBuf> = planned.iter().map(|(p, _)| p.clone()).collect();
    if opts.check && !changed.is_empty() {
        let list: Vec<String> = changed
            .iter()
            .map(|p| format!("  {}", p.display()))
            .collect();
        return Err(format!(
            "{} .lipos file(s) need formatting:\n{}",
            changed.len(),
            list.join("\n")
        ));
    }
    if !opts.check {
        for (file, formatted) in &planned {
            let parent = file.parent().unwrap_or_else(|| Path::new("."));
            let tmp = parent.join(format!(
                ".{}.lipos-fmt-{}.tmp",
                file.file_name().and_then(|n| n.to_str()).unwrap_or("file"),
                std::process::id()
            ));
            fs::write(&tmp, formatted)
                .map_err(|e| format!("failed to write temp file {}: {e}", tmp.display()))?;
            if let Err(e) = fs::rename(&tmp, file) {
                let _ = fs::remove_file(&tmp);
                return Err(format!("failed to replace {}: {e}", file.display()));
            }
        }
    }
    Ok((files.len(), changed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_file_and_passes_check_mode() {
        let dir = std::env::temp_dir().join(format!("cargo-lipos-fmt-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("demo.lipos");
        fs::write(
            &file,
            "component Demo{pub property<int> n:0;Text{text:\"\\{n}\";}}\n",
        )
        .unwrap();

        let check_opts = FmtOptions {
            check: true,
            paths: vec![dir.clone()],
        };
        assert!(run_fmt(&check_opts).is_err());

        let write_opts = FmtOptions {
            check: false,
            paths: vec![dir.clone()],
        };
        let (count, changed) = run_fmt(&write_opts).unwrap();
        assert_eq!(count, 1);
        assert_eq!(changed.len(), 1);

        let (count2, changed2) = run_fmt(&check_opts).unwrap();
        assert_eq!(count2, 1);
        assert!(changed2.is_empty());

        let _ = fs::remove_dir_all(&dir);
    }
}
