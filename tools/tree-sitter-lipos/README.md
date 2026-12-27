# tree-sitter-lipos

[Tree-sitter](https://tree-sitter.github.io/) grammar, external scanner, and query
suite for the Lipos `.lipos` UI language.

## Features

- Full coverage of the `.lipos` language (`import`, `component`, `struct`, `enum`,
  `extern`, `property`, `callback`, `fn`, `if`/`else`, `for x[i] in ...`, `slot;`,
  `states { ... }`, `animate ... { ... }`, bindings `:` / `@=`, handlers `=>`,
  strings with nested `\{expr}` interpolation, `px`/`ms`/`s` units, hex colors,
  and `rust { ... }` escape blocks).
- Stateless C11 external scanner (`src/scanner.c`) supporting Rust brace balancing
  (normal strings, raw strings `r#"..."#`, char literals vs lifetimes, line and
  nested block comments) and single-line interpolated strings.
- Bundled queries: `highlights.scm`, `injections.scm` (Rust inside `rust { ... }`),
  `extras/rust-injections.scm` (`.lipos` inside `lipos!(r#"..."#)`), `locals.scm`,
  `folds.scm`, `indents.scm`, `textobjects.scm`, and `tags.scm`.

## Usage in Rust

```rust
use tree_sitter::Parser;

let mut parser = Parser::new();
parser
    .set_language(&tree_sitter_lipos::LANGUAGE.into())
    .expect("error loading Lipos parser");

let tree = parser
    .parse("component App { Text { text: \"Hello\"; } }", None)
    .unwrap();
assert!(!tree.root_node().has_error());
```

## Regenerating the parser

`src/parser.c` and `src/node-types.json` are committed so Cargo builds require only
a C11 compiler (no Node.js). To regenerate after editing `grammar.js`:

```sh
npm install
npm run generate
npm test
```

## License

Dual-licensed under MIT or Apache-2.0.
