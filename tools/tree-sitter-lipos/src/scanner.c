// SPDX-License-Identifier: MIT OR Apache-2.0
// External scanner for tree-sitter-lipos:
//   - RUST_CODE: balanced Rust block body inside `rust { ... }`, mirroring
//     `tools/lipos-compiler/src/syntax/rust_block.rs` (strings, raw strings,
//     char literals vs lifetimes, line comments, nested block comments).
//   - STRING_CONTENT: single-line string literal runs before `"`, `\`, or EOL
//     so `extras` (whitespace and `//`/`/* */` comments) never split strings.

#include "tree_sitter/parser.h"
#include <stdbool.h>
#include <stdint.h>

enum TokenType {
    RUST_CODE,
    STRING_CONTENT,
};

static inline void advance(TSLexer *lexer) {
    lexer->advance(lexer, false);
}

static inline bool is_ascii_ident_char(int32_t c) {
    return (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') ||
           (c >= '0' && c <= '9') || c == '_';
}

static void skip_quoted_string(TSLexer *lexer) {
    // Assumes opening `"` has already been consumed.
    while (!lexer->eof(lexer)) {
        if (lexer->lookahead == '\\') {
            advance(lexer);
            if (!lexer->eof(lexer)) {
                advance(lexer);
            }
        } else if (lexer->lookahead == '"') {
            advance(lexer);
            return;
        } else {
            advance(lexer);
        }
    }
}

static void skip_raw_string(TSLexer *lexer, unsigned hashes) {
    // Assumes opening `"` has already been consumed.
    while (!lexer->eof(lexer)) {
        if (lexer->lookahead == '"') {
            advance(lexer);
            unsigned matched = 0;
            while (matched < hashes && !lexer->eof(lexer) && lexer->lookahead == '#') {
                advance(lexer);
                matched++;
            }
            if (matched == hashes) {
                return;
            }
        } else {
            advance(lexer);
        }
    }
}

static void skip_char_or_lifetime(TSLexer *lexer) {
    // Assumes opening `'` has already been consumed.
    if (lexer->eof(lexer)) {
        return;
    }
    if (lexer->lookahead == '\\') {
        advance(lexer);
        while (!lexer->eof(lexer) && lexer->lookahead != '\'' && lexer->lookahead != '\n') {
            advance(lexer);
        }
        if (lexer->lookahead == '\'') {
            advance(lexer);
        }
        return;
    }
    // Single Unicode scalar followed immediately by `'` is a char literal (`'{'`, `'x'`).
    // Otherwise it is a lifetime (`'a`, `'static`).
    if (lexer->lookahead != '\n' && lexer->lookahead != '\r') {
        advance(lexer);
        if (lexer->lookahead == '\'') {
            advance(lexer);
        }
    }
}

static void skip_nested_block_comment(TSLexer *lexer) {
    // Assumes opening `/*` has already been consumed.
    int32_t depth = 1;
    while (!lexer->eof(lexer) && depth > 0) {
        if (lexer->lookahead == '/') {
            advance(lexer);
            if (lexer->lookahead == '*') {
                advance(lexer);
                depth++;
            }
        } else if (lexer->lookahead == '*') {
            advance(lexer);
            if (lexer->lookahead == '/') {
                advance(lexer);
                depth--;
            }
        } else {
            advance(lexer);
        }
    }
}

static bool scan_string_content(TSLexer *lexer) {
    bool consumed = false;
    while (!lexer->eof(lexer)) {
        int32_t c = lexer->lookahead;
        if (c == '"' || c == '\\' || c == '\n' || c == '\r') {
            break;
        }
        advance(lexer);
        consumed = true;
    }
    if (consumed) {
        lexer->mark_end(lexer);
        lexer->result_symbol = STRING_CONTENT;
        return true;
    }
    return false;
}

static bool scan_rust_code(TSLexer *lexer) {
    if (lexer->eof(lexer) || lexer->lookahead == '}') {
        return false;
    }

    int32_t depth = 1;
    bool consumed = false;

    while (!lexer->eof(lexer)) {
        int32_t c = lexer->lookahead;

        if (c == '{') {
            depth++;
            advance(lexer);
            consumed = true;
        } else if (c == '}') {
            if (depth == 1) {
                break;
            }
            depth--;
            advance(lexer);
            consumed = true;
        } else if (c == '"') {
            advance(lexer);
            consumed = true;
            skip_quoted_string(lexer);
        } else if (c == '\'') {
            advance(lexer);
            consumed = true;
            skip_char_or_lifetime(lexer);
        } else if (c == '/') {
            advance(lexer);
            consumed = true;
            if (lexer->lookahead == '/') {
                advance(lexer);
                while (!lexer->eof(lexer) && lexer->lookahead != '\n') {
                    advance(lexer);
                }
            } else if (lexer->lookahead == '*') {
                advance(lexer);
                skip_nested_block_comment(lexer);
            }
        } else if (c == 'r' || c == 'b' || c == 'c') {
            int32_t first = c;
            advance(lexer);
            consumed = true;

            if (first == 'b' || first == 'c') {
                if (lexer->lookahead == '"') {
                    advance(lexer);
                    skip_quoted_string(lexer);
                    continue;
                }
                if (first == 'b' && lexer->lookahead == '\'') {
                    advance(lexer);
                    skip_char_or_lifetime(lexer);
                    continue;
                }
                if (lexer->lookahead == 'r') {
                    advance(lexer);
                    if (lexer->lookahead == '#' || lexer->lookahead == '"') {
                        unsigned hashes = 0;
                        while (lexer->lookahead == '#') {
                            advance(lexer);
                            hashes++;
                        }
                        if (lexer->lookahead == '"') {
                            advance(lexer);
                            skip_raw_string(lexer, hashes);
                        }
                        continue;
                    }
                }
            } else {
                // first == 'r'
                if (lexer->lookahead == '#' || lexer->lookahead == '"') {
                    unsigned hashes = 0;
                    while (lexer->lookahead == '#') {
                        advance(lexer);
                        hashes++;
                    }
                    if (lexer->lookahead == '"') {
                        advance(lexer);
                        skip_raw_string(lexer, hashes);
                    }
                    continue;
                }
            }

            // Otherwise it was an ordinary identifier (`return`, `bar`, `count`, etc.):
            // consume the rest so trailing `r"` in `bar"` cannot start a raw string.
            while (!lexer->eof(lexer) && is_ascii_ident_char(lexer->lookahead)) {
                advance(lexer);
            }
        } else if (is_ascii_ident_char(c)) {
            while (!lexer->eof(lexer) && is_ascii_ident_char(lexer->lookahead)) {
                advance(lexer);
            }
            consumed = true;
        } else {
            advance(lexer);
            consumed = true;
        }
    }

    if (consumed) {
        lexer->mark_end(lexer);
        lexer->result_symbol = RUST_CODE;
        return true;
    }
    return false;
}

void *tree_sitter_lipos_external_scanner_create(void) {
    return NULL;
}

void tree_sitter_lipos_external_scanner_destroy(void *payload) {
    (void)payload;
}

unsigned tree_sitter_lipos_external_scanner_serialize(void *payload, char *buffer) {
    (void)payload;
    (void)buffer;
    return 0;
}

void tree_sitter_lipos_external_scanner_deserialize(
    void *payload,
    const char *buffer,
    unsigned length
) {
    (void)payload;
    (void)buffer;
    (void)length;
}

bool tree_sitter_lipos_external_scanner_scan(
    void *payload,
    TSLexer *lexer,
    const bool *valid_symbols
) {
    (void)payload;

    if (valid_symbols[STRING_CONTENT] && valid_symbols[RUST_CODE]) {
        return false;
    }

    if (valid_symbols[STRING_CONTENT]) {
        return scan_string_content(lexer);
    }

    if (valid_symbols[RUST_CODE]) {
        return scan_rust_code(lexer);
    }

    return false;
}
