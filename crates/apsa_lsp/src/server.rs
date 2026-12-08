use std::collections::HashMap;

use lsp_server::{Connection, ErrorCode, Message, Notification, Request, Response};
use lsp_types::{
    CodeActionKind, CodeActionOptions, CodeActionParams, CodeActionProviderCapability, CodeActionResponse, DidChangeTextDocumentParams,
    DidCloseTextDocumentParams, DidOpenTextDocumentParams, InitializeResult, PublishDiagnosticsParams, SemanticToken,
    SemanticTokensFullOptions, SemanticTokensLegend, SemanticTokensOptions, SemanticTokensParams, SemanticTokensResult,
    SemanticTokensServerCapabilities, ServerCapabilities, ServerInfo, TextDocumentSyncCapability, TextDocumentSyncKind, Uri,
    WorkDoneProgressOptions,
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

#[derive(Clone, Debug)]
struct Document {
    text: String,
    version: Option<i32>,
}

pub fn serve() -> Result<(), ServerError> {
    let (connection, io_threads) = Connection::stdio();
    let (initialize_id, _params) = connection.initialize_start()?;
    let result = InitializeResult {
        capabilities: capabilities(),
        server_info: Some(ServerInfo { name: "apsa-lsp".to_owned(), version: Some(env!("CARGO_PKG_VERSION").to_owned()) }),
    };
    connection.initialize_finish(initialize_id, serde_json::to_value(result)?)?;

    let mut documents: HashMap<String, Document> = HashMap::new();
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
    let semantic_tokens = SemanticTokensOptions {
        work_done_progress_options: WorkDoneProgressOptions::default(),
        legend: SemanticTokensLegend { token_types, token_modifiers: Vec::new() },
        range: None,
        full: Some(SemanticTokensFullOptions::Bool(true)),
    };
    let code_actions = CodeActionOptions {
        code_action_kinds: Some(vec![CodeActionKind::QUICKFIX]),
        work_done_progress_options: WorkDoneProgressOptions::default(),
        resolve_provider: Some(false),
    };
    ServerCapabilities {
        text_document_sync: Some(TextDocumentSyncCapability::Kind(TextDocumentSyncKind::FULL)),
        semantic_tokens_provider: Some(SemanticTokensServerCapabilities::SemanticTokensOptions(semantic_tokens)),
        code_action_provider: Some(CodeActionProviderCapability::Options(code_actions)),
        ..ServerCapabilities::default()
    }
}

fn handle_request(connection: &Connection, documents: &HashMap<String, Document>, request: Request) -> Result<(), ServerError> {
    match request.method.as_str() {
        "textDocument/semanticTokens/full" => {
            let Request { id, params, .. } = request;
            match serde_json::from_value::<SemanticTokensParams>(params) {
                Ok(params) => {
                    let source = documents.get(params.text_document.uri.as_str()).map_or("", |document| document.text.as_str());
                    let response = Response::new_ok(
                        id,
                        SemanticTokensResult::Tokens(lsp_types::SemanticTokens { result_id: None, data: encode(source) }),
                    );
                    send(connection, response.into())
                }
                Err(error) => send(connection, Response::new_err(id, ErrorCode::InvalidParams as i32, error.to_string()).into()),
            }
        }
        "textDocument/codeAction" => {
            let Request { id, params, .. } = request;
            match serde_json::from_value::<CodeActionParams>(params) {
                Ok(params) => {
                    let source = documents.get(params.text_document.uri.as_str()).map_or("", |document| document.text.as_str());
                    let actions: CodeActionResponse = crate::diagnostic::actions(&params, source);
                    send(connection, Response::new_ok(id, actions).into())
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
    documents: &mut HashMap<String, Document>,
    notification: Notification,
) -> Result<bool, ServerError> {
    match notification.method.as_str() {
        "textDocument/didOpen" => {
            if let Ok(params) = serde_json::from_value::<DidOpenTextDocumentParams>(notification.params) {
                let uri = params.text_document.uri;
                let document = Document { text: params.text_document.text, version: Some(params.text_document.version) };
                publish(connection, uri.clone(), &document)?;
                documents.insert(uri.as_str().to_owned(), document);
            }
        }
        "textDocument/didChange" => {
            if let Ok(params) = serde_json::from_value::<DidChangeTextDocumentParams>(notification.params) {
                let uri = params.text_document.uri;
                if let Some(change) = params.content_changes.into_iter().last() {
                    let document = Document { text: change.text, version: Some(params.text_document.version) };
                    publish(connection, uri.clone(), &document)?;
                    documents.insert(uri.as_str().to_owned(), document);
                }
            }
        }
        "textDocument/didClose" => {
            if let Ok(params) = serde_json::from_value::<DidCloseTextDocumentParams>(notification.params) {
                documents.remove(params.text_document.uri.as_str());
                let params = PublishDiagnosticsParams { uri: params.text_document.uri, diagnostics: Vec::new(), version: None };
                send(connection, Notification::new("textDocument/publishDiagnostics".to_owned(), params).into())?;
            }
        }
        "exit" => return Ok(true),
        _ => {}
    }
    Ok(false)
}

fn publish(connection: &Connection, uri: Uri, document: &Document) -> Result<(), ServerError> {
    let diagnostics = crate::diagnostic::diagnostics(&document.text, uri.as_str());
    let params = PublishDiagnosticsParams { uri, diagnostics, version: document.version };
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

fn semantic_token_type(kind: HighlightKind) -> lsp_types::SemanticTokenType {
    match kind {
        HighlightKind::Namespace => lsp_types::SemanticTokenType::NAMESPACE,
        HighlightKind::Type => lsp_types::SemanticTokenType::TYPE,
        HighlightKind::EnumMember => lsp_types::SemanticTokenType::ENUM_MEMBER,
        HighlightKind::Keyword => lsp_types::SemanticTokenType::KEYWORD,
        HighlightKind::Comment => lsp_types::SemanticTokenType::COMMENT,
        HighlightKind::String => lsp_types::SemanticTokenType::STRING,
        HighlightKind::Number => lsp_types::SemanticTokenType::NUMBER,
        HighlightKind::Decorator => lsp_types::SemanticTokenType::DECORATOR,
        HighlightKind::Property => lsp_types::SemanticTokenType::PROPERTY,
        HighlightKind::Variable => lsp_types::SemanticTokenType::VARIABLE,
        HighlightKind::Function => lsp_types::SemanticTokenType::FUNCTION,
    }
}

fn send(connection: &Connection, message: Message) -> Result<(), ServerError> {
    connection.sender.send(message).map_err(|_| ServerError::Disconnected)
}
