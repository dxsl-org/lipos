# `.lipos` in one page

A compact reference: each construct with one example and the mistake people
(and AI agents) make most. The full rules are in [lipos-language.md](lipos-language.md);
when they differ, that document wins. Porting from Slint: [slint-to-lipos.md](slint-to-lipos.md).

## File

```lipos
import { ToneBadge } from "parts/badge.lipos";   // components and types of another file

struct Contact { name: string, online: bool }
enum Status { Online, Away }
extern type Portrait;                         // a Rust type carried, never looked into

component App { … }
```
Mistake: `export component` — everything is importable; drop `export`.

## Component, properties, types

```lipos
component Profile {
    pub property <string> name: "Ann";       // readable and writable from Rust
    property <int> visits;                    // private
    property <[Contact]> friends;             // a list (model)
    property <duration> step: 250ms;          // an int of milliseconds
    property <brush> fill: linear_gradient(90, #ff8800, #ff0088);
    Column { Text { text: name; } }
}
```
Types: `int`, `float`, `length` (`16px`), `duration` (`250ms`, `1s`), `string`, `bool`, `color` (`#rrggbb`),
`brush` (color or gradient), structs, enums, extern types, `[T]`.
Mistake: `in property` / `in-out property` — write `pub property`.

## Elements and bindings

```lipos
Column {
    padding: 8px; gap: 4px;
    Text { text: "Hello \{name}"; }          // `:` follows the properties it reads
    TextEdit { text @= name; }                // `@=` shares the property both ways
    Slider as volume { value: 0.5; }          // `as` names an element
    Text { text: "\{volume.value}"; }         // read a named element's member
}
```
Mistake: `name := Element { }` or `<=>` — write `Element as name { }` and `@=`.

## Handlers and statements

```lipos
Button {
    text: "Add";
    clicked => { count += 1; log.push("added"); }
}
TextEdit { submitted(text) => { last = text; } }
```
Statements: `p = e;`, `p += e;`, `p -= e;`, `f(args);`, `name.f(args);`, `xs.push(e);`, `if c { … } else { … }`, `return e;` (last, outside `if`), `rust { … }`.
Built-in functions: `min`, `max`, `abs`, `clamp`, `round`, `floor`, `ceil` (to int), `linear_gradient`.
Mistake: `count++;` — write `count += 1;`.

## Callbacks and functions

```lipos
component Search {
    callback submitted(query: string) -> bool;
    fn valid(text: string) -> bool { text != "" }       // pure: computes a value
    pub fn clear() { input.text = ""; }                  // action: runs statements
    pub property <string> status;
    TextEdit as input { submitted(t) => { status = submitted(t) ? "found" : "none"; } }
}
Search { submitted(q) => { return q == "lipos"; } }       // a parent handles it
```
Mistake: `pure function` / `public function` — write `fn` / `pub fn`.

## `if` and `for`

```lipos
if count > 0 { Text { text: "some"; } } else { Text { text: "none"; } }
for c[i] in friends { Text { text: "\{i + 1}. \{c.name}"; } }
for word in ["a", "b"] { Text { text: word; } }
```
Mistake: `for c in friends : Text { }` or `if c : Text { }` — a body is a block: `{ Text { } }`.

## Lists (models)

```lipos
property <[Task]> tasks;
Button { clicked => { tasks.push(Task { title: "new" }); } }
Text { text: "\{tasks.length} tasks"; }
for t[i] in tasks { Checkbox { checked: t.done; toggled(on) => { t.done = on; } } }
ListView { item_height: 24px; for t in tasks { Text { text: t.title; } } }
```
Edits: `push`, `insert(i, e)`, `remove(i)`, `clear()`, `xs[i] = e;`, `xs[i].f = e;`. `xs[i]` reads only in handlers.
Mistake: `model: tasks` on `ListView` — write a `for` body.

## Slots

```lipos
component Panel { Column { padding: 8px; slot; } }
Panel { Text { text: "inside"; } }
```
Mistake: `@children` — write `slot;`.

## Box properties (every element)

```lipos
Text {
    text: "Badge";
    background: #ffeeaa; border_radius: 6px;
    border_width: 1px; border_color: #cc9900;
    opacity: 0.9; clip: true; enabled: true; focusable: true; padding: 4px;
    drop_shadow_color: #00000040; drop_shadow_blur: 6px; drop_shadow_offset_y: 2px;
}
```
Mistake: `Rectangle { }` — any element takes these; an empty box is `Space { width: ..; height: ..; background: ..; }`.

## Text

```lipos
Text {
    text: note; width: 200px;
    font_size: 18px; font_weight: semibold; font_italic: true; font_family: "mono";
    horizontal_alignment: center; vertical_alignment: center;
    wrap: word_wrap; overflow: elide; letter_spacing: 1px;
}
```
Mistake: `font-size` — names use `_`.

## Text fields and keys

```lipos
TextEdit as field { text @= notes; multiline: true; height: 80px; password: false;
                    read_only: false; max_length: 200; edited(t) => { dirty = true; } }
KeyArea { key_pressed(event) => { moves += 1; return event.key == "Left"; } Text { text: "keys"; } }
Button { text: "Edit"; clicked => { field.focus(); } }
```
Mistake: `FocusScope` — write `KeyArea`; a key handler returns `true` when it handled the key.

## Tabs

```lipos
TabWidget {
    current @= tab;                         // the page shown, an int
    changed(index) => { visits += 1; }       // the user switched
    Tab { title: "General"; Column { … } }
    Tab { title: "About"; Text { text: "v1"; } }
}
```
Mistake: `Tab` outside `TabWidget`, or other elements directly in `TabWidget` — each page is a `Tab`.

## Time

```lipos
Timer { interval: 1s; running: ticking; triggered => { seconds += 1; } }
Text {
    text: "status"; background: #dddddd; opacity: level;
    states { busy when load > 0.8 { background: #ff8800; } }
    animate background { duration: 200ms; easing: ease_out; }
}
```
Mistake: `states [ name when c : { } ]` — write `states { name when c { } }`.

## Widgets

`Column`, `Row`, `FlexRow`, `FlexColumn`, `Text`, `Button` (with `variant`, `icon`), `StandardButton`, `ToggleButton`, `SegmentedControl`, `TextEdit`, `Checkbox` (with `indeterminate`), `Switch`, `RadioGroup`, `SpinBox`, `NumberInput`, `Slider`, `RangeSlider`, `Rating`, `OtpInput`, `ProgressBar`, `Spinner`, `Skeleton`,
`Dropdown`, `ComboBox`, `ListView`, `TableView` (with `TableColumn` children), `TreeView` (with `TreeItem` children), `DatePicker`, `Calendar`, `TimePicker`, `ColorPicker`, `ScrollArea`, `SafeArea`, `Card`, `TouchArea`, `KeyArea`, `Divider`, `Space`, `Icon`, `Image`, `Svg`, `QrCode`, `Drawing`,
`Badge`, `Tag`, `Avatar`, `Kbd`, `Alert`, `EmptyState`, `DescriptionList` (with `DescriptionItem` children), `DiffView`, `PieChart` (with `PieSlice` children), `Sparkline`,
`RichText`, `Markdown`, `Timer`, `Grid` (with `Row` children), `Stack`, `Align`, `GroupBox`, `Splitter`, `Collapsible`, `Accordion` (with `AccordionItem` children), `TabWidget` (with `Tab` children), `Breadcrumb`, `Pagination`, `Sidebar` (with `SidebarItem` children), `Toolbar`, `StatusBar`, `Carousel`, `Drawer`, `HoverCard`, `CommandPalette`, `ContextMenuArea` and `MenuBar` (with `Menu`, `MenuItem`, `MenuSeparator`). Every element takes `tooltip: "..";`. Their properties and handlers: [lipos-language.md §6.2](lipos-language.md#62-the-widgets).

```lipos
TouchArea {
    has_hover @= hot; mouse_cursor: pointer;
    secondary_tapped(x, y) => { menu.show_at(x, y); }
    Text { text: hot ? "over" : "out"; }
    PopupWindow as menu { Button { text: "Copy"; clicked => { menu.close(); } } }
}
```
A `PopupWindow` goes inside the element it opens next to; `menu.show()` opens it below.
