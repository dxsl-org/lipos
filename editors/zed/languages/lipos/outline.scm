; SPDX-License-Identifier: MIT OR Apache-2.0
; Zed symbol outline queries for `.lipos`.

(component_declaration
  "component" @context
  name: (type_identifier) @name) @item

(struct_declaration
  "struct" @context
  name: (type_identifier) @name) @item

(enum_declaration
  "enum" @context
  name: (type_identifier) @name) @item

(extern_type_declaration
  "extern" @context
  "type" @context
  name: (type_identifier) @name) @item

(property_declaration
  "property" @context
  name: (identifier) @name) @item

(callback_declaration
  "callback" @context
  name: (identifier) @name) @item

(function_declaration
  "fn" @context
  name: (identifier) @name) @item
