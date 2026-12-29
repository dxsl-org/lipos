; SPDX-License-Identifier: MIT OR Apache-2.0
; Helix textobjects queries for `.lipos`.

(component_declaration) @class.around
(struct_declaration) @class.around
(enum_declaration) @class.around

(function_declaration) @function.around
(function_declaration
  body: (statement_block) @function.inside)

(handler) @function.around
(handler
  body: (statement_block) @function.inside)

(callback_declaration) @function.around

(element) @block.around
(if_node) @conditional.around
(if_stmt) @conditional.around
(for_node) @loop.around

(parameter) @parameter.inside
(argument_list
  (_) @parameter.inside)

(line_comment) @comment.around
(block_comment) @comment.around
