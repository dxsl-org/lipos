-- SPDX-License-Identifier: MIT OR Apache-2.0
-- Neovim 0.11+ native LSP configuration (`vim.lsp.enable("lipos_lsp")`).
return {
  cmd = { "lipos-lsp", "--stdio" },
  filetypes = { "lipos" },
  root_markers = { "Cargo.toml", ".git" },
}
