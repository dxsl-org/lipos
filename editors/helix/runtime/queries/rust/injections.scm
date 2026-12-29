; inherits: rust
; SPDX-License-Identifier: MIT OR Apache-2.0
; Inject `.lipos` highlighting inside Rust `lipos!(r#"..."#)` and `lipos::lipos!(r#"..."#)` macro invocations.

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
