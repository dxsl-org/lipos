#!/usr/bin/env bash
set -euo pipefail
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
IOS_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
CRATE_DIR="$(cd "$IOS_DIR/../.." && pwd)"

PROFILE="$(printf '%s' "${1:-debug}" | tr '[:upper:]' '[:lower:]')"
if [ "${PLATFORM_NAME:-iphonesimulator}" = "iphoneos" ]; then
    TARGET="aarch64-apple-ios"
else
    TARGET="aarch64-apple-ios-sim"
fi

CARGO_ARGS=(build --lib --target "$TARGET")
if [ "$PROFILE" = "release" ]; then
    CARGO_ARGS+=(--release)
fi

(cd "$CRATE_DIR" && cargo "${CARGO_ARGS[@]}")
mkdir -p "$IOS_DIR/libs"
if [ -n "${CARGO_TARGET_DIR:-}" ]; then
    TARGET_DIR="$CARGO_TARGET_DIR"
else
    TARGET_DIR="$(cd "$CRATE_DIR" && cargo metadata --format-version 1 --no-deps | python3 -c 'import json, sys; print(json.load(sys.stdin)["target_directory"])')"
fi
cp "$TARGET_DIR/$TARGET/$PROFILE/lib{{lib_name}}.a" "$IOS_DIR/libs/lib{{lib_name}}.a"
