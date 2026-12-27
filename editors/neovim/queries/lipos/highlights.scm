; SPDX-License-Identifier: MIT OR Apache-2.0
; Syntax highlighting queries for the Lipos `.lipos` UI language.

; ── Comments ──────────────────────────────────────────────────────────────────

(line_comment) @comment
(block_comment) @comment

; ── Keywords ──────────────────────────────────────────────────────────────────

[
  "component"
  "property"
  "struct"
  "enum"
  "type"
  "slot"
  "animate"
  "states"
  "rust"
] @keyword

[
  "pub"
  "extern"
] @keyword.modifier

[
  "fn"
  "callback"
] @keyword.function

"return" @keyword.return

[
  "import"
  "from"
] @keyword.import

[
  "if"
  "else"
  "when"
] @keyword.conditional

[
  "for"
  "in"
] @keyword.repeat

"as" @keyword.operator

(self_keyword) @variable.builtin

; ── Types ─────────────────────────────────────────────────────────────────────

(primitive_type) @type.builtin

((type_identifier) @type.builtin
  (#any-of? @type.builtin "Date" "Time" "KeyEvent"))

((type_identifier) @type
  (#not-any-of? @type "Date" "Time" "KeyEvent"))

(struct_declaration
  name: (type_identifier) @type.definition)

(enum_declaration
  name: (type_identifier) @type.definition)

(extern_type_declaration
  name: (type_identifier) @type.definition)

(component_declaration
  name: (type_identifier) @type.definition)

(enum_declaration
  variant: (identifier) @constant)

; ── Elements: built-in widgets vs custom components ───────────────────────────

((element_name) @type.builtin
  (#any-of? @type.builtin
    "Accordion"
    "AccordionItem"
    "Alert"
    "Align"
    "Avatar"
    "Badge"
    "Breadcrumb"
    "Button"
    "Calendar"
    "Card"
    "Carousel"
    "Checkbox"
    "Collapsible"
    "ColorPicker"
    "Column"
    "ComboBox"
    "CommandPalette"
    "ContextMenuArea"
    "DatePicker"
    "DescriptionItem"
    "DescriptionList"
    "DiffView"
    "CodeView"
    "Modal"
    "ResponsiveBox"
    "Divider"
    "Drawer"
    "Drawing"
    "Dropdown"
    "EmptyState"
    "FlexColumn"
    "FlexRow"
    "Grid"
    "GroupBox"
    "HoverCard"
    "Icon"
    "Image"
    "Kbd"
    "KeyArea"
    "ListView"
    "Markdown"
    "Menu"
    "MenuBar"
    "MenuItem"
    "MenuSeparator"
    "NumberInput"
    "OtpInput"
    "Pagination"
    "PieChart"
    "PieSlice"
    "PopupWindow"
    "ProgressBar"
    "QrCode"
    "RadioGroup"
    "RangeSlider"
    "Rating"
    "RichText"
    "Row"
    "SafeArea"
    "ScrollArea"
    "SegmentedControl"
    "Sidebar"
    "SidebarItem"
    "Skeleton"
    "Slider"
    "Space"
    "Sparkline"
    "SpinBox"
    "Spinner"
    "Splitter"
    "Stack"
    "StandardButton"
    "StatusBar"
    "Svg"
    "Switch"
    "Tab"
    "TabWidget"
    "TableColumn"
    "TableView"
    "Tag"
    "Text"
    "TextEdit"
    "TimePicker"
    "Timer"
    "ToggleButton"
    "Toolbar"
    "TouchArea"
    "TreeItem"
    "TreeView"))

((element_name) @type
  (#not-any-of? @type
    "Accordion"
    "AccordionItem"
    "Alert"
    "Align"
    "Avatar"
    "Badge"
    "Breadcrumb"
    "Button"
    "Calendar"
    "Card"
    "Carousel"
    "Checkbox"
    "Collapsible"
    "ColorPicker"
    "Column"
    "ComboBox"
    "CommandPalette"
    "ContextMenuArea"
    "DatePicker"
    "DescriptionItem"
    "DescriptionList"
    "DiffView"
    "CodeView"
    "Modal"
    "ResponsiveBox"
    "Divider"
    "Drawer"
    "Drawing"
    "Dropdown"
    "EmptyState"
    "FlexColumn"
    "FlexRow"
    "Grid"
    "GroupBox"
    "HoverCard"
    "Icon"
    "Image"
    "Kbd"
    "KeyArea"
    "ListView"
    "Markdown"
    "Menu"
    "MenuBar"
    "MenuItem"
    "MenuSeparator"
    "NumberInput"
    "OtpInput"
    "Pagination"
    "PieChart"
    "PieSlice"
    "PopupWindow"
    "ProgressBar"
    "QrCode"
    "RadioGroup"
    "RangeSlider"
    "Rating"
    "RichText"
    "Row"
    "SafeArea"
    "ScrollArea"
    "SegmentedControl"
    "Sidebar"
    "SidebarItem"
    "Skeleton"
    "Slider"
    "Space"
    "Sparkline"
    "SpinBox"
    "Spinner"
    "Splitter"
    "Stack"
    "StandardButton"
    "StatusBar"
    "Svg"
    "Switch"
    "Tab"
    "TabWidget"
    "TableColumn"
    "TableView"
    "Tag"
    "Text"
    "TextEdit"
    "TimePicker"
    "Timer"
    "ToggleButton"
    "Toolbar"
    "TouchArea"
    "TreeItem"
    "TreeView"))

(element
  alias: (identifier) @label)

; ── Properties, fields, animations, states ────────────────────────────────────

(property_declaration
  name: (identifier) @property)

(field_declaration
  name: (identifier) @property)

(struct_field_init
  name: (identifier) @property)

(binding
  name: (identifier) @property)

(animation
  property: (identifier) @property)

(animation_option
  "duration" @property)

(animation_option
  "easing" @property)

(animation_option
  easing: (identifier) @constant.builtin)

(state_arm
  name: (identifier) @label)

(self_expr
  property: (identifier) @property)

(field_expr
  field: (identifier) @property)

; ── Functions, callbacks, handlers & parameters ───────────────────────────────

(callback_declaration
  name: (identifier) @function)

(function_declaration
  name: (identifier) @function)

(handler
  name: (identifier) @function.method)

(parameter
  name: (identifier) @variable.parameter)

(handler_parameters
  (identifier) @variable.parameter)

(for_node
  variable: (identifier) @variable)

(for_node
  index: (identifier) @variable)

((call_expr
  function: (identifier) @function.builtin)
  (#any-of? @function.builtin
    "min"
    "max"
    "abs"
    "clamp"
    "round"
    "floor"
    "ceil"
    "linear_gradient"
    "image_url"))

((call_expr
  function: (identifier) @function.call)
  (#not-any-of? @function.call
    "min"
    "max"
    "abs"
    "clamp"
    "round"
    "floor"
    "ceil"
    "linear_gradient"
    "image_url"))

(method_call_expr
  method: (identifier) @function.method.call)

; ── Imports ───────────────────────────────────────────────────────────────────

(import_declaration
  name: (identifier) @type)

; ── Literals ──────────────────────────────────────────────────────────────────

(string_literal) @string
(escape_sequence) @string.escape

(interpolation
  "\\{" @punctuation.special
  "}" @punctuation.special)

(int_literal) @number
(float_literal) @number.float
(length_literal) @number
(duration_literal) @number
(boolean_literal) @boolean
(color_literal) @constant

; ── Operators & Punctuation ───────────────────────────────────────────────────

[
  ":"
  "@="
  "=>"
  "->"
  "="
  "+="
  "-="
  "+"
  "-"
  "*"
  "/"
  "%"
  "=="
  "!="
  "<"
  "<="
  ">"
  ">="
  "&&"
  "||"
  "!"
  "?"
  "::"
] @operator

[
  "("
  ")"
  "{"
  "}"
  "["
  "]"
] @punctuation.bracket

[
  ","
  ";"
  "."
] @punctuation.delimiter
