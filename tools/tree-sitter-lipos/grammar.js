// SPDX-License-Identifier: MIT OR Apache-2.0
// Tree-sitter grammar for the Lipos `.lipos` UI language.
// Normative spec: `docs/lipos-language.md` and `tools/lipos-compiler/src/syntax/`.

const PREC = {
  TERNARY: 1,
  OR: 2,
  AND: 3,
  COMPARE: 4,
  ADD: 5,
  MUL: 6,
  UNARY: 7,
  POSTFIX: 8,
  CALL: 9,
  PATH: 10,
};

function sepTrailing(sep, rule) {
  return seq(rule, repeat(seq(sep, rule)), optional(sep));
}

module.exports = grammar({
  name: "lipos",

  word: ($) => $.identifier,

  extras: ($) => [/\s+/, $.line_comment, $.block_comment],

  externals: ($) => [$.rust_code, $.string_content],

  conflicts: ($) => [
    [$.assign_target, $.self_expr],
  ],

  rules: {
    source_file: ($) => repeat($._top_item),

    _top_item: ($) =>
      choice(
        $.import_declaration,
        $.struct_declaration,
        $.enum_declaration,
        $.extern_type_declaration,
        $.component_declaration
      ),

    // ── Top-level declarations ────────────────────────────────────────────────

    import_declaration: ($) =>
      seq(
        "import",
        "{",
        sepTrailing(",", field("name", $.identifier)),
        "}",
        "from",
        field("path", $.string_literal),
        ";"
      ),

    struct_declaration: ($) =>
      seq(
        optional("extern"),
        "struct",
        field("name", alias($.identifier, $.type_identifier)),
        "{",
        optional(sepTrailing(",", $.field_declaration)),
        "}"
      ),

    field_declaration: ($) =>
      seq(field("name", $.identifier), ":", field("type", $._type)),

    enum_declaration: ($) =>
      seq(
        optional("extern"),
        "enum",
        field("name", alias($.identifier, $.type_identifier)),
        "{",
        optional(sepTrailing(",", field("variant", $.identifier))),
        "}"
      ),

    extern_type_declaration: ($) =>
      seq(
        "extern",
        "type",
        field("name", alias($.identifier, $.type_identifier)),
        ";"
      ),

    component_declaration: ($) =>
      seq(
        "component",
        field("name", alias($.identifier, $.type_identifier)),
        "{",
        repeat($._component_item),
        "}"
      ),

    _component_item: ($) =>
      choice(
        $.property_declaration,
        $.callback_declaration,
        $.function_declaration,
        $._node
      ),

    property_declaration: ($) =>
      seq(
        optional("pub"),
        "property",
        "<",
        field("type", $._type),
        ">",
        field("name", $.identifier),
        optional(seq(":", field("default", $._expr))),
        ";"
      ),

    callback_declaration: ($) =>
      seq(
        "callback",
        field("name", $.identifier),
        field("parameters", $.parameter_list),
        optional(seq("->", field("return_type", $._type))),
        ";"
      ),

    function_declaration: ($) =>
      seq(
        optional("pub"),
        "fn",
        field("name", $.identifier),
        field("parameters", $.parameter_list),
        choice(
          seq(
            "->",
            field("return_type", $._type),
            "{",
            field("value", $._expr),
            "}"
          ),
          field("body", $.statement_block)
        )
      ),

    parameter_list: ($) =>
      seq("(", optional(sepTrailing(",", $.parameter)), ")"),

    parameter: ($) =>
      seq(field("name", $.identifier), ":", field("type", $._type)),

    // ── Types ─────────────────────────────────────────────────────────────────

    _type: ($) =>
      choice(
        $.primitive_type,
        $.list_type,
        alias($.identifier, $.type_identifier)
      ),

    primitive_type: ($) =>
      choice(
        "int",
        "float",
        "length",
        "duration",
        "string",
        "bool",
        "color",
        "brush"
      ),

    list_type: ($) => seq("[", field("element", $._type), "]"),

    // ── UI nodes ──────────────────────────────────────────────────────────────

    _node: ($) => choice($.element, $.if_node, $.for_node, $.slot_node),

    slot_node: ($) => seq("slot", ";"),

    if_node: ($) =>
      seq(
        "if",
        field("condition", $._header_expr),
        field("consequence", $.node_block),
        optional(seq("else", field("alternative", choice($.if_node, $.node_block))))
      ),

    for_node: ($) =>
      seq(
        "for",
        field("variable", $.identifier),
        optional(seq("[", field("index", $.identifier), "]")),
        "in",
        field("iterable", $._header_expr),
        field("body", $.node_block)
      ),

    node_block: ($) => seq("{", repeat($._node), "}"),

    element: ($) =>
      seq(
        field("type", alias($.identifier, $.element_name)),
        optional(seq("as", field("alias", $.identifier))),
        "{",
        repeat($._element_item),
        "}"
      ),

    _element_item: ($) =>
      choice($.binding, $.handler, $.animation, $.states_block, $._node),

    binding: ($) =>
      seq(
        field("name", $.identifier),
        field("operator", choice(":", "@=")),
        field("value", $._expr),
        ";"
      ),

    handler: ($) =>
      seq(
        field("name", $.identifier),
        optional(field("parameters", $.handler_parameters)),
        "=>",
        field("body", $.statement_block)
      ),

    handler_parameters: ($) =>
      seq("(", optional(sepTrailing(",", $.identifier)), ")"),

    animation: ($) =>
      seq(
        "animate",
        field("property", $.identifier),
        "{",
        repeat($.animation_option),
        "}"
      ),

    animation_option: ($) =>
      choice(
        seq("duration", ":", field("value", $._expr), ";"),
        seq("easing", ":", field("easing", $.identifier), ";")
      ),

    states_block: ($) => seq("states", "{", repeat($.state_arm), "}"),

    state_arm: ($) =>
      seq(
        field("name", $.identifier),
        "when",
        field("condition", $._header_expr),
        "{",
        repeat($.binding),
        "}"
      ),

    // ── Handler / action statements ───────────────────────────────────────────

    statement_block: ($) => seq("{", repeat($._stmt), "}"),

    _stmt: ($) =>
      choice(
        $.if_stmt,
        $.return_stmt,
        $.rust_stmt,
        $.call_stmt,
        $.assign_stmt
      ),

    if_stmt: ($) =>
      seq(
        "if",
        field("condition", $._header_expr),
        field("consequence", $.statement_block),
        optional(
          seq("else", field("alternative", choice($.if_stmt, $.statement_block)))
        )
      ),

    return_stmt: ($) => seq("return", field("value", $._expr), ";"),

    rust_stmt: ($) => seq($.rust_block, optional(";")),

    call_stmt: ($) =>
      seq(
        field(
          "call",
          choice(
            $.call_expr,
            alias($._stmt_method_call_expr, $.method_call_expr)
          )
        ),
        ";"
      ),

    _stmt_method_call_expr: ($) =>
      seq(
        field("object", choice($.self_expr, $.identifier)),
        ".",
        field("method", $.identifier),
        field("arguments", $.argument_list)
      ),

    assign_stmt: ($) =>
      seq(
        field("target", $.assign_target),
        field("operator", choice("=", "+=", "-=")),
        field("value", $._expr),
        ";"
      ),

    assign_target: ($) =>
      seq(
        optional(seq($.self_keyword, ".")),
        field("root", $.identifier),
        optional(seq("[", field("index", $._expr), "]")),
        repeat(seq(".", field("field", $.identifier)))
      ),

    // ── Expressions (full) ────────────────────────────────────────────────────

    _expr: ($) =>
      choice(
        $.ternary_expr,
        $.binary_expr,
        $.unary_expr,
        $._primary_expr
      ),

    ternary_expr: ($) =>
      prec.right(
        PREC.TERNARY,
        seq(
          field("condition", $._expr),
          "?",
          field("consequence", $._expr),
          ":",
          field("alternative", $._expr)
        )
      ),

    binary_expr: ($) =>
      choice(
        ...[
          ["||", PREC.OR],
          ["&&", PREC.AND],
          ["==", PREC.COMPARE],
          ["!=", PREC.COMPARE],
          ["<=", PREC.COMPARE],
          [">=", PREC.COMPARE],
          ["<", PREC.COMPARE],
          [">", PREC.COMPARE],
          ["+", PREC.ADD],
          ["-", PREC.ADD],
          ["*", PREC.MUL],
          ["/", PREC.MUL],
          ["%", PREC.MUL],
        ].map(([op, p]) =>
          prec.left(
            p,
            seq(
              field("left", $._expr),
              field("operator", op),
              field("right", $._expr)
            )
          )
        )
      ),

    unary_expr: ($) =>
      prec.right(
        PREC.UNARY,
        seq(field("operator", choice("!", "-")), field("operand", $._expr))
      ),

    _primary_expr: ($) =>
      choice(
        $.int_literal,
        $.float_literal,
        $.length_literal,
        $.duration_literal,
        $.color_literal,
        $.string_literal,
        $.boolean_literal,
        $.rust_block,
        $.paren_expr,
        $.list_literal,
        $.self_expr,
        $.path_expr,
        $.struct_literal,
        $.call_expr,
        $.method_call_expr,
        $.field_expr,
        $.index_expr,
        $.identifier
      ),

    // ── Header expressions (`if`, `for`, `when`: no unparenthesized struct literal)

    _header_expr: ($) =>
      choice(
        alias($.header_ternary_expr, $.ternary_expr),
        alias($.header_binary_expr, $.binary_expr),
        alias($.header_unary_expr, $.unary_expr),
        $._header_primary_expr
      ),

    header_ternary_expr: ($) =>
      prec.right(
        PREC.TERNARY,
        seq(
          field("condition", $._header_expr),
          "?",
          field("consequence", $._expr),
          ":",
          field("alternative", $._header_expr)
        )
      ),

    header_binary_expr: ($) =>
      choice(
        ...[
          ["||", PREC.OR],
          ["&&", PREC.AND],
          ["==", PREC.COMPARE],
          ["!=", PREC.COMPARE],
          ["<=", PREC.COMPARE],
          [">=", PREC.COMPARE],
          ["<", PREC.COMPARE],
          [">", PREC.COMPARE],
          ["+", PREC.ADD],
          ["-", PREC.ADD],
          ["*", PREC.MUL],
          ["/", PREC.MUL],
          ["%", PREC.MUL],
        ].map(([op, p]) =>
          prec.left(
            p,
            seq(
              field("left", $._header_expr),
              field("operator", op),
              field("right", $._header_expr)
            )
          )
        )
      ),

    header_unary_expr: ($) =>
      prec.right(
        PREC.UNARY,
        seq(
          field("operator", choice("!", "-")),
          field("operand", $._header_expr)
        )
      ),

    _header_primary_expr: ($) =>
      choice(
        $.int_literal,
        $.float_literal,
        $.length_literal,
        $.duration_literal,
        $.color_literal,
        $.string_literal,
        $.boolean_literal,
        $.rust_block,
        $.paren_expr,
        $.list_literal,
        $.self_expr,
        $.path_expr,
        $.call_expr,
        alias($.header_method_call_expr, $.method_call_expr),
        alias($.header_field_expr, $.field_expr),
        alias($.header_index_expr, $.index_expr),
        $.identifier
      ),

    header_method_call_expr: ($) =>
      prec(
        PREC.CALL,
        seq(
          field("object", $._header_primary_expr),
          ".",
          field("method", $.identifier),
          field("arguments", $.argument_list)
        )
      ),

    header_field_expr: ($) =>
      prec(
        PREC.POSTFIX,
        seq(
          field("value", $._header_primary_expr),
          ".",
          field("field", $.identifier)
        )
      ),

    header_index_expr: ($) =>
      prec(
        PREC.POSTFIX,
        seq(
          field("value", $._header_primary_expr),
          "[",
          field("index", $._expr),
          "]"
        )
      ),

    // ── Primary expression forms ──────────────────────────────────────────────

    paren_expr: ($) => seq("(", $._expr, ")"),

    list_literal: ($) => seq("[", optional(sepTrailing(",", $._expr)), "]"),

    self_keyword: ($) => "self",

    self_expr: ($) => seq($.self_keyword, ".", field("property", $.identifier)),

    path_expr: ($) =>
      prec.left(PREC.PATH, seq($.identifier, repeat1(seq("::", $.identifier)))),

    struct_literal: ($) =>
      seq(
        field("type", alias($.identifier, $.type_identifier)),
        "{",
        optional(sepTrailing(",", $.struct_field_init)),
        "}"
      ),

    struct_field_init: ($) =>
      seq(field("name", $.identifier), ":", field("value", $._expr)),

    call_expr: ($) =>
      prec(
        PREC.CALL,
        seq(
          field("function", $.identifier),
          field("arguments", $.argument_list)
        )
      ),

    method_call_expr: ($) =>
      prec(
        PREC.CALL,
        seq(
          field("object", $._primary_expr),
          ".",
          field("method", $.identifier),
          field("arguments", $.argument_list)
        )
      ),

    argument_list: ($) => seq("(", optional(sepTrailing(",", $._expr)), ")"),

    field_expr: ($) =>
      prec(
        PREC.POSTFIX,
        seq(field("value", $._primary_expr), ".", field("field", $.identifier))
      ),

    index_expr: ($) =>
      prec(
        PREC.POSTFIX,
        seq(
          field("value", $._primary_expr),
          "[",
          field("index", $._expr),
          "]"
        )
      ),

    rust_block: ($) => seq("rust", "{", optional($.rust_code), "}"),

    // ── Strings & Literals ────────────────────────────────────────────────────

    string_literal: ($) =>
      seq(
        '"',
        repeat(choice($.string_content, $.escape_sequence, $.interpolation)),
        token.immediate('"')
      ),

    escape_sequence: ($) => token.immediate(/\\["\\nt]/),

    interpolation: ($) => seq(token.immediate("\\{"), $._expr, "}"),

    color_literal: ($) => /#[0-9a-fA-F]{3,8}/,

    length_literal: ($) => token(seq(/\d+(\.\d+)?/, "px")),

    duration_literal: ($) => token(seq(/\d+(\.\d+)?/, choice("ms", "s"))),

    float_literal: ($) => /\d+\.\d+/,

    int_literal: ($) => /\d+/,

    boolean_literal: ($) => choice("true", "false"),

    identifier: ($) => /[A-Za-z_][A-Za-z0-9_]*/,

    // ── Comments ──────────────────────────────────────────────────────────────

    line_comment: ($) => token(seq("//", /[^\n]*/)),

    block_comment: ($) => token(seq("/*", /[^*]*\*+([^/*][^*]*\*+)*/, "/")),
  },
});
