; SPDX-License-Identifier: MIT OR Apache-2.0
; Language injections for `.lipos` files.

((rust_code) @injection.content
  (#set! injection.language "rust"))

((line_comment) @injection.content
  (#set! injection.language "comment"))

((block_comment) @injection.content
  (#set! injection.language "comment"))
