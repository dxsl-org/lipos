// SPDX-License-Identifier: MIT OR Apache-2.0
//! Language Server Protocol (LSP) server for the Lipos `.lipos` UI language.
//!
//! Combines incremental, error-recovering CST parsing from
//! [`tree_sitter_lipos`] with semantic analysis and the widget catalog from
//! [`lipos_compiler::analysis`].

#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod code_actions;
mod colors;
mod completion;
mod diagnostics;
mod goto;
mod hover;
mod line_index;
mod semantic_tokens;
mod symbols;
mod uri;
mod workspace;

use std::error::Error;
use std::path::PathBuf;

use lsp_server::{Connection, ErrorCode, Message, Notification, Request, Response};
use lsp_types::notification::{
    DidChangeTextDocument, DidChangeWatchedFiles, DidCloseTextDocument, DidOpenTextDocument,
    DidSaveTextDocument, Notification as _, PublishDiagnostics,
};
use lsp_types::request::{
    CodeActionRequest, ColorPresentationRequest, Completion, DocumentColor, DocumentSymbolRequest,
    FoldingRangeRequest, Formatting, GotoDefinition, HoverRequest, PrepareRenameRequest,
    References, Rename, Request as _, SemanticTokensFullRequest, SemanticTokensRangeRequest,
};
use lsp_types::{
    CodeActionKind, CodeActionOptions, CodeActionProviderCapability, CompletionOptions,
    CompletionResponse, DocumentSymbolResponse, HoverProviderCapability, InitializeParams, OneOf,
    PositionEncodingKind, PublishDiagnosticsParams, RenameOptions, SemanticTokens,
    SemanticTokensFullOptions, SemanticTokensOptions, SemanticTokensResult,
    SemanticTokensServerCapabilities, ServerCapabilities, TextDocumentSyncCapability,
    TextDocumentSyncKind, WorkDoneProgressOptions,
};

use crate::line_index::Encoding;
use crate::uri::url_to_path;
use crate::workspace::Workspace;

/// Run the Lipos language server over standard input/output (`--stdio`).
///
/// # Errors
/// Returns an error if LSP initialization, transport I/O, or graceful shutdown fails.
pub fn run_stdio() -> Result<(), Box<dyn Error + Send + Sync>> {
    let (connection, io_threads) = Connection::stdio();
    run_connection(&connection)?;
    io_threads.join()?;
    Ok(())
}

/// Run the Lipos language server over an existing [`lsp_server::Connection`].
///
/// Accepts both [`Connection::stdio`] and in-memory [`Connection::memory`]
/// connections for deterministic integration tests.
///
/// # Errors
/// Returns an error if LSP handshake or message transport fails.
pub fn run_connection(connection: &Connection) -> Result<(), Box<dyn Error + Send + Sync>> {
    let (id, params_val) = connection.initialize_start()?;
    let init_params: InitializeParams = serde_json::from_value(params_val)?;

    let encoding = negotiate_encoding(&init_params);
    let roots = collect_workspace_roots(&init_params);
    let capabilities = server_capabilities(encoding);

    let init_result = serde_json::json!({
        "capabilities": capabilities,
        "serverInfo": {
            "name": "lipos-lsp",
            "version": env!("CARGO_PKG_VERSION"),
        }
    });
    connection.initialize_finish(id, init_result)?;

    let mut ws = Workspace::new(encoding, roots);
    main_loop(connection, &mut ws)?;
    Ok(())
}

fn negotiate_encoding(params: &InitializeParams) -> Encoding {
    let supports_utf8 = params
        .capabilities
        .general
        .as_ref()
        .and_then(|g| g.position_encodings.as_ref())
        .is_some_and(|encs| encs.contains(&PositionEncodingKind::UTF8));
    if supports_utf8 {
        Encoding::Utf8
    } else {
        Encoding::Utf16
    }
}

#[allow(deprecated)]
fn collect_workspace_roots(params: &InitializeParams) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(folders) = &params.workspace_folders {
        for f in folders {
            if let Some(p) = url_to_path(&f.uri) {
                roots.push(p);
            }
        }
    }
    if roots.is_empty() {
        if let Some(uri) = &params.root_uri {
            if let Some(p) = url_to_path(uri) {
                roots.push(p);
            }
        } else if let Some(root_path) = &params.root_path {
            roots.push(PathBuf::from(root_path));
        }
    }
    roots
}

fn server_capabilities(encoding: Encoding) -> ServerCapabilities {
    ServerCapabilities {
        position_encoding: Some(match encoding {
            Encoding::Utf8 => PositionEncodingKind::UTF8,
            Encoding::Utf16 => PositionEncodingKind::UTF16,
        }),
        text_document_sync: Some(TextDocumentSyncCapability::Kind(
            TextDocumentSyncKind::INCREMENTAL,
        )),
        completion_provider: Some(CompletionOptions {
            trigger_characters: Some(vec![
                ".".to_string(),
                ":".to_string(),
                "<".to_string(),
                "\"".to_string(),
                " ".to_string(),
            ]),
            ..CompletionOptions::default()
        }),
        hover_provider: Some(HoverProviderCapability::Simple(true)),
        definition_provider: Some(OneOf::Left(true)),
        references_provider: Some(OneOf::Left(true)),
        rename_provider: Some(OneOf::Right(RenameOptions {
            prepare_provider: Some(true),
            work_done_progress_options: WorkDoneProgressOptions::default(),
        })),
        document_symbol_provider: Some(OneOf::Left(true)),
        document_formatting_provider: Some(OneOf::Left(true)),
        folding_range_provider: Some(lsp_types::FoldingRangeProviderCapability::Simple(true)),
        color_provider: Some(lsp_types::ColorProviderCapability::Simple(true)),
        code_action_provider: Some(CodeActionProviderCapability::Options(CodeActionOptions {
            code_action_kinds: Some(vec![CodeActionKind::QUICKFIX]),
            ..CodeActionOptions::default()
        })),
        semantic_tokens_provider: Some(SemanticTokensServerCapabilities::SemanticTokensOptions(
            SemanticTokensOptions {
                legend: semantic_tokens::legend(),
                range: Some(true),
                full: Some(SemanticTokensFullOptions::Bool(true)),
                work_done_progress_options: WorkDoneProgressOptions::default(),
            },
        )),
        ..ServerCapabilities::default()
    }
}

fn main_loop(
    connection: &Connection,
    ws: &mut Workspace,
) -> Result<(), Box<dyn Error + Send + Sync>> {
    for msg in &connection.receiver {
        match msg {
            Message::Request(req) => {
                if connection.handle_shutdown(&req)? {
                    return Ok(());
                }
                let resp = handle_request(req, ws);
                connection.sender.send(Message::Response(resp))?;
            }
            Message::Notification(notif) => {
                let publish = handle_notification(notif, ws);
                for (uri, diagnostics) in publish {
                    let version = ws.docs.get(&uri).map(|d| d.version);
                    let params = PublishDiagnosticsParams {
                        uri,
                        diagnostics,
                        version,
                    };
                    let n = Notification::new(PublishDiagnostics::METHOD.to_string(), params);
                    connection.sender.send(Message::Notification(n))?;
                }
            }
            Message::Response(_) => {}
        }
    }
    Ok(())
}

fn handle_notification(
    notif: Notification,
    ws: &mut Workspace,
) -> Vec<(lsp_types::Url, Vec<lsp_types::Diagnostic>)> {
    match notif.method.as_str() {
        DidOpenTextDocument::METHOD => {
            if let Ok(p) =
                serde_json::from_value::<lsp_types::DidOpenTextDocumentParams>(notif.params)
            {
                return ws.open_document(
                    p.text_document.uri,
                    p.text_document.version,
                    p.text_document.text,
                );
            }
        }
        DidChangeTextDocument::METHOD => {
            if let Ok(p) =
                serde_json::from_value::<lsp_types::DidChangeTextDocumentParams>(notif.params)
            {
                return ws.change_document(
                    &p.text_document.uri,
                    p.text_document.version,
                    p.content_changes,
                );
            }
        }
        DidSaveTextDocument::METHOD => {
            if let Ok(p) =
                serde_json::from_value::<lsp_types::DidSaveTextDocumentParams>(notif.params)
            {
                if let Some(text) = p.text {
                    if let Some(doc) = ws.docs.get(&p.text_document.uri) {
                        let ver = doc.version;
                        return ws.open_document(p.text_document.uri, ver, text);
                    }
                }
                return ws.reanalyze_for(&p.text_document.uri);
            }
        }
        DidCloseTextDocument::METHOD => {
            if let Ok(p) =
                serde_json::from_value::<lsp_types::DidCloseTextDocumentParams>(notif.params)
            {
                return ws.close_document(&p.text_document.uri);
            }
        }
        DidChangeWatchedFiles::METHOD => {
            if let Ok(p) =
                serde_json::from_value::<lsp_types::DidChangeWatchedFilesParams>(notif.params)
            {
                return ws.handle_watched_files_changed(p.changes);
            }
        }
        _ => {}
    }
    Vec::new()
}

fn handle_request(req: Request, ws: &Workspace) -> Response {
    let id = req.id.clone();
    let result: Result<serde_json::Value, (ErrorCode, String)> = match req.method.as_str() {
        Completion::METHOD => parse_params::<lsp_types::CompletionParams>(req.params).map(|p| {
            let uri = &p.text_document_position.text_document.uri;
            let pos = p.text_document_position.position;
            let items = match ws.docs.get(uri) {
                Some(doc) => {
                    let crate_root = doc.path.as_deref().map(|p| ws.crate_root_for(p));
                    completion::complete(
                        doc.path.as_deref(),
                        crate_root.as_deref(),
                        &doc.text,
                        &doc.line_index,
                        &doc.tree,
                        ws.best_analysis(uri),
                        ws.project_for(uri),
                        pos,
                        ws.encoding,
                        |path| ws.text_for_path(path),
                    )
                }
                None => Vec::new(),
            };
            serde_json::to_value(CompletionResponse::Array(items)).unwrap()
        }),
        HoverRequest::METHOD => parse_params::<lsp_types::HoverParams>(req.params).map(|p| {
            let uri = &p.text_document_position_params.text_document.uri;
            let pos = p.text_document_position_params.position;
            let res = ws.docs.get(uri).and_then(|doc| {
                hover::hover(
                    &doc.text,
                    &doc.line_index,
                    &doc.tree,
                    ws.best_analysis(uri),
                    pos,
                    ws.encoding,
                )
            });
            serde_json::to_value(res).unwrap()
        }),
        GotoDefinition::METHOD => {
            parse_params::<lsp_types::GotoDefinitionParams>(req.params).map(|p| {
                let uri = &p.text_document_position_params.text_document.uri;
                let pos = p.text_document_position_params.position;
                let res = ws.docs.get(uri).and_then(|doc| {
                    goto::goto_definition(
                        uri,
                        doc.path.as_deref(),
                        &doc.text,
                        &doc.line_index,
                        &doc.tree,
                        ws.best_analysis(uri),
                        pos,
                        ws.encoding,
                        |path| ws.text_for_path(path),
                        |path| ws.uri_for_path(path),
                    )
                });
                serde_json::to_value(res).unwrap()
            })
        }
        References::METHOD => parse_params::<lsp_types::ReferenceParams>(req.params).map(|p| {
            let uri = &p.text_document_position.text_document.uri;
            let pos = p.text_document_position.position;
            let locs = match ws.docs.get(uri) {
                Some(doc) => goto::find_references(
                    uri,
                    &doc.text,
                    &doc.line_index,
                    ws.best_analysis(uri),
                    ws.project_for(uri),
                    pos,
                    p.context.include_declaration,
                    ws.encoding,
                    |path| ws.text_for_path(path),
                    |path| ws.uri_for_path(path),
                ),
                None => Vec::new(),
            };
            serde_json::to_value(locs).unwrap()
        }),
        PrepareRenameRequest::METHOD => {
            parse_params::<lsp_types::TextDocumentPositionParams>(req.params).map(|p| {
                let uri = &p.text_document.uri;
                let res = ws.docs.get(uri).and_then(|doc| {
                    goto::prepare_rename(
                        &doc.text,
                        &doc.line_index,
                        ws.strict_current_analysis(uri),
                        p.position,
                        ws.encoding,
                    )
                });
                serde_json::to_value(res).unwrap()
            })
        }
        Rename::METHOD => parse_params::<lsp_types::RenameParams>(req.params).and_then(|p| {
            let uri = &p.text_document_position.text_document.uri;
            let pos = p.text_document_position.position;
            let Some(doc) = ws.docs.get(uri) else {
                return Err((ErrorCode::InvalidParams, "document is not open".to_string()));
            };
            goto::rename(
                uri,
                &doc.text,
                &doc.line_index,
                ws.strict_current_analysis(uri),
                ws.project_for(uri),
                pos,
                &p.new_name,
                ws.encoding,
                |path| ws.text_for_path(path),
                |path| ws.uri_for_path(path),
            )
            .map(|edit| serde_json::to_value(edit).unwrap())
            .map_err(|msg| (ErrorCode::RequestFailed, msg))
        }),
        DocumentSymbolRequest::METHOD => {
            parse_params::<lsp_types::DocumentSymbolParams>(req.params).map(|p| {
                let uri = &p.text_document.uri;
                let syms = match ws.docs.get(uri) {
                    Some(doc) => symbols::document_symbols(
                        &doc.text,
                        &doc.line_index,
                        &doc.tree,
                        ws.best_analysis(uri),
                        ws.encoding,
                    ),
                    None => Vec::new(),
                };
                serde_json::to_value(DocumentSymbolResponse::Nested(syms)).unwrap()
            })
        }
        Formatting::METHOD => {
            parse_params::<lsp_types::DocumentFormattingParams>(req.params).map(|p| {
                let uri = &p.text_document.uri;
                let edits: Option<Vec<lsp_types::TextEdit>> = ws.docs.get(uri).and_then(|doc| {
                    let formatted = lipos_compiler::format::format_source(&doc.text).ok()?;
                    if formatted == doc.text {
                        return Some(Vec::new());
                    }
                    let end = doc
                        .line_index
                        .position(&doc.text, doc.text.len(), ws.encoding);
                    Some(vec![lsp_types::TextEdit {
                        range: lsp_types::Range::new(lsp_types::Position::new(0, 0), end),
                        new_text: formatted,
                    }])
                });
                serde_json::to_value(edits).unwrap()
            })
        }
        FoldingRangeRequest::METHOD => parse_params::<lsp_types::FoldingRangeParams>(req.params)
            .map(|p| {
                let uri = &p.text_document.uri;
                let ranges = ws
                    .docs
                    .get(uri)
                    .map(|doc| symbols::folding_ranges(&doc.tree))
                    .unwrap_or_default();
                serde_json::to_value(ranges).unwrap()
            }),
        DocumentColor::METHOD => {
            parse_params::<lsp_types::DocumentColorParams>(req.params).map(|p| {
                let uri = &p.text_document.uri;
                let cols = ws
                    .docs
                    .get(uri)
                    .map(|doc| {
                        colors::document_colors(&doc.text, &doc.line_index, &doc.tree, ws.encoding)
                    })
                    .unwrap_or_default();
                serde_json::to_value(cols).unwrap()
            })
        }
        ColorPresentationRequest::METHOD => {
            parse_params::<lsp_types::ColorPresentationParams>(req.params)
                .map(|p| serde_json::to_value(colors::color_presentations(&p)).unwrap())
        }
        CodeActionRequest::METHOD => {
            parse_params::<lsp_types::CodeActionParams>(req.params).map(|p| {
                let uri = &p.text_document.uri;
                let actions = ws
                    .docs
                    .get(uri)
                    .map(|doc| {
                        code_actions::code_actions(uri, &doc.text, &doc.line_index, ws.encoding, &p)
                    })
                    .unwrap_or_default();
                serde_json::to_value(actions).unwrap()
            })
        }
        SemanticTokensFullRequest::METHOD => {
            parse_params::<lsp_types::SemanticTokensParams>(req.params).map(|p| {
                let uri = &p.text_document.uri;
                let data = ws
                    .docs
                    .get(uri)
                    .map(|doc| {
                        semantic_tokens::semantic_tokens(
                            &doc.text,
                            &doc.line_index,
                            &doc.tree,
                            ws.best_analysis(uri),
                            ws.encoding,
                            None,
                        )
                    })
                    .unwrap_or_default();
                let res = SemanticTokensResult::Tokens(SemanticTokens {
                    result_id: None,
                    data,
                });
                serde_json::to_value(res).unwrap()
            })
        }
        SemanticTokensRangeRequest::METHOD => {
            parse_params::<lsp_types::SemanticTokensRangeParams>(req.params).map(|p| {
                let uri = &p.text_document.uri;
                let data = ws
                    .docs
                    .get(uri)
                    .map(|doc| {
                        semantic_tokens::semantic_tokens(
                            &doc.text,
                            &doc.line_index,
                            &doc.tree,
                            ws.best_analysis(uri),
                            ws.encoding,
                            Some(p.range),
                        )
                    })
                    .unwrap_or_default();
                let res = SemanticTokensResult::Tokens(SemanticTokens {
                    result_id: None,
                    data,
                });
                serde_json::to_value(res).unwrap()
            })
        }
        other => Err((
            ErrorCode::MethodNotFound,
            format!("unsupported LSP method `{other}`"),
        )),
    };

    match result {
        Ok(val) => Response::new_ok(id, val),
        Err((code, msg)) => Response::new_err(id, code as i32, msg),
    }
}

fn parse_params<T: serde::de::DeserializeOwned>(
    val: serde_json::Value,
) -> Result<T, (ErrorCode, String)> {
    serde_json::from_value(val).map_err(|e| (ErrorCode::InvalidParams, e.to_string()))
}
