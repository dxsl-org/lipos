; SPDX-License-Identifier: MIT OR Apache-2.0
; Textobjects queries for `.lipos`.

(component_declaration) @class.outer
(struct_declaration) @class.outer
(enum_declaration) @class.outer

(function_declaration) @function.outer
(function_declaration
  body: (statement_block) @function.inner)

(handler) @function.outer
(handler
  body: (statement_block) @function.inner)

(callback_declaration) @function.outer

(element) @block.outer
(if_node) @conditional.outer
(if_stmt) @conditional.outer
(for_node) @loop.outer

(parameter) @parameter.inner
(argument_list
  (_) @parameter.inner)

(line_comment) @comment.outer
(block_comment) @comment.outer
