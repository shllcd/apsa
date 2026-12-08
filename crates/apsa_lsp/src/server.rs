use std::collections::HashMap;

use lsp_server::{Connection, ErrorCode, Message, Notification, Request, Response};
use lsp_types::{
    DiagnosticSeverity, DidChangeTextDocumentParams, DidCloseTextDocumentParams, DidOpenTextDocumentParams, InitializeResult,
    Position as LspPosition, PublishDiagnosticsParams, Range, SemanticToken, SemanticTokenType, SemanticTokens, SemanticTokensFullOptions,
    SemanticTokensLegend, SemanticTokensOptions, SemanticTokensParams, SemanticTokensResult, SemanticTokensServerCapabilities,
    ServerCapabilities, ServerInfo, TextDocumentSyncCapability, TextDocumentSyncKind, Uri, WorkDoneProgressOptions,
};

use crate::highlight::{HighlightKind, highlight};

#[derive(Debug, thiserror::Error)]
pub enum ServerError {
    #[error("lsp protocol error: {0}")]
    Protocol(#[from] lsp_server::ProtocolError),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("lsp client disconnected")]
    Disconnected,
}

pub fn serve() -> Result<(), ServerError> {
    let (connection, io_threads) = Connection::stdio();
    let (initialize_id, _params) = connection.initialize_start()?;
    let result = InitializeResult {
        capabilities: capabilities(),
        server_info: Some(ServerInfo { name: "apsa-lsp".to_owned(), version: Some(env!("CARGO_PKG_VERSION").to_owned()) }),
    };
    connection.initialize_finish(initialize_id, serde_json::to_value(result)?)?;

    let mut documents: HashMap<String, String> = HashMap::new();
    for message in &connection.receiver {
        match message {
            Message::Request(request) => {
                if connection.handle_shutdown(&request)? {
                    break;
                }
                handle_request(&connection, &documents, request)?;
            }
            Message::Notification(notification) => {
                if handle_notification(&connection, &mut documents, notification)? {
                    break;
                }
            }
            Message::Response(_) => {}
        }
    }

    drop(connection);
    io_threads.join()?;
    Ok(())
}

fn capabilities() -> ServerCapabilities {
    let token_types = HighlightKind::ALL.iter().map(|kind| semantic_token_type(*kind)).collect();
    let options = SemanticTokensOptions {
        work_done_progress_options: WorkDoneProgressOptions::default(),
        legend: SemanticTokensLegend { token_types, token_modifiers: Vec::new() },
        range: None,
        full: Some(SemanticTokensFullOptions::Bool(true)),
    };
    ServerCapabilities {
        text_document_sync: Some(TextDocumentSyncCapability::Kind(TextDocumentSyncKind::FULL)),
        semantic_tokens_provider: Some(SemanticTokensServerCapabilities::SemanticTokensOptions(options)),
        ..ServerCapabilities::default()
    }
}

fn handle_request(connection: &Connection, documents: &HashMap<String, String>, request: Request) -> Result<(), ServerError> {
    match request.method.as_str() {
        "textDocument/semanticTokens/full" => {
            let Request { id, params, .. } = request;
            match serde_json::from_value::<SemanticTokensParams>(params) {
                Ok(params) => {
                    let source = documents.get(params.text_document.uri.as_str()).map(String::as_str).unwrap_or_default();
                    let response =
                        Response::new_ok(id, SemanticTokensResult::Tokens(SemanticTokens { result_id: None, data: encode(source) }));
                    send(connection, response.into())
                }
                Err(error) => send(connection, Response::new_err(id, ErrorCode::InvalidParams as i32, error.to_string()).into()),
            }
        }
        _ => send(
            connection,
            Response::new_err(request.id, ErrorCode::MethodNotFound as i32, format!("unsupported method `{}`", request.method)).into(),
        ),
    }
}

fn handle_notification(
    connection: &Connection,
    documents: &mut HashMap<String, String>,
    notification: Notification,
) -> Result<bool, ServerError> {
    match notification.method.as_str() {
        "textDocument/didOpen" => {
            if let Ok(params) = serde_json::from_value::<DidOpenTextDocumentParams>(notification.params) {
                let uri = params.text_document.uri;
                let text = params.text_document.text;
                documents.insert(uri.as_str().to_owned(), text.clone());
                publish(connection, uri, &text)?;
            }
        }
        "textDocument/didChange" => {
            if let Ok(params) = serde_json::from_value::<DidChangeTextDocumentParams>(notification.params) {
                let uri = params.text_document.uri;
                if let Some(change) = params.content_changes.into_iter().last() {
                    documents.insert(uri.as_str().to_owned(), change.text.clone());
                    publish(connection, uri, &change.text)?;
                }
            }
        }
        "textDocument/didClose" => {
            if let Ok(params) = serde_json::from_value::<DidCloseTextDocumentParams>(notification.params) {
                let uri = params.text_document.uri;
                documents.remove(uri.as_str());
                let params = PublishDiagnosticsParams { uri, diagnostics: Vec::new(), version: None };
                send(connection, Notification::new("textDocument/publishDiagnostics".to_owned(), params).into())?;
            }
        }
        "exit" => return Ok(true),
        _ => {}
    }
    Ok(false)
}

fn publish(connection: &Connection, uri: Uri, source: &str) -> Result<(), ServerError> {
    let diagnostics = crate::diagnostics(source)
        .into_iter()
        .map(|diagnostic| lsp_types::Diagnostic {
            range: Range {
                start: LspPosition { line: diagnostic.line, character: diagnostic.column },
                end: LspPosition { line: diagnostic.line, character: diagnostic.column + diagnostic.length },
            },
            severity: Some(DiagnosticSeverity::ERROR),
            code: None,
            code_description: None,
            source: Some("apsa".to_owned()),
            message: diagnostic.message,
            related_information: None,
            tags: None,
            data: None,
        })
        .collect();
    let params = PublishDiagnosticsParams { uri, diagnostics, version: None };
    send(connection, Notification::new("textDocument/publishDiagnostics".to_owned(), params).into())
}

fn encode(source: &str) -> Vec<SemanticToken> {
    let mut previous_line = 0;
    let mut previous_column = 0;
    highlight(source)
        .into_iter()
        .map(|highlight| {
            let delta_line = highlight.line - previous_line;
            let delta_start = if delta_line == 0 { highlight.column - previous_column } else { highlight.column };
            previous_line = highlight.line;
            previous_column = highlight.column;
            SemanticToken {
                delta_line,
                delta_start,
                length: highlight.length,
                token_type: highlight.kind.legend_index(),
                token_modifiers_bitset: 0,
            }
        })
        .collect()
}

fn semantic_token_type(kind: HighlightKind) -> SemanticTokenType {
    match kind {
        HighlightKind::Namespace => SemanticTokenType::NAMESPACE,
        HighlightKind::Type => SemanticTokenType::TYPE,
        HighlightKind::EnumMember => SemanticTokenType::ENUM_MEMBER,
        HighlightKind::Keyword => SemanticTokenType::KEYWORD,
        HighlightKind::Comment => SemanticTokenType::COMMENT,
        HighlightKind::String => SemanticTokenType::STRING,
        HighlightKind::Number => SemanticTokenType::NUMBER,
        HighlightKind::Decorator => SemanticTokenType::DECORATOR,
        HighlightKind::Property => SemanticTokenType::PROPERTY,
        HighlightKind::Variable => SemanticTokenType::VARIABLE,
        HighlightKind::Function => SemanticTokenType::FUNCTION,
    }
}

fn send(connection: &Connection, message: Message) -> Result<(), ServerError> {
    connection.sender.send(message).map_err(|_| ServerError::Disconnected)
}
