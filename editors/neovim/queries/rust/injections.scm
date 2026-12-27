; extends
; SPDX-License-Identifier: MIT OR Apache-2.0
; Highlight inline `.lipos` inside Rust `lipos!(r#"..."#)` and `lipos::lipos!(r#"..."#)`.

(macro_invocation
  macro: [
    (identifier) @_macro_name
    (scoped_identifier
      name: (identifier) @_macro_name)
  ]
  (#eq? @_macro_name "lipos")
  (token_tree
    (raw_string_literal
      (string_content) @injection.content))
  (#set! injection.language "lipos"))

(macro_invocation
  macro: [
    (identifier) @_macro_name
    (scoped_identifier
      name: (identifier) @_macro_name)
  ]
  (#eq? @_macro_name "lipos")
  (token_tree
    (string_literal
      (string_content) @injection.content))
  (#set! injection.language "lipos"))
