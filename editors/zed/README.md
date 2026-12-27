# Lipos for Zed

Zed extension providing Tree-sitter syntax highlighting, Rust ↔ `.lipos`
injections (`rust { ... }` and `lipos!(r#"..."#)`), symbol outlines, and
`lipos-lsp` integration.

## Install `lipos-lsp`

```sh
cargo install lipos-lsp
```

## Install as a Dev Extension in Zed

1. Open Zed → Command Palette (`Cmd/Ctrl+Shift+P`) → **zed: install dev extension**.
2. Select the `editors/zed` directory of this repository.
3. Open any `.lipos` file (or `.rs` file with `lipos!(r#"..."#)`).
