#!/usr/bin/env bash
# Everything CI checks, in order. Needs rustup with the stable toolchain, the
# MSRV toolchain (the `rust-version` of libs/lipos) and the
# riscv64gc-unknown-none-elf target on both.
# LIPOS_STABLE / LIPOS_MSRV override the toolchain names.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

CORE=(-p lipos -p lipos-raster -p lipos-text -p lipos-fonts)
BARE=riscv64gc-unknown-none-elf
STABLE="${LIPOS_STABLE:-stable}"
MSRV="${LIPOS_MSRV:-$(sed -n 's/^rust-version = "\(.*\)"/\1/p' libs/lipos/Cargo.toml)}"
HOST="$(rustc "+$STABLE" -vV | sed -n 's/^host: //p')"

step() { echo "==> $*"; "$@"; }
step cargo "+$STABLE" fmt --all --check
step cargo "+$STABLE" clippy --locked --workspace --all-targets --target "$HOST" -- -D warnings
step cargo "+$STABLE" clippy --locked "${CORE[@]}" --target "$BARE" -- -D warnings
step cargo "+$STABLE" test --locked --workspace --target "$HOST"
RUSTDOCFLAGS="-D warnings" step cargo "+$STABLE" doc --locked --workspace --no-deps --target "$HOST"
# Packages every publishable crate and builds each from the tarballs alone, as
# crates.io would (lipos-eject-tests is publish = false and skipped).
step cargo "+$STABLE" publish --locked --dry-run --workspace --allow-dirty
step cargo "+$MSRV" test --locked --workspace --target "$HOST"
step cargo "+$MSRV" build --locked "${CORE[@]}" --target "$BARE"
echo "Lipos: OK ($STABLE and $MSRV)"
