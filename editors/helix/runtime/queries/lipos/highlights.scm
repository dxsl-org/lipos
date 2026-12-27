; SPDX-License-Identifier: MIT OR Apache-2.0
; Helix syntax highlighting queries for `.lipos`.

(line_comment) @comment.line
(block_comment) @comment.block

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
] @keyword.storage.modifier

[
  "fn"
  "callback"
] @keyword.function

"return" @keyword.control.return

[
  "import"
  "from"
] @keyword.control.import

[
  "if"
  "else"
  "when"
] @keyword.control.conditional

[
  "for"
  "in"
] @keyword.control.repeat

"as" @keyword.operator

(self_keyword) @variable.builtin

(primitive_type) @type.builtin

((type_identifier) @type.builtin
  (#any-of? @type.builtin "Date" "Time" "KeyEvent"))

((type_identifier) @type
  (#not-any-of? @type "Date" "Time" "KeyEvent"))

(enum_declaration
  variant: (identifier) @type.enum.variant)

((element_name) @type.builtin
  (#any-of? @type.builtin
    "Accordion" "AccordionItem" "Alert" "Align" "Avatar" "Badge" "Breadcrumb"
    "Button" "Calendar" "Card" "Carousel" "Checkbox" "Collapsible" "ColorPicker"
    "Column" "ComboBox" "CommandPalette" "ContextMenuArea" "DatePicker"
    "DescriptionItem" "DescriptionList" "DiffView" "CodeView" "Modal" "ResponsiveBox" "Divider" "Drawer" "Drawing"
    "Dropdown" "EmptyState" "FlexColumn" "FlexRow" "Grid" "GroupBox" "HoverCard"
    "Icon" "Image" "Kbd" "KeyArea" "ListView" "Markdown" "Menu" "MenuBar"
    "MenuItem" "MenuSeparator" "NumberInput" "OtpInput" "Pagination" "PieChart"
    "PieSlice" "PopupWindow" "ProgressBar" "QrCode" "RadioGroup" "RangeSlider"
    "Rating" "RichText" "Row" "SafeArea" "ScrollArea" "SegmentedControl"
    "Sidebar" "SidebarItem" "Skeleton" "Slider" "Space" "Sparkline" "SpinBox"
    "Spinner" "Splitter" "Stack" "StandardButton" "StatusBar" "Svg" "Switch"
    "Tab" "TabWidget" "TableColumn" "TableView" "Tag" "Text" "TextEdit"
    "TimePicker" "Timer" "ToggleButton" "Toolbar" "TouchArea" "TreeItem"
    "TreeView"))

((element_name) @type
  (#not-any-of? @type
    "Accordion" "AccordionItem" "Alert" "Align" "Avatar" "Badge" "Breadcrumb"
    "Button" "Calendar" "Card" "Carousel" "Checkbox" "Collapsible" "ColorPicker"
    "Column" "ComboBox" "CommandPalette" "ContextMenuArea" "DatePicker"
    "DescriptionItem" "DescriptionList" "DiffView" "CodeView" "Modal" "ResponsiveBox" "Divider" "Drawer" "Drawing"
    "Dropdown" "EmptyState" "FlexColumn" "FlexRow" "Grid" "GroupBox" "HoverCard"
    "Icon" "Image" "Kbd" "KeyArea" "ListView" "Markdown" "Menu" "MenuBar"
    "MenuItem" "MenuSeparator" "NumberInput" "OtpInput" "Pagination" "PieChart"
    "PieSlice" "PopupWindow" "ProgressBar" "QrCode" "RadioGroup" "RangeSlider"
    "Rating" "RichText" "Row" "SafeArea" "ScrollArea" "SegmentedControl"
    "Sidebar" "SidebarItem" "Skeleton" "Slider" "Space" "Sparkline" "SpinBox"
    "Spinner" "Splitter" "Stack" "StandardButton" "StatusBar" "Svg" "Switch"
    "Tab" "TabWidget" "TableColumn" "TableView" "Tag" "Text" "TextEdit"
    "TimePicker" "Timer" "ToggleButton" "Toolbar" "TouchArea" "TreeItem"
    "TreeView"))

(element
  alias: (identifier) @label)

(property_declaration
  name: (identifier) @variable.other.member)

(field_declaration
  name: (identifier) @variable.other.member)

(struct_field_init
  name: (identifier) @variable.other.member)

(binding
  name: (identifier) @variable.other.member)

(animation
  property: (identifier) @variable.other.member)

(animation_option
  "duration" @variable.other.member)

(animation_option
  "easing" @variable.other.member)

(animation_option
  easing: (identifier) @constant.builtin)

(state_arm
  name: (identifier) @label)

(self_expr
  property: (identifier) @variable.other.member)

(field_expr
  field: (identifier) @variable.other.member)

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
    "min" "max" "abs" "clamp" "round" "floor" "ceil" "linear_gradient" "image_url"))

((call_expr
  function: (identifier) @function)
  (#not-any-of? @function
    "min" "max" "abs" "clamp" "round" "floor" "ceil" "linear_gradient" "image_url"))

(method_call_expr
  method: (identifier) @function.method)

(import_declaration
  name: (identifier) @type)

(string_literal) @string
(escape_sequence) @constant.character.escape

(interpolation
  "\\{" @punctuation.special
  "}" @punctuation.special)

(int_literal) @constant.numeric.integer
(float_literal) @constant.numeric.float
(length_literal) @constant.numeric
(duration_literal) @constant.numeric
(boolean_literal) @constant.builtin.boolean
(color_literal) @constant

[
  ":" "@=" "=>" "->" "=" "+=" "-=" "+" "-" "*" "/" "%"
  "==" "!=" "<" "<=" ">" ">=" "&&" "||" "!" "?" "::"
] @operator

[ "(" ")" "{" "}" "[" "]" ] @punctuation.bracket
[ "," ";" "." ] @punctuation.delimiter
