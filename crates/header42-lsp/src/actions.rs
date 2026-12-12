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

use crate::text;

/// Inserts a header into a file that has none.
pub const INSERT: CodeActionKind = CodeActionKind::new("source.header42.insert");

/// Refreshes the header of a file; meant to run on save.
pub const UPDATE: CodeActionKind = CodeActionKind::new("source.header42.update");

/// Every kind of action the server may return.
#[must_use]
pub fn kinds() -> Vec<CodeActionKind> {
    vec![INSERT, UPDATE]
}

/// An open document, as last synchronised by the editor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextDocument {
    /// LSP language identifier, e.g. `c` or `python`.
    pub language_id: String,
    /// Full text.
    pub text: String,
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
    /// When the file was created on disk, if known. Used as the header's
    /// creation date when the file has none; ignored if later than `now`.
    pub file_created: Option<NaiveDateTime>,
}

/// Computes the action available for `request`, if any.
///
/// The action is returned if its kind equals, or is a sub-kind of, one of the
/// requested kinds; without a filter, only if the selection starts in the
/// header zone (see the [module documentation](self)).
#[must_use]
pub fn code_action(request: &ActionRequest, environment: Environment) -> Option<CodeAction> {
    let ActionRequest {
        uri,
        document,
        range,
        only,
    } = *request;
    let path = text::file_path(uri)?;
    let style = HeaderStyle::resolve(&document.language_id, &path)?;
    let parsed = Document::new(&document.text);

    let (kind, title) = if parsed.has_header() {
        (UPDATE, "Update 42 header")
    } else {
        (INSERT, "Insert 42 header")
    };
    let wanted = match only {
        Some(only) => is_requested(&kind, only),
        None => range.start.line <= header_zone_last_line(&document.text, &parsed),
    };
    if !wanted {
        return None;
    }

    let filename = path.file_name()?.to_string_lossy();
    let context = Context {
        style,
        filename: &filename,
        author: environment.author,
        now: environment.now,
        created: environment
            .file_created
            .filter(|created| *created <= environment.now)
            .unwrap_or(environment.now),
    };
    let edit = parsed.upsert_header(&context)?;
    Some(CodeAction {
        title: title.to_owned(),
        kind: Some(kind),
        edit: Some(workspace_edit(uri, &document.text, edit)),
        ..CodeAction::default()
    })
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
fn is_requested(kind: &CodeActionKind, only: &[CodeActionKind]) -> bool {
    let kind = kind.as_str();
    only.iter().any(|requested| {
        let requested = requested.as_str();
        kind.strip_prefix(requested)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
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
    use lsp_types::Position;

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

    fn time(hour: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 1, 27)
            .and_then(|date| date.and_hms_opt(hour, 0, 0))
            .unwrap()
    }

    fn at(author: &Author, hour: u32) -> Environment<'_> {
        Environment {
            author,
            now: time(hour),
            file_created: None,
        }
    }

    fn c_document(text: &str) -> TextDocument {
        TextDocument {
            language_id: "c".into(),
            text: text.into(),
        }
    }

    /// Requests the action with the cursor at the start of `line`.
    fn action(
        uri: &Uri,
        document: &TextDocument,
        line: u32,
        only: Option<&[CodeActionKind]>,
        environment: Environment,
    ) -> Option<CodeAction> {
        let cursor = Position::new(line, 0);
        let request = ActionRequest {
            uri,
            document,
            range: Range::new(cursor, cursor),
            only,
        };
        code_action(&request, environment)
    }

    fn edit(action: &CodeAction, uri: &Uri) -> lsp_types::TextEdit {
        let edits = &action.edit.as_ref().unwrap().changes.as_ref().unwrap()[uri];
        assert_eq!(edits.len(), 1);
        edits[0].clone()
    }

    fn apply(text: &str, action: &CodeAction) -> String {
        let edit = edit(action, &uri());
        assert_eq!(edit.range.start, Position::new(0, 0));
        let rest: String = text
            .split_inclusive('\n')
            .skip(edit.range.end.line as usize)
            .collect();
        format!("{}{rest}", edit.new_text)
    }

    #[test]
    fn offers_insert_for_files_without_header() {
        let author = author();
        let action = action(&uri(), &c_document("int x;\n"), 0, None, at(&author, 10)).unwrap();
        assert_eq!(action.kind, Some(INSERT));
        assert_eq!(action.title, "Insert 42 header");
        let text = apply("int x;\n", &action);
        assert!(text.contains("main.c"));
        assert!(text.ends_with(" */\n\nint x;\n"));
    }

    #[test]
    fn offers_update_for_outdated_headers_only() {
        let author = author();
        let original = "int x;\n";
        let insert = action(&uri(), &c_document(original), 0, None, at(&author, 10)).unwrap();
        let document = c_document(&apply(original, &insert));

        let same_time = action(&uri(), &document, 0, None, at(&author, 10));
        assert_eq!(same_time, None, "already up to date");

        let later = action(&uri(), &document, 0, None, at(&author, 11)).unwrap();
        assert_eq!(later.kind, Some(UPDATE));
        assert!(apply(&document.text, &later).contains("Updated: 2026/01/27 11:00:00"));
    }

    #[test]
    fn interactive_requests_are_limited_to_the_header_zone() {
        let author = author();
        let document = c_document("int x;\nint y;\n");
        assert_eq!(action(&uri(), &document, 1, None, at(&author, 10)), None);
        let insert = action(&uri(), &document, 0, None, at(&author, 10)).unwrap();

        let with_header = c_document(&apply(&document.text, &insert));
        let later = at(&author, 11);
        // Lines 0 to 11 are the header and its blank line; 12 is `int x;`.
        assert!(action(&uri(), &with_header, 11, None, later).is_some());
        assert_eq!(action(&uri(), &with_header, 12, None, later), None);

        let on_save = action(&uri(), &with_header, 12, Some(&[UPDATE]), later);
        assert!(on_save.is_some(), "save-time requests are not restricted");
    }

    #[test]
    fn insert_uses_the_file_creation_date_unless_it_is_in_the_future() {
        let author = author();
        let document = c_document("int x;\n");
        let created = |file_created| {
            let environment = Environment {
                file_created,
                ..at(&author, 12)
            };
            let action = action(&uri(), &document, 0, None, environment).unwrap();
            apply(&document.text, &action)
        };
        assert!(created(Some(time(9))).contains("Created: 2026/01/27 09:00:00"));
        assert!(created(Some(time(13))).contains("Created: 2026/01/27 12:00:00"));
        assert!(created(None).contains("Created: 2026/01/27 12:00:00"));
    }

    #[test]
    fn update_filter_never_inserts_headers() {
        let author = author();
        let document = c_document("int x;\n");
        let action = action(&uri(), &document, 0, Some(&[UPDATE]), at(&author, 10));
        assert_eq!(action, None);
    }

    #[test]
    fn kind_filter_is_hierarchical() {
        assert!(is_requested(&UPDATE, &[UPDATE]));
        assert!(is_requested(&UPDATE, &[CodeActionKind::SOURCE]));
        assert!(is_requested(
            &UPDATE,
            &[CodeActionKind::new("source.header42")]
        ));
        assert!(!is_requested(
            &UPDATE,
            &[CodeActionKind::new("source.header")]
        ));
        assert!(!is_requested(&UPDATE, &[CodeActionKind::QUICKFIX]));
        assert!(!is_requested(&UPDATE, &[]));
    }

    #[test]
    fn unsupported_languages_get_no_action() {
        let author = author();
        let document = TextDocument {
            language_id: "brainfuck".into(),
            text: String::new(),
        };
        let uri = Uri::from_str("file:///project/hello.bf").unwrap();
        assert_eq!(action(&uri, &document, 0, None, at(&author, 10)), None);
    }

    #[test]
    fn language_is_inferred_from_path_when_id_is_unknown() {
        let author = author();
        let document = TextDocument {
            language_id: "make".into(),
            text: String::new(),
        };
        let uri = Uri::from_str("file:///project/Makefile").unwrap();
        let action = action(&uri, &document, 0, None, at(&author, 10)).unwrap();
        assert!(edit(&action, &uri).new_text.starts_with("# ****"));
    }
}
