# Lipos

A small retained UI toolkit for Rust: `no_std` + `alloc`, CPU rendering into a
pixel buffer, signal-driven partial repaint. Widgets read `Signal`s; a changed
signal repaints only the widgets that read it.

## Crates

| Crate | Role | License |
|---|---|---|
| `lipos` | Core: layout, widgets, signals, themes, renderer, `PixelTarget` contract | MIT OR Apache-2.0 |
| `lipos-raster` | Pixel primitives: canvas, rounded rects, shadow, line icons, 8×8 bitmap font | MPL-2.0 |
| `lipos-text` | Glyph atlas and typography over `ab_glyph` | MPL-2.0 |
| `lipos-fonts` | Bundled Inter 4.1 and JetBrains Mono 2.304 | OFL-1.1 |
| `lipos-macros` | `lipos!`: `.lipos` markup inline in Rust | MIT OR Apache-2.0 |
| `lipos-compiler` | The `.lipos` compiler: source to Rust builder code | MIT OR Apache-2.0 |
| `lipos-build` | `build.rs` helper that compiles `*.lipos` files | MIT OR Apache-2.0 |
| `lipos-winit` | Desktop adapter: winit window plus softbuffer/wgpu presentation (std) | MIT OR Apache-2.0 |
| `lipos-designs` | Design systems: Fluent, Material 3, Cupertino, Cellos, Classic, Paper | MIT OR Apache-2.0 |
| `lipos-webview` | Embedded desktop WebView bridge (`wry`) | MIT OR Apache-2.0 |
| `lipos-mobile` | Shared mobile runtime: suspendable presenters (`softbuffer`/`wgpu`), AccessKit, OS services | MIT OR Apache-2.0 |
| `lipos-android` | Native Android adapter: `android-activity` (`GameActivity`) + thin Kotlin bridge | MIT OR Apache-2.0 |
| `lipos-ios` | Native iOS adapter: C-ABI + `accesskit_ios` + thin Swift `UIKit`/`CAMetalLayer` shell | MIT OR Apache-2.0 |
| `cargo-lipos` | CLI subcommand (`cargo lipos fmt \| preview \| mobile ...`) | MIT OR Apache-2.0 |
| `lipos-preview` | Live `.lipos` UI evaluator for hot-reload preview and playgrounds | MIT OR Apache-2.0 |
| `tree-sitter-lipos` | Tree-sitter grammar, C11 external scanner, and editor queries for `.lipos` | MIT OR Apache-2.0 |
| `lipos-lsp` | Language Server Protocol (LSP) server for `.lipos` | MIT OR Apache-2.0 |

A platform plugs in through `lipos::render::PixelTarget` (a CPU pixel buffer
plus damage), feeds `lipos::event::Event`s and may report the system appearance with
`lipos::theme::set_system_appearance`. `lipos` itself depends on no OS crate.

## One API, two ways to write it

Lipos has one widget API on one runtime. It is written either way, and both
build the same widget tree:

- **Rust** (`use lipos::prelude::*`): each widget is its type, built with a
  constructor that takes only what it needs and chained setters;
  `lipos::column!`/`lipos::row!` stack any widgets:

  ```rust
  use lipos::prelude::*;

  let count = Signal::new(0);
  let inc = count.clone();
  let ui = lipos::column![
      Text::new(count.map(|n| format!("Count: {n}"))),
      Button::new("Increment").on_clicked(move || inc.update(|n| *n += 1)),
  ];
  ```

- **`.lipos`**: markup compiled to exactly that Rust, by `lipos-build` in
  `build.rs` (`lipos_build::compile("ui/*.lipos")`, then
  `include!(concat!(env!("OUT_DIR"), "/lipos.rs"));` and `Counter::new()`) or
  inline with `lipos!` (feature `macros`, on by default). The language:
  [one-page syntax](https://github.com/dxsl-org/lipos/blob/main/docs/lipos-syntax.md),
  [reference](https://github.com/dxsl-org/lipos/blob/main/docs/lipos-language.md),
  [porting from Slint](https://github.com/dxsl-org/lipos/blob/main/docs/slint-to-lipos.md).

The names are the same in both: the `.lipos` element `Button` is the type
`Button`, its handler `clicked` is the method `on_clicked`, and a property is
set by the method of the same name.

## What is in it

- Layout & disclosure: `Column`, `Row`, `FlexRow`/`FlexColumn` (grow, wrap, justify, align), `Grid`
  (spans), `Stack` + `Align`, `GroupBox`, `Card`, `Collapsible`, `Accordion`, `Splitter`,
  `ScrollArea` (both ways), `SafeArea`, `Carousel`, `Toolbar`, `StatusBar`, `DescriptionList`.
- Controls & pickers: `Button` (variants and built-in `LineIcon`), `StandardButton`,
  `ToggleButton`, `SegmentedControl`, `TextEdit` (single and multi line, selection, undo, clipboard,
  IME, touch handles), `Checkbox` (including tristate `indeterminate`), `Switch`, `RadioGroup`,
  `SpinBox`, `NumberInput`, `Slider` (range, step, vertical), `RangeSlider`, `Rating`, `OtpInput`,
  `Dropdown`, filtering `ComboBox`, `DatePicker`, standalone `Calendar`, `TimePicker`,
  `ColorPicker` (HSV + alpha + presets).
- Display, data & charts: `Text` (weights, italics, wrap, elide, alignment, RTL/bidi, font fallback),
  `RichText`, `Markdown`, `Icon`, `Badge`, `Tag`, `Avatar`, `Kbd`, `Alert`, `ProgressBar`,
  `Spinner`, `Skeleton`, `EmptyState`, virtualised `ListView`, `VirtualListView`, `MessageList`,
  `TableView`, `TreeView`, `DiffView`, `LineChart`, `BarChart`, `PieChart`, `Sparkline`, `Image`,
  `Drawing`.
- Navigation & overlays: `TabWidget`, `StackNavigator`, `Breadcrumb`, `Pagination`, `Sidebar`,
  `Drawer`, `HoverCard`, `CommandPalette`, `PopupAnchor` + `PopupHandle`, menus (`MenuBar`,
  `ContextMenuArea`, `Menu`, `MenuItem`), `Tooltip`, `Dialog`, `Toast`.
- Markdown: a bounded GitHub-flavoured parser (`lipos::markdown`: tables, task lists, strikethrough,
  autolinks, nested lists and quotes) giving blocks with source ranges; a streamed reply appended to a
  `MarkdownSource` (`Markdown::from_source`) re-parses only its open last block.
- Box properties on any widget (`Decoration`): background colour or linear gradient, rounded corners,
  border, drop shadow, opacity, clip, padding, `enabled`, `focusable`.
- Input: `TouchArea` (taps, drags, right and double clicks, wheel, hover, cursor shape), `KeyArea`,
  `ShortcutArea`, `FocusHandle`.
- Time: `Timer`, `Animated` values with easing, `App::channel` to hand results from other threads (`std`).
- Models: `VecModel`/`ModelRc` lists that rows follow.
- Themes: light, dark and paper; `App::follow_palette` switches them from UI code. A `Theme` sets
  colours and design tokens: `shape()` (corner radii, outline width), `metrics()` (control padding
  and heights, indicator, slider, scroll bar and row sizes), `state_layer()` (hover and pressed
  tint), `focus_ring()`, `elevation()` (popup and dialog shadows) and `window_backdrop()` (Mica,
  Acrylic, vibrancy; drawn as their solid fallback colours until an adapter can show them). The defaults are the compact
  desktop look; `KioskTheme` shows touch-sized controls. A theme's `look()` (`theme::Look`) paints the
  chrome of the standard controls (the focus ring per `ControlKind`, within `FOCUS_RING_REACH` of
  the widget); a `theme::Design` groups a light and a dark theme with one look,
  and `App::set_design` / `App::follow_design` draw an app in it (`lipos-designs`
  ships six light/dark designs: `FLUENT`, `MATERIAL`, `CUPERTINO`, `CLASSIC`, and
  Cellos's two house designs — usable on any platform — `CELLOS` and `PAPER`,
  where `PAPER` shares `CELLOS`'s linear iconography with book-page colours and
  ruled borders for calm reading).
- Optional features, off by default: `image-decode` (`Bitmap::decode` for PNG and JPEG, and
  `image_url("..")` in `.lipos`), `svg` (the `Svg` widget: icons drawn sharp at any size, tintable),
  `qr` (the `QrCode` widget), `color-glyphs` (emoji in their own colours: COLR v0/v1 and
  CBDT/sbix fonts; `lipos-winit` turns it on). Without them nothing is added to the build.

`lipos::testing` runs a tree without a window: send clicks, drags, scrolls and
keys, compare frames, and (with `image-decode`) save a frame as a PNG.

## Running it

`lipos::App` owns the widget tree and a renderer. A platform adapter calls
`App::tick` once per frame with the input it collected; the app lays out,
repaints the damaged region and presents it through the `PixelTarget`.

On the desktop, `lipos-winit` does all of that:
`lipos_winit::run(title, (width, height), || root.into_node())` opens one
window and runs until it closes. On Android and iOS, `lipos-android` and
`lipos-ios` (built on `lipos-mobile`) drive the same widget tree natively
over `GameActivity` / `UIKit` + `CAMetalLayer`.

## Used in

- **[Cellos GUI](https://github.com/dxsl-org/cellos)** — Graphical desktop shell and cell applications of Cellos, a `no_std` single-address-space Rust operating system (`riscv64gc-unknown-none-elf`).
- **[Buttre](https://github.com/dxsl-org/buttre)** — Vietnamese and ethnic-minority input method written in Rust.
- **[Demen](https://github.com/dxsl-org/demen)** — Open-source Markdown-first office suite (documents, spreadsheets, slides, and diagrams).
- **Haily** — Native AI assistant client for desktop and mobile (streaming `Markdown`, `MessageList`, and `lipos-webview` skill windows).

## Licenses

- `lipos`, `lipos-macros`, `lipos-compiler`, `lipos-build`, `lipos-winit`,
  `lipos-designs`, `lipos-webview`, `lipos-mobile`, `lipos-android`, `lipos-ios`,
  `cargo-lipos`, `lipos-preview`, `tree-sitter-lipos`, and `lipos-lsp` are MIT OR Apache-2.0, at your option.
- `lipos-raster` and `lipos-text` are MPL-2.0, which is file-level copyleft. An
  application that links them keeps its own license. Changes to those files
  stay MPL-2.0. A binary that contains them, changed or not, must tell
  recipients where to get their source (MPL-2.0 §3.2).
- The fonts in `lipos-fonts` are under the SIL Open Font License 1.1. Ship each
  family's `OFL.txt` with any binary that embeds them.
