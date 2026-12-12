//! The LSP event loop: initialisation, request dispatch and notifications.

use std::collections::HashMap;

use anyhow::{Context as _, Result};
use chrono::{DateTime, Local, NaiveDateTime};
use lsp_server::{Connection, ErrorCode, Message, Notification, Request, Response};
use lsp_types::{
    CodeActionOptions, CodeActionOrCommand, CodeActionParams, CodeActionProviderCapability,
    DidChangeConfigurationParams, DidChangeTextDocumentParams, DidCloseTextDocumentParams,
    DidOpenTextDocumentParams, InitializeParams, InitializeResult, ServerCapabilities, ServerInfo,
    TextDocumentSyncCapability, TextDocumentSyncKind, Uri,
    notification::{
        DidChangeConfiguration, DidChangeTextDocument, DidCloseTextDocument, DidOpenTextDocument,
        Notification as _,
    },
    request::{CodeActionRequest, Request as _},
};
use serde_json::Value;

use crate::{
    actions::{self, ActionRequest, Environment, TextDocument},
    config::Settings,
    text,
};

/// Runs the server on `connection` until the client asks it to shut down.
///
/// # Errors
///
/// Fails if the initialisation handshake fails or the connection breaks.
pub fn run(connection: &Connection) -> Result<()> {
    let (id, params) = connection
        .initialize_start()
        .context("waiting for `initialize`")?;
    let params: InitializeParams =
        serde_json::from_value(params).context("parsing `initialize` params")?;
    let result = InitializeResult {
        capabilities: capabilities(),
        server_info: Some(ServerInfo {
            name: env!("CARGO_PKG_NAME").to_owned(),
            version: Some(env!("CARGO_PKG_VERSION").to_owned()),
        }),
    };
    connection
        .initialize_finish(id, serde_json::to_value(result)?)
        .context("completing initialisation")?;

    let mut server = Server::new(connection);
    server.apply_settings(params.initialization_options.unwrap_or_default());
    server.main_loop()
}

fn capabilities() -> ServerCapabilities {
    ServerCapabilities {
        text_document_sync: Some(TextDocumentSyncCapability::Kind(TextDocumentSyncKind::FULL)),
        code_action_provider: Some(CodeActionProviderCapability::Options(CodeActionOptions {
            code_action_kinds: Some(actions::kinds()),
            resolve_provider: Some(false),
            ..CodeActionOptions::default()
        })),
        ..ServerCapabilities::default()
    }
}

struct Server<'a> {
    connection: &'a Connection,
    /// Open documents, kept in full-text sync: headers only concern the top
    /// of small source files, so incremental sync would buy nothing.
    documents: HashMap<Uri, TextDocument>,
    settings: Settings,
}

impl<'a> Server<'a> {
    fn new(connection: &'a Connection) -> Self {
        Self {
            connection,
            documents: HashMap::new(),
            settings: Settings::default(),
        }
    }

    fn main_loop(&mut self) -> Result<()> {
        for message in &self.connection.receiver {
            match message {
                Message::Request(request) => {
                    if self.connection.handle_shutdown(&request)? {
                        return Ok(());
                    }
                    let response = self.handle_request(request);
                    self.connection.sender.send(response.into())?;
                }
                Message::Notification(notification) => self.handle_notification(notification),
                Message::Response(_) => {}
            }
        }
        Ok(())
    }

    fn handle_request(&self, request: Request) -> Response {
        match request.method.as_str() {
            CodeActionRequest::METHOD => {
                match serde_json::from_value::<CodeActionParams>(request.params) {
                    Ok(params) => Response::new_ok(request.id, self.code_actions(&params)),
                    Err(error) => Response::new_err(
                        request.id,
                        ErrorCode::InvalidParams as i32,
                        error.to_string(),
                    ),
                }
            }
            method => Response::new_err(
                request.id,
                ErrorCode::MethodNotFound as i32,
                format!("unsupported request `{method}`"),
            ),
        }
    }

    fn code_actions(&self, params: &CodeActionParams) -> Vec<CodeActionOrCommand> {
        let uri = &params.text_document.uri;
        let Some(document) = self.documents.get(uri) else {
            log(&format!(
                "code actions requested for unknown document {uri:?}"
            ));
            return Vec::new();
        };
        let author = self.settings.author(|name| std::env::var(name).ok());
        let environment = Environment {
            author: &author,
            now: Local::now().naive_local(),
            file_created: file_created(uri),
        };
        let request = ActionRequest {
            uri,
            document,
            range: params.range,
            only: params.context.only.as_deref(),
        };
        actions::code_action(&request, environment)
            .map(CodeActionOrCommand::CodeAction)
            .into_iter()
            .collect()
    }

    fn handle_notification(&mut self, notification: Notification) {
        let method = notification.method.clone();
        if let Err(error) = self.dispatch_notification(notification) {
            log(&format!("failed to handle `{method}`: {error:#}"));
        }
    }

    fn dispatch_notification(&mut self, notification: Notification) -> Result<()> {
        let Notification { method, params } = notification;
        match method.as_str() {
            DidOpenTextDocument::METHOD => {
                let params: DidOpenTextDocumentParams = serde_json::from_value(params)?;
                let document = params.text_document;
                self.documents.insert(
                    document.uri,
                    TextDocument {
                        language_id: document.language_id,
                        text: document.text,
                    },
                );
            }
            DidChangeTextDocument::METHOD => {
                let params: DidChangeTextDocumentParams = serde_json::from_value(params)?;
                // Full sync: the last change carries the whole text.
                if let Some(change) = params.content_changes.into_iter().last() {
                    let uri = params.text_document.uri;
                    match self.documents.get_mut(&uri) {
                        Some(document) => document.text = change.text,
                        None => log(&format!("change for unknown document {uri:?}")),
                    }
                }
            }
            DidCloseTextDocument::METHOD => {
                let params: DidCloseTextDocumentParams = serde_json::from_value(params)?;
                self.documents.remove(&params.text_document.uri);
            }
            DidChangeConfiguration::METHOD => {
                let params: DidChangeConfigurationParams = serde_json::from_value(params)?;
                self.apply_settings(params.settings);
            }
            _ => {}
        }
        Ok(())
    }

    fn apply_settings(&mut self, value: Value) {
        match Settings::from_value(value) {
            Ok(settings) => self.settings = settings,
            Err(error) => log(&format!("ignoring invalid settings: {error}")),
        }
    }
}

/// When the file behind `uri` was created on disk. `None` for unsaved
/// buffers, and on file systems that do not record creation times.
fn file_created(uri: &Uri) -> Option<NaiveDateTime> {
    let created = std::fs::metadata(text::file_path(uri)?)
        .ok()?
        .created()
        .ok()?;
    Some(DateTime::<Local>::from(created).naive_local())
}

/// Logs to stderr, which editors surface in their language server logs.
fn log(message: &str) {
    eprintln!("[header42-lsp] {message}");
}
