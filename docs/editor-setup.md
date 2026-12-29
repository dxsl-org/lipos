# Editor Setup: Tree-sitter & `lipos-lsp`

Lipos ships first-class syntax highlighting ([`tree-sitter-lipos`](../tools/tree-sitter-lipos))
and a Language Server Protocol server ([`lipos-lsp`](../tools/lipos-lsp)) for `.lipos`
UI files, plus two-way language injection between Rust (`lipos!(r#"..."#)`) and
`.lipos` (`rust { ... }`).

## 1. Install `lipos-lsp`

```sh
cargo install lipos-lsp
```

Or build from a local checkout:

```sh
cargo install --path tools/lipos-lsp
```

Verify installation:

```sh
lipos-lsp --version
```

### LSP Capabilities

- Live multi-file diagnostics across `import { ... } from "..."` graphs (with unsaved in-memory buffer overlays)
- Semantic highlighting (distinguishing widgets, custom components, signals/properties, callbacks, functions, loop variables, and context-sensitive enum keywords)
- Fault-tolerant completion (even while typing incomplete syntax): widgets, widget/box/flex/grid properties, handlers, enum keywords (`primary`, `fill`, `ease_out`, icons), `self.`/`alias.` members, list methods, struct fields, enum variants, and `import` paths/items
- Hover docs with `.lipos` types and generated Rust `Signal` / `Callback` signatures
- Go to definition (including imported `.lipos` modules and `image_url("...")` assets), Find references, and Workspace rename
- Document symbols (outline), Folding ranges, Document formatting (`textDocument/formatting` via `lipos_compiler::format`), and inline Color picker (`#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`)
- Quick-fix code actions for Slint-to-Lipos migrations (`in-out property` → `pub property`, `<=>` → `@=`, `font-size` → `font_size`, `id := Widget` → `Widget as id`, `@children` → `slot;`, widget renames)
- Live `.lipos` preview via `cargo lipos preview <file.lipos>` (desktop hot-reload window or `--png <out.png>` headless render) and VS Code's **Lipos: Open Live Preview** command

---

## 2. Editor Integrations

### VS Code / Cursor / Antigravity ([`editors/vscode`](../editors/vscode))

Includes a TextMate grammar (`source.lipos`) with two-way Rust injection
(`rust { ... }` and `lipos!(r#"..."#)` in `.rs` files) paired with `lipos-lsp`
semantic tokens and full IDE features:

```sh
cd editors/vscode
npm install
npm run compile
```

Load `editors/vscode` via Extension Development Host (`F5`) or package with
`npx @vscode/vsce package`. Configure `lipos.server.path` if `lipos-lsp` is not on `PATH`.

### Neovim ([`editors/neovim`](../editors/neovim))

Add `editors/neovim` as a plugin (e.g. `lazy.nvim`):

```lua
{
  dir = "/path/to/lipos/editors/neovim",
  ft = { "lipos", "rust" },
  config = function()
    require("lipos").setup()
  end,
}
```

Then run `:TSInstall lipos`. Includes `queries/rust/injections.scm` (`;; extends`)
for highlighting `lipos!(r#"..."#)` inside Rust buffers and `lsp/lipos_lsp.lua`
for Neovim 0.11+ native `vim.lsp.config`.

### Helix ([`editors/helix`](../editors/helix))

1. Append [`editors/helix/languages.toml`](../editors/helix/languages.toml) to `~/.config/helix/languages.toml`.
2. Copy `editors/helix/runtime/queries/lipos/*.scm` into `~/.config/helix/runtime/queries/lipos/`.
3. Optional: append `editors/helix/runtime/queries/rust/injections.scm` to `~/.config/helix/runtime/queries/rust/injections.scm`.
4. Build the grammar:

```sh
hx --grammar fetch
hx --grammar build
hx --health lipos
```

### Zed ([`editors/zed`](../editors/zed))

1. Open Zed → Command Palette → **zed: install dev extension**.
2. Select the `editors/zed` directory.
3. Ensure `lipos-lsp` is on your `PATH`.
