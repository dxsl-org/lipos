# Lipos for VS Code / Cursor / Antigravity

Provides `.lipos` syntax highlighting (TextMate grammar + two-way Rust ↔ `.lipos`
injection for `rust { ... }` and `lipos!(r#"..."#)`), semantic highlighting,
completion, hover, go-to-definition, rename, color picker, and Slint quick-fixes
via `lipos-lsp`.

## 1. Install `lipos-lsp`

```sh
cargo install lipos-lsp
```

## 2. Build & load the extension locally

```sh
cd editors/vscode
npm install
npm run compile
```

Open `editors/vscode` in VS Code and press `F5` (Extension Development Host), or
package with `npx @vscode/vsce package` and install the generated `.vsix`.

## Configuration

- `lipos.server.path`: path to `lipos-lsp` (default `"lipos-lsp"` on `PATH`)
- `lipos.server.extraArgs`: additional arguments passed to `lipos-lsp`
