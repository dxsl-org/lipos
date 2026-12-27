# The `.lipos` UI Language

**Version**: 1 (generated-code ABI `ABI_V1`)
**Status**: Normative for `lipos-compiler` 0.3
**Last Updated**: 2026-12-11

`.lipos` declares Lipos components. It is the second way to write Lipos' one
widget API; the first is Rust. `lipos-compiler` turns a `.lipos` source into the
Rust a person would write with that API. The code reaches a crate in one of
three ways:

- `lipos-build` from `build.rs`;
- the `lipos!` macro;
- `lipos-compiler --emit rust`, which prints the code so it can be committed (ejected).

There is no runtime interpreter. This document defines the language. When the
compiler and this document disagree, the compiler has the bug.

Source anchors:
- the compiler: `tools/lipos-compiler/src`;
- the widget table: `tools/lipos-compiler/src/lower/widget_table.rs`;
- the generated-code facade: `libs/lipos/src/lib.rs` (`__lipos`).

## 1. Lexical structure

- **Whitespace and comments.** Whitespace separates tokens. Comments are `// …` to end of line and `/* … */`; block comments do not nest.
- **Names.** Names are ASCII: `[A-Za-z_][A-Za-z0-9_]*`. Any other character is an error.
- **Numbers.** `42` is an int and `1.5` is a float. A number directly followed by a unit is a length in logical pixels (`16px`; a 2× display draws it 32 physical pixels) or a duration in milliseconds (`250ms`, `1s`, `0.5s`; an int). `%` and other units are errors.
- **Colours.** `#rgb`, `#rgba`, `#rrggbb` or `#rrggbbaa`, in hex. A missing alpha means opaque.
- **Strings.** A string is `"…"` on one line. Escapes are `\"`, `\\`, `\n`, `\t` and `\{expr}` (interpolation); any other escape is an error. The braces of an interpolation may contain strings and braces of their own.
- **Rust blocks.** `rust { … }` holds Rust source, read the way rustc reads it, so braces inside strings, chars and comments do not count. The text is copied into the output byte for byte.
- **Keywords.** `component`, `property`, `pub`, `callback`, `fn`, `return`, `as`, `struct`, `enum`, `extern`, `type`, `import`, `from`, `slot`, `if`, `else`, `for`, `in`, `self`, `true`, `false`, `rust`, `animate`, `states`, `when`.
- **Reserved words.** These have no meaning yet, and using one is an error:
  - `export` (everything at file level can be imported), `transitions`, `global`;
  - `let`, `match`, `while`, `loop`.

  The operators `@` and `#=` are errors too: `#=` was removed, and `:` already follows the properties it reads; `@linear-gradient`, `@image-url` and `@tr` name their `.lipos` replacements in the error.

## 2. Grammar

```ebnf
file      = { import } { component | struct | enum | extern } ;
import    = "import" "{" NAME { "," NAME } [ "," ] "}" "from" STRING ";" ;
struct    = "struct" NAME "{" [ field { "," field } [ "," ] ] "}" ;
enum      = "enum" NAME "{" NAME { "," NAME } [ "," ] "}" ;
extern    = "extern" ( struct | enum | "type" NAME ";" ) ;
field     = NAME ":" type ;
component = "component" NAME "{" { property | callback | function | node } "}" ;
property  = [ "pub" ] "property" "<" type ">" NAME [ ":" expr ] ";" ;
callback  = "callback" NAME "(" [ param { "," param } ] ")" [ "->" type ] ";" ;
function  = [ "pub" ] "fn" NAME "(" [ param { "," param } ] ")"
            ( "->" type "{" expr "}"            (* pure function *)
            | "{" { stmt } "}" ) ;               (* action function *)
param     = NAME ":" type ;
type      = "int" | "float" | "length" | "duration" | "string" | "bool" | "color" | "brush"
          | NAME                                                           (* struct, enum, extern type *)
          | "[" type "]" ;                                                 (* list: not of lists *)
node      = element | if | for | "slot" ";" ;
element   = NAME [ "as" NAME ] "{" { binding | handler | animate | states | node } "}" ;
animate   = "animate" NAME "{" { ( "duration" ":" expr | "easing" ":" NAME ) ";" } "}" ;
states    = "states" "{" { NAME "when" expr "{" { binding } "}" } "}" ;
binding   = NAME ( ":" | "@=" ) expr ";" ;
handler   = NAME [ "(" [ NAME { "," NAME } ] ")" ] "=>" "{" { stmt } "}" ;
stmt      = target ( "=" | "+=" | "-=" ) expr ";"
          | call ";"
          | "return" expr ";"
          | "if" expr "{" { stmt } "}" [ "else" ( "if" … | "{" { stmt } "}" ) ]
          | RUST [ ";" ] ;
target    = [ "self" "." ] NAME [ "[" expr "]" ] { "." NAME } ;
call      = [ NAME "." ] NAME "(" [ expr { "," expr } [ "," ] ] ")" ;
if        = "if" expr "{" { node } "}" [ "else" ( if | "{" { node } "}" ) ] ;
for       = "for" NAME [ "[" NAME "]" ] "in" expr "{" { node } "}" ;

expr      = or [ "?" expr ":" expr ] ;
or        = and { "||" and } ;
and       = cmp { "&&" cmp } ;
cmp       = add [ ( "==" | "!=" | "<" | "<=" | ">" | ">=" ) add ] ;
add       = mul { ( "+" | "-" ) mul } ;
mul       = unary { ( "*" | "/" | "%" ) unary } ;
unary     = ( "!" | "-" ) unary | primary ;
primary   = INT | FLOAT | LENGTH | COLOR | STRING | "true" | "false"
          | NAME | "self" "." NAME | NAME "." NAME | NAME { "::" NAME } | call
          | NAME "{" [ NAME ":" expr { "," NAME ":" expr } [ "," ] ] "}"   (* struct value *)
          | primary "." NAME                                               (* field *)
          | primary "[" expr "]"                                           (* row of a list *)
          | "(" expr ")" | "[" [ expr { "," expr } [","] ] "]" | RUST ;
```

How the parser tells the forms apart:
- Inside an element, a name followed by `{` starts a child element. Followed by `:` or `@=` it starts a binding; followed by `=>` or `(` it starts a handler.
- Comparisons do not chain: `a < b < c` is an error.
- A statement starting with a name followed by `(`, or `name.name(`, is a call; any other is an assignment.

## 3. Components and properties

- **Struct.** A component `C` becomes `#[derive(Clone)] pub struct C`, a handle: its fields are shared (`Signal`s, `Callback`s, functions) and its tree waits in a `TreeSlot`. `C::new()` builds the tree, `Default` calls `new()`, and `IntoNode` hands the tree to a parent. Keep one clone to talk to the component and place another; a tree is placed once.
- **Properties.** Each property is a `Signal` of its type. A `pub property` is also a field of the struct, which the app reads, writes and subscribes to. Any other property is private to the tree.
- **Types and defaults.**

  | `.lipos` type | Rust type | Default |
  |---|---|---|
  | `int` | `i32` | `0` |
  | `float`, `length` | `f32` (a length is in pixels) | `0.0` |
  | `string` | `String` | `""` |
  | `bool` | `bool` | `false` |
  | `color` | `Color` | transparent |
  | `brush` | `Paint` (a color or a gradient) | transparent |
  | `duration` | `i32` (milliseconds) | `0` |

- **Default values.** A default is computed once and cannot read properties. A `rust { }` default is Rust run once while the component is built; it sees the `Signal`s of the properties declared before it (for example to build a model over another list).
- **The root.** A component's nodes form its root. Several nodes are stacked in a `Column`.
- **Name rules.**
  - Component, property, callback, function, element, variable and parameter names must not be Rust keywords or start with `__lipos`.
  - A component must not reuse a widget name or a name the generated code imports (`Signal`, `String`, `Color`, `Box`, `Callback`, `TreeSlot`, `Rc`, …).
  - Properties, callbacks, functions, element names and variables share one namespace; a duplicate is an error. Duplicate components, bindings and handlers are errors.
  - A variable or parameter must not hide another name.

### 3.1 Element names

`Element as name { … }` names an element. The name is visible in its whole scope, also before the element. A scope is the component body, a `for` body (one element per item) or an `if`/`else` branch; a nested scope sees the names around it, and a name declared in a nested scope is not visible outside it.

`name.member` reads or writes a **member**:

| Element | Members | Type |
|---|---|---|
| `TextEdit` | `text` | string |
| `OtpInput` | `text` | string |
| `Slider` | `value` | float |
| `RangeSlider` | `low`, `high` | float |
| `NumberInput` | `value` | float |
| `TabWidget` | `current` | int |
| `Accordion` | `current` | int, `-1` for none |
| `Carousel` | `current` | int |
| `Checkbox`, `Switch`, `ToggleButton` | `checked` | bool |
| `Collapsible`, `Drawer` | `open` | bool |
| `RadioGroup`, `SegmentedControl`, `TreeView` | `selected` | int, `-1` for none |
| `Sidebar` | `selected`, `collapsed` | int, bool |
| `Pagination` | `page` | int (1-based) |
| `SpinBox`, `Rating` | `value` | int |
| `Dropdown` | `selected` | string |
| `ComboBox` | `selected` | string |
| `CommandPalette` | `query` | string |
| `TableView` | `current_row` | int, `-1` for none |
| `DatePicker`, `Calendar` | `value` | Date |
| `TimePicker` | `value` | Time |
| `ColorPicker` | `value` | color |
| `ListView` | `selected` | int, `-1` for none |
| `TouchArea` | `has_hover` (read only: the area sets it) | bool |
| another component | its `pub property`s | their types |

A member is read like a property (§4.2): it follows in values and `if` conditions, is read when the handler runs in handlers and action functions, and is an error in fixed properties and defaults. The property a widget's member comes from may still be bound: `text: e` makes the member follow `e`, `text @= p` makes the member the property `p` itself.

`name.focus();` in a handler or action function gives a named focusable widget (`TextEdit`, `KeyArea`, `Button`, `StandardButton`, `ToggleButton`, `SegmentedControl`, `Tag`, `Checkbox`, `Switch`, `RadioGroup`, `ComboBox`, `DatePicker`, `TimePicker`, `TableView`, `SpinBox`, `Slider`, `RangeSlider`, `NumberInput`, `Rating`, `OtpInput`, `ColorPicker`, `Calendar`, `TabWidget`, `Collapsible`, `Accordion`, `TreeView`, `Breadcrumb`, `Pagination`, `Sidebar`, `Carousel`, or `CommandPalette`) the keyboard focus (it holds a `FocusHandle` in Rust).

`PopupWindow as menu { content }` inside an element makes `content` a popup that opens next to that element: `menu.show();` opens it below the element (above when there is no room), `menu.show_at(x, y);` with its top-left corner at `(x, y)` from the element's top-left corner, as a context menu opens at the pointer, and `menu.close();` closes it; Escape and a press outside it close it too. The content is built anew each time it opens, in a scope of its own: names declared in it are not visible outside. A `PopupWindow` takes no properties or handlers, must be named, and holds one child; in Rust the element is a `PopupAnchor` and `menu` a `PopupHandle`.

### 3.2 Using another component

An element may name another component of the same file. It then accepts:
- bindings to that component's `pub property`s: `count: e;` (the property follows `e`), `count @= p;` (shared both ways with property `p`);
- handlers for its callbacks: `submitted(q) => { … }`;
- `as name`, for `name.count` and `name.reset()` (its `pub fn`s).

With a `slot;` it also takes children (§3.6); otherwise children are an error. A component cannot contain itself.

### 3.3 Callbacks

- `callback name(p: type, …) [-> type];` declares an event the component raises. Callbacks are always part of the component's interface.
- The component raises one with a call, `name(args)`, in a handler or an action function, also inside an expression there: `found = submitted(input.text);`. Raising a callback in a value, the condition of an element-level `if` (§5), a fixed property or a pure function is an error; a handler's `if` statement may test one.
- The code using the component attaches what runs: in `.lipos`, a handler on the element; in Rust, `component.on_name(|args| …)`. Attaching again replaces the previous handler. With none attached, raising it does nothing and returns the type's default.
- A handler of a callback with a result ends with `return e;`, `e` of that type. `return` is allowed only there, as the last statement.

### 3.4 Functions

- **Pure function:** `fn name(params) -> type { expr }`. Its body is one expression that may read properties, members and parameters and call pure functions. In a value or `if` condition, a call follows every property and member the function reads, directly or through other functions.
- **Action function:** `fn name(params) { stmts }`. Its body is statements, as in a handler, without `return`. It is called as a statement, from handlers and other action functions.
- A function cannot call itself, directly or through others.
- `pub fn` also makes it a method of the struct, callable by the app and, from `.lipos`, by a parent through `name.f(args)`: pure ones in handlers, action ones as statements.
- `min`, `max`, `abs` and `clamp` (numbers of one kind) and `round`, `floor`, `ceil` (a number to an int) are built-in and cannot be redefined.

### 3.5 Struct and enum types

- `Date { year, month, day }` and `Time { hour, minute }` (all ints) are built-in structs, `lipos::date::{Date, Time}` in Rust: `property <Date> d: Date { year: 2025, month: 3, day: 14 };`. A file cannot declare its own `Date` or `Time`.
- `struct Name { field: type, … }` declares a record; `enum Name { A, B, … }` a choice. Field types are the scalar types, structs, enums and extern types; a struct cannot contain itself, directly or through others. Variants are written as Rust variants (`Online`); the first is the default.
- `extern struct Point { x: float }`, `extern enum Align { Start, End }` and `extern type Avatar;` name Rust types in the including scope. The declaration lists the fields and variants `.lipos` uses; rustc checks them. An extern struct or enum must be `Clone + PartialEq + Default` (`Copy` for an enum); an `extern type` must be `Clone + Default` and can only be carried: `.lipos` cannot read into it, build it or compare it. Nothing is emitted for an extern declaration.
- Types, components and widgets share the file's namespace.
- Struct and enum types are valid for properties, callback and function parameters and results, and list items.

  | `.lipos` | Rust | Default |
  |---|---|---|
  | `struct Contact { name: string, online: bool }` | `#[derive(Clone, Debug, Default, PartialEq)] pub struct Contact { pub name: String, pub online: bool }` | every field's default |
  | `enum Status { Online, Away }` | `#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)] pub enum Status { #[default] Online, Away }` | the first variant |

### 3.6 Child slots

- `slot;` in a component's tree marks where the children its user writes go; a component has at most one, and not inside a `for` body.
- The children are built in the user's scope (they read the user's properties and names). Inside `Column`, `Row`, `FlexRow` or `FlexColumn` they are placed in place; elsewhere they are stacked in a column. With no children the slot takes no space.
- In Rust the component has `C::new()` (no children), `C::with_children(children)` and `c.set_children(children)`; its tree is built when it is placed (`TreeSlot::deferred`).

### 3.7 Imports

- `import { A, B } from "path.lipos";` (at the top of a file) makes components and types of another file usable. Everything declared at file level can be imported.
- The path is relative to the importing file, uses `/`, ends in `.lipos` and stays inside the crate. Cycles are errors, as are names the file does not declare and imported names the importing file declares too.
- Files compiled together share one namespace: generated code finds imported items through the scope that includes it, so all of a project's files go in one Rust module. `lipos-build` compiles imported files too and writes `$OUT_DIR/lipos.rs` including them all; `lipos_compiler::compile_files` does the same for other tools.
- `lipos!` has no file to resolve paths against: `import` there is an error.

### 3.8 List properties

- `property <[T]> xs;` is a list that can change while it is shown: rows are added, removed and changed, and what shows them follows. `T` is any `.lipos` type but a list; a struct field cannot be a list. It starts empty; a default may be a list literal (`: [Task { title: "a" }]`), which gives the first rows, or a `rust { }` block giving a `ModelRc<T>`.
- In Rust the property is `Signal<ModelRc<T>>`. The app edits its rows (`app.xs.value().push(row)`) or replaces the whole model, for example with its own `Model` implementation (`app.xs.set(ModelRc::new(rows))`); what shows the list rebuilds once. It reads them with `app.xs.value().len()` and `app.xs.value().get(i)` (an `Option<T>` copy).
- `xs.length` is the number of rows, an int that follows edits and a replaced model. It cannot be assigned.
- In handlers and action functions:
  - `xs[i]` reads a copy of row `i`. Past the end, debug builds panic and release builds give the type's default.
  - `xs.push(e);`, `xs.insert(i, e);`, `xs.remove(i);`, `xs.clear();`, `xs[i] = e;` and `xs[i].field = e;` each make one edit. On a read-only model an edit does nothing, and debug builds panic.
  - These are statements: a value cannot edit a list or read `xs[i]`. A value shows rows with `for` (§5).

## 4. Expressions

### 4.1 Types and operators

Expression types are int, float, string, bool, color, list, the declared struct, enum and extern types, and `rust`, the opaque value of a `rust { }` block that rustc checks.

**Records.** `Contact { name: "Ann" }` builds a struct; fields left out take their default. `me.name` reads a field, also through nested structs (`me.pos.x`), and follows the property like any read. `Status.Online` is a variant.

**Arithmetic.**
- `+ - * / %` take numbers. Two ints give an int, with integer division; otherwise both sides are floats.
- An int is accepted wherever a float is expected.
- Strings are joined by interpolation, not `+`.

**Comparison and logic.**
- `< <= > >=` compare numbers.
- `== !=` compare numbers, or two values of the same type among string, bool, color, struct and enum.
- `&& || !` take bools.

**Conditional.** `c ? a : b` takes a bool condition and two branches of one type; ints and floats meet as float.

**Text.** `"…\{e}…"` formats each interpolated value, which may be a number, string, bool or `rust` value; a struct or enum is written out with a conditional or a function.

**Durations.** `250ms`, `1s` and `0.5s` are ints of milliseconds; they mix with int arithmetic (`2 * 100ms`).

**Lists.** `[a, b]` is a list literal whose items share one type. It feeds `for`, list-valued widget properties and the defaults of list properties (§3.8).

**Functions.** `min(a, b)`, `max(a, b)`, `abs(x)` and `clamp(x, lo, hi)` take numbers; `linear_gradient(angle, c1, c2, …)` makes a brush (§6.2). The component's pure functions take their declared parameters (an int is accepted for a float). Callbacks are called in handlers only (§3.3).

**Names.**
- `x` is a loop variable or handler parameter if one is in scope, else a property. `self.x` is always the property. `name.member` is a member of a named element (§3.1).
- `a::b` and a bare name that is not in scope are Rust paths. They are allowed only where a widget property takes a function (§6).

### 4.2 Where a value is read

Where a value is read decides what a property reference means:

| Context | Meaning |
|---|---|
| A widget value (`text: "\{n}"`), an `if` condition | Follows every property it reads. A bare property is shared as is. Otherwise the code is `a.zip(&b)…map(…)`, so any number of properties can be read. |
| A fixed property (`padding`, `color`, `width`, …), a property default, a `for` list | Computed once while the tree is built. Reading a property here is an error. |
| A handler | Reads each property's current value when the handler runs. |

A binding may hold a `rust { }` block or read properties, but not both. Inside a `rust { }` block, a property name is its `Signal`. For example, `rust { count.map(|n| …) }` passes a derived value.

## 5. Control flow

- **`if`.** `if c { A } else { B }` shows `A` while `c` holds and `B` otherwise. It is `When::new(c, A).otherwise(B)`, and the condition follows its properties. A false `if` without `else` takes no slot in its container: no size, and no gap. `else if` chains. Inside `FlexRow`/`FlexColumn` a branch's element may take flex child properties (`grow`, `align_self`…); they apply to the `if` as one item, so every branch sets the same ones.
- **`for`.** `for x in list { … }` builds its body once per item. Inside `Column`, `Row`, `FlexRow` and `FlexColumn`, the items become children in place; elsewhere they are stacked in a column.
  - Over a list literal or `rust { }`, the body is built once, when the component is built; the body may read properties reactively.
  - Over a list property (§3.8), or a list member of a named component, the rows follow the model: an added row builds its body, a removed row drops it, and a changed row updates in place. In the body, `x` is the row, and its reads follow that row. `x = e;` and `x.field = e;` in a handler write the row back to the model.
  - `for x[i] in list` also names the row's position `i`, an int. Over a list property it follows inserts and removes above the row.
  - **Rows of a `ListView`.** `ListView { for x[i] in xs { … } }` builds a row from the body for each row in view only (virtualised). Rows share one height: `item_height`, else the height the first row asks for. `selected`, `rows.selected` and `selected(index)` work as for string lists, with the model's row index. `items` and `item_heights` do not go with a `for` body.
- **`states`.** Inside an element, `states { name when cond { p: v; … } … }` gives properties of the element other values while a condition holds; the first state whose condition holds wins, otherwise the element's own bindings apply. Every property a state sets needs its own binding on the element. It is the same as writing each property as `cond1 ? v1 : cond2 ? v2 : own`.
- **`animate`.** Inside an element, `animate p { duration: 200ms; easing: ease_out; }` makes the element's value property `p` (a float, length, color, or a brush given as a color) move to each new value over `duration` (default 250 ms) instead of jumping. `easing` is `linear`, `ease_in`, `ease_out` or `ease_in_out` (the default). Changes from `states` animate too. In Rust: an `Animated` value shown by the property, and the element wrapped in `Animate::new(..).with(&animated)`.
- In an `if` condition or a `for` list, `Name {` opens the body; write a struct value there in parentheses.

## 6. Widgets

One table in the compiler defines every widget: its Rust constructor, its properties and its handlers. Unknown names give an error, with the current name when a familiar one is used (for example, `VBox` suggests `Column`).

### 6.1 Property kinds

| Kind | Accepts |
|---|---|
| value | any expression of the type (§4.2) |
| bound | a value; `@= p` shares property `p`, so the widget's edits write into `p` |
| fixed | an expression computed once |
| length | a length in px, `fill` or `shrink`; `fill` is all the room the parent offers (in a `Column` or `Row`, its whole size, not what the other children leave: use `FlexColumn`/`FlexRow` with `grow` to share the rest) |
| flag | `true` or `false` |
| keyword | one of the listed keywords |
| function | a Rust function name or path, or `rust { }` |
| Rust value | a Rust function called with no arguments, or `rust { }` |

### 6.2 The widgets

| Widget | Properties | Handlers |
|---|---|---|
| `Column`, `Row` | `padding`, `gap` (fixed), `width`, `height` (length), `align_items` (start, end, center, stretch) | — |
| `FlexRow`, `FlexColumn` | `padding`, `gap`, `width`, `height`; `justify` (start, end, center, space_between, space_around, space_evenly), `align_items` (start, end, center, stretch), `align_content` (start, end, center, stretch, space_between, space_around), `wrap` (no_wrap, wrap, wrap_reverse) | — |
| `Text` | `text` (value string), `color` (value), `font_size`, `letter_spacing` (fixed lengths), `font_weight` (normal, semibold, bold), `font_italic` (fixed bool), `font_family` (fixed string: `"ui"`, `"mono"` or a registered font), `horizontal_alignment` (left, center, right), `vertical_alignment` (top, center, bottom), `wrap` (no_wrap, word_wrap), `overflow` (clip, elide), `width`, `height` | — |
| `Button` | `text` (value string), `font_size`, `font_weight`, `variant` (default, primary, outline, ghost, danger), `icon` (built-in `LineIcon` keyword) | `clicked` |
| `StandardButton` | `kind` (ok, cancel, apply, close, reset, help, yes, no, abort, retry, ignore) | `clicked` |
| `ToggleButton` | `checked` (bound bool), `label` (value string), `icon` | `toggled(checked)` |
| `SegmentedControl` | `selected` (bound int), `options` (value list of strings), `width` | `changed(index)` |
| `ProgressBar` | `value` (value float), `color` and `track` (fixed colors), `vertical`, `show_label` (flags) | — |
| `Slider` | `value` (bound float), `minimum`, `maximum` (fixed floats, default 0 and 1), `step` (fixed float: snap to it, 0 for none), `vertical` (flag: bottom to top), `width`, `height`; the arrows move one step (a hundredth of the range without a step), Page Up/Down ten, Home/End to the ends | `changed(value)` |
| `Switch` | `checked` (bound bool), `label` (value string); a click, Space or Enter flips it | `toggled(checked)` |
| `RadioGroup` | `selected` (bound int, `-1` for none), `options` (value list of strings), `horizontal` (flag); one Tab stop, the arrows move the choice round | `selected(index)` |
| `SpinBox` | `value` (bound int), `minimum`, `maximum` (fixed ints, default 0 and 100), `step` (fixed int, default 1), `width`; typed text is taken when it is a number in range, clamped on Enter and put back when it is not a number; − / + buttons, Up/Down, Page Up/Down (ten steps), the wheel | `changed(value)` |
| `Spinner` | `progress` (value float, 0 to 1); without it the ring turns | — |
| `ContextMenuArea` | children: one `Menu` (its menu) and the area's child; a right click on the child opens the menu at the pointer, Shift+F10 inside it at its corner | — |
| `MenuBar` | children: `Menu { title: ..; .. }` elements; a click or Down/Enter/Space opens a menu, Left/Right in an open menu move to the next one; it fills its width | — |
| `Menu` | `title` (fixed string; needed in a `MenuBar` and for a submenu); children: `MenuItem`, `MenuSeparator` and `Menu` (a submenu, opened with Right or by pointing at it) | — |
| `MenuItem` | `title` (fixed string), `shortcut` (fixed string, shown only: bind the keys with a `KeyArea`), `enabled`, `checked` (value bools); the arrows skip disabled items and separators, Enter runs the item and closes the menu | `activated` |
| `MenuSeparator` | — | — |
| `Grid` | `gap` (fixed), `stretch_column` (fixed int: the column that takes the room left), `width`; children: `Row { cells }` elements, one per grid row. A cell takes the next free column; `colspan` and `rowspan` (whole numbers written out) on a cell make it cover more. Columns are as wide as their widest cell, rows as tall as their tallest; cells fill their width | — |
| `Stack` | `width`, `height`; children drawn over each other, the last on top, each given the whole stack | — |
| `Align` | `horizontal`, `vertical` (start, end, center, stretch; default center); one child, placed in all the room it gets | — |
| `GroupBox` | `title` (value string); one child, framed under the title | — |
| `Splitter` | `ratio` (bound float, the first child's share, default 0.5), `vertical` (flag: one above the other); two children, a handle between them to drag (or move with the arrow keys when it has the focus) | — |
| `TabWidget` | `current` (bound int, default 0); children: `Tab { title: ..; page }` elements only, `title` a value string. Pages are kept while hidden; Left/Right/Home/End on the title row and Ctrl+Tab / Ctrl+Shift+Tab inside switch | `changed(index)` (user switches only) |
| `Checkbox` | `checked` (bound bool), `label` (value string), `indeterminate` (value bool) | `toggled(checked)` |
| `TextEdit` | `text` (bound string), `placeholder` (value string), `multiline`, `password`, `read_only` (fixed bools), `input_type` (`text`, `multiline`, `email`, `number`, `decimal`, `phone`, `password`, `url`, `search`), `return_key` (`default`, `done`, `go`, `next`, `search`, `send`), `max_length` (fixed int), `font_size`, `font_family`, `width`, `height` | `submitted(text)`, `edited(text)` |
| `KeyArea` | one child | `key_pressed(event)`, `key_released(event)`: return `true` when handled |
| `ListView` | `items` (value list of strings, or a Rust value), `item_height` (fixed), `item_heights`, `selected` (fixed int, `-1` for none), `width`, `height` | `selected(index)` |
| `Dropdown` | `selected` (bound string), `items` (value list of strings, or a Rust value), `width` | `selected(value)` |
| `ComboBox` | `selected` (bound string), `items` (value list of strings), `allow_custom` (flag: Enter takes text that is no item), `width`. Typing filters the items (case- and accent-composition-insensitive) into a list under the field; Down/Up move in it, Enter takes one, Escape puts the text back | `selected(value)` |
| `DatePicker` | `value` (bound `Date`), `today` (fixed Date: marked, and opened on when `value` is no real day), `minimum`, `maximum` (fixed Dates), `labels` (english, vietnamese: month and weekday names, date format). A button opening a month calendar: arrows by day and week, Page Up/Down by month, Enter picks, Escape closes | `accepted(date)` |
| `TimePicker` | `value` (bound `Time`), `twelve_hour` (flag: 1–12 with AM/PM). Left/Right pick hour or minute, Up/Down and the wheel step it, two typed digits set it, `a`/`p` set AM/PM | — |
| `TableView` | `rows` (a list property of struct rows, by name), `current_row` (bound int, `-1` for none), `width`, `height`; children: `TableColumn { title: "..."; field: name; width: 120px; }` elements, each showing one field (text, number or bool) of the row. Only the rows in view are drawn; columns are resized by dragging a header edge; the arrows, Page Up/Down and Home/End move the current row | `sort_requested(column, ascending)` (the app reorders the list), `row_activated(index)` (double click or Enter) |
| `ScrollArea`, `SafeArea`, `Card`, `TouchArea` | one child; `ScrollArea`: `horizontal` (flag: scrolls sideways too); `SafeArea`: `edges` (`none`, `top`, `right`, `bottom`, `left`, `horizontal`, `vertical`, `all`), `avoid_keyboard` (fixed bool, default `true`), `padding`; `Card`: `padding`, `background` (value brush), `border` (value color); `TouchArea`: `has_hover` (`@=` a bool property, or read `name.has_hover`: true while the mouse pointer is over it), `mouse_cursor` (default, pointer, text, resize_horizontal, resize_vertical, move, not_allowed) | `TouchArea`: `tapped`, `dragged(dx, dy)`, `secondary_tapped(x, y)` (a right click, at a point of the area), `double_tapped`, `scrolled(dx, dy)` (the wheel, in lines; the child then gets none) |
| `Divider` | `color` | — |
| `Space` | `width`, `height` (fixed) | — |
| `Image` | `source`: `image_url("photo.png")` (a PNG or JPEG next to the `.lipos` file, built into the program and decoded when the component is built; feature `image-decode` of lipos, in files compiled by lipos-build), or a Rust value (`Signal<Option<Bitmap>>`); `width`, `height` (fixed; default: the bitmap's size, else scaled) | — |
| `Svg` | `source`: `image_url("icon.svg")` or a Rust value (text or bytes); `colorize` (value color: every shape that colour, alpha kept); `width`, `height` (fixed; default: the SVG's size). Feature `svg` of lipos. Icons: paths and basic shapes, solid fills and strokes, opacity, transforms; text, images, gradients, filters and masks are left out | — |
| `QrCode` | `data` (value string), `cell_size` (fixed, px per module, default 4), `error_correction` (low, medium, quartile, high). Feature `qr` of lipos | — |
| `Timer` | `interval` (value duration, default 1 s), `running` (value bool, default true), `repeat` (fixed bool, default true; `false` fires once and sets `running` to false); takes no space; a frame that covers several intervals fires once for each (up to 100), so counting ticks keeps time | `triggered` |
| `Drawing` | `paint` (required: a Rust `Fn(&mut RenderCtx, Rect)`, usually returned by a function that takes the signals it draws, as `paint: rust { gauge(level.clone()) }`), `width`, `height`, `redraw` (a property or a list of properties), `event` (function) | — |
| `RichText` | `spans` (required: a Rust `Vec<TextSpan>`), `line_spacing`, `color` | `link(url)` |
| `Markdown` | `text` (value string), `font_scale` | `link(url)` |
| `Icon` | `icon` (application, appearance, blocks, code, counter, dashboard, document, folder, globe, image, pulse, search, terminal), `size` (fixed), `color` (value color) | — |
| `Badge` | `text` (value string), `kind` (accent, neutral, info, success, warning, error), `dot` (flag) | — |
| `Tag` | `text` (value string), `kind` (accent, neutral, info, success, warning, error), `selected` (value bool), `closable` (flag) | `clicked`, `closed` |
| `Avatar` | `name` (value string), `size` (fixed), `status` (none, online, busy, away, offline), `color` (fixed color) | — |
| `Kbd` | `keys` (value string, `+`-separated keycaps) | — |
| `Alert` | `message` (value string), `title` (value string), `kind` (info, success, warning, error), `closable` (flag), `width` | `dismissed` |
| `Skeleton` | `width`, `height`, `circle` (flag), `animated` (fixed bool) | — |
| `EmptyState` | `title` (value string), `description` (value string), `icon`, `width`; optional action child elements | — |
| `NumberInput` | `value` (bound float), `minimum`, `maximum`, `step` (fixed floats), `decimals` (fixed int), `width` | `changed(value)` |
| `RangeSlider` | `low`, `high` (bound floats), `minimum`, `maximum`, `step` (fixed floats), `width` | `changed(low, high)` |
| `Rating` | `value` (bound int), `maximum` (fixed int), `read_only` (fixed bool), `size` (fixed) | `changed(value)` |
| `OtpInput` | `text` (bound string), `length` (fixed int), `password` (fixed bool) | `edited(text)`, `completed(text)` |
| `ColorPicker` | `value` (bound `color`), `show_hex`, `show_alpha` (fixed bools) | `changed(color)` |
| `Calendar` | `value` (bound `Date`), `today`, `minimum`, `maximum` (fixed Dates), `labels` (english, vietnamese) | `selected(date)` |
| `Collapsible` | `title` (value string), `open` (bound bool); one child | `toggled(open)` |
| `Accordion` | `current` (bound int, `-1` for none), `multiple` (flag), `width`; children: `AccordionItem { title: ..; body }` | `changed(index)` |
| `TreeView` | `selected` (bound int, DFS pre-order index), `item_height` (fixed), `width`, `height`; children: nested `TreeItem { label: ..; icon: ..; expanded: ..; }` | `selected(index)`, `activated(index)` |
| `Breadcrumb` | `items` (value list of strings), `separator` (fixed string) | `activated(index)` |
| `Pagination` | `page` (bound int, 1-based), `total_pages` (value int) | `changed(page)` |
| `Sidebar` | `selected` (bound int), `collapsed` (bound bool), `title` (value string), `expanded_width`, `collapsed_width` (fixed), `height`; children: `SidebarItem { label: ..; icon: ..; badge: ..; }` | `changed(index)`, `toggled(collapsed)` |
| `Toolbar` | `padding`, `gap`, `width`, `height`; flex children (`grow`, `align_self`…) | — |
| `StatusBar` | `left`, `center`, `right` (value strings), `height`, `width` | — |
| `DescriptionList` | `label_width` (fixed), `striped`, `bordered` (flags), `width`; children: `DescriptionItem { label: ..; child }` | — |
| `Carousel` | `current` (bound int), `width`, `height`, `show_arrows`, `show_dots` (fixed bools), `loop_around` (flag); slide children | `changed(index)` |
| `Drawer` | `open` (bound bool), `side` (right, left, bottom, top), `size` (fixed), `title` (value string); two children: body and sheet panel | `closed` |
| `HoverCard` | `delay_ms`, `close_delay_ms` (fixed ints/durations); two children: trigger and card body | — |
| `CommandPalette` | `items` (value list of strings), `query` (bound string), `placeholder` (value string), `width`, `height` | `activated(index)`, `dismissed` |
| `DiffView` | `diff` (value string), `show_line_numbers` (fixed bool), `width`, `height` | — |
| `PieChart` | `hole_ratio` (fixed float), `show_legend` (fixed bool), `width`, `height`; children: `PieSlice { label: ..; value: ..; color: ..; }` | — |
| `Sparkline` | `data` (Rust `Value<Vec<f32>>`: `Signal<Vec<f32>>` or `Vec<f32>`), `color` (fixed color), `fill_area` (fixed bool), `width`, `height` | — |

**Text.** A `Text` shows its text in lines: `\n` always starts a line, `wrap: word_wrap` breaks lines at spaces to fit the width (a word wider than the line breaks between characters), and `overflow: elide` shortens a line that does not fit and ends it with `…`. Its box is the text's own size unless `width`/`height` are set or the parent stretches it; the alignments place the lines in the box. `font_weight: bold` draws the nearest bundled face (Inter SemiBold; JetBrains Mono Bold for `"mono"`). A registered font family `name` uses fonts registered as `name-bold`, `name-italic` and `name-bold-italic` for the other faces (`App::register_font`); a character no font has is drawn from the fallback fonts (`App::add_fallback_font`) — Lipos bundles no CJK font.

**Text fields.** A `TextEdit` edits with the usual keys: arrows (with `Ctrl`: by word), `Home`/`End` (with `Ctrl`: the ends of the text), `Up`/`Down` between lines, `Shift` with any of them to select; a drag selects and a double click selects a word. `Ctrl+A`, `Ctrl+C`, `Ctrl+X`, `Ctrl+V`, `Ctrl+Z` and `Ctrl+Shift+Z` (or `Ctrl+Y`) select all, copy, cut, paste, undo and redo; `Ctrl` is also the Command key. `Enter` raises `submitted`; in a `multiline` field it starts a line and `Ctrl+Enter` submits. `edited` runs after every change the user makes. A `password` field shows `•` and cannot be copied from. The system input method composes text in place (underlined) and the field reports its caret so the composition window sits next to it.

**Keys.** A `KeyArea` takes the keyboard focus like a field (a click or Tab) and reports keys while it has it. A key handler returns `true` with `return` when it handled the key, so `Tab`, `Escape` and `Enter` keep their app-wide meaning otherwise; a handler without `return` returns `false`.

**Box properties.** Every element, widgets and components alike, also takes `background` (value brush), `tooltip` (value string: a hint under the pointer after it rests on the element for half a second), `border_radius`, `border_width` (value lengths), `border_color` (value color), `opacity` (value float, 0 to 1), `clip`, `enabled` and `focusable` (value bools), `drop_shadow_color` (value color: no shadow without it), `drop_shadow_blur`, `drop_shadow_offset_x`, `drop_shadow_offset_y` (value lengths; blur and offsets at most 32px), and `padding` (fixed length: room between the box's edge and the element, by which the box grows). An element using any of them is wrapped in `Decoration::new(element)` with those methods; the box is the element's own size. A drop shadow is drawn first, under the box: darkest along its outline moved by the offsets, fading out over the blur (0: a hard edge). The background is drawn behind the element, the border along the inside of its edge over it, `clip` clips the element to the rounded box, and `opacity` applies to all of it as one group. `enabled: false` draws the element at half its opacity and takes its input and focus away; `focusable: false` keeps the focus out of it. A property the widget or component defines itself (`Card.background`) is the widget's.

**Brushes.** A brush is a color or `linear_gradient(angle, c1, c2, …)`: colors evenly spaced along a line at `angle` degrees (0 runs from the bottom up, 90 from left to right, as in CSS). A color is accepted wherever a brush is expected.

**Flex children.** A child of `FlexRow` or `FlexColumn` also takes `grow`, `shrink`, `min_size`, `max_size` (fixed floats) and `align_self` (start, end, center, stretch).

**Rust-only widgets.** `Dialog`, `Toast`, `LineChart` and `BarChart` are built in Rust; naming them in `.lipos` is an error.

### 6.3 Handlers

A handler's parameters, when given, must match the table in number. They are local names in its statements:

| Parameter | Type |
|---|---|
| `value`, `dx`, `dy`, `x`, `y` | float (`SpinBox`: `value` is an int) |
| `checked` | bool |
| `text`, `url` | string |
| `index` | int |
| `event` | `KeyEvent`: `text`, `key` (string: the character, `"a"`, or `"Enter"`, `"Escape"`, `"Tab"`, `"Space"`, `"Backspace"`, `"Delete"`, `"Left"`, `"Right"`, `"Up"`, `"Down"`, `"Home"`, `"End"`, `"PageUp"`, `"PageDown"`, `"F1"`…), `shift`, `ctrl`, `alt`, `logo` (bool) |

Statements run in order:

- `p = e` sets a property; `name.m = e` sets a member (§3.1).
- `p += e` and `p -= e` change a number property or member.
- `f(args);` runs an action function or raises a callback; `name.f(args);` runs a named component's action.
- `return e;` ends a handler of a callback with a result (§3.3); it is the last statement, outside any `if`.
- `if c { … } else if d { … } else { … }` runs one branch; `c` is a bool.
- `rust { }` runs Rust code; in it a property name is the property's `Signal`, a `for` item is the row's `Signal`, and an action function is a Rust closure of the same name.

Only properties and members can be assigned. A value that reads a signal is computed before the write, and reads take a copy, so a statement may read and write the same signal.

### 6.4 Names

`.lipos` and Rust use one vocabulary, so code reads the same written either way:

- **Element = type.** A widget element is built by the Rust type of the same name (`Button { }` is `Button::new(..)`). The exceptions are the stacks, `Column`/`Row` (`column!`/`row!`, a `FlexBox` that hugs its content), and `FlexRow`/`FlexColumn` (`FlexBox::row()`/`FlexBox::column()`).
- **Handler `x` = method `on_x`.** `clicked` is `.on_clicked(..)`, `toggled` is `.on_toggled(..)`.
- **Property = method of the same name**, or a constructor argument for the values a widget needs (`Text`'s `text`, `Slider`'s `value`). The exception is `Drawing.event` (`.on_event`).

A test in the compiler checks the widget table against these rules.

## 7. Generated code (ABI v1)

- **Module.** Each component is a module `__lipos_<Name>`, with the struct re-exported into the including scope. The struct's tree is held in a private field `__lipos_root: TreeSlot`.
- **Members of the struct.**

  | `.lipos` | On the struct `C` |
  |---|---|
  | `pub property <int> n` | `pub n: Signal<i32>` |
  | `pub property <[Task]> xs` | `pub xs: Signal<ModelRc<Task>>`; `xs.length` is `ModelRc::length_of(&xs)` |
  | `callback found(q: string) -> bool;` | `pub fn on_found(&self, f: impl Fn(String) -> bool + 'static)`, held in a `Callback<(String,), bool>` |
  | `pub fn total(a: int) -> int { … }` | `pub fn total(&self, a: i32) -> i32` |
  | `pub fn reset(name: string) { … }` | `pub fn reset(&self, name: &str)` |

- **Inside `new()`.** Each member of a named widget is a `Signal` named `<name>_<member>` that the widget is built on; a named component is a handle `let name = C::new();`. A pure function is a module item taking its parameters (text as `&str`, structs as `&T`) and then each signal it reads as `&T`. An action function is a `Rc<dyn Fn(..)>` handlers hold a clone of. A field write `me.name = e;` is `me.update(|v| v.name = e);`.
- **Types.** Each struct and enum is a module `__lipos_<Name>` with the type re-exported, like components.
- **Lipos paths.** Generated code names `lipos` only through `::lipos::__lipos::…`, and starts with `const _: () = ::lipos::__lipos::ABI_V1;`. A `lipos` that no longer provides `ABI_V1` rejects the output at compile time instead of misbehaving.
- **The including scope.** Generated code imports `super::*`, so Rust functions named in `.lipos` resolve in the including module. The names it imports from `__lipos` win over the including module's.
- **Lints.** The modules allow `non_snake_case`, `unused_*`, `dead_code` and `clippy::all`.
- **Requirements on the including crate.** It needs only a `lipos` dependency, under that name; `alloc` is not named.
- **Stability.** Output stability is promised for ejected code, not byte-exact output across compiler versions.
- **Public API only.** Every name `__lipos` provides is a re-export of an item with a public path (`__lipos::ui` is `lipos::widgets` plus `column!`/`row!`), so ejected code can be rewritten against the public API. A test in `lipos` checks each name.
- **Rust first.** Every construct lowers to public Rust API a person could write. A feature adds its Rust API in the same change as its `.lipos` syntax.
- **Equivalence.** Each fixture in `tools/lipos-compiler/tests/fixtures` has a hand-written Rust twin in `tools/lipos-eject-tests`; both are run through the same input and must draw the same frames and hold the same state.

## 8. Diagnostics

- **Form.** Every error has a byte span in the source, a 1-based line and column, and a message. It is printed as `file:line:col: message` followed by the source line with the span underlined.
- **How errors are collected.**
  - A syntax error stops at the first one.
  - Semantic errors are all collected.
  - No output is produced while any error exists.
- **Where errors are reported.**
  - `lipos!` reports each error at its string literal, with the line and column inside it.
  - `lipos-build` prints them with the file path and fails the build script. `try_compile` returns them.
- **Errors in Rust.** Errors inside `rust { }` blocks are rustc's, reported in the generated file.
- **Familiar spellings.** Spellings from other UI languages name the `.lipos` form: `in`/`in-out`/`out property` (`pub property`), `callback f;` (`callback f();`), `global` and `inherits` (not needed), kebab-case names (`font_size`), `for x in xs : E` and `if c : E` (a `{ .. }` body), `x++` (`x += 1;`), CSS color names (hex), `@linear-gradient`/`@image-url`/`@tr`, `states [ .. ]` (`states { .. }`), element names such as `Rectangle`, `LineEdit`, `FocusScope`, `Flickable`, `VerticalBox`, `GridLayout`, `Switch` (the replacement or workaround), handler names such as `TouchArea.clicked` (`tapped`), `name := Element` (write `Element as name`), unnamed callback parameters (`callback f(value: int)`), `pure function` / `public function` (`fn` / `pub fn`), `root.x` (`self.x`), `<=>` (`@=`), `export` (not needed), `@children` (`slot;`), an anonymous `{ x: 1 }` (`Point { x: 1 }`), a lower-case variant (`Status.Online`).

## See also

- [`lipos` crate documentation](../libs/lipos/README.md): the runtime this language targets, and the Rust way to write the same UI.
- [`lipos::testing`](../libs/lipos/src/testing.rs): headless runs for comparing a component with its Rust twin.
