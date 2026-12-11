# Writing `.lipos` with an AI agent

Guidance for coding agents (and the skill or MCP setups that load them) that
write Lipos UI or port Slint UI to it.

## Load these first

1. [docs/lipos-syntax.md](../lipos-syntax.md) — the whole language on one page.
2. [docs/slint-to-lipos.md](../slint-to-lipos.md) — when the input is Slint.
3. The widget table in [docs/lipos-language.md §6.2](../lipos-language.md#62-the-widgets) — which property and
   handler each widget has, and of which kind (value, bound, fixed).

## Loop

1. Write the component in a `.lipos` file; keep one component per concern and
   name things in `snake_case` (components in `CamelCase`).
2. Compile: in a crate, `lipos_build::compile("ui/*.lipos")` in `build.rs` and
   `cargo build`; standalone, `cargo run -p lipos-compiler -- --emit rust file.lipos`.
3. Read the errors: each points at the text and, for a Slint spelling, names the
   `.lipos` replacement. Fix and compile again.
4. Check behaviour headless with `lipos::testing::Harness` (click, type, press,
   advance time) and assert on the component's `pub` properties.

## Rules that save round trips

- Bindings follow what they read: `text: "\{count}"` updates by itself. Only
  fixed properties (marked "fixed" in the table) are computed once.
- Two-way is only `widget_value @= property`. There is no `<=>`.
- Text joins by interpolation (`"\{a} \{b}"`), never `+`.
- Colors are hex; gradients are `linear_gradient(angle, c1, c2, …)`.
- Lists that change are `property <[T]>`; show them with `for` (or a `ListView`
  with a `for` body), edit them in handlers (`xs.push(e)`, `xs.remove(i)`).
- Handlers run statements; values never have side effects.
- What `.lipos` cannot express (custom drawing, file IO, threads) goes in Rust:
  a `Drawing { paint: f; }`, an `Image { source: f; }`, `rust { … }` blocks, or
  `App::channel` for work on other threads.
