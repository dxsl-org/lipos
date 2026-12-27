# Lipos for Neovim

Provides `.lipos` filetype detection, Tree-sitter queries (including two-way
Rust ↔ `.lipos` injections for `rust { ... }` and `lipos!(r#"..."#)`), and
`lipos-lsp` configuration.

## Install `lipos-lsp`

```sh
cargo install lipos-lsp
```

## Setup with `lazy.nvim`

Point a local (or git) plugin spec at `editors/neovim`:

```lua
{
  dir = "/path/to/lipos/editors/neovim",
  ft = { "lipos", "rust" },
  config = function()
    require("lipos").setup({
      -- Optional: point to a local checkout of `tools/tree-sitter-lipos`:
      -- grammar_url = "/path/to/lipos",
    })
  end,
}
```

Then install the grammar in Neovim:

```vim
:TSInstall lipos
```

On Neovim 0.11+, `lsp/lipos_lsp.lua` is automatically discovered on `runtimepath`
and can be activated via `vim.lsp.enable("lipos_lsp")`.
