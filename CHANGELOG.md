# Changelog

All notable changes to the Lipos crates are listed here. The crates share one
version. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and versions follow [Semantic Versioning](https://semver.org/) (0.x: a minor
version may break the API).

## [Unreleased]

## [0.5.5] - 2027-01-02

### Added

- Mouse click-and-drag scrolling across all scrollable widgets (`lipos`): added
  a shared `no_std` scrollbar interaction controller supporting thumb grab
  without jump (1:1 anchored drag even when the pointer leaves widget bounds),
  track click jump-and-drag in one gesture, minimum `8 px` pointer hit strips on
  narrow overlay scrollbars, active drag thumb contrast, hover suppression, and
  double/triple-click guards across `ScrollArea` (vertical & horizontal),
  `ListView`, `VirtualListView`, `TreeView`, `CodeView`, `TableView`,
  `MessageList`, `Dropdown` popups, and `ZoomPanArea`.

## [0.5.4] - 2027-01-02

### Fixed

- Linux X11 & Wayland custom-chrome window grabs (`lipos-winit`): guard
  `WinitPlatform::begin_window_drag` and `begin_window_resize` against
  same-frame press+release taps (e.g. Linux touchpad tap-to-click) so X11 window
  managers never enter a stuck `_NET_WM_MOVERESIZE` grab and Wayland double-click
  maximize works reliably; emit a synthetic off-window `MouseRelease` after OS
  move/resize grabs consume the physical button release.
- Linux X11 pointer grab recovery (`lipos-winit`): preserve the last in-window
  cursor position when an X11 grab-induced `CursorLeft` precedes a replayed
  `MouseInput(Pressed)` so clicks on tabs and controls are not routed to
  `(-1, -1)`.
- Linux stale Wayland fallback & XDG Portal timeout (`lipos-winit`): probe
  Wayland socket reachability before `winit`'s one-shot
  `EventLoopBuilder::build()` call and automatically fall back to X11 when
  `WAYLAND_DISPLAY`/`WAYLAND_SOCKET` cannot connect while `DISPLAY` is set;
  only fall back from `org.freedesktop.portal.Settings.ReadOne` to `Read` on
  `UnknownMethod` errors.
- Keyboard `Tab` & `Ctrl+Tab` routing (`lipos`): offer `KeyCode::Tab` /
  `Shift+Tab` to the focused widget (`KeyArea::on_key_pressed`,
  `TextEdit::on_key_down`) before stepping focus, and route `Ctrl+Tab` /
  `Ctrl+Shift+Tab` through `unhandled_key` even when no widget is focused so
  `TabWidget` switches pages immediately after window launch.
- Tab, menu, and context-menu widgets (`lipos`): add `Event::TouchBegin` (for
  Linux touchscreens where `winit` suppresses pointer emulation), AT-SPI
  `AccessAction::Click`, `Node::translate`, and pointer hover cursors across
  `TabBar`, `TabWidget`, `DynamicTabStrip`, and `MenuBar`; add
  `DynamicTabStrip::focus_handle` and accessible tab parts; give inner widgets
  (`DynamicTabStrip::on_tab_context_menu`, `TreeView::on_context_menu`)
  priority over outer `ContextMenuArea` on right-click.

## [0.5.3] - 2026-12-29

### Added

- Desktop workbench & rich-text widgets and APIs (`lipos`, `lipos-winit`,
  `lipos-webview`, `lipos-compiler`): added virtualized `CodeView`,
  `DynamicTabStrip`, `Modal` (with close-lock), `ResponsiveBox`, `ZoomPanArea`,
  `Drawer::chromeless`, pixel-sized `Splitter::fixed_first`/`fixed_second`,
  grouped/disabled `SelectItem` entries in `Dropdown`, `TextEditHandle`,
  `TextAnnotation` highlights/underlines/hit-testing, viewport-culled multiline
  `TextEdit` composer auto-grow (`min_height`, `max_height`, `submit_on_enter`,
  `on_focus`, `on_blur`, `on_key_down`, `on_selection_changed`), `EventCx`
  input-state & desktop window lifecycle APIs, `WebviewBuilder`
  `on_request`/`theme`/`background_color`/`min_size`/`on_closed`, and upgraded
  `zbus` to `6.9.0`.
- Canonical `.lipos` formatter (`lipos_compiler::format::format_source`) preserving
  all `//` and `/* ... */` comments and verbatim `rust { ... }` blocks, wired into
  `lipos-compiler --fmt [--check | -i]`, `cargo lipos fmt [--check]`, and
  `lipos-lsp` (`textDocument/formatting`).
- New [`lipos-preview`](tools/lipos-preview) crate: live `.lipos` UI evaluator
  constructing interactive `lipos::Node` trees without `rustc`, powering
  `cargo lipos preview <file.lipos>` (hot-reload desktop window across all 6
  designs + `--png` headless render) and VS Code's **Lipos: Open Live Preview**.
- Added `scripts/package-editors.sh`, `.vscodeignore`, missing-`lipos-lsp`
  installation prompts in `editors/vscode`, and tagged release binary/VSIX
  packaging in `.github/workflows/release.yml`.
- Wired Android TalkBack accessibility end-to-end across `lipos-mobile`
  (`ConsumerTree::is_active`, `ConsumerTree::snapshot_all`,
  `NodeSnapshot::android_class_name`), `lipos-android` (non-blocking JNI
  accessibility snapshot cache & action queue), and `LiposActivity.kt`
  (`AccessibilityNodeProvider` + `AccessibilityManager` state listeners).
- Unified Android application data/cache directory resolution via
  `lipos_mobile::services::set_android_app_dirs`, populated at startup from
  `LiposActivity`'s `filesDir`/`cacheDir` (with `internal_data_path()` fallback).
- Extended CI to smoke-test the `paper` design showcase binary and verify
  `editors/vscode` TypeScript compilation and `editors/zed` crate checking.

### Fixed

- `lipos` / `lipos-raster` / `lipos-text` / `lipos-designs`: fixed `Svg::new`
  panic on malformed `transform` attributes and bounded SVG raster allocation;
  fixed `TextEdit` fading-overlay `ImePreedit` UTF-8 panic, extended grapheme
  cluster navigation/deletion (`Editor`), and reactive `placeholder` updates;
  added touch, keyboard, and Escape-cancel handling to modal `Dialog`; fixed
  `VirtualListView` `VecProvider` reactivity and mouse forwarding to row
  children; added clipping, scrolling, keyboard, and touch support to
  `Dropdown`/`DropdownPopup`; fixed partial-repaint `paint_overflow` across
  `Slider`, `Button`, `Checkbox`, `RadioGroup`, `Dropdown`, `TextEdit`, and
  popup transitions; fixed `lipos_raster::font8x8::draw_text` LSB-first glyph
  orientation and `shadow::distance16` / `corner_inset` large-radius overflows;
  fixed `TableView`, `RangeSlider`, `SpinBox`, `Calendar`, `DatePicker`,
  `NumberInput`, `Splitter`, `DiffView`, `Drawer`, `Markdown`, `Carousel`,
  `OtpInput`, `Toast`, `TimePicker` contrast, `FluentLook` vertical sliders,
  and missing widget `Node::accessibility` implementations.
- `lipos-android` / `lipos-ios` / `lipos-mobile` / `lipos-winit` / `lipos-webview`:
  added stable `TextInputConfig::field_id` so Android and iOS IME composition
  survives keystrokes while resetting cleanly on field switches; fixed Android
  TalkBack 32-bit virtual view ID interning, physical bounds, Explore-by-Touch
  hover hit-testing, `findFocus`, and overlapped Activity `teardown` races;
  fixed `lipos_mobile::GpuPresenter` stale retry scheduling, iOS `keyboardWillChange`
  screen-space conversion, and eager `accesskit_ios` attachment; fixed
  `lipos-webview` non-ASCII URL byte-slicing panic and restricted `post`/`eval`
  to own-origin pages; rejected `file:` URLs in `lipos-winit::open_url`, fixed
  macOS/Wayland `ScaleFactorChanged` double-scaling, and dispatched `Event::Blur`
  on `WindowEvent::Focused(false)`.
- `lipos-compiler` / `lipos-build` / `lipos-preview` / `cargo-lipos` / `lipos-lsp` /
  `tree-sitter-lipos` / editors / release scripts: fixed non-ASCII UTF-8 panics,
  `'\''` escapes, and `cr#"..."#` raw C-strings in `rust { ... }` blocks; added
  multi-hop component cycle detection, Rust prelude/method hygiene checks,
  formatter `Tok::Rust` verbatim preservation, inline-brace and block-comment
  newlines, and `lipos-build` output name disambiguation; fixed `lipos-preview`
  recursion/arithmetic guards, `Markdown` `text:` binding, reactive sub-components,
  `@=` two-way bindings, reactive `for` loops, `as id` widget signals, 15+
  previously missing widgets, and `cargo lipos preview` hot-reload; hardened
  `lipos-lsp` Windows URI matching, rename safety on syntax errors, closed-importer
  discovery, cache invalidation, and import completions; added Tree-sitter
  error-recovery guard; fixed VS Code Workspace Trust/machine-scoped settings,
  process lifecycle, multi-line Rust TextMate injection, Zed/Helix queries, and
  pre-publish editor & version-tag release gates.
- Synchronized crate tables and design naming (`CELLOS` / `PAPER`) across
  `llms.txt`, `libs/lipos/README.md`, `docs/lipos-language.md`, and
  `scripts/publish.sh`.

## [0.5.2] - 2026-12-27

### Added

- New [`tree-sitter-lipos`](tools/tree-sitter-lipos) crate: Tree-sitter grammar
  (ABI 14), stateless C11 external scanner (`rust { ... }` balanced blocks and
  single-line `\{expr}` interpolated strings), and full query suite (`highlights`,
  `injections`, `extras/rust-injections.scm` for `lipos!(r#"..."#)`, `locals`,
  `folds`, `indents`, `textobjects`, `tags`).
- New `lipos_compiler::analysis` module (zero external dependencies): exposes the
  compiler's widget/sub-element/box/flex catalog and multi-file semantic analysis
  with in-memory buffer overlays.
- New [`lipos-lsp`](tools/lipos-lsp) crate and binary (`cargo install lipos-lsp`):
  Language Server Protocol server for `.lipos` providing live multi-file
  diagnostics, semantic tokens, fault-tolerant context-aware completion, hover
  with Rust ABI signatures, go-to-definition, find references, workspace rename,
  document symbols, folding ranges, hex color swatches, and Slint-to-Lipos
  quick-fix code actions.
- Editor integrations under `editors/` for Neovim, Helix, Zed, and VS Code /
  Cursor / Antigravity (including TextMate grammars with two-way Rust ↔ `.lipos`
  injection), documented in `docs/editor-setup.md`.

## [0.5.1] - 2026-12-26

### Added

- New `PAPER` design system in `lipos-designs` (`Paper`, `PaperLook`, `PAPER`,
  `PAPER_LIGHT`, `PAPER_DARK`, feature `paper` enabled by default): Cellos's
  calm reading design (usable on any platform), sharing `CELLOS`'s linear
  iconography while styling colours, borders, and framing after printed pages
  and books — preserving `PaperTheme`'s warm cream-paper & terracotta palette
  for light mode paired with a WCAG-AA walnut/parchment night-reading dark mode,
  plus `cargo run -p lipos-examples --bin paper`.
- Published `cargo-lipos` to `crates.io` (`cargo install cargo-lipos` for
  `cargo lipos mobile doctor | init | build | dev`).

### Changed

- Renamed the `LIPOS` design system in `lipos-designs` to `CELLOS` (`Cellos`,
  `CellosLook`, `CELLOS`, `CELLOS_LIGHT`, `CELLOS_DARK`, feature `cellos`) with
  backwards-compatible deprecated aliases for `LIPOS`, `LIPOS_LIGHT`,
  `LIPOS_DARK`, `LiposDesign`, `LiposLook`, and feature `lipos = ["cellos"]`.

## [0.5.0] - 2026-12-25

### Breaking

- Unified all widget index callbacks to `i32`: `ListView::on_selected`,
  `VirtualListView::on_selected`, `TableView::on_sort_requested`, and
  `TableView::on_row_activated` now pass `i32` instead of `usize`, matching all
  other widget callbacks, `Signal<i32>` properties, and `.lipos` `<int>`.
  Low-level Rust collection traits (`Model`, `ListDataProvider`, `KeyedProvider`)
  remain on `usize`.
- SemVer forward-compatibility: marked public option/data structs (`ToastConfig`,
  `TextStyle`, `LayoutOptions`, `Line`, `TextLayout`, `TextRun`, `ShapedGlyph`,
  `BidiRun`, `LayerStyle`, `AccessRequest`, `AccessEntry`, `AccessUpdate`,
  `FrameOutcome`, `ClassicLook`, `CupertinoLook`, `FluentLook`, `LiposLook`,
  `MaterialLook`, `CommandItem`, `TreeNode`) and open enums (`ToastKind`,
  `Placement`, `ModelEvent`, `FontWeight`, `FontFamily`, `TextOverflow`, `Fit`,
  `QrErrorCorrection`, `lipos_mobile::Backend`, `ButtonVariant`,
  `StandardButtonKind`, `BadgeKind`, `AvatarStatus`, `AlertKind`) as
  `#[non_exhaustive]`. Construct structs through their constructors / `with_*`
  builders instead of struct literals and include wildcard arms in cross-crate
  matches.
- Hid redundant/internal submodules: `lipos::navigation::router` and
  `lipos::navigation::stack_nav` are now private (import `Router`,
  `StackNavigator`, and `Navigator` directly from `lipos::navigation`);
  `lipos_android::protocol` and `lipos_ios::{ffi, platform, protocol}` are
  marked `#[doc(hidden)]`.

### Added

- Core control enhancements: `ButtonVariant` (`Default`, `Primary`, `Outline`,
  `Ghost`, `Danger`) with `Button::variant(..)`, `Button::icon(LineIcon)`,
  `LineIcon` re-exported from `lipos::widgets` and `lipos::prelude`, tristate
  `Checkbox::indeterminate(..)`, and `Dropdown::on_selected(..)` (in Rust and
  `.lipos`).
- 31 new widgets in `lipos::widgets` (and `.lipos` via `lipos-compiler` with
  structured children and Rust-twin verification):
  - Display & feedback: `Icon`, `Badge` (`BadgeKind`), `Tag`, `Avatar`
    (`AvatarStatus`), `Kbd`, `Alert` (`AlertKind`), `Skeleton`, `EmptyState`.
  - Rich inputs & pickers: `StandardButton` (`StandardButtonKind`),
    `ToggleButton`, `SegmentedControl`, `NumberInput`, `RangeSlider`, `Rating`,
    `OtpInput`, `Calendar` (standalone inline calendar), `ColorPicker` (2D HSV
    + hue + alpha + presets popup).
  - Disclosure, navigation & layout: `Collapsible`, `Accordion`
    (`AccordionItem`), `TreeView` (`TreeNode` / `TreeItem`), `Breadcrumb`,
    `Pagination`, `Sidebar` (`SidebarItem`), `Toolbar`, `StatusBar`,
    `DescriptionList` (`DescriptionItem`), `Carousel`.
  - Overlays, tools & charts: `Drawer` (`DrawerSide`), `HoverCard`,
    `CommandPalette` (`CommandItem`), `DiffView`, `PieChart` (`PieSlice`),
    `Sparkline`.
- Unified reactive inputs & sizing: extended `Value<T>` constant conversions
  (`Date`, `Time`, `LineIcon`, `Vec<f32>`, `Vec<TreeNode>`); `DatePicker::new`,
  `TimePicker::new`, `Dropdown::new`, `ComboBox::new`, `ListView::item_heights`,
  `ColorPicker::new`, `Calendar::new`, and `Sparkline::new` accept
  `impl Into<Value<T>>`; `StatusBar::height` accepts `impl Into<Length>`.
- Programmatic focus parity: added `.focus_handle(&FocusHandle)` (and `.lipos`
  `name.focus();`) to `SpinBox`, `ComboBox`, `DatePicker`, `TimePicker`, and
  `TableView`.
- Ergonomic constructors and builders: `ToastConfig::{new, info, success,
  warning, error, duration_ms}`, `TextStyle::{new, with_size, with_weight,
  with_italic, with_family, with_letter_spacing, with_direction}`,
  `LayoutOptions::{with_letter_spacing, with_max_width, with_wrap, with_elide,
  with_direction}`, `LayerStyle::{new, with_opacity, with_transform}`,
  `AccessRequest::new`, `AccessEntry::new`, `AccessUpdate::new`, and
  `FrameOutcome::new`; added `Copy, Debug, PartialEq, Eq` on `ToastKind`,
  `Debug, PartialEq, Eq` on `ToastConfig`, and `Clone, Copy, Debug` on
  `lipos_designs::Classic`.
- Pre-publish release gate script (`scripts/release-check.sh`) validating
  workspace version alignment, per-crate license files, changelog coverage,
  `cargo deny`, optional `cargo semver-checks`, and full `scripts/check.sh`.
- Three new design showcase pages (`pickers_ext`, `display`, `navigation_ext`)
  covering all new widgets across all 5 designs in light/dark and 1.0×/1.5×.

## [0.4.0] - 2026-12-20

### Breaking

- `Event::Scroll` has a `unit: ScrollUnit` field (`Lines` for wheel notches,
  `Pixels` for touchpads; `ScrollUnit::to_pixels`/`to_lines` convert).
  Code building the event adds `unit: ScrollUnit::Lines`; patterns without
  `..` add the field. lipos-winit now reports touchpad deltas as pixels
  (physical; the app turns them logical) instead of dividing by 20.
- The focus ring no longer shows after a click, only after keyboard use.
- A `&` in `Button`, `Menu` and `MenuItem` titles now marks an access key
  and is not shown (`Q&A` shows "QA" with A underlined while Alt is held);
  write `&&` for a literal `&`.
- Window shortcuts wait while a modal dialog is open.
- `Paint` is `#[non_exhaustive]` (it gained `Radial`; match it with a
  wildcard arm), and `Canvas` has a new required method, `paint_layer`.
- `Node::activate` takes the `EventCx` (`fn activate(&mut self, cx:
  &EventCx<'_>) -> bool`).
- `App::show_toast` and `EventCx::show_toast` return a `ToastId`; a closure
  that returned the call adds a `;`.
- `lipos::navigation` is public. `StackNavigator` is moved by its
  `Navigator` (`stack.navigator()`, cloned into the pages' buttons: `push`,
  `pop`, `replace`, `can_pop`, `current`) and slides by itself on the app's
  frames, anywhere in a tree: `tick_animation`, the `router` field and the
  `&mut` `push`/`pop`/`can_pop` are gone, `StackNavigator::new` takes only
  the `Router`, `Router::register` builders get the `&Navigator`, and
  `Router::push`/`pop`/`replace` are gone (navigate through the
  `Navigator`).
- `LiposLook` has a new field, `mark_border` (the border of empty check
  boxes and radios).
- Right-to-left text: `TextStyle` and `LayoutOptions` have a `direction`
  field and `TextRun` `bidi_runs` and `len` fields (struct literals without
  `..` add them). `Fonts::shape`, `shape_spaced`, `shape_cached`, `measure`
  and `FontContext::shape` take the direction from the text: Hebrew or
  Arabic comes back at `level` 1 with its glyphs in right-to-left order. In
  right-to-left and mixed-direction text `TextRun::boundaries` lists caret
  positions in text order whose x no longer only grows; measure line widths
  with the new `TextRun::advances`, hit test with `TextRun::hit`. For a line
  laid out with spaces hanging past its end, `boundaries` also has a stop
  at the end of the shaped text. `FontContext::hit_position` picks the
  nearest position. A `Text` without `horizontal_alignment` puts a
  right-to-left paragraph at the right, and a `RichText` or `Markdown`
  paragraph that is right to left measures as the full width it is given
  (when that is finite) so it can sit at the right.

### Added

- Native mobile core primitives (`lipos`, `no_std` + `alloc`): multi-touch
  events (`TouchBegin`, `TouchMove`, `TouchEnd`, `TouchCancel`,
  `TouchLongPress`), surrounding-text IME deletion (`ImeDeleteSurrounding`
  and `ImeDeleteSurroundingUtf16`), rich IME metadata (`TextInputConfig`,
  `TextInputKind`, `ReturnKeyAction`, `AutoCapitalize`), `HapticKind`,
  `EdgeInsets` and `SafeArea` (`.avoid_keyboard(true)`), `App::back_requested`,
  `App::purge_caches`, inertial `TouchScroller` kinetic scrolling and fling
  physics on `ScrollArea`, `ListView`, `VirtualListView`, and `MessageList`,
  teardrop selection handles and floating Cut/Copy/Paste/Select All toolbar on
  `TextEdit` and `SelectableArea`, and `.lipos` support for `SafeArea` plus
  `TextEdit` mobile properties (`input_type`, `return_key`, `autocorrect`).
- New crate `lipos-mobile`: shared pure-Rust mobile runtime with
  `MobileSession`, suspendable dirty-row `GpuPresenter` (`wgpu` Vulkan on
  Android and Metal on iOS) with automatic `SoftPresenter` (`softbuffer`)
  fallback, `ConsumerTree` (`accesskit_consumer`), and hardened
  `validate_external_url`, `app_data_dir`, and `app_cache_dir` OS services.
- New crate `lipos-android`: native Android adapter built on `android-activity`
  (`GameActivity`) with an embedded thin Kotlin `LiposActivity.kt` bridge
  (edge-to-edge `WindowInsetsAnimation`, Vietnamese Telex/VNI `InputConnection`,
  synchronous Predictive Back, Material You palette and font scale,
  deadlock-free clipboard cache, haptics, and `logcat` diagnostics).
- New crate `lipos-ios`: native iOS C-ABI adapter (`lipos_ios.h`),
  `accesskit_ios` VoiceOver integration, and an embedded thin Swift
  `LiposShell.swift` (`UIView` + `CAMetalLayer`, `UITextInput` marked-text
  composition, ProMotion 120 Hz auto-sleeping `CADisplayLink`, SafeArea and
  keyboard insets, and synchronous background GPU suspend).
- Mobile developer CLI (`tools/cargo-lipos`: `mobile doctor`, `init`, `build`,
  `dev`) and `examples/mobile-showcase` sharing one `.lipos` UI natively across
  Desktop, Android, and iOS.
- `Button::on_clicked_cx(|cx, bounds| ..)`: an action with the event context
  and the button's bounds (a modal, a popup beside the button, a toast, the
  clipboard), run on a click, Enter, the access key or an assistive
  technology's click.
- Toasts with `duration_ms: 0` stay until `App::dismiss_toast(id)` or
  `EventCx::dismiss_toast(id)` removes them (any toast can be dismissed
  early).
- `ShortcutArea::new(child).shortcut(combo, action)`: window shortcuts bound
  while that part of the tree is shown (a page's own keys).
- The window material is live on Windows 11: where a frame still shows the
  window fill of a theme asking for `Backdrop::Mica` or `Backdrop::Acrylic`
  (the Fluent design asks for Mica), the system draws the material, tinted
  light or dark with the theme. lipos-winit feature `backdrop` (default);
  only the CPU presenter (the GPU surface is opaque); other systems, and
  macOS vibrancy, keep the solid colour. `App::window_backdrop()` reports
  the material and the fill.
- lipos-winit `dialog::MessageDialog`: the system's message box (MessageBox,
  a macOS system alert, zenity on Linux) with a `MessageLevel` icon and `MessageButtons`
  (Ok, OkCancel, YesNo, YesNoCancel), shown off the event loop; the
  `MessageAnswer` arrives through an `App::channel` sender. On Windows the
  buttons take the modern style only in an executable whose manifest asks
  for Common Controls 6. The showcase Windows page has Message boxes and
  Window backdrop sections.
- Bidirectional text (Unicode bidi, UAX #9): Hebrew, Arabic and other
  right-to-left scripts read right to left, also inside left-to-right
  text and the other way round, with mirrored brackets. A paragraph takes
  its direction from its first strong letter, or from
  `TextDirection::LeftToRight`/`RightToLeft` (`Text::direction`,
  `TextEdit::direction`, `TextStyle::direction`,
  `LayoutOptions::direction`); a right-to-left paragraph sits at the right
  in `Text`, `RichText`, `Markdown` and `TextEdit`. In a `TextEdit` the text
  is stored in typing order, `Left`/`Right` move the caret on screen
  (visually) once the text has right-to-left parts, `Home`/`End` stay
  logical; selections across a change of direction (`TextEdit`,
  `SelectableArea`, `Markdown`) paint one box per piece. lipos-text:
  `bidi` module (`TextDirection`, `ParagraphLevels`, resolved once per
  paragraph so wrapped lines order their text as UAX #9 says, `needs_bidi`,
  `level_runs`, `visual_order`), `Fonts::shape_directed` and
  `Fonts::shape_uniform`, `TextRun::is_rtl`, `is_bidi`, `hit`, `selection`,
  `advances`, `BidiRun`, `run::nearest_stop` and `run::visual_neighbor`.
  Text without right-to-left characters skips the algorithm. The showcase
  Text page has a Bidirectional text section.
- Accessibility (`lipos::access`): nodes describe themselves
  (`Node::accessibility`, `Node::child_access` for keyed children,
  `Node::access_order`, `Node::reveal` for scrolling); `App::access_tree`,
  `App::access_update` (only what changed, nothing built until asked),
  `App::access_action` (refused under a modal dialog), `App::set_access_name`
  and `Event::Access`. Buttons, check boxes, switches, text fields (passwords
  hide their value), text, rich text, Markdown blocks, message-list rows
  (ids follow their keys), menus and dialogs describe themselves.
- lipos-winit feature `accesskit` (default): screen readers (Narrator,
  NVDA, VoiceOver, Orca) through AccessKit; `Host` windows have it,
  `Embedded::enable_accessibility` adds it to windows a host makes. `Host`
  windows are created hidden (and unmaximized) and shown once attached.
  Example `a11y`.
- lipos-winit: on Wayland a frame that drew nothing no longer stops every
  later redraw (a frame callback was asked for without a commit, so timers,
  closing and values from other threads stalled until the next input).
- lipos-winit: typed text is kept while an input method is enabled but not
  composing (X11 and Wayland enable it with input focus, macOS after the first
  composition, and plain keys were dropped); `LIPOS_LOG_INPUT=1` (debug
  builds) prints key and input-method events. Clipboard on Wayland
  (data-control). CI also runs on Wayland (headless sway) and Intel macOS;
  `docs/platform-matrix.md`.
- lipos-winit feature `gpu`: `Window::backend(Backend::Gpu)` (or
  `LIPOS_BACKEND=gpu`) presents through wgpu — the damaged rows of the
  CPU-drawn frame are uploaded to a texture and drawn 1:1; no GPU work while
  idle. Without a hardware GPU (or the feature) windows present on the CPU
  as before. `Embedded::with_backend`, `Embedded::backend`,
  `Embedded::presented`; example `bench_present`.
- New crate `lipos-webview`: `WebviewWindow::builder()` (title, size,
  `html` or `dir`, `csp`, `allow_origin`, `on_message`) opens a sandboxed
  system webview window on a `lipos_winit::Host`; `WebviewHandle` posts
  messages (`post`, `eval`), closes it, and reports why it could not open
  (`error`). Content is served from its own origin with a
  Content-Security-Policy (`DEFAULT_CSP`), paths cannot leave its folder,
  navigation outside it, new windows, downloads and permission requests are
  denied, devtools only in debug builds. On Linux the webview gets a GTK
  window (X11 or Wayland). Example `skill_ui`.
- lipos-winit: `WindowOpener::open_window` and the `HostWindow` trait for
  windows a `Host` drives that Lipos does not draw; `WindowOpener::close`.
- Keyboard interaction: window shortcuts (`App::shortcuts`, `Shortcuts`,
  `KeyCombo::parse("Ctrl+Shift+K")`, `ShortcutPolicy`, `Shortcuts::add_when`), checked before the
  focused widget (typing keys yield to a focused text field); a
  `MenuBar` binds its items' `shortcut`s while it is in the tree; access
  keys with `&` in `Button`, `MenuBar` and menu item titles (`&&` is a
  literal `&`): Alt+letter activates, underlined while Alt is held
  (`Event::ModifiersChanged`, reported by lipos-winit), always in open
  menus; the focus ring shows only after keyboard use
  (`RenderCtx::focus_visible`, `mnemonics_visible`); `Tooltip::delay_ms`
  and `Theme::tooltip_delay_ms`; open popups follow their anchor when it
  scrolls or moves and flip when out of room; overlay enter/exit fade and
  scale with `Theme::overlay_transition_ms` (0, off, by default).
- `Node::activate_mnemonic`, `Node::retired`; `KeyCode` is `Ord + Hash`.
- Transforms and radial gradients: `Paint::Radial(RadialGradient)` and
  `Paint::radial`; public `math::Affine` (translate, scale, rotate, about,
  then, invert, map_rect); `Canvas::paint_layer(bounds, LayerStyle, …)`
  (a move or even scale draws straight through; a rotation or skew through
  an offscreen layer with anti-aliased edges); a `Transform` widget whose
  child is drawn, hit, focused and repainted where the transform puts it
  (`Node::transform`, `Node::child_region`); `ScaledCanvas` is public with
  `ScaledCanvas::with_offset`; `Lerp` for `Point`, `Size`, `Rect` and
  `Affine`; `StackNavigator` draws its slide transition.
- Images: features `image-webp` (WebP lossy, lossless, alpha) and
  `image-gif` (a GIF's first frame) for `Bitmap::decode`, both needing
  `std`; `Texture`, a bitmap updated in place (stable id, a version per
  update, only the image's rectangle repaints) with `update`,
  `update_from` and `Bitmap::decode_into` (a same-size JPEG decodes
  straight into it); `Bitmap::version`; `Image::texture` and
  `Image::fit(Fit::{Fill, Contain, Cover, None})`; bitmaps drawn at half
  their size or less are drawn from cached halvings (`MipCache`, kept by
  `TargetRenderer`; `FramebufferCanvas::with_mips`), so they no longer
  shimmer. Example `screencast`.
- Channels with backpressure: a channel wakes the event loop at most once
  a tick however often it is sent to, and a tick takes at most
  `channel::DRAIN_CAP` (256) values from it, the rest next tick.
  `App::channel_bounded` with `Sender::try_send` / `TrySendError`,
  `App::channel_batch` (what arrived since the last tick in one call),
  `App::latest` (only the newest value), `Sender::len`. Module
  `lipos::channel` is public. Example `tokio_events`.
- OS services for a composer: `Platform::open_url` (lipos-winit opens only
  `http`, `https` and `mailto` URLs, off the UI thread), `clipboard_image` and
  `set_clipboard_image` (images up to 8192 px a side); file drag and drop as
  `Event::FileHover`/`FileDrop`/`FileHoverCancel` (one event per drag step,
  with the pointer position when the system reports one) and a `DropArea`
  widget;
  `lipos_winit::dialog::FileDialog` (open, open several, folder, save) that
  never blocks the event loop and answers through an `App::channel` sender
  (feature `dialogs`, on by default); `App::platform`. Example `composer`.
- Self-drawn window frames: `lipos_winit::Window::decorations(false)`,
  `shadow`, and (macOS) `transparent_titlebar`; core widgets `DragRegion`
  (drag, double click maximizes), `ResizeBorder` (edges and corners resize,
  off while maximized) and `TitleBarButtons` (minimize, maximize/restore,
  close; follows `App::window_state`). They report where they are through
  `Platform::set_chrome_regions` (`ChromeRegions`); on Windows (feature
  `win-chrome`, on by default) a window subclass then lets the system treat
  them as its frame: dragging with snapping, the snap layouts flyout over the
  maximize button, edge resizing. The `two_windows` example's first window
  draws its own frame.
- `MessageList`: a chat history of keyed rows of any height, built only near
  the viewport (`KeyedProvider`, or `ModelRows` over a `Model`); offsets in
  O(log n); the view stays anchored to a row when rows arrive above or change
  height; at the end it follows growth until the user scrolls up; wheel
  notches glide. `MessageListHandle`: `scroll_to_key(key, ScrollAlign)`,
  `scroll_to_bottom`, `invalidate`, `is_at_bottom`. Example `chat_history`.

- `lipos::testing`: `Harness::double_click`, `drag`, `scroll` and `size`; `diff`
  bounds the pixels two frames differ in; with `image-decode`, `png` and
  `Harness::frame_png` (plus `save_png` with `std`) write a frame as a PNG.
- Examples: a changed golden frame is written as a PNG under
  `target/tmp/lipos-goldens/`; the `headless` example renders a tree to a PNG at
  a size and scale.
- `lipos::markdown`: a GitHub-flavoured Markdown parser (`parse`) into `Block`s with a `source`
  byte range each: paragraphs with continuation lines, ATX and setext headings with inline markup,
  nested block quotes, bullet and ordered lists (tight or loose), task items, fenced and indented
  code, tables with column alignment (`ColumnAlign`), thematic breaks and HTML blocks (as text);
  inlines by the CommonMark emphasis rules plus strikethrough, code spans, links, images,
  `<…>` and bare `www.`/`http(s)://` autolinks, hard breaks, escapes and entities. GitHub
  footnotes: `[^label]:` definitions (`BlockKind::FootnoteDefinition`, holding the blocks indented
  4 columns under them) and `[^label]` references (superscript spans), which are references only
  when some definition, before or after them, has the label (ignoring case and runs of white
  space); otherwise they stay text. Reference links are not supported. Untrusted input stays
  bounded: nesting is capped at `MAX_NESTING` (footnote definitions count), tables at
  `MAX_TABLE_COLUMNS` columns, footnote labels at 999 bytes, and past `MAX_FOOTNOTES` (1000)
  distinct footnote labels only the first defined count.
- `IncrementalDoc`: a source with its blocks; after an append it re-parses only the open last
  block, after an edit only the blocks the edit can reach, always equal to a whole parse. The
  blocks citing a footnote whose first definition arrives or last one goes are built again and
  listed by `refreshed` (`changed` stays the re-parsed blocks).
- `MarkdownSource`, a shared appendable document (`append`, `set`, `version`, `subscribe`,
  `blocks`, `first_changed_block`), and `Markdown::from_source`: streamed tokens re-parse and
  lay out only the open block, without copying the text.
- `TextSpan::strike` and `TextSpan::image` (alt text with the image source; the widget draws the
  alt text) with their constructors; struck-through spans draw a line.
- `TextSpan::superscript` (a field and a builder): three quarters of the size, raised above the
  baseline.
- `lipos-winit`: `Host` runs several windows on one loop and ends when the last
  closes; `WindowOpener` (from `Host::opener` or `lipos_winit::opener(platform)`)
  opens windows at runtime and returns a `WindowHandle`, or ends the loop with
  `exit`. `Window::position` and `Window::maximized`; `Embedded::geometry` and
  `Embedded::on_geometry` report a `WindowGeometry` to save. A DPI change now
  keeps the window's logical size.
- `lipos`: window control through `Platform` default methods
  (`begin_window_drag`, `begin_window_resize(ResizeEdge)`, `set_window_state`,
  `window_state`), `App::window_state()` signal, `WindowState`, `ResizeEdge`,
  `CursorIcon::{ResizeNwse, ResizeNesw}`, and `Platform::as_any`.
- `lipos-text`: OpenType shaping through HarfRust (GSUB substitutions and
  ligatures, GPOS kerning and mark positioning) with font fallback per
  grapheme cluster; `Fonts::shape_cached` shares runs with a bounded cache, so
  text drawn every frame is shaped once; `layout::break_opportunities` (UAX #14).
- `lipos-text`: `FallbackSource` finds fonts on demand for characters no
  registered font draws (asked at most once per character; a face it gives is
  reused for later characters); `Fonts::set_fallback_source`, `FontData`,
  `font_covers`; faces of font collections (`.ttc`) by index
  (`GlyphAtlas::from_static_index`).
- `lipos-winit`: `system_fonts()` takes emoji, CJK and symbols from the fonts
  installed on the machine (fontdb on Windows, macOS and Linux).
- Frame work scales with what changed: a scroll moves the content
  (`Node::translate`) instead of laying it out again, moves the pixels already
  drawn (`Canvas::scroll_rect`, `EventCx::repaint_scrolled`; only when nothing
  else paints there — `Node::paints_over_children`) and repaints only the
  uncovered strip; only the moved subtree subscribes again and refreshes
  its tab stops; content that grows (a streamed reply) is laid out at its
  nearest relayout boundary (`Node::relayout_inside`, a `ScrollArea` that
  keeps its size; `Measure::node_path`, `DirtyRect::subscribing_path`) instead
  of the whole tree. Scrolling a 5 000-row list: 28.5 ms → 1.6–2.0 ms a tick.
- Damage is kept as up to four rectangles, each painted apart and presented
  apart (`BufferTarget::take_damage_rects`).
- `SelectableArea`: selection across the read-only text inside it
  (`RichText`, `Markdown`, and any widget returning `Node::selectable_text`):
  drag, double click (a word), triple click (a block), Shift+arrows and
  Shift+Home/End, Ctrl+A, Esc, and Ctrl+C copying the text joined by `\n`, or
  what `on_copy` makes of a `CopiedText` (plain text and Markdown source).
  The `SelectableText` trait describes such text.
- `Event::TripleClick`, after a double click's third press; `Harness::triple_click`.
- `Node::draws_focus_ring` (default `true`): a node focused only to take
  shortcuts can ask for no ring.
- `Markdown` draws every GFM block: tables (columns as wide as their content,
  the header row on a band, column alignment), task boxes, numbered and nested
  lists with their own markers, nested quote bars, block images and monospace
  code blocks; code blocks and tables wider than the widget scroll sideways
  (horizontal wheel or touchpad). Links show the hand cursor.
- `Markdown` shows footnotes as GitHub does: a reference is a superscript number, by order of
  first reference; the first definition of each cited label is listed at the end under a divider,
  ending in a back link `↩`, and definitions show nowhere else (uncited ones not at all). A click
  on a reference reports `#fn-<n>` to `on_link`, on `↩` `#fnref-<n>` (the widget does not scroll
  itself). Copied text and screen readers get the notes after the text; a no-break space sets a
  reference apart from the word before it in copied text, and screen readers hear "footnote 1"
  and "Back to reference 1". Copying a note as Markdown gives its definition. Streaming or
  editing lays out only the blocks and notes whose text or numbers changed.
- `Markdown::highlighter` (with `CodeStyle`) colours code blocks, called once
  per distinct block; `Markdown::image_resolver` supplies image bitmaps (a box
  with the alt text until one loads, then only that block is laid out again);
  `Markdown::on_code_copy` adds a copy button to code blocks.
- Examples `chat_transcript` and `markdown_stream` (a reply streamed in a few
  bytes at a time).
- `RichText::font_size` and a reactive `Markdown::font_scale` (a constant or a
  signal): a chat's font-size setting changes the content's text size and lays
  only those widgets out again, leaving the rest of the window as it is.
- Colour emoji (feature `color-glyphs` of `lipos-text` and `lipos`, on in
  `lipos-winit`): COLR v0 layers and v1 paint graphs (gradients, transforms,
  compositing) and CBDT/sbix bitmaps, drawn in their own colours with the text
  colour's opacity and cached per font; `ShapedGlyph::color`. An emoji with the
  presentation selector (❤️) takes a colour face over a text font that has the
  character; keycaps (1️⃣) resolve as emoji.

### Changed

- `ShapedGlyph` has a new public field, `color`: code building it with a
  struct literal must set it.
- A repaint covers whole pixels: a damaged rectangle with a fractional
  edge no longer clears a pixel row of a widget it then skipped (stale edges
  in the Classic design's bevels).
- A double click in a text field selects a word by UAX #29 (each ideograph is
  a word; was a run of letters and digits). A third press of a run is now a
  triple click rather than the start of a new double click.
- A `Button` follows its label signal (the label was read only at layout).
- `ScrollArea` offers the sideways part of a wheel or touchpad scroll to its
  content first; what the content does not take scrolls the area as before.
- A streamed Markdown append that keeps the document's height repaints only
  from the changed block down (was the whole widget): 1920×1080 append + frame
  p50 19 µs, p99 0.78 ms.
- `RichText` and Markdown paragraphs share one paragraph layout: each line is
  shaped once per span (kerning across words, no shaping at paint), spans of
  different sizes share a baseline, and a word wider than the line breaks
  between characters instead of overflowing.
- Text wraps at Unicode line break opportunities (after hyphens, between CJK
  ideographs) instead of only at spaces, in `Fonts::layout` and `RichText` /
  `Markdown`. Kerning now comes from the font's GPOS table, so text is a few
  pixels narrower than before; letter spacing is added after each grapheme
  cluster. `Fonts::advance` and `Fonts::kerning` are measured by shaping.
- `Markdown` renders the new parser's blocks: lines of a paragraph join, ordered items show
  their number, task items `[ ]`/`[x]`, table rows show as text with `|` between cells and HTML
  blocks as code. A changed `Markdown::new` source re-parses only from its first changed block.
- `TextSpan` has two more public fields: code building it with a struct literal must set them
  (or use `..TextSpan::plain(text)`).
- `lipos-winit`: `run`, `run_app` and `Window::run` run on `Host`. The
  `two_windows` example opens its second window from a button.
- `MessageList` scrolling moves the drawn pixels even when a row built just
  outside the view measures differently from its estimate (was a repaint of
  the whole list on those steps, about one step in seven of a long chat).
- Windows 11: hovering a self-drawn maximize button (`TitleBarButtons`) opens
  the snap layouts flyout when the window is not maximized too. A window that
  draws its own title bar (`DragRegion`/`TitleBarButtons`) keeps its 1-pixel
  strip of frame (which gives it the system shadow) along the bottom edge
  instead of the top.
- `TitleBarButtons` follow WinUI 3's Fluent title bar: 32 px tall
  (`TitleBarButtons::HEIGHT`; `.height(TitleBarButtons::HEIGHT_TALL)` for a
  48-px bar), with 10-px glyphs whose strokes are `round(scale)` device
  pixels wherever the buttons sit (were 11 px, blurred over two rows at
  125 %). The `two_windows` title is 12 px, 16 px in, as WinUI sets it.
- `Canvas::scale` (default 1): device pixels per surface pixel, so a widget
  can size a stroke to whole device pixels.
- Material keeps its own colour roles when the system reports an accent
  colour (`Design::follows_system_accent`, default `true`; Material says
  `false`): the system accent in place of `primary` alone clashed with its
  tonal containers. High contrast still applies.
- Text fields inset their text by the theme's `Metrics::field_pad_x`
  (default 4 as before; Material 16, Fluent 11); a drop-down's field keeps at
  least 8.
- `SpinBox` sizes itself to a 72-px field beside its buttons unless given a
  width (was 120 px in all, which left Material's field about 30 px); a set
  width widens the field.
- Design showcases: `cargo run -p lipos-examples --bin
  fluent|material|win32|cellos|cupertino` shows every widget and the ways to
  use it in that design, on any OS, light or dark.

### Fixed

- Desktop (`lipos-winit`) and mobile (`lipos-mobile`) GPU/software presenter
  hardening: drop lost `wgpu::Surface` before recreating `VkSurfaceKHR`, use
  universally supported `Rgba8*` upload textures with shader BGRA swizzle and
  `usize` pixel offsets, guard `resize` against GPU texture limits with
  automatic CPU fallback, resize `softbuffer` surfaces only on dimension
  changes with clamped damage rects, and keep `Event::ImePreedit` blocked and
  masked on password and `read_only` fields.
- Lipos design: an empty check box or radio has a border that stands out
  (3:1) on the light and the dark palette.

## [0.3.0] - unreleased

First release on crates.io. Lipos grew inside [Cellos](https://github.com/dxsl-org/cellos)
as ViUI; 0.3.0 is its first version as a standalone toolkit.

### Crates

- `lipos`: `no_std` + `alloc` core with layout, widgets, signals and models, themes,
  the CPU renderer and the `PixelTarget` contract.
- `lipos-raster`, `lipos-text`, `lipos-fonts`: the pixel primitives, text layout,
  and the bundled Inter and JetBrains Mono fonts.
- `lipos-compiler`, `lipos-build`, `lipos-macros`: the `.lipos` language, compiled
  to Rust from `build.rs` or inline with `lipos!`.
- `lipos-winit`: a desktop window (winit + softbuffer), with clipboard and IME,
  drawn at the window's DPI scale. `Window` sets a minimum or maximum
  size, resizability and centring; `App::close_handle` closes it from UI code.
  `lipos_winit::Embedded` attaches an app to a window of an event loop the host
  owns (several windows, custom user events); `run` is built on it. With the default
  `system-appearance` feature it follows the OS's light or dark mode, accent colour,
  contrast, reduced motion and text size while the app runs, and `run` draws with the
  OS's UI font (`Window::system_font`, `lipos_winit::system_fonts`).
- `lipos-designs`: design systems, each a light and a dark theme with its own look:
  Fluent, Material 3, Cupertino, Lipos (the Cellos look) and Classic, one feature each;
  `native_design()` picks the one for the OS.

### The `.lipos` language

- Components with properties, two-way bindings to widget values (`@=`), named
  elements (`as`), callbacks, pure and action functions, structs, enums, extern
  types, imports and child slots.
- Lists that change (`property <[T]>`), shown with `for` and virtualised
  `ListView` rows.
- Handlers with assignments, calls, list edits, `if`/`else` and `return`.
- Box properties on every element: `background` (color or `linear_gradient`),
  `border_radius`, `border_width`, `border_color`, `opacity`, `clip`, `padding`,
  `enabled`, `focusable`.
- Text styling: size, weight, italics, family, alignment, wrapping, eliding and
  letter spacing.
- Input: `TextEdit` options, `KeyArea` key handlers, `name.focus()`.
- Settings controls: `Switch`, `RadioGroup`, `SpinBox`, `Spinner`; `Slider` takes
  `minimum`, `maximum`, `step` and `vertical`.
- Menus and hints: `ContextMenuArea` and `MenuBar` with `Menu`, `MenuItem`, `MenuSeparator`;
  `tooltip` on every element.
- Layouts: `Grid { Row { .. } }` with `colspan`/`rowspan`, `Stack`, `Align`, `GroupBox`, `Splitter`.
- Pictures: `Image { source: image_url("photo.png"); }` (a file next to the `.lipos` file, built in),
  `Svg { source: image_url("icon.svg"); colorize: c; }`, `QrCode { data: s; }` (features of lipos).
- Pickers: `DatePicker` (`labels: vietnamese;`, `minimum`/`maximum`, `accepted(date)`) and `TimePicker`
  (`twelve_hour`); built-in `Date` and `Time` structs.
- Data views: `TableView { rows: xs; TableColumn { title: ..; field: ..; } }` (sort requests, row
  activation, `current_row`), `ComboBox` (filters as you type, `allow_custom`), `ScrollArea { horizontal: true; }`.
- `TabWidget { Tab { title: ..; page } }` with a bound `current` tab.
- Pointer and popups: `TouchArea` `has_hover`, `mouse_cursor`, `secondary_tapped(x, y)`,
  `double_tapped`, `scrolled(dx, dy)`; `PopupWindow as menu { .. }` inside an element,
  opened with `menu.show()` / `menu.show_at(x, y)` and closed with `menu.close()`.
- Time: `duration` values (`250ms`, `1s`), `Timer`, `states { }` and
  `animate p { }`.
- Built-in functions: `min`, `max`, `abs`, `clamp`, `round`, `floor`, `ceil`,
  `linear_gradient`.
- Drop shadows on every element: `drop_shadow_color`, `drop_shadow_blur`,
  `drop_shadow_offset_x`, `drop_shadow_offset_y` (Slint's `drop-shadow-*`).
- Diagnostics recognise spellings from other UI languages (Slint among them) and
  name the `.lipos` form.

### Rust API

- One API for both ways of writing a UI: the `.lipos` element `Button` is the
  type `Button`, its handler `clicked` is `on_clicked`.
- `Canvas` drawing with rounded rectangles, gradients (`Paint`), bitmaps, text
  runs, drop shadows (`BoxShadow`), wide round-ended strokes (`stroke_line`: the 2px check
  mark), clips and opacity groups; `docs/canvas-gpu-mapping.md`
  maps it to a GPU. The CPU canvas anti-aliases rounded corners, rounded clips and slanted
  lines (straight edges stay on whole pixels) and filters scaled bitmaps (interpolated when
  enlarged, averaged when shrunk, exact at their own size). `lipos-raster` keeps its
  pixel-grid primitives and adds `*_smooth` ones.
- `Animated` values and the `Animate` node, `Timer`, `App::channel` (`std`),
  `App::next_deadline` so a runner can sleep.
- Logical pixels: every length is logical; `App::set_scale` draws them at a
  display's scale (text rasterised at the scaled size, edges on whole pixels)
  and maps pointer positions back.
- Fonts: `App::register_font`, `App::add_fallback_font`, `App::set_font_size`.
- `lipos_text::fonts::Fonts` for code drawing into its own pixels: `shape` + `draw_run`,
  `measure`, per-character `advance` and `kerning`. `Fonts::with_faces` and
  `App::with_fonts` link only the bundled faces a program draws (`Fonts::new` links all six).
- Themes: light, dark and paper; `App::set_theme`, `App::follow_palette`. Besides colours a
  `Theme` carries design tokens: `shape()`, `metrics()`, `state_layer()`, `focus_ring()` and
  `elevation()` and `window_backdrop()` (Mica, Acrylic, vibrancy, shown as their solid fallback
  colours); `KioskTheme` has touch-sized controls. `Theme::look()` (`theme::Look`) paints the
  chrome of the standard controls (button, text field, check box, radio, switch, slider, progress
  bar, drop-down, popups, scroll bar, tabs, focus ring); `theme::Design` is a light and a dark
  theme with one look, drawn with `App::set_design` or switched from UI code with
  `App::follow_design`. Single-line text fields grow to `Metrics::control_min_height` with
  their text centred, and drop-downs follow `Metrics::field_height` / `field_pad_y`.
- System appearance: `theme::set_system_appearance` reports the palette, accent colour (made
  readable on each palette), contrast, reduced motion and text scale from any thread;
  `theme::system()` applies the accent and contrast, animations jump to their end under reduced
  motion, and every text size follows the text scale.
- Optional features `image-decode` (`Bitmap::decode`: PNG of any depth, baseline and progressive
  JPEG; sizes checked from the header before decoding; errors, never panics), `svg` (`Svg`: a flat
  SVG subset for icons, anti-aliased, `colorize`, `skipped()` names what is left out) and `qr`
  (`QrCode`). `scripts/check.sh` checks each alone on the bare-metal target.
- `lipos::date`: `Date` (validation, weekday, adding days and months), `Time`, `DateLabels` (English,
  Vietnamese). `DatePicker` (month calendar, keyboard, range, today) and `TimePicker` (24 or 12 hour;
  keys, digits, wheel).
- `TableView` and `TableColumn`: rows of a model under resizable column headers, only the rows in
  view drawn, a current row kept on its item as rows come and go, sorting on request. `ComboBox`:
  a text field that filters its items as you type. `ScrollArea::horizontal`.
- Layouts: `Grid` (columns and rows that line up, spans, one stretching column), `Stack` and
  `Align` (children over each other, placed at edges or corners), `GroupBox`, `Splitter` (dragged or
  moved with the keys, minimum pane sizes, a bound ratio).
- Menus: `Menu` / `MenuItem` (shortcut text, check mark, disabled, submenus), `ContextMenuArea`
  (right click, Shift+F10), `MenuBar` (click or keys; Left/Right move between menus); menus take the
  keys while open (`EventCx::push_menu_at`). `Tooltip` (`Decoration::tooltip`) shows after the
  pointer rests half a second.
- Controls: `Switch`, `RadioGroup` (one Tab stop, arrows move the choice), `SpinBox` (typed,
  stepped by buttons, keys and the wheel), `Spinner` (turning or a fraction); `Slider` gains
  `minimum`/`maximum`/`step`/`vertical` and keyboard steps.
- Pointer: `TouchArea` reports hover (`has_hover`), right clicks (`on_secondary_tapped`),
  double clicks and the wheel, and sets the mouse cursor (`mouse_cursor`, `CursorIcon`, `Platform::set_cursor`;
  text fields show an I-beam). Popups open next to a widget from code (`PopupAnchor`,
  `PopupHandle`) or from an event (`EventCx::push_popup_at`), placed by `popup::place`
  (flipping to the side with room).
- `lipos::testing`: run a tree headless, send input, advance time and compare
  frames.

### Documentation and examples

- `docs/lipos-syntax.md` (one page), `docs/lipos-language.md` (reference),
  `docs/slint-to-lipos.md` (porting table), `llms.txt` and `docs/ai/AGENTS.md`
  for AI agents.
- `examples/`: 21 feature examples, the 7GUIs tasks and four demo apps, each
  frame-checked and tested in CI.

[0.5.5]: https://github.com/dxsl-org/lipos/releases/tag/v0.5.5
[0.5.4]: https://github.com/dxsl-org/lipos/releases/tag/v0.5.4
[0.5.3]: https://github.com/dxsl-org/lipos/releases/tag/v0.5.3
[0.5.2]: https://github.com/dxsl-org/lipos/releases/tag/v0.5.2
[0.5.1]: https://github.com/dxsl-org/lipos/releases/tag/v0.5.1
[0.5.0]: https://github.com/dxsl-org/lipos/releases/tag/v0.5.0
[0.4.0]: https://github.com/dxsl-org/lipos/releases/tag/v0.4.0
[0.3.0]: https://github.com/dxsl-org/lipos/releases/tag/v0.3.0
