//! End-to-end tests: drive the server over an in-memory connection the way an
//! editor would.

// `WorkspaceEdit::changes` is keyed by `Uri`, which lsp-types defines with
// interior mutability; its hash never changes in practice.
#![allow(clippy::mutable_key_type)]

use std::{str::FromStr, thread};

use lsp_server::{Connection, Message, Notification, Request, RequestId, Response};
use lsp_types::{
    CodeActionContext, CodeActionKind, CodeActionOrCommand, CodeActionParams,
    DidChangeConfigurationParams, DidOpenTextDocumentParams, InitializeParams, InitializeResult,
    PartialResultParams, Position, Range, TextDocumentIdentifier, TextDocumentItem, Uri,
    WorkDoneProgressParams,
    notification::{
        DidChangeConfiguration, DidOpenTextDocument, Exit, Initialized, Notification as _,
    },
    request::{CodeActionRequest, Initialize, Request as _, Shutdown},
};
use serde_json::{Value, json};

/// A client connected to a server running on a background thread.
struct Client {
    connection: Connection,
    server: Option<thread::JoinHandle<anyhow::Result<()>>>,
    next_id: i32,
}

impl Client {
    fn start(initialization_options: Value) -> (Self, InitializeResult) {
        let (server_side, connection) = Connection::memory();
        let server = thread::spawn(move || header42_lsp::run(&server_side));
        let mut client = Self {
            connection,
            server: Some(server),
            next_id: 0,
        };

        let params = InitializeParams {
            initialization_options: Some(initialization_options),
            ..InitializeParams::default()
        };
        let result = client.request(Initialize::METHOD, serde_json::to_value(params).unwrap());
        client.notify(Initialized::METHOD, json!({}));
        let result = serde_json::from_value(result.response_result.unwrap()).unwrap();
        (client, result)
    }

    fn request(&mut self, method: &str, params: Value) -> Response {
        self.next_id += 1;
        let id = RequestId::from(self.next_id);
        let request = Request::new(id.clone(), method.to_owned(), params);
        self.connection.sender.send(request.into()).unwrap();
        loop {
            match self.connection.receiver.recv().unwrap() {
                Message::Response(response) if response.id == id => return response,
                _ => {}
            }
        }
    }

    fn notify(&self, method: &str, params: Value) {
        let notification = Notification::new(method.to_owned(), params);
        self.connection.sender.send(notification.into()).unwrap();
    }

    fn open(&self, uri: &Uri, language_id: &str, text: &str) {
        let params = DidOpenTextDocumentParams {
            text_document: TextDocumentItem::new(uri.clone(), language_id.into(), 1, text.into()),
        };
        self.notify(
            DidOpenTextDocument::METHOD,
            serde_json::to_value(params).unwrap(),
        );
    }

    fn code_actions(
        &mut self,
        uri: &Uri,
        only: Option<Vec<CodeActionKind>>,
    ) -> Vec<CodeActionOrCommand> {
        let params = CodeActionParams {
            text_document: TextDocumentIdentifier::new(uri.clone()),
            range: Range::new(Position::new(0, 0), Position::new(0, 0)),
            context: CodeActionContext {
                only,
                ..CodeActionContext::default()
            },
            work_done_progress_params: WorkDoneProgressParams::default(),
            partial_result_params: PartialResultParams::default(),
        };
        let response = self.request(
            CodeActionRequest::METHOD,
            serde_json::to_value(params).unwrap(),
        );
        let result = response.response_result.expect("code actions succeed");
        serde_json::from_value(result).unwrap()
    }

    fn shutdown(mut self) {
        let response = self.request(Shutdown::METHOD, Value::Null);
        response.response_result.expect("shutdown succeeds");
        self.notify(Exit::METHOD, Value::Null);
        let server = self.server.take().unwrap();
        server.join().unwrap().unwrap();
    }
}

fn only_action(actions: Vec<CodeActionOrCommand>) -> lsp_types::CodeAction {
    let mut actions = actions.into_iter();
    let action = match actions.next() {
        Some(CodeActionOrCommand::CodeAction(action)) => action,
        other => panic!("expected one code action, got {other:?}"),
    };
    assert!(actions.next().is_none());
    action
}

fn new_text(action: &lsp_types::CodeAction, uri: &Uri) -> String {
    let changes = action.edit.as_ref().unwrap().changes.as_ref().unwrap();
    changes[uri][0].new_text.clone()
}

#[test]
fn advertises_header_code_action_kinds() {
    let (client, result) = Client::start(Value::Null);
    let provider = serde_json::to_value(result.capabilities.code_action_provider).unwrap();
    assert_eq!(
        provider["codeActionKinds"],
        json!(["source.header42.insert", "source.header42.update"])
    );
    assert_eq!(result.server_info.unwrap().name, "header42-lsp");
    client.shutdown();
}

#[test]
fn inserts_header_with_configured_identity() {
    let (mut client, _) = Client::start(json!({ "username": "jdoe", "email": "jdoe@42.fr" }));
    let uri = Uri::from_str("file:///project/src/ft_strlen.c").unwrap();
    client.open(&uri, "c", "int x;\n");

    let action = only_action(client.code_actions(&uri, None));
    assert_eq!(action.title, "Insert 42 header");
    let text = new_text(&action, &uri);
    assert!(text.contains("/*   ft_strlen.c "));
    assert!(text.contains("By: jdoe <jdoe@42.fr>"));
    client.shutdown();
}

#[test]
fn save_time_update_only_touches_existing_headers() {
    let (mut client, _) = Client::start(json!({ "header42": { "username": "jdoe" } }));
    let update_only = Some(vec![CodeActionKind::new("source.header42.update")]);

    let bare = Uri::from_str("file:///project/bare.py").unwrap();
    client.open(&bare, "python", "print(42)\n");
    assert_eq!(client.code_actions(&bare, update_only.clone()), []);

    let stale_header = "\
#!/usr/bin/env python3

# ########################################################################### #
#   shebang: 1                                                                #
#                                                          :::      ::::::::  #
#   old.py                                               :+:      :+:    :+:  #
#                                                      +:+ +:+         +:+    #
#   By: someone <someone@student.42.fr>              +#+  +:+       +#+       #
#                                                  +#+#+#+#+#+   +#+          #
#   Created: 2020/01/01 00:00:00 by someone             #+#    #+#            #
#   Updated: 2020/01/01 00:00:00 by someone            ###   ########.fr      #
#                                                                             #
# ########################################################################### #

print(42)
";
    let stale = Uri::from_str("file:///project/stale.py").unwrap();
    client.open(&stale, "python", stale_header);
    let action = only_action(client.code_actions(&stale, update_only));
    assert_eq!(
        action.kind,
        Some(CodeActionKind::new("source.header42.update"))
    );

    let edit = &action.edit.as_ref().unwrap().changes.as_ref().unwrap()[&stale][0];
    assert_eq!(edit.range.start, Position::new(0, 0));
    assert_eq!(edit.range.end, Position::new(14, 0), "print(42) is kept");
    assert!(edit.new_text.contains("#   stale.py "));
    assert!(
        edit.new_text
            .contains("Created: 2020/01/01 00:00:00 by someone")
    );
    assert!(edit.new_text.contains("By: jdoe <jdoe@student.42.fr>"));
    client.shutdown();
}

#[test]
fn configuration_changes_apply_to_later_actions() {
    let (mut client, _) = Client::start(Value::Null);
    let settings = DidChangeConfigurationParams {
        settings: json!({ "username": "updated", "email": "updated@42.fr" }),
    };
    client.notify(
        DidChangeConfiguration::METHOD,
        serde_json::to_value(settings).unwrap(),
    );

    let uri = Uri::from_str("file:///project/Makefile").unwrap();
    client.open(&uri, "makefile", "all:\n");
    let text = new_text(&only_action(client.code_actions(&uri, None)), &uri);
    assert!(text.starts_with("# ****"));
    assert!(text.contains("By: updated <updated@42.fr>"));
    client.shutdown();
}

#[test]
fn unknown_documents_and_requests_are_handled_gracefully() {
    let (mut client, _) = Client::start(Value::Null);
    let uri = Uri::from_str("file:///project/never-opened.c").unwrap();
    assert_eq!(client.code_actions(&uri, None), []);

    let response = client.request("textDocument/hover", json!({}));
    assert!(response.response_result.is_err());
    client.shutdown();
}
