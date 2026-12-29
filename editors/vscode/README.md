# Lipos for VS Code / Cursor / Antigravity

Provides `.lipos` syntax highlighting (TextMate grammar + two-way Rust ↔ `.lipos`
injection for `rust { ... }` and `lipos!(r#"..."#)`), semantic highlighting,
completion, hover, document formatting (`Format Document`), go-to-definition,
rename, color picker, Slint quick-fixes via `lipos-lsp`, and side-by-side live
`.lipos` preview across all 6 built-in designs via `cargo-lipos`.

## 1. Install `lipos-lsp` and `cargo-lipos`

```sh
cargo install lipos-lsp cargo-lipos
```

## 2. Build & load the extension locally

```sh
cd editors/vscode
npm install
npm run compile
```

Open `editors/vscode` in VS Code and press `F5` (Extension Development Host), or
package with `npm run package` and install the generated `.vsix`.

## Commands

- **Lipos: Open Live Preview** (`lipos.openPreview`): opens a side-by-side preview
  panel for the active `.lipos` file with live reload on save, design switcher
  (`fluent`, `material`, `cupertino`, `cellos`, `classic`, `paper`), and Light/Dark toggle.
- **Lipos: Restart Language Server** (`lipos.restartServer`)

## Configuration

- `lipos.server.path`: path to `lipos-lsp` (default `"lipos-lsp"` on `PATH`, `~/.cargo/bin`, or extension storage)
- `lipos.server.extraArgs`: additional arguments passed to `lipos-lsp`
- `lipos.cli.path`: path to `cargo-lipos` used for live `.lipos` previews (default `"cargo-lipos"`)
