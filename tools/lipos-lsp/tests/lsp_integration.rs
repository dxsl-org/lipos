// SPDX-License-Identifier: MIT OR Apache-2.0
//! End-to-end in-process JSON-RPC integration tests for `lipos-lsp`.

use std::thread;

use lsp_server::{Connection, Message, Notification, Request, RequestId};
use lsp_types::notification::{
    DidChangeTextDocument, DidOpenTextDocument, Exit, Initialized, Notification as _,
    PublishDiagnostics,
};
use lsp_types::request::{
    CodeActionRequest, Completion, DocumentColor, DocumentSymbolRequest, GotoDefinition,
    HoverRequest, Initialize, Rename, SemanticTokensFullRequest, Shutdown,
};
use lsp_types::{
    CodeActionContext, CodeActionOrCommand, CodeActionParams, CompletionParams, CompletionResponse,
    DidChangeTextDocumentParams, DidOpenTextDocumentParams, DocumentColorParams,
    DocumentSymbolParams, DocumentSymbolResponse, GotoDefinitionParams, GotoDefinitionResponse,
    Hover, HoverParams, InitializeParams, InitializedParams, Position, PublishDiagnosticsParams,
    Range, RenameParams, SemanticTokensParams, SemanticTokensResult,
    TextDocumentContentChangeEvent, TextDocumentIdentifier, TextDocumentItem,
    TextDocumentPositionParams, Url, VersionedTextDocumentIdentifier, WorkspaceEdit,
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

    fn request<R: lsp_types::request::Request>(&mut self, params: R::Params) -> R::Result {
        let id = RequestId::from(self.next_id);
        self.next_id += 1;
        let req = Request::new(id.clone(), R::METHOD.to_string(), params);
        self.conn.sender.send(Message::Request(req)).unwrap();
        loop {
            match self.conn.receiver.recv().unwrap() {
                Message::Response(resp) if resp.id == id => {
                    assert!(resp.error.is_none(), "LSP error: {:?}", resp.error);
                    return serde_json::from_value(resp.result.unwrap()).unwrap();
                }
                Message::Notification(_) => continue,
                other => panic!("unexpected LSP message: {other:?}"),
            }
        }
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

    // Document symbols contain `App`.
    let syms = client.request::<DocumentSymbolRequest>(DocumentSymbolParams {
        text_document: TextDocumentIdentifier { uri: uri.clone() },
        work_done_progress_params: Default::default(),
        partial_result_params: Default::default(),
    });
    let Some(DocumentSymbolResponse::Nested(nested)) = syms else {
        panic!("expected nested document symbols");
    };
    assert_eq!(nested[0].name, "App");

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
