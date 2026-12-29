; SPDX-License-Identifier: MIT OR Apache-2.0
; Helix local scope and variable definitions for `.lipos`.

[
  (source_file)
  (component_declaration)
  (function_declaration)
  (handler)
  (for_node)
  (if_node)
  (node_block)
  (statement_block)
] @local.scope

(component_declaration
  name: (type_identifier) @local.definition)

(struct_declaration
  name: (type_identifier) @local.definition)

(enum_declaration
  name: (type_identifier) @local.definition)

(extern_type_declaration
  name: (type_identifier) @local.definition)

(import_declaration
  name: (identifier) @local.definition)

(property_declaration
  name: (identifier) @local.definition)

(callback_declaration
  name: (identifier) @local.definition)

(function_declaration
  name: (identifier) @local.definition)

(parameter
  name: (identifier) @local.definition)

(handler_parameters
  (identifier) @local.definition)

(for_node
  variable: (identifier) @local.definition)

(for_node
  index: (identifier) @local.definition)

(element
  alias: (identifier) @local.definition)

(identifier) @local.reference
