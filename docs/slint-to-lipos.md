# Porting from Slint to `.lipos`

Lipos has its own syntax; it does not read `.slint` files. This table maps
Slint constructs to the `.lipos` way of writing them, so a port (by hand or by an
AI agent with this page and [lipos-syntax.md](lipos-syntax.md)) is mechanical. The
compiler recognises most Slint spellings and names the replacement in its
error, so a port converges quickly.

Written from Slint's public documentation; no Slint source is used.

## Files and components

| Slint | `.lipos` | Note |
|---|---|---|
| `export component App inherits Window { }` | `component App { }` | No `export`, no `inherits`; the window belongs to the app (`lipos_winit::run`). |
| `import { X } from "x.slint";` | `import { X } from "x.lipos";` | |
| `global Settings { in-out property <bool> dark; }` | — | No globals: put shared state on a component and pass it along, or keep it in Rust signals. |
| `struct P { x: int }` | `struct P { x: int }` | Same. |
| `enum E { a, b }` | `enum E { A, B }` | Variants are written `E.A`. |
| `in property <int> x;` / `in-out` / `out` | `pub property <int> x;` | One visibility for the app's fields; private is `property`. |
| `property <int> x <=> other.x;` | `TextEdit { text @= x; }` | `@=` shares a property with a widget both ways. |
| `callback clicked;` | `callback clicked();` | Parameters are named: `callback found(q: string) -> bool;` |
| `property <bool> busy: load > 0.8;` (computed) | `fn busy() -> bool { load > 0.8 }`, or the expression where it is used | A default is computed once; a pure function follows what it reads. |
| `pure function f(a: int) -> int { a * 2 }` | `fn f(a: int) -> int { a * 2 }` | |
| `public function reset() { … }` | `pub fn reset() { … }` | |
| `root.x`, `self.x` | `x` or `self.x` | |
| `@children` | `slot;` | |
| `name := Element { }` | `Element as name { }` | |

## Values and expressions

| Slint | `.lipos` | Note |
|---|---|---|
| `"a" + b` | `"a\{b}"` | Strings join by interpolation. |
| `red`, `#f00` | `#ff0000` | Colors are hex (`#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`). |
| `@linear-gradient(90deg, #f00 0%, #00f 100%)` | `linear_gradient(90, #ff0000, #0000ff)` | Stops are evenly spaced. Radial gradients: not supported. |
| `250ms`, `1s` | `250ms`, `1s` | Ints of milliseconds. |
| `100%` | `fill` (in `width`/`height`) | No percentages. |
| `@image-url("a.png")` | `Image { source: image_url("a.png"); }` | PNG/JPEG embedded at build time (feature `image-decode`; `Svg` also supports `image_url("icon.svg")` with feature `svg`), or a Rust `Signal<Option<Bitmap>>`. |
| `@tr("Hello")` | `"Hello"` | Translations: not supported. |
| `x++` | `x += 1;` | |
| `cond ? a : b` | `cond ? a : b` | Same. |
| `model.length` | `xs.length` | |
| `[1, 2, 3]` | `[1, 2, 3]` | A list literal; a property `<[int]>` is a model that can change. |

## Layout and elements

| Slint | `.lipos` | Note |
|---|---|---|
| `VerticalLayout` / `VerticalBox` | `Column` | `padding`, `gap` (not `spacing`). |
| `HorizontalLayout` / `HorizontalBox` | `Row` | |
| `GridLayout { Row { a b } }`, `colspan`, `rowspan` | `Grid { Row { a b } }`, `colspan`, `rowspan` | `spacing` → `gap`; one stretching column (`stretch_column`) instead of stretch factors; no `row`/`col` placement. |
| `GroupBox { title: ..; }` | `GroupBox { title: ..; }` | |
| children placed with `x`/`y` over each other | `Stack { a Align { horizontal: end; vertical: start; b } }` | |
| `Rectangle { background: …; border-radius: …; }` | any element with `background`, `border_radius`, `border_width`, `border_color` | An empty box: `Space { width: ..; height: ..; background: ..; }`. |
| `opacity`, `clip` | `opacity`, `clip` | On every element. |
| `drop-shadow-color`, `drop-shadow-blur`, `drop-shadow-offset-x`, `drop-shadow-offset-y` | `drop_shadow_color`, `drop_shadow_blur`, `drop_shadow_offset_x`, `drop_shadow_offset_y` | On every element; blur and offsets at most 32px. |
| `Text { font-size: 12px; }` | `Text { font_size: 12px; }` | Property names use `_`. |
| `font-weight: 700;` | `font_weight: bold;` | `normal`, `semibold`, `bold`. |
| `padding-left: 8px;` | — | One `padding` for every side; add a `Space` for one side. |
| `x: 10px; y: 4px;` | — | No absolute positions: layouts place children. |
| `width: parent.width * load;` | `ProgressBar { value: load; }`, or a `Drawing` | Sizes are fixed or `fill`/`shrink`; they do not follow properties. |
| `Window { preferred-width: 600px; min-width: 460px; … }` | `lipos_winit::Window::new("…", (600, 420)).min_size((460, 360)).centered(true)` | Also `max_size`, `resizable`. A `width`/`height` on the root layout fixes the content size. |
| `horizontal-alignment: center;` | `horizontal_alignment: center;` | |
| `wrap: word-wrap; overflow: elide;` | `wrap: word_wrap; overflow: elide;` | |
| `Image { }` | `Image { source: f; width: ..; height: ..; }` | |
| `Flickable`, `ScrollView` | `ScrollArea` | `horizontal: true` scrolls sideways too. |
| `Path`, custom drawing | `Drawing { paint: rust_fn; }` | Drawn in Rust on a `Canvas`. |
| `if cond : Element { }` | `if cond { Element { } }` | |
| `for x in model : Element { }` | `for x in model { Element { } }` | `for x[i] in model` names the index. |
| `ListView { for x in model : Row { } }` | `ListView { for x in model { Row { } } }` | Virtualised; rows share one height (`item_height`). |
| `popup := PopupWindow { x: ..; y: ..; }`, `popup.show()` | `PopupWindow as popup { content }` inside the element it opens next to; `popup.show()`, `popup.show_at(x, y)`, `popup.close()` | No `x`/`y` properties: `show()` opens below the element, `show_at` at a point of it. Rust: `PopupAnchor` + `PopupHandle`, or `EventCx::push_popup_at`. Modal dialogs: `Dialog` (Rust). |
| `Window { title: … }` | `lipos_winit::run("title", (w, h), …)` | |

## Widgets

| Slint | `.lipos` | Note |
|---|---|---|
| `Button { clicked => { } }` | `Button { variant: primary; icon: document; clicked => { } }` | Supports `variant` (`default`, `primary`, `outline`, `ghost`, `danger`) and built-in `icon`. For Slint's `checkable: true`, use `ToggleButton { checked @= on; label: ..; }`. |
| `StandardButton { kind: ok; }` | `StandardButton { kind: ok; clicked => { } }` | Kinds: `ok`, `cancel`, `apply`, `close`, `reset`, `help`, `yes`, `no`, `abort`, `retry`, `ignore`. |
| `LineEdit`, `TextInput` | `TextEdit` | `placeholder-text` → `placeholder`; `input-type: password` → `password: true`; `accepted` → `submitted(text)`; `edited(text)`. |
| `TextEdit` (multiline) | `TextEdit { multiline: true; }` | |
| `CheckBox` | `Checkbox` | `text` → `label`; `toggled(checked)`; supports `indeterminate: true` (tristate). |
| `Slider { minimum: 0; maximum: 100; step: 5; orientation: vertical; }` | `Slider { minimum: 0; maximum: 100; step: 5; vertical: true; }` | `changed(value)`; default range 0–1. |
| `ProgressIndicator` | `ProgressBar` | |
| `Spinner { indeterminate: true; }`, `Spinner { progress: p; }` | `Spinner { }`, `Spinner { progress: p; }` | Turns unless `progress` is set. |
| `ComboBox` | `Dropdown` | Lipos's own `ComboBox` is the editable one: typing filters `items`; `allow_custom: true` is Slint's `editable`-style free text. |
| `StandardTableView { columns: [..]; rows: [..]; }` | `TableView { rows: people; TableColumn { title: "Name"; field: name; } }` | Rows are a list of structs, one field per column; `sort-ascending`/`sort-descending` → `sort_requested(column, ascending)`; `current-row` → `current_row`; `row-pointer-event` → `row_activated(index)`. |
| `StandardListView` | `ListView { items: [..]; }` | |
| `DatePickerPopup` | `DatePicker { value @= day; labels: vietnamese; accepted(date) => { } }` | A button that opens the calendar; `Date` is a built-in struct. No typed date entry. |
| `TimePickerPopup` | `TimePicker { value @= at; twelve_hour: true; }` | An inline field, not a popup; `Time { hour, minute }`. |
| `TouchArea { clicked => { } }` | `TouchArea { tapped => { } }` | `dragged(dx, dy)`, `double_tapped`. |
| `TouchArea { has-hover; mouse-cursor: pointer; }` | `TouchArea { has_hover @= hot; mouse_cursor: pointer; }` | Or name it and read `area.has_hover`. |
| `TouchArea { pointer-event(e) => { if e.button == PointerEventButton.right … } }` | `TouchArea { secondary_tapped(x, y) => { … } }` | `scrolled(dx, dy)` for the wheel (`scroll-event`). |
| `FocusScope { key-pressed(e) => { accept } }` | `KeyArea { key_pressed(event) => { return event.key == "Up"; } }` | `return` is the last statement, outside any `if`: return a condition. Key names: `"Up"`, `"Down"`, `"Left"`, `"Right"`, `"Enter"`, `"Escape"`, `"Tab"`… ([§6.3](lipos-language.md#63-handlers)). |
| `Timer { interval: 1s; triggered => { } }` | same | `running`, `repeat`. |
| `Switch { text: ..; checked <=> on; }` | `Switch { label: ..; checked @= on; }` | `toggled(checked)`. |
| `SpinBox { minimum: 0; maximum: 100; step-size: 5; value <=> n; }` | `SpinBox { minimum: 0; maximum: 100; step: 5; value @= n; }` | Ints; `changed(value)`. |
| radio buttons (none in Slint; iced `radio`) | `RadioGroup { options: [..]; selected @= i; }` | One Tab stop; `horizontal: true`. |
| `TabWidget { Tab { title: "A"; … } }` | `TabWidget { current @= tab; Tab { title: "A"; … } }` | `current-index` → `current`; `changed(index)`. |
| `ContextMenuArea { Menu { MenuItem { title: "Copy"; activated => { } } } child }` | same | `MenuSeparator { }`; a nested `Menu { title: ..; }` is a submenu. Shortcuts: `shortcut: "Ctrl+C";` (shown; bind keys with `KeyArea`). |
| `MenuBar { Menu { title: "File"; … } }` (in a `Window`) | `MenuBar { Menu { title: "File"; … } }` at the top of the tree | Drawn by Lipos (no system menu bar). |
| tooltips (none built in) | `tooltip: "..";` on any element | |

## Behaviour

| Slint | `.lipos` | Note |
|---|---|---|
| `states [ hot when t > 30 : { color: red; } ]` | `states { hot when t > 30 { color: #ff0000; } }` | Inside the element whose properties change; each property needs its own binding too. |
| `animate background { duration: 250ms; easing: ease-in-out; }` | `animate background { duration: 250ms; easing: ease_in_out; }` | Float, length, color and brush properties that follow values; a widget's fixed properties (§6.2) cannot be animated. |
| `transitions [ … ]` | — | `animate` animates state changes. |
| `element.focus()` | `name.focus();` | `TextEdit`, `KeyArea`, `Button`, `StandardButton`, `ToggleButton`, `SegmentedControl`, `Tag`, `Checkbox`, `Switch`, `RadioGroup`, `ComboBox`, `DatePicker`, `TimePicker`, `TableView`, `SpinBox`, `NumberInput`, `Slider`, `RangeSlider`, `Rating`, `OtpInput`, `ColorPicker`, `Calendar`, `TabWidget`, `Collapsible`, `Accordion`, `TreeView`, `Breadcrumb`, `Pagination`, `Sidebar`, `Carousel`, `CommandPalette`. |
| `enabled: false` | `enabled: false` | On every element. |
| `invoke_from_event_loop` / `Weak::upgrade_in_event_loop` | `App::channel` | Rust: a `Sender<T>` usable from any thread. |
| `slint::quit_event_loop()` | `app.close_handle().close()` | Get the handle in `Window::run_app`; call it from a `.lipos` callback (`ui.on_close_window(move || close.close())`). |

## Rust side

| Slint | Lipos | Note |
|---|---|---|
| `slint::include_modules!()` | `include!(concat!(env!("OUT_DIR"), "/lipos.rs"));` | With `lipos_build::compile("ui/*.lipos")` in `build.rs`. |
| `App::new()?.run()` | `lipos_winit::run("App", (w, h), App::new)` | |
| `app.get_x()` / `app.set_x(v)` | `app.x.get()` / `app.x.set(v)` | Properties are `Signal`s. |
| `app.on_clicked(..)` | `app.on_clicked(..)` | Callbacks. |
| `VecModel`, `ModelRc` | `VecModel`, `ModelRc` | Lists are `Signal<ModelRc<T>>`. |
| `slint!{ … }` | `lipos::lipos!{ … }` | |

## Not supported

Hover on elements other than `TouchArea`, per-side padding, absolute `x`/`y` positions, sizes that follow properties, translations (`@tr`), radial gradients in `.lipos` (available in Rust via `Paint::radial`), globals, `transitions`,
two-way bindings between arbitrary properties (only a property and a widget's own value), and GPU-side vector rasterization (widgets rasterize on the CPU; `lipos-winit` and `lipos-mobile` offer an optional `wgpu` dirty-row GPU presenter).
