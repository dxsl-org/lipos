#!/usr/bin/env bash
# Everything CI checks, in order. Needs rustup with the stable toolchain, the
# MSRV toolchain (the `rust-version` of libs/lipos) and the
# riscv64gc-unknown-none-elf target on both.
# LIPOS_STABLE / LIPOS_MSRV override the toolchain names.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

CORE=(-p lipos -p lipos-raster -p lipos-text -p lipos-fonts -p lipos-designs)
BARE=riscv64gc-unknown-none-elf
STABLE="${LIPOS_STABLE:-stable}"
MSRV="${LIPOS_MSRV:-$(sed -n 's/^rust-version = "\(.*\)"/\1/p' libs/lipos/Cargo.toml)}"
HOST="$(rustc "+$STABLE" -vV | sed -n 's/^host: //p')"

step() { echo "==> $*"; "$@"; }
step cargo "+$STABLE" fmt --all --check
step cargo "+$STABLE" clippy --locked --workspace --all-targets --target "$HOST" -- -D warnings
step cargo "+$STABLE" clippy --locked "${CORE[@]}" --target "$BARE" -- -D warnings
# The optional media features, each alone and off, on the bare target.
for features in "" image-decode svg qr color-glyphs; do
    step cargo "+$STABLE" clippy --locked -p lipos --no-default-features --features "$features" --target "$BARE" -- -D warnings
done
step cargo "+$STABLE" test --locked --workspace --target "$HOST"
# WebP and GIF decoding (their decoders need std, so host only).
step cargo "+$STABLE" clippy --locked -p lipos --all-targets --features image-webp,image-gif --target "$HOST" -- -D warnings
step cargo "+$STABLE" test --locked -p lipos --features image-webp,image-gif --target "$HOST" --lib image_decode
# lipos-winit with no optional feature (examples needing one are skipped).
step cargo "+$STABLE" clippy --locked -p lipos-winit --no-default-features --all-targets --target "$HOST" -- -D warnings
# The GPU presenter (wgpu), off by default.
step cargo "+$STABLE" clippy --locked -p lipos-winit --all-targets --features gpu --target "$HOST" -- -D warnings
step cargo "+$STABLE" test --locked -p lipos-winit --features gpu --target "$HOST" --lib
RUSTDOCFLAGS="-D warnings" step cargo "+$STABLE" doc --locked --workspace --no-deps --target "$HOST"
# Packages every publishable crate and builds each from the tarballs alone, as
# crates.io would (lipos-eject-tests is publish = false and skipped). Cargo
# treats a packaged crate of an unchanged version as immutable, so a reused
# target dir or unpacked copy of the temporary registry (the `-<hash>` entries
# under `registry/`) would build against an earlier run's copy: start fresh.
rm -rf target/publish-check "${CARGO_HOME:-$HOME/.cargo}"/registry/{cache,src,index}/-[0-9a-f]*
CARGO_TARGET_DIR=target/publish-check step cargo "+$STABLE" publish --locked --dry-run --workspace --allow-dirty
step cargo "+$MSRV" test --locked --workspace --target "$HOST"
step cargo "+$MSRV" build --locked "${CORE[@]}" --target "$BARE"
step cargo "+$MSRV" build --locked -p lipos-winit --features gpu --target "$HOST"
step cargo "+$MSRV" build --locked -p lipos --no-default-features --features image-decode,svg,qr,color-glyphs --target "$BARE"
echo "Lipos: OK ($STABLE and $MSRV)"
