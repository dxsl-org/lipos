// SPDX-License-Identifier: MIT OR Apache-2.0
//! Conversion from `lipos_compiler::Diagnostic` to LSP [`lsp_types::Diagnostic`].

use lipos_compiler::Diagnostic as CompilerDiagnostic;
use lsp_types::{Diagnostic, DiagnosticSeverity, Position, Range};

use crate::line_index::{Encoding, LineIndex};

/// Convert compiler diagnostics into LSP diagnostics with accurate start/end ranges.
pub(crate) fn to_lsp_diagnostics(
    src: &str,
    index: &LineIndex,
    diags: &[CompilerDiagnostic],
    encoding: Encoding,
) -> Vec<Diagnostic> {
    diags
        .iter()
        .map(|d| {
            let mut range = index.range(src, d.span.clone(), encoding);
            // Make zero-width ranges (e.g. missing `;`) at least 1 character wide when possible.
            if range.start == range.end {
                let end_col = range.start.character.saturating_add(1);
                range = Range::new(range.start, Position::new(range.start.line, end_col));
            }
            Diagnostic {
                range,
                severity: Some(DiagnosticSeverity::ERROR),
                code: None,
                code_description: None,
                source: Some("lipos".to_string()),
                message: d.message.clone(),
                related_information: None,
                tags: None,
                data: None,
            }
        })
        .collect()
}
