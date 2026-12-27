; SPDX-License-Identifier: MIT OR Apache-2.0
; Code navigation tags for `.lipos`.

(component_declaration
  name: (type_identifier) @name) @definition.class

(struct_declaration
  name: (type_identifier) @name) @definition.class

(enum_declaration
  name: (type_identifier) @name) @definition.class

(extern_type_declaration
  name: (type_identifier) @name) @definition.class

(function_declaration
  name: (identifier) @name) @definition.function

(callback_declaration
  name: (identifier) @name) @definition.method

(element
  type: (element_name) @name) @reference.class

(call_expr
  function: (identifier) @name) @reference.call

(method_call_expr
  method: (identifier) @name) @reference.call
