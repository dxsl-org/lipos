# Lipos for Helix

## 1. Install `lipos-lsp`

```sh
cargo install lipos-lsp
```

## 2. Configure Helix (`~/.config/helix/languages.toml`)

Append [`languages.toml`](./languages.toml) to your `~/.config/helix/languages.toml`
(or point `source = { path = "/path/to/lipos/tools/tree-sitter-lipos" }` for local development).

## 3. Install queries & build the Tree-sitter grammar

```sh
mkdir -p ~/.config/helix/runtime/queries/lipos
cp runtime/queries/lipos/*.scm ~/.config/helix/runtime/queries/lipos/

# Optional: highlight inline `lipos!(r#"..."#)` inside `.rs` files by appending
# `runtime/queries/rust/injections.scm` to `~/.config/helix/runtime/queries/rust/injections.scm`.

hx --grammar fetch
hx --grammar build
```

Verify with `hx --health lipos`.
