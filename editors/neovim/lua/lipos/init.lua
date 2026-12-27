-- SPDX-License-Identifier: MIT OR Apache-2.0
-- Optional setup helper for Neovim (works with Neovim 0.11+ native LSP and nvim-treesitter).
local M = {}

---@param opts? { cmd?: string[], grammar_url?: string, grammar_branch?: string, enable_lsp?: boolean }
function M.setup(opts)
  opts = opts or {}

  vim.filetype.add({
    extension = {
      lipos = "lipos",
    },
  })

  local ok_parsers, parsers = pcall(require, "nvim-treesitter.parsers")
  if ok_parsers and type(parsers.get_parser_configs) == "function" then
    local configs = parsers.get_parser_configs()
    configs.lipos = {
      install_info = {
        url = opts.grammar_url or "https://github.com/dxsl-org/lipos",
        location = "tools/tree-sitter-lipos",
        files = { "src/parser.c", "src/scanner.c" },
        branch = opts.grammar_branch or "main",
      },
      filetype = "lipos",
    }
  end

  if opts.enable_lsp ~= false then
    local cmd = opts.cmd or { "lipos-lsp", "--stdio" }
    if vim.lsp and vim.lsp.config then
      vim.lsp.config("lipos_lsp", {
        cmd = cmd,
        filetypes = { "lipos" },
        root_markers = { "Cargo.toml", ".git" },
      })
      vim.lsp.enable("lipos_lsp")
    else
      vim.api.nvim_create_autocmd("FileType", {
        pattern = "lipos",
        callback = function(args)
          vim.lsp.start({
            name = "lipos-lsp",
            cmd = cmd,
            root_dir = vim.fs.root(args.buf, { "Cargo.toml", ".git" }),
          })
        end,
      })
    end
  end
end

return M
