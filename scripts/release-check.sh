#!/usr/bin/env bash
# Pre-publish release gate for all 17 publishable Lipos crates.
# Verifies version alignment, per-crate license files, CHANGELOG coverage,
# cargo-deny policy, optional cargo-semver-checks, and the full CI suite
# (`scripts/check.sh`).
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

OFL_CRATES=(
    "libs/lipos-fonts"
)

MPL_CRATES=(
    "libs/lipos-raster"
    "libs/lipos-text"
)

DUAL_CRATES=(
    "tools/lipos-compiler"
    "tools/lipos-build"
    "libs/lipos-macros"
    "libs/lipos"
    "libs/lipos-designs"
    "libs/lipos-winit"
    "libs/lipos-webview"
    "libs/lipos-mobile"
    "libs/lipos-android"
    "libs/lipos-ios"
    "tools/cargo-lipos"
    "tools/lipos-preview"
    "tools/tree-sitter-lipos"
    "tools/lipos-lsp"
)

ALL_CRATES=("${OFL_CRATES[@]}" "${MPL_CRATES[@]}" "${DUAL_CRATES[@]}")

VERSION="$(sed -n 's/^version[[:space:]]*=[[:space:]]*"\([^"]*\)"/\1/p' libs/lipos/Cargo.toml | head -n 1)"
if [[ -z "$VERSION" ]]; then
    echo "ERROR: could not read version from libs/lipos/Cargo.toml" >&2
    exit 1
fi
echo "==> Checking release version consistency ($VERSION)"

for dir in "${ALL_CRATES[@]}"; do
    manifest="$dir/Cargo.toml"
    pkg_ver="$(sed -n 's/^version[[:space:]]*=[[:space:]]*"\([^"]*\)"/\1/p' "$manifest" | head -n 1)"
    if [[ "$pkg_ver" != "$VERSION" ]]; then
        echo "ERROR: $manifest has version '$pkg_ver', expected '$VERSION'" >&2
        exit 1
    fi
    while IFS= read -r line; do
        dep_ver="$(echo "$line" | sed -n 's/.*version[[:space:]]*=[[:space:]]*"\([^"]*\)".*/\1/p')"
        if [[ -n "$dep_ver" && "$dep_ver" != "$VERSION" ]]; then
            echo "ERROR: $manifest pins internal dependency at '$dep_ver', expected '$VERSION': $line" >&2
            exit 1
        fi
    done < <(grep -E '^(lipos(-[a-z]+)?|tree-sitter-lipos)[[:space:]]*=' "$manifest" || true)
done

echo "==> Checking license files in all 17 publishable crates"
for dir in "${OFL_CRATES[@]}"; do
    if [[ ! -f "$dir/fonts/inter/OFL.txt" || ! -f "$dir/fonts/jetbrains-mono/OFL.txt" ]]; then
        echo "ERROR: missing OFL.txt license files in $dir" >&2
        exit 1
    fi
done
for dir in "${MPL_CRATES[@]}"; do
    if [[ ! -f "$dir/LICENSE" ]]; then
        echo "ERROR: missing $dir/LICENSE (MPL-2.0)" >&2
        exit 1
    fi
done
for dir in "${DUAL_CRATES[@]}"; do
    if [[ ! -f "$dir/LICENSE-MIT" || ! -f "$dir/LICENSE-APACHE" ]]; then
        echo "ERROR: missing LICENSE-MIT or LICENSE-APACHE in $dir" >&2
        exit 1
    fi
done

echo "==> Checking CHANGELOG.md for [$VERSION]"
if ! grep -q "^## \[$VERSION\]" CHANGELOG.md; then
    echo "ERROR: CHANGELOG.md is missing '## [$VERSION]' heading" >&2
    exit 1
fi
if ! grep -q "^\[$VERSION\]:" CHANGELOG.md; then
    echo "ERROR: CHANGELOG.md is missing '[$VERSION]:' reference link" >&2
    exit 1
fi

if command -v cargo-deny >/dev/null 2>&1; then
    echo "==> cargo deny --offline --all-features check licenses bans sources"
    cargo deny --offline --all-features check licenses bans sources
else
    echo "==> SKIP: cargo-deny not installed"
fi

if command -v cargo-semver-checks >/dev/null 2>&1; then
    echo "==> cargo semver-checks --workspace"
    cargo semver-checks --workspace || echo "NOTE: cargo semver-checks reported findings or no crates.io baseline yet"
else
    echo "==> SKIP: cargo-semver-checks not installed (install with 'cargo install cargo-semver-checks')"
fi

if command -v node >/dev/null 2>&1; then
    echo "==> Running scripts/package-editors.sh"
    ./scripts/package-editors.sh
else
    echo "==> SKIP: node not installed (skipping scripts/package-editors.sh)"
fi

if [[ "${LIPOS_SKIP_CHECK_SH:-0}" != "1" ]]; then
    echo "==> Running scripts/check.sh"
    ./scripts/check.sh
fi

echo "Lipos release-check ($VERSION): OK"
