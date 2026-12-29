#!/usr/bin/env bash
# Validate and prepare Lipos editor integrations (VS Code / OpenVSX, Zed, Neovim, Helix, tree-sitter-lipos).
# Supports `--pin-rev <sha>` to pin `editors/zed/extension.toml`'s grammar revision before registry submission.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

PIN_REV=""
while [[ $# -gt 0 ]]; do
    case "$1" in
        --pin-rev)
            PIN_REV="${2:-}"
            if [[ -z "$PIN_REV" ]]; then
                echo "ERROR: --pin-rev requires a git commit SHA" >&2
                exit 1
            fi
            shift 2
            ;;
        -h|--help)
            echo "Usage: scripts/package-editors.sh [--pin-rev <git-sha>]"
            exit 0
            ;;
        *)
            echo "ERROR: unknown argument '$1'" >&2
            exit 1
            ;;
    esac
done

VERSION="$(sed -n 's/^version[[:space:]]*=[[:space:]]*"\([^"]*\)"/\1/p' libs/lipos/Cargo.toml | head -n 1)"
echo "==> Validating Lipos editor packages (v$VERSION)"

node -e '
const fs = require("fs");
const expectedVer = process.argv[1];
for (const p of [
  "tools/tree-sitter-lipos/tree-sitter.json",
  "tools/tree-sitter-lipos/package.json",
  "editors/vscode/package.json",
  "editors/vscode/language-configuration.json",
  "editors/vscode/tsconfig.json",
  "editors/vscode/syntaxes/lipos.tmLanguage.json",
  "editors/vscode/syntaxes/lipos-rust-injection.tmLanguage.json",
]) {
  const data = JSON.parse(fs.readFileSync(p, "utf8"));
  if (p.endsWith("package.json") && data.version !== expectedVer) {
    throw new Error(`${p} has version ${data.version}, expected ${expectedVer}`);
  }
  if (p.endsWith("tree-sitter.json") && data.metadata?.version !== expectedVer) {
    throw new Error(`${p} metadata.version is ${data.metadata?.version}, expected ${expectedVer}`);
  }
}
console.log("  JSON manifests and TextMate grammars: OK");
' "$VERSION"

if [[ -n "$PIN_REV" ]]; then
    node -e '
const fs = require("fs");
const sha = process.argv[1];
const p = "editors/zed/extension.toml";
const src = fs.readFileSync(p, "utf8");
const next = src.replace(/^rev = "[^"]+"/m, `rev = "${sha}"`);
if (next === src && !src.includes(`rev = "${sha}"`)) {
  throw new Error(`could not find rev field in ${p}`);
}
fs.writeFileSync(p, next);
' "$PIN_REV"
    echo "  Pinned editors/zed/extension.toml grammar rev -> $PIN_REV"
fi

if ! grep -q "^version = \"$VERSION\"" editors/zed/extension.toml; then
    echo "ERROR: editors/zed/extension.toml version does not match $VERSION" >&2
    exit 1
fi
if ! grep -q "^version = \"$VERSION\"" editors/zed/Cargo.toml; then
    echo "ERROR: editors/zed/Cargo.toml version does not match $VERSION" >&2
    exit 1
fi
echo "  Zed extension manifest: OK"

if [[ -d editors/vscode/node_modules ]]; then
    (cd editors/vscode && npm run compile)
    echo "  VS Code TypeScript compile: OK"
else
    echo "  SKIP: editors/vscode/node_modules absent (run 'cd editors/vscode && npm install && npm run compile')"
fi

echo "Lipos editor packaging validation (v$VERSION): OK"
