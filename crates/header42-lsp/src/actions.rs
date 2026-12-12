//! The code actions offered by the server.
//!
//! | Kind                      | Offered when              | Typical trigger        |
//! |---------------------------|---------------------------|------------------------|
//! | `source.header42.insert`  | the file has no header    | code actions menu      |
//! | `source.header42.update`  | the header is out of date | format on save, menu   |
//!
//! Editors request code actions on every cursor move to decide whether to
//! show a lightbulb. Since "update" is nearly always available (time passes)
//! and "insert" is available in every file without a header, interactive
//! requests (those without a kind filter) only get actions while the cursor
//! is in the header zone at the top of the file. Requests that ask for our
//! kinds explicitly, such as format on save, are not restricted.

use std::collections::HashMap;

use chrono::NaiveDateTime;
use header42::{Author, Context, Document, HeaderStyle, TextEdit};
use lsp_types::{CodeAction, CodeActionKind, Range, Uri, WorkspaceEdit};

use crate::{documents::TextDocument, text};

/// Inserts a header into a file that has none.
pub const INSERT: CodeActionKind = CodeActionKind::new("source.header42.insert");

/// Refreshes the header of a file; meant to run on save.
pub const UPDATE: CodeActionKind = CodeActionKind::new("source.header42.update");

/// Every kind of action the server may return.
#[must_use]
pub fn kinds() -> Vec<CodeActionKind> {
    vec![INSERT, UPDATE]
}

/// A `textDocument/codeAction` request, resolved against an open document.
#[derive(Debug, Clone, Copy)]
pub struct ActionRequest<'a> {
    /// The document's URI.
    pub uri: &'a Uri,
    /// The document's current content.
    pub document: &'a TextDocument,
    /// The selection the actions are requested for.
    pub range: Range,
    /// The request's kind filter, if any.
    pub only: Option<&'a [CodeActionKind]>,
}

/// Inputs to [`code_actions`] that do not come from the request itself.
#[derive(Debug, Clone, Copy)]
pub struct Environment<'a> {
    /// The person editing the file.
    pub author: &'a Author,
    /// Local date and time to stamp.
    pub now: NaiveDateTime,
}

/// Computes the actions available for `request`.
///
/// An action is returned if its kind equals, or is a sub-kind of, one of the
/// requested kinds; without a filter, only if the selection starts in the
/// header zone (see the [module documentation](self)).
#[must_use]
pub fn code_actions(request: &ActionRequest, environment: Environment) -> Vec<CodeAction> {
    let ActionRequest {
        uri,
        document,
        range,
        only,
    } = *request;
    let path = text::file_path(uri).unwrap_or_default();
    let Some(style) = HeaderStyle::resolve(&document.language_id, &path) else {
        return Vec::new();
    };

    let parsed = Document::new(&document.text);
    if only.is_none() && range.start.line > header_zone_last_line(&document.text, &parsed) {
        return Vec::new();
    }

    let filename = text::file_name(uri).unwrap_or_default();
    let context = Context {
        style,
        filename: &filename,
        author: environment.author,
        now: environment.now,
    };
    let (kind, title, edit) = if parsed.header().is_some() {
        (UPDATE, "Update 42 header", parsed.upsert_header(&context))
    } else {
        (INSERT, "Insert 42 header", parsed.upsert_header(&context))
    };

    if !is_requested(&kind, only) {
        return Vec::new();
    }
    edit.map(|edit| CodeAction {
        title: title.to_owned(),
        kind: Some(kind),
        edit: Some(workspace_edit(uri, &document.text, edit)),
        ..CodeAction::default()
    })
    .into_iter()
    .collect()
}

/// Last line of the shebang and header block, or `0` if there is none.
fn header_zone_last_line(text: &str, document: &Document) -> u32 {
    let preamble = document.preamble();
    if preamble.is_empty() {
        0
    } else {
        text::position_at(text, preamble.end - 1).line
    }
}

/// Whether `kind` passes the request's `only` filter, using LSP's
/// hierarchical matching (`source` selects `source.header42.update`).
fn is_requested(kind: &CodeActionKind, only: Option<&[CodeActionKind]>) -> bool {
    let Some(only) = only else {
        return true;
    };
    let kind = kind.as_str();
    only.iter().any(|requested| {
        let requested = requested.as_str();
        kind == requested
            || kind
                .strip_prefix(requested)
                .is_some_and(|rest| rest.starts_with('.'))
    })
}

fn workspace_edit(uri: &Uri, text: &str, edit: TextEdit) -> WorkspaceEdit {
    let range = Range::new(
        text::position_at(text, edit.range.start),
        text::position_at(text, edit.range.end),
    );
    let edits = vec![lsp_types::TextEdit::new(range, edit.new_text)];
    WorkspaceEdit::new(HashMap::from([(uri.clone(), edits)]))
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use chrono::NaiveDate;

    use super::*;

    fn uri() -> Uri {
        Uri::from_str("file:///project/main.c").unwrap()
    }

    fn author() -> Author {
        Author {
            login: "alice".into(),
            email: "alice@student.42.fr".into(),
        }
    }

    fn environment(author: &Author, hour: u32) -> Environment<'_> {
        Environment {
            author,
            now: NaiveDate::from_ymd_opt(2026, 1, 27)
                .and_then(|date| date.and_hms_opt(hour, 0, 0))
                .unwrap(),
        }
    }

    fn actions(
        uri: &Uri,
        document: &TextDocument,
        line: u32,
        only: Option<&[CodeActionKind]>,
        environment: Environment,
    ) -> Vec<CodeAction> {
        let cursor = lsp_types::Position::new(line, 0);
        let request = ActionRequest {
            uri,
            document,
            range: Range::new(cursor, cursor),
            only,
        };
        code_actions(&request, environment)
    }

    fn c_document(text: &str) -> TextDocument {
        TextDocument {
            language_id: "c".into(),
            text: text.into(),
        }
    }

    fn apply(text: &str, action: &CodeAction) -> String {
        let edits = &action.edit.as_ref().unwrap().changes.as_ref().unwrap()[&uri()];
        assert_eq!(edits.len(), 1);
        let edit = &edits[0];
        assert_eq!(edit.range.start, lsp_types::Position::new(0, 0));
        let end_line = edit.range.end.line as usize;
        let rest: String = text.split_inclusive('\n').skip(end_line).collect();
        format!("{}{rest}", edit.new_text)
    }

    #[test]
    fn offers_insert_for_files_without_header() {
        let author = author();
        let actions = actions(
            &uri(),
            &c_document("int x;\n"),
            0,
            None,
            environment(&author, 10),
        );
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].kind, Some(INSERT));
        assert_eq!(actions[0].title, "Insert 42 header");
        let text = apply("int x;\n", &actions[0]);
        assert!(text.contains("main.c"));
        assert!(text.ends_with(" */\n\nint x;\n"));
    }

    #[test]
    fn offers_update_for_outdated_headers_only() {
        let author = author();
        let original = "int x;\n";
        let insert = &actions(
            &uri(),
            &c_document(original),
            0,
            None,
            environment(&author, 10),
        )[0];
        let with_header = apply(original, insert);

        let document = c_document(&with_header);
        let same_time = actions(&uri(), &document, 0, None, environment(&author, 10));
        assert_eq!(same_time, [], "already up to date");

        let later = actions(&uri(), &document, 0, None, environment(&author, 11));
        assert_eq!(later[0].kind, Some(UPDATE));
        assert!(apply(&with_header, &later[0]).contains("Updated: 2026/01/27 11:00:00"));
    }

    #[test]
    fn interactive_requests_are_limited_to_the_header_zone() {
        let author = author();
        let document = c_document("int x;\nint y;\n");
        assert_eq!(
            actions(&uri(), &document, 1, None, environment(&author, 10)),
            []
        );
        let insert = &actions(&uri(), &document, 0, None, environment(&author, 10))[0];

        let with_header = c_document(&apply(&document.text, insert));
        let later = environment(&author, 11);
        // Lines 0 to 11 are the header and its blank line; 12 is `int x;`.
        assert_eq!(actions(&uri(), &with_header, 11, None, later).len(), 1);
        assert_eq!(actions(&uri(), &with_header, 12, None, later), []);

        let only = [UPDATE];
        let on_save = actions(&uri(), &with_header, 12, Some(&only), later);
        assert_eq!(on_save.len(), 1, "save-time requests are not restricted");
    }

    #[test]
    fn update_filter_never_inserts_headers() {
        let author = author();
        let only = [UPDATE];
        let actions = actions(
            &uri(),
            &c_document("int x;\n"),
            0,
            Some(&only),
            environment(&author, 10),
        );
        assert_eq!(actions, []);
    }

    #[test]
    fn kind_filter_is_hierarchical() {
        assert!(is_requested(&UPDATE, Some(&[CodeActionKind::SOURCE])));
        assert!(is_requested(
            &UPDATE,
            Some(&[CodeActionKind::new("source.header42")])
        ));
        assert!(!is_requested(
            &UPDATE,
            Some(&[CodeActionKind::new("source.header")])
        ));
        assert!(!is_requested(&UPDATE, Some(&[CodeActionKind::QUICKFIX])));
        assert!(!is_requested(&UPDATE, Some(&[])));
    }

    #[test]
    fn unsupported_languages_get_no_actions() {
        let author = author();
        let document = TextDocument {
            language_id: "brainfuck".into(),
            text: String::new(),
        };
        let uri = Uri::from_str("file:///project/hello.bf").unwrap();
        assert_eq!(
            actions(&uri, &document, 0, None, environment(&author, 10)),
            []
        );
    }

    #[test]
    fn language_is_inferred_from_path_when_id_is_unknown() {
        let author = author();
        let document = TextDocument {
            language_id: "make".into(),
            text: String::new(),
        };
        let uri = Uri::from_str("file:///project/Makefile").unwrap();
        let actions = actions(&uri, &document, 0, None, environment(&author, 10));
        let new_text =
            &actions[0].edit.as_ref().unwrap().changes.as_ref().unwrap()[&uri][0].new_text;
        assert!(new_text.starts_with("# ****"));
    }
}
