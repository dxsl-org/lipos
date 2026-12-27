; SPDX-License-Identifier: MIT OR Apache-2.0
; Local scope and variable definitions for `.lipos`.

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
  name: (type_identifier) @local.definition.type)

(struct_declaration
  name: (type_identifier) @local.definition.type)

(enum_declaration
  name: (type_identifier) @local.definition.type)

(extern_type_declaration
  name: (type_identifier) @local.definition.type)

(import_declaration
  name: (identifier) @local.definition.import)

(property_declaration
  name: (identifier) @local.definition.field)

(callback_declaration
  name: (identifier) @local.definition.function)

(function_declaration
  name: (identifier) @local.definition.function)

(parameter
  name: (identifier) @local.definition.parameter)

(handler_parameters
  (identifier) @local.definition.parameter)

(for_node
  variable: (identifier) @local.definition.var)

(for_node
  index: (identifier) @local.definition.var)

(element
  alias: (identifier) @local.definition.var)

(identifier) @local.reference
