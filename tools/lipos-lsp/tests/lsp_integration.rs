// SPDX-License-Identifier: MIT OR Apache-2.0
//! End-to-end in-process JSON-RPC integration tests for `lipos-lsp`.

use std::thread;

use lsp_server::{Connection, Message, Notification, Request, RequestId};
use lsp_types::notification::{
    DidChangeTextDocument, DidChangeWatchedFiles, DidCloseTextDocument, DidOpenTextDocument, Exit,
    Initialized, Notification as _, PublishDiagnostics,
};
use lsp_types::request::{
    CodeActionRequest, Completion, DocumentColor, DocumentSymbolRequest, Formatting,
    GotoDefinition, HoverRequest, Initialize, PrepareRenameRequest, Rename,
    SemanticTokensFullRequest, Shutdown,
};
use lsp_types::{
    CodeActionContext, CodeActionOrCommand, CodeActionParams, CompletionParams, CompletionResponse,
    DidChangeTextDocumentParams, DidChangeWatchedFilesParams, DidCloseTextDocumentParams,
    DidOpenTextDocumentParams, DocumentColorParams, DocumentSymbolParams, DocumentSymbolResponse,
    FileChangeType, FileEvent, GotoDefinitionParams, GotoDefinitionResponse, Hover, HoverParams,
    InitializeParams, InitializedParams, Position, PublishDiagnosticsParams, Range, RenameParams,
    SemanticTokensParams, SemanticTokensResult, TextDocumentContentChangeEvent,
    TextDocumentIdentifier, TextDocumentItem, TextDocumentPositionParams, Url,
    VersionedTextDocumentIdentifier, WorkspaceEdit,
};

struct TestClient {
    conn: Connection,
    next_id: i32,
    server: Option<thread::JoinHandle<()>>,
}

impl TestClient {
    fn start() -> Self {
        let (server_conn, client_conn) = Connection::memory();
        let server = thread::spawn(move || {
            lipos_lsp::run_connection(&server_conn).expect("lipos-lsp server exits cleanly");
        });
        let mut client = Self {
            conn: client_conn,
            next_id: 1,
            server: Some(server),
        };
        let _init = client.request::<Initialize>(InitializeParams::default());
        client.notify::<Initialized>(InitializedParams {});
        client
    }

    fn request_raw<R: lsp_types::request::Request>(
        &mut self,
        params: R::Params,
    ) -> lsp_server::Response {
        let id = RequestId::from(self.next_id);
        self.next_id += 1;
        let req = Request::new(id.clone(), R::METHOD.to_string(), params);
        self.conn.sender.send(Message::Request(req)).unwrap();
        loop {
            match self.conn.receiver.recv().unwrap() {
                Message::Response(resp) if resp.id == id => return resp,
                Message::Notification(_) => continue,
                other => panic!("unexpected LSP message: {other:?}"),
            }
        }
    }

    fn request<R: lsp_types::request::Request>(&mut self, params: R::Params) -> R::Result {
        let resp = self.request_raw::<R>(params);
        assert!(resp.error.is_none(), "LSP error: {:?}", resp.error);
        serde_json::from_value(resp.result.unwrap()).unwrap()
    }

    fn notify<N: lsp_types::notification::Notification>(&self, params: N::Params) {
        let notif = Notification::new(N::METHOD.to_string(), params);
        self.conn.sender.send(Message::Notification(notif)).unwrap();
    }

    fn next_diagnostics_for(&self, uri: &Url) -> PublishDiagnosticsParams {
        loop {
            match self.conn.receiver.recv().unwrap() {
                Message::Notification(n) if n.method == PublishDiagnostics::METHOD => {
                    let params: PublishDiagnosticsParams =
                        serde_json::from_value(n.params).unwrap();
                    if &params.uri == uri {
                        return params;
                    }
                }
                _ => continue,
            }
        }
    }
}

impl Drop for TestClient {
    fn drop(&mut self) {
        let _: () = self.request::<Shutdown>(());
        self.notify::<Exit>(());
        if let Some(h) = self.server.take() {
            h.join().unwrap();
        }
    }
}

#[test]
fn handles_broken_buffer_completion_vietnamese_utf16_hover_colors_and_semantic_tokens() {
    let mut client = TestClient::start();
    let uri = Url::parse("file:///tmp/lipos-lsp-test-single.lipos").unwrap();

    let src = "\
component App {
    pub property <string> msg: \"Xin chào\";
    Column {
        Text { text: msg; color: #ff8800; }
        Button {
            text: \"OK\";
            variant: primary;
        }
    }
}
";
    client.notify::<DidOpenTextDocument>(DidOpenTextDocumentParams {
        text_document: TextDocumentItem {
            uri: uri.clone(),
            language_id: "lipos".to_string(),
            version: 1,
            text: src.to_string(),
        },
    });
    let diags = client.next_diagnostics_for(&uri);
    assert!(
        diags.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        diags.diagnostics
    );

    // Document colors finds `#ff8800`.
    let cols = client.request::<DocumentColor>(DocumentColorParams {
        text_document: TextDocumentIdentifier { uri: uri.clone() },
        work_done_progress_params: Default::default(),
        partial_result_params: Default::default(),
    });
    assert_eq!(cols.len(), 1);
    assert!((cols[0].color.red - 1.0).abs() < 0.01);

    // Semantic tokens are non-empty.
    let sem = client.request::<SemanticTokensFullRequest>(SemanticTokensParams {
        text_document: TextDocumentIdentifier { uri: uri.clone() },
        work_done_progress_params: Default::default(),
        partial_result_params: Default::default(),
    });
    let Some(SemanticTokensResult::Tokens(toks)) = sem else {
        panic!("expected semantic tokens");
    };
    assert!(!toks.data.is_empty());

    // Hover on `Button` shows widget docs.
    let hover: Option<Hover> = client.request::<HoverRequest>(HoverParams {
        text_document_position_params: TextDocumentPositionParams {
            text_document: TextDocumentIdentifier { uri: uri.clone() },
            position: Position::new(4, 10),
        },
        work_done_progress_params: Default::default(),
    });
    assert!(format!("{hover:?}").contains("widget Button"));

    // Document symbols contain `App` with an enclosing `range` covering `selection_range` and children.
    let syms = client.request::<DocumentSymbolRequest>(DocumentSymbolParams {
        text_document: TextDocumentIdentifier { uri: uri.clone() },
        work_done_progress_params: Default::default(),
        partial_result_params: Default::default(),
    });
    let Some(DocumentSymbolResponse::Nested(nested)) = syms else {
        panic!("expected nested document symbols");
    };
    assert_eq!(nested[0].name, "App");
    assert!(nested[0].range.start <= nested[0].selection_range.start);
    assert!(nested[0].range.end >= nested[0].selection_range.end);
    for child in nested[0].children.as_deref().unwrap_or(&[]) {
        assert!(
            nested[0].range.start <= child.range.start && nested[0].range.end >= child.range.end,
            "parent range {:?} does not enclose child `{}` range {:?}",
            nested[0].range,
            child.name,
            child.range
        );
    }

    // Incremental edit breaking syntax (`variant: ` without `;` or value) still offers `primary`, `danger`, etc.!
    client.notify::<DidChangeTextDocument>(DidChangeTextDocumentParams {
        text_document: VersionedTextDocumentIdentifier {
            uri: uri.clone(),
            version: 2,
        },
        content_changes: vec![TextDocumentContentChangeEvent {
            range: Some(Range::new(Position::new(6, 21), Position::new(6, 29))),
            range_length: None,
            text: String::new(),
        }],
    });
    let broken_diags = client.next_diagnostics_for(&uri);
    assert!(!broken_diags.diagnostics.is_empty());

    let comp = client.request::<Completion>(CompletionParams {
        text_document_position: TextDocumentPositionParams {
            text_document: TextDocumentIdentifier { uri: uri.clone() },
            position: Position::new(6, 21),
        },
        work_done_progress_params: Default::default(),
        partial_result_params: Default::default(),
        context: None,
    });
    let Some(CompletionResponse::Array(items)) = comp else {
        panic!("expected completion items");
    };
    assert!(
        items.iter().any(|i| i.label == "primary") && items.iter().any(|i| i.label == "danger"),
        "expected Button.variant enum completions, got: {:?}",
        items.iter().map(|i| &i.label).collect::<Vec<_>>()
    );
}

#[test]
fn cross_file_import_definition_rename_and_slint_quick_fix() {
    let dir = std::env::temp_dir().join(format!("lipos-lsp-proj-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("ui/parts")).unwrap();
    std::fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();

    let badge_path = dir.join("ui/parts/badge.lipos");
    let app_path = dir.join("ui/app.lipos");
    let badge_src =
        "component ToneBadge { pub property <string> label: \"ok\"; Text { text: label; } }\n";
    let app_src = "import { ToneBadge } from \"parts/badge.lipos\";\ncomponent App { ToneBadge { label: \"hi\"; } }\n";
    std::fs::write(&badge_path, badge_src).unwrap();
    std::fs::write(&app_path, app_src).unwrap();

    let badge_uri = Url::from_file_path(&badge_path).unwrap();
    let app_uri = Url::from_file_path(&app_path).unwrap();

    let mut client = TestClient::start();
    client.notify::<DidOpenTextDocument>(DidOpenTextDocumentParams {
        text_document: TextDocumentItem {
            uri: app_uri.clone(),
            language_id: "lipos".to_string(),
            version: 1,
            text: app_src.to_string(),
        },
    });
    let diags = client.next_diagnostics_for(&app_uri);
    assert!(
        diags.diagnostics.is_empty(),
        "diags: {:?}",
        diags.diagnostics
    );

    // Go to definition on `ToneBadge` in `component App { ToneBadge { ... } }`.
    let def = client.request::<GotoDefinition>(GotoDefinitionParams {
        text_document_position_params: TextDocumentPositionParams {
            text_document: TextDocumentIdentifier {
                uri: app_uri.clone(),
            },
            position: Position::new(1, 18),
        },
        work_done_progress_params: Default::default(),
        partial_result_params: Default::default(),
    });
    let Some(GotoDefinitionResponse::Scalar(loc)) = def else {
        panic!("expected definition location");
    };
    assert_eq!(loc.uri, badge_uri);

    // Workspace rename `ToneBadge` -> `StatusBadge` edits both `app.lipos` and `badge.lipos`.
    let edit: Option<WorkspaceEdit> = client.request::<Rename>(RenameParams {
        text_document_position: TextDocumentPositionParams {
            text_document: TextDocumentIdentifier {
                uri: app_uri.clone(),
            },
            position: Position::new(1, 18),
        },
        new_name: "StatusBadge".to_string(),
        work_done_progress_params: Default::default(),
    });
    let changes = edit.unwrap().changes.unwrap();
    assert!(changes.contains_key(&app_uri));
    assert!(changes.contains_key(&badge_uri));

    // Slint quick-fix: `in-out property` -> `pub property`.
    let slint_uri = Url::from_file_path(dir.join("ui/slint_mig.lipos")).unwrap();
    client.notify::<DidOpenTextDocument>(DidOpenTextDocumentParams {
        text_document: TextDocumentItem {
            uri: slint_uri.clone(),
            language_id: "lipos".to_string(),
            version: 1,
            text: "component Bad { in-out property <int> n: 0; Text { text: \"\"; } }\n"
                .to_string(),
        },
    });
    let bad_diags = client.next_diagnostics_for(&slint_uri);
    assert!(!bad_diags.diagnostics.is_empty());

    let actions = client.request::<CodeActionRequest>(CodeActionParams {
        text_document: TextDocumentIdentifier {
            uri: slint_uri.clone(),
        },
        range: bad_diags.diagnostics[0].range,
        context: CodeActionContext {
            diagnostics: bad_diags.diagnostics,
            only: None,
            trigger_kind: None,
        },
        work_done_progress_params: Default::default(),
        partial_result_params: Default::default(),
    });
    let actions = actions.unwrap();
    assert!(
        actions.iter().any(|a| matches!(
            a,
            CodeActionOrCommand::CodeAction(ca) if ca.title.contains("pub")
        )),
        "expected `in-out` -> `pub` quick fix, got {actions:?}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn formats_valid_document_and_skips_broken_document() {
    let mut client = TestClient::start();
    let uri = Url::parse("file:///tmp/lipos-lsp-format.lipos").unwrap();
    let messy = "component Demo{pub property<int> n:0;Column{Text{text:\"\\{n}\";}}}\n";
    client.notify::<DidOpenTextDocument>(DidOpenTextDocumentParams {
        text_document: TextDocumentItem {
            uri: uri.clone(),
            language_id: "lipos".to_string(),
            version: 1,
            text: messy.to_string(),
        },
    });
    let _ = client.next_diagnostics_for(&uri);

    let edits = client.request::<Formatting>(lsp_types::DocumentFormattingParams {
        text_document: TextDocumentIdentifier { uri: uri.clone() },
        options: lsp_types::FormattingOptions::default(),
        work_done_progress_params: Default::default(),
    });
    let edits = edits.expect("valid buffer returns edits");
    assert_eq!(edits.len(), 1);
    assert!(edits[0].new_text.contains("pub property <int> n: 0;"));
    assert!(edits[0].new_text.contains("component Demo {\n"));

    // Formatting an already-canonical document returns an empty edit list.
    let clean_uri = Url::parse("file:///tmp/lipos-lsp-format-clean.lipos").unwrap();
    client.notify::<DidOpenTextDocument>(DidOpenTextDocumentParams {
        text_document: TextDocumentItem {
            uri: clean_uri.clone(),
            language_id: "lipos".to_string(),
            version: 1,
            text: edits[0].new_text.clone(),
        },
    });
    let _ = client.next_diagnostics_for(&clean_uri);
    let clean_edits = client.request::<Formatting>(lsp_types::DocumentFormattingParams {
        text_document: TextDocumentIdentifier { uri: clean_uri },
        options: lsp_types::FormattingOptions::default(),
        work_done_progress_params: Default::default(),
    });
    assert_eq!(clean_edits, Some(Vec::new()));

    // Broken syntax must be skipped (returning None) without corrupting the buffer.
    let broken_uri = Url::parse("file:///tmp/lipos-lsp-broken.lipos").unwrap();
    client.notify::<DidOpenTextDocument>(DidOpenTextDocumentParams {
        text_document: TextDocumentItem {
            uri: broken_uri.clone(),
            language_id: "lipos".to_string(),
            version: 1,
            text: "component Broken { Button { text: ".to_string(),
        },
    });
    let _ = client.next_diagnostics_for(&broken_uri);
    let broken_edits = client.request::<Formatting>(lsp_types::DocumentFormattingParams {
        text_document: TextDocumentIdentifier { uri: broken_uri },
        options: lsp_types::FormattingOptions::default(),
        work_done_progress_params: Default::default(),
    });
    assert!(
        broken_edits.is_none(),
        "broken document must not emit formatting edits"
    );
}

#[test]
fn rename_refuses_cleanly_after_syntax_error_instead_of_using_stale_offsets() {
    let mut client = TestClient::start();
    let uri = Url::parse("file:///tmp/lipos-lsp-stale-rename.lipos").unwrap();
    let valid_src = "\
component App {
    pub property <int> count: 0;
    Text { text: \"\\{count}\"; }
}
";
    client.notify::<DidOpenTextDocument>(DidOpenTextDocumentParams {
        text_document: TextDocumentItem {
            uri: uri.clone(),
            language_id: "lipos".to_string(),
            version: 1,
            text: valid_src.to_string(),
        },
    });
    let diags = client.next_diagnostics_for(&uri);
    assert!(diags.diagnostics.is_empty());

    // Insert lines at the top AND introduce a syntax error so byte offsets shift and
    // `current_analysis` fails while `last_valid_analysis` still holds the old spans.
    let broken_src = format!("\n\n// extra lines\n{valid_src}component Broken {{ Text {{ text: ");
    client.notify::<DidChangeTextDocument>(DidChangeTextDocumentParams {
        text_document: VersionedTextDocumentIdentifier {
            uri: uri.clone(),
            version: 2,
        },
        content_changes: vec![TextDocumentContentChangeEvent {
            range: None,
            range_length: None,
            text: broken_src,
        }],
    });
    let broken_diags = client.next_diagnostics_for(&uri);
    assert!(!broken_diags.diagnostics.is_empty());

    // Both `prepareRename` and `rename` must refuse cleanly instead of emitting stale edits.
    let prep = client.request::<PrepareRenameRequest>(TextDocumentPositionParams {
        text_document: TextDocumentIdentifier { uri: uri.clone() },
        position: Position::new(1, 24),
    });
    assert!(
        prep.is_none(),
        "prepareRename must return None on a broken buffer, got {prep:?}"
    );

    let rename_resp = client.request_raw::<Rename>(RenameParams {
        text_document_position: TextDocumentPositionParams {
            text_document: TextDocumentIdentifier { uri: uri.clone() },
            position: Position::new(1, 24),
        },
        new_name: "total".to_string(),
        work_done_progress_params: Default::default(),
    });
    assert!(
        rename_resp.error.is_some(),
        "rename must return an error on a broken buffer, got {rename_resp:?}"
    );
}

#[test]
fn rename_updates_closed_importer_on_disk_and_preserves_client_uri() {
    let dir = std::env::temp_dir().join(format!("lipos-lsp-closed-imp-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("ui/parts")).unwrap();
    std::fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname = \"closed-imp\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();

    let badge_path = dir.join("ui/parts/badge.lipos");
    let app_path = dir.join("ui/app.lipos");
    let badge_src =
        "component ToneBadge { pub property <string> label: \"ok\"; Text { text: label; } }\n";
    let app_src = "import { ToneBadge } from \"parts/badge.lipos\";\ncomponent App { ToneBadge { label: \"hi\"; } }\n";
    std::fs::write(&badge_path, badge_src).unwrap();
    std::fs::write(&app_path, app_src).unwrap();

    // Use a client URI with percent-encoded `-` (`%2D`) so it differs from `Url::from_file_path`
    // (mirroring VS Code's Windows `file:///c%3A/...` vs `file:///C:/...` mismatch).
    let canonical_badge_uri = Url::from_file_path(&badge_path).unwrap();
    let client_badge_uri = Url::parse(
        &canonical_badge_uri
            .as_str()
            .replace("closed-imp", "closed%2Dimp"),
    )
    .unwrap();
    assert_ne!(client_badge_uri, canonical_badge_uri);
    let app_uri = Url::from_file_path(&app_path).unwrap();

    let mut client = TestClient::start();
    // Open ONLY `badge.lipos` (leaving `app.lipos` closed on disk!).
    client.notify::<DidOpenTextDocument>(DidOpenTextDocumentParams {
        text_document: TextDocumentItem {
            uri: client_badge_uri.clone(),
            language_id: "lipos".to_string(),
            version: 1,
            text: badge_src.to_string(),
        },
    });
    let diags = client.next_diagnostics_for(&client_badge_uri);
    assert!(
        diags.diagnostics.is_empty(),
        "unexpected diags: {:?}",
        diags.diagnostics
    );

    // Rename `ToneBadge` -> `StatusBadge` from `badge.lipos`.
    let edit: Option<WorkspaceEdit> = client.request::<Rename>(RenameParams {
        text_document_position: TextDocumentPositionParams {
            text_document: TextDocumentIdentifier {
                uri: client_badge_uri.clone(),
            },
            position: Position::new(0, 12),
        },
        new_name: "StatusBadge".to_string(),
        work_done_progress_params: Default::default(),
    });
    let changes = edit.expect("workspace edit").changes.expect("changes map");
    assert!(
        changes.contains_key(&client_badge_uri),
        "expected edit under client's exact URI `{client_badge_uri}`, got keys: {:?}",
        changes.keys().collect::<Vec<_>>()
    );
    assert!(
        changes.contains_key(&app_uri),
        "expected closed importer `{app_uri}` to be updated by workspace rename, got keys: {:?}",
        changes.keys().collect::<Vec<_>>()
    );
    assert_eq!(changes[&app_uri].len(), 2);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn did_close_and_watched_files_invalidate_cross_file_diagnostics_and_import_completion() {
    let dir = std::env::temp_dir().join(format!("lipos-lsp-cache-inv-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("ui/parts")).unwrap();
    std::fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname = \"cache-inv\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();

    let badge_path = dir.join("ui/parts/badge.lipos");
    let app_path = dir.join("ui/app.lipos");
    let badge_src =
        "component ToneBadge { pub property <string> label: \"ok\"; Text { text: label; } }\n";
    let app_src = "import { ToneBadge } from \"./parts/badge.lipos\";\ncomponent App { ToneBadge { label: \"hi\"; } }\n";
    std::fs::write(&badge_path, badge_src).unwrap();
    std::fs::write(&app_path, app_src).unwrap();

    let badge_uri = Url::from_file_path(&badge_path).unwrap();
    let app_uri = Url::from_file_path(&app_path).unwrap();

    let mut client = TestClient::start();
    client.notify::<DidOpenTextDocument>(DidOpenTextDocumentParams {
        text_document: TextDocumentItem {
            uri: badge_uri.clone(),
            language_id: "lipos".to_string(),
            version: 1,
            text: badge_src.to_string(),
        },
    });
    let _ = client.next_diagnostics_for(&badge_uri);

    client.notify::<DidOpenTextDocument>(DidOpenTextDocumentParams {
        text_document: TextDocumentItem {
            uri: app_uri.clone(),
            language_id: "lipos".to_string(),
            version: 1,
            text: app_src.to_string(),
        },
    });
    let clean = client.next_diagnostics_for(&app_uri);
    assert!(clean.diagnostics.is_empty());

    // 1. Unsaved edit in `badge.lipos` renames `ToneBadge` -> breaks `app.lipos`.
    client.notify::<DidChangeTextDocument>(DidChangeTextDocumentParams {
        text_document: VersionedTextDocumentIdentifier {
            uri: badge_uri.clone(),
            version: 2,
        },
        content_changes: vec![TextDocumentContentChangeEvent {
            range: None,
            range_length: None,
            text: "component RenamedBadge { Text { text: \"x\"; } }\n".to_string(),
        }],
    });
    let broken_app = client.next_diagnostics_for(&app_uri);
    assert!(
        !broken_app.diagnostics.is_empty(),
        "expected broken import diagnostic in app.lipos"
    );

    // 2. Closing `badge.lipos` discards the unsaved overlay and clears `app.lipos` diagnostics.
    client.notify::<DidCloseTextDocument>(DidCloseTextDocumentParams {
        text_document: TextDocumentIdentifier {
            uri: badge_uri.clone(),
        },
    });
    let cleared_app = client.next_diagnostics_for(&app_uri);
    assert!(
        cleared_app.diagnostics.is_empty(),
        "expected stale diagnostics in app.lipos to clear after closing badge.lipos, got: {:?}",
        cleared_app.diagnostics
    );

    // 3. Modifying closed `badge.lipos` on disk + `didChangeWatchedFiles` refreshes `app.lipos`.
    std::fs::write(
        &badge_path,
        "component DiskRenamed { Text { text: \"x\"; } }\n",
    )
    .unwrap();
    client.notify::<DidChangeWatchedFiles>(DidChangeWatchedFilesParams {
        changes: vec![FileEvent {
            uri: badge_uri.clone(),
            typ: FileChangeType::CHANGED,
        }],
    });
    let disk_broken = client.next_diagnostics_for(&app_uri);
    assert!(
        !disk_broken.diagnostics.is_empty(),
        "expected didChangeWatchedFiles to re-analyze app.lipos against disk changes"
    );

    // Restore `badge.lipos` on disk and test import name completion on `import { | } from "./parts/badge.lipos";`.
    std::fs::write(&badge_path, badge_src).unwrap();
    client.notify::<DidChangeWatchedFiles>(DidChangeWatchedFilesParams {
        changes: vec![FileEvent {
            uri: badge_uri,
            typ: FileChangeType::CHANGED,
        }],
    });
    let restored = client.next_diagnostics_for(&app_uri);
    assert!(restored.diagnostics.is_empty());

    let incomplete_import =
        "import {  } from \"./parts/badge.lipos\";\ncomponent App { Text { text: \"hi\"; } }\n";
    client.notify::<DidChangeTextDocument>(DidChangeTextDocumentParams {
        text_document: VersionedTextDocumentIdentifier {
            uri: app_uri.clone(),
            version: 2,
        },
        content_changes: vec![TextDocumentContentChangeEvent {
            range: None,
            range_length: None,
            text: incomplete_import.to_string(),
        }],
    });
    let _ = client.next_diagnostics_for(&app_uri);

    let comp = client.request::<Completion>(CompletionParams {
        text_document_position: TextDocumentPositionParams {
            text_document: TextDocumentIdentifier { uri: app_uri },
            position: Position::new(0, 9),
        },
        work_done_progress_params: Default::default(),
        partial_result_params: Default::default(),
        context: None,
    });
    let Some(CompletionResponse::Array(items)) = comp else {
        panic!("expected completion items");
    };
    assert!(
        items.iter().any(|i| i.label == "ToneBadge"),
        "expected `ToneBadge` in `import {{ | }} from \"./parts/badge.lipos\";`, got: {:?}",
        items.iter().map(|i| &i.label).collect::<Vec<_>>()
    );

    let _ = std::fs::remove_dir_all(&dir);
}
