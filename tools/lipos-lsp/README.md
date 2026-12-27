# lipos-lsp

Language Server Protocol (LSP) server for the Lipos `.lipos` UI language.

`lipos-lsp` combines incremental, error-recovering parsing from
[`tree-sitter-lipos`](../tree-sitter-lipos) with semantic analysis and the
authoritative widget catalog from [`lipos-compiler`](../lipos-compiler).

## Capabilities

- **Live multi-file diagnostics** with unsaved in-memory buffer overlays across `import` graphs
- **Semantic tokens** distinguishing widgets, custom components, properties, callbacks, functions, loop variables, and context-sensitive enum keywords
- **Context-aware completion** (even on incomplete/broken syntax): widgets, widget/box/flex/grid properties, handlers, enum keywords, `self.`/`alias.` members, list methods, struct fields, enum variants, and `import` paths/symbols
- **Hover documentation** with `.lipos` types and lowered Rust `Signal`/`Callback` ABI signatures
- **Go to definition, Find references, and Workspace rename** across `.lipos` files and `image_url(...)` assets
- **Document symbols (outline), Folding ranges, and Color picker swatches** (`#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`)
- **Slint-to-Lipos quick-fix code actions** (`in-out property` → `pub property`, `<=>` → `@=`, kebab-case → snake_case, `id := Widget` → `Widget as id`, `@children` → `slot;`, widget renames)

## Install

```sh
cargo install lipos-lsp
```

Editor setup guides for VS Code, Neovim, Helix, and Zed are in
[`docs/editor-setup.md`](../../docs/editor-setup.md).

## License

Dual-licensed under MIT or Apache-2.0.
