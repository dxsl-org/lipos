# Lipos

A small retained UI toolkit for Rust: `no_std` + `alloc`, CPU rendering into a
pixel buffer, signal-driven partial repaint. Widgets read `Signal`s; a changed
signal repaints only the widgets that read it. One widget API, written in Rust
or in `.lipos` markup compiled to that Rust at build time (or inline with `lipos!`).

| Crate | Role | License |
|---|---|---|
| [`lipos`](libs/lipos) | Core: layout, widgets, signals, themes, renderer, `PixelTarget` contract | MIT OR Apache-2.0 |
| [`lipos-raster`](libs/lipos-raster) | Pixel primitives: canvas, rounded rects, shadow, line icons, 8×8 bitmap font | MPL-2.0 |
| [`lipos-text`](libs/lipos-text) | Glyph atlas and typography over `ab_glyph` | MPL-2.0 |
| [`lipos-fonts`](libs/lipos-fonts) | Bundled Inter 4.1 and JetBrains Mono 2.304 | OFL-1.1 |
| [`lipos-macros`](libs/lipos-macros) | `lipos!`: `.lipos` markup inline in Rust | MIT OR Apache-2.0 |
| [`lipos-compiler`](tools/lipos-compiler) | The `.lipos` compiler: source to Rust builder code | MIT OR Apache-2.0 |
| [`lipos-build`](tools/lipos-build) | `build.rs` helper that compiles `*.lipos` files | MIT OR Apache-2.0 |
| [`lipos-winit`](libs/lipos-winit) | Desktop adapter: winit window plus softbuffer/wgpu presentation | MIT OR Apache-2.0 |
| [`lipos-designs`](libs/lipos-designs) | Design systems: Fluent, Material 3, Cupertino, Cellos, Classic, Paper | MIT OR Apache-2.0 |
| [`lipos-webview`](libs/lipos-webview) | Embedded desktop WebView bridge (`wry`) | MIT OR Apache-2.0 |
| [`lipos-mobile`](libs/lipos-mobile) | Shared mobile runtime: suspendable presenters (`softbuffer`/`wgpu`), AccessKit, OS services | MIT OR Apache-2.0 |
| [`lipos-android`](libs/lipos-android) | Native Android adapter: `android-activity` (`GameActivity`) + thin Kotlin bridge | MIT OR Apache-2.0 |
| [`lipos-ios`](libs/lipos-ios) | Native iOS adapter: C-ABI + `accesskit_ios` + thin Swift `UIKit`/`CAMetalLayer` shell | MIT OR Apache-2.0 |
| [`cargo-lipos`](tools/cargo-lipos) | CLI subcommand (`cargo lipos fmt \| preview \| mobile doctor \| init \| build \| dev`) | MIT OR Apache-2.0 |
| [`lipos-preview`](tools/lipos-preview) | Live `.lipos` UI evaluator for instant hot-reload preview and playgrounds | MIT OR Apache-2.0 |
| [`tree-sitter-lipos`](tools/tree-sitter-lipos) | Tree-sitter grammar, C11 external scanner, and editor queries for `.lipos` | MIT OR Apache-2.0 |
| [`lipos-lsp`](tools/lipos-lsp) | Language Server Protocol (LSP) server for `.lipos` (diagnostics, formatting, completion, semantic tokens, navigation) | MIT OR Apache-2.0 |

`tools/lipos-eject-tests`, `examples`, and `examples/mobile-showcase` are workspace-only crates (`publish = false`).

## Quick start

A whole app, in Rust:

```rust,ignore
use lipos::prelude::*;

fn main() -> Result<(), lipos_winit::Error> {
    let count = Signal::new(0);
    lipos_winit::run("Quick start", (320, 160), move || {
        let inc = count.clone();
        lipos::column![
            Text::new(count.map(|n| format!("Clicked {n} times"))),
            Button::new("Click me").on_clicked(move || inc.update(|n| *n += 1)),
        ]
        .padding(16.0)
        .gap(8.0)
    })
}
```

```sh
cargo run -p lipos-winit --example quick_start   # the app above
cargo run -p lipos-winit --example counter       # the same kind of UI in .lipos
cargo run -p lipos-winit --example designs       # every design, light and dark
```

The `.lipos` language: [one-page syntax](docs/lipos-syntax.md), [full reference](docs/lipos-language.md),
[porting from Slint](docs/slint-to-lipos.md), [editor setup (Tree-sitter & LSP)](docs/editor-setup.md). The full widget catalog (70+ widgets across layout,
controls, pickers, navigation, overlays, tree/table/diff views, Markdown, and charts) is listed in
[libs/lipos/README.md](libs/lipos/README.md). Examples for every feature and demo apps (the 7GUIs
tasks among them) are in [examples](examples/ui). AI agents: start at [llms.txt](llms.txt).

## Platforms

`lipos` depends on no OS crate. A platform supplies a `lipos::render::PixelTarget`
(a CPU pixel buffer plus damage), feeds `lipos::event::Event`s (mouse, keyboard,
multi-touch, mobile IME, safe-area & keyboard insets) and may report its
appearance (palette, accent, contrast, motion, text size) through
`lipos::theme::set_system_appearance`:

- **Desktop:** `lipos-winit` (Windows, macOS, Linux X11 & Wayland).
- **Android & iOS (pure native):** `lipos-mobile` + `lipos-android` (`GameActivity` + thin Kotlin bridge) and `lipos-ios` (C-ABI + thin Swift `UIKit`/`CAMetalLayer` shell), scaffolded and built with `cargo run -p cargo-lipos -- mobile doctor | init | build | dev` (see [examples/mobile-showcase](examples/mobile-showcase)).
- **Bare metal:** [Cellos](https://github.com/dxsl-org/cellos) has its own adapter (`riscv64gc-unknown-none-elf`).

## Used in

- **[Cellos GUI](https://github.com/dxsl-org/cellos)** — Graphical desktop shell and cell applications of Cellos, a `no_std` single-address-space Rust operating system (`riscv64gc-unknown-none-elf`).
- **[Buttre](https://github.com/dxsl-org/buttre)** — Vietnamese and ethnic-minority input method written in Rust.
- **[Demen](https://github.com/dxsl-org/demen)** — Open-source Markdown-first office suite (documents, spreadsheets, slides, and diagrams).
- **Haily** — Native AI assistant client for desktop and mobile (streaming `Markdown`, `MessageList`, and `lipos-webview` skill windows).

## Development

`scripts/check.sh` runs what CI runs: rustfmt; clippy `-D warnings` on the host
and on `riscv64gc-unknown-none-elf` (the `no_std` core); tests and doctests;
rustdoc `-D warnings`; `cargo publish --dry-run --workspace`; and the tests and
the `no_std` build on the MSRV (1.89). `scripts/release-check.sh` adds the
pre-publish release gate (workspace version alignment, per-crate license files,
`CHANGELOG.md`, `cargo deny`, and optional `cargo semver-checks`), and
`scripts/publish.sh` publishes all 17 crates in dependency order (`--dry-run`
by default, `--execute` to upload with resumable rate-limit handling).

## License

Each crate states its license in its manifest and ships the license texts; see
[LICENSE](LICENSE) for the overview and [NOTICE](NOTICE) for third-party
material.
