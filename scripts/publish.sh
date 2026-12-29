#!/usr/bin/env bash
# Safe, resumable, rate-limit-aware publisher for all 17 publishable Lipos crates.
# Defaults to --dry-run; pass --execute to upload to crates.io.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

# Exact 6-tier topological dependency order.
CRATES=(
    # Tier 1 (leaf crates)
    lipos-fonts
    lipos-raster
    lipos-compiler
    tree-sitter-lipos
    # Tier 2
    lipos-text
    lipos-build
    lipos-macros
    # Tier 3 (core)
    lipos
    # Tier 4 (design systems & live preview)
    lipos-designs
    lipos-preview
    # Tier 5 (desktop & mobile runtimes)
    lipos-winit
    lipos-mobile
    # Tier 6 (platform adapters)
    lipos-webview
    lipos-android
    lipos-ios
    # Tier 7 (CLI & editor tooling)
    cargo-lipos
    lipos-lsp
)

MODE="dry-run"
ALLOW_DIRTY=0
SKIP_CHECKS=0
MAX_RETRIES=25
DEFAULT_RATE_LIMIT_WAIT=630 # 10m30s: crates.io refills 1 new crate every 10 minutes
INDEX_SETTLE_SECS=5
INDEX_LAG_WAIT_SECS=15

usage() {
    cat <<'EOF'
Usage: scripts/publish.sh [OPTIONS]

Publishes all 17 publishable Lipos crates to crates.io in dependency order.
Safe by default: runs in --dry-run mode unless --execute is explicitly passed.

Options:
  --dry-run       Validate manifests and run workspace publish dry-run (default)
  --execute       Upload crates to crates.io (resumable; auto-retries HTTP 429)
  --allow-dirty   Pass --allow-dirty to cargo publish (not recommended for releases)
  --skip-checks   Skip scripts/release-check.sh before publishing (useful when resuming)
  -h, --help      Show this help message

Environment:
  CARGO_REGISTRY_TOKEN   crates.io API token (needs publish-new + publish-update on first release)
  LIPOS_REQUIRE_TAG=1    Abort --execute unless HEAD is tagged v<version>

Examples:
  ./scripts/publish.sh --dry-run
  CARGO_REGISTRY_TOKEN=... ./scripts/publish.sh --execute
  # After first publish, grant org team ownership on all 17 crates:
  # for c in lipos-fonts lipos-raster lipos-compiler tree-sitter-lipos lipos-text lipos-build \
  #          lipos-macros lipos lipos-designs lipos-preview lipos-winit lipos-mobile lipos-webview \
  #          lipos-android lipos-ios cargo-lipos lipos-lsp; do
  #   cargo owner --add github:dxsl-org:<team> "$c"
  # done
EOF
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --dry-run) MODE="dry-run" ;;
        --execute) MODE="execute" ;;
        --allow-dirty) ALLOW_DIRTY=1 ;;
        --skip-checks) SKIP_CHECKS=1 ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            echo "ERROR: unknown option '$1'" >&2
            usage >&2
            exit 1
            ;;
    esac
    shift
done

VERSION="$(sed -n 's/^version[[:space:]]*=[[:space:]]*"\([^"]*\)"/\1/p' libs/lipos/Cargo.toml | head -n 1)"
if [[ -z "$VERSION" ]]; then
    echo "ERROR: could not read version from libs/lipos/Cargo.toml" >&2
    exit 1
fi

DIRTY_ARGS=()
if [[ "$ALLOW_DIRTY" -eq 1 ]]; then
    DIRTY_ARGS=(--allow-dirty)
fi

if [[ "$SKIP_CHECKS" -eq 0 ]]; then
    echo "==> Running pre-publish release checks for v$VERSION"
    LIPOS_SKIP_CHECK_SH=1 ./scripts/release-check.sh
fi

if [[ "$MODE" == "dry-run" ]]; then
    echo "==> Running workspace publish dry-run for v$VERSION (${#CRATES[@]} crates)"
    rm -rf target/publish-check
    cargo publish --target-dir target/publish-check --locked --dry-run --workspace "${DIRTY_ARGS[@]}"
    rm -rf target/publish-check
    echo "Lipos publish dry-run (v$VERSION): OK"
    exit 0
fi

# ── Execute mode ─────────────────────────────────────────────────────────────

if [[ "$ALLOW_DIRTY" -eq 0 ]]; then
    if [[ -n "$(git status --porcelain --untracked-files=no)" ]]; then
        echo "ERROR: git working tree is dirty. Commit changes first (or pass --allow-dirty)." >&2
        exit 1
    fi
else
    echo "WARNING: publishing with --allow-dirty enabled" >&2
fi

if existing_tag_sha="$(git rev-parse -q --verify "refs/tags/v${VERSION}^{commit}" 2>/dev/null)"; then
    head_sha="$(git rev-parse HEAD)"
    if [[ "$existing_tag_sha" != "$head_sha" ]]; then
        echo "ERROR: tag 'v$VERSION' already exists at $existing_tag_sha (HEAD is $head_sha). Bump workspace version before running --execute." >&2
        exit 1
    fi
fi

if [[ "${LIPOS_REQUIRE_TAG:-0}" == "1" ]]; then
    if ! git tag --points-at HEAD | grep -qx "v$VERSION"; then
        echo "ERROR: HEAD is not tagged 'v$VERSION' (LIPOS_REQUIRE_TAG=1)" >&2
        exit 1
    fi
fi

is_published() {
    local crate="$1"
    local ver="$2"
    local code
    code="$(curl -s -o /dev/null -w "%{http_code}" \
        -A "lipos-publish-script/0.5.0 (https://github.com/dxsl-org/lipos)" \
        "https://crates.io/api/v1/crates/${crate}/${ver}")"
    [[ "$code" == "200" ]]
}

wait_secs_from_output() {
    local text="$1"
    # crates.io often reports: "Please try again after Thu, 25 Dec 2026 04:12:34 GMT"
    local after_ts
    after_ts="$(printf '%s\n' "$text" | sed -nE 's/.*try again after ([^.]+ GMT).*/\1/p' | head -n 1)"
    if [[ -n "$after_ts" ]]; then
        local target now diff
        if target="$(date -u -d "$after_ts" +%s 2>/dev/null)"; then
            now="$(date -u +%s)"
            diff=$(( target - now + 10 ))
            if (( diff > 0 && diff < 3600 )); then
                echo "$diff"
                return
            fi
        fi
    fi
    echo "$DEFAULT_RATE_LIMIT_WAIT"
}

publish_one() {
    local crate="$1"
    local attempt=1
    while (( attempt <= MAX_RETRIES )); do
        echo "==> Publishing ${crate}@${VERSION} (attempt ${attempt}/${MAX_RETRIES})"
        local tmp_log
        tmp_log="$(mktemp)"
        if cargo publish --locked -p "$crate" "${DIRTY_ARGS[@]}" 2>&1 | tee "$tmp_log"; then
            rm -f "$tmp_log"
            echo "    OK: ${crate}@${VERSION} published; waiting ${INDEX_SETTLE_SECS}s for sparse index"
            sleep "$INDEX_SETTLE_SECS"
            return 0
        fi
        local out
        out="$(cat "$tmp_log")"
        rm -f "$tmp_log"

        if printf '%s\n' "$out" | grep -qiE '429|too many requests|rate limit|try again after'; then
            local wait_s
            wait_s="$(wait_secs_from_output "$out")"
            local resume_at
            resume_at="$(date -u -d "+${wait_s} seconds" '+%Y-%m-%d %H:%M:%S UTC' 2>/dev/null || echo "+${wait_s}s")"
            echo "    RATE-LIMITED by crates.io for ${crate}@${VERSION}; sleeping ${wait_s}s (until ${resume_at})..."
            sleep "$wait_s"
            attempt=$(( attempt + 1 ))
        elif printf '%s\n' "$out" | grep -qiE "no matching package named \`(lipos|tree-sitter-lipos)|failed to select a version for the requirement \`(lipos|tree-sitter-lipos)"; then
            echo "    INDEX-LAG: waiting ${INDEX_LAG_WAIT_SECS}s for crates.io index propagation before retrying ${crate}@${VERSION}..."
            sleep "$INDEX_LAG_WAIT_SECS"
            attempt=$(( attempt + 1 ))
        elif printf '%s\n' "$out" | grep -qiE 'already uploaded|already exists'; then
            echo "    SKIP: ${crate}@${VERSION} already uploaded on crates.io"
            return 0
        else
            echo "ERROR: cargo publish failed for ${crate}@${VERSION} (non-rate-limit error)" >&2
            return 1
        fi
    done

    echo "ERROR: exceeded ${MAX_RETRIES} retries for ${crate}@${VERSION}" >&2
    return 1
}

echo "==> Publishing ${#CRATES[@]} Lipos crates at v$VERSION in dependency order"
published_count=0
skipped_count=0
for crate in "${CRATES[@]}"; do
    if is_published "$crate" "$VERSION"; then
        echo "SKIP: ${crate}@${VERSION} already on crates.io"
        skipped_count=$(( skipped_count + 1 ))
        continue
    fi
    publish_one "$crate"
    published_count=$(( published_count + 1 ))
done

echo "Lipos publish (v$VERSION): DONE (${published_count} published, ${skipped_count} already present)"
