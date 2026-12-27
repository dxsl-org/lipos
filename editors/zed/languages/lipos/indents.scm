; SPDX-License-Identifier: MIT OR Apache-2.0
; Indentation queries for `.lipos`.

[
  (component_declaration)
  (struct_declaration)
  (enum_declaration)
  (function_declaration)
  (element)
  (node_block)
  (statement_block)
  (states_block)
  (state_arm)
  (animation)
  (struct_literal)
  (list_literal)
  (argument_list)
  (parameter_list)
  (handler_parameters)
  (import_declaration)
  (rust_block)
] @indent.begin

[
  "}"
  ")"
  "]"
] @indent.branch

[
  "}"
  ")"
  "]"
] @indent.end

[
  (line_comment)
  (block_comment)
] @indent.ignore
