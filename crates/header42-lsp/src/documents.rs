//! In-memory mirror of the documents open in the editor.

use std::collections::HashMap;

use lsp_types::Uri;

/// An open document, as last synchronised by the editor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextDocument {
    /// LSP language identifier, e.g. `c` or `python`.
    pub language_id: String,
    /// Full text.
    pub text: String,
}

/// Documents open in the editor, keyed by URI.
///
/// The server uses full-text synchronisation: headers only concern the top of
/// small source files, so incremental sync would add complexity for nothing.
#[derive(Debug, Default)]
pub struct Documents {
    by_uri: HashMap<Uri, TextDocument>,
}

impl Documents {
    /// Tracks a newly opened document.
    pub fn open(&mut self, uri: Uri, language_id: String, text: String) {
        self.by_uri.insert(uri, TextDocument { language_id, text });
    }

    /// Replaces a document's text. Returns `false` if it is not open.
    pub fn replace_text(&mut self, uri: &Uri, text: String) -> bool {
        match self.by_uri.get_mut(uri) {
            Some(document) => {
                document.text = text;
                true
            }
            None => false,
        }
    }

    /// Stops tracking a document.
    pub fn close(&mut self, uri: &Uri) {
        self.by_uri.remove(uri);
    }

    /// Looks up an open document.
    #[must_use]
    pub fn get(&self, uri: &Uri) -> Option<&TextDocument> {
        self.by_uri.get(uri)
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use super::*;

    #[test]
    fn tracks_document_lifecycle() {
        let uri = Uri::from_str("file:///tmp/main.c").unwrap();
        let mut documents = Documents::default();

        documents.open(uri.clone(), "c".into(), "a".into());
        assert_eq!(documents.get(&uri).unwrap().text, "a");

        assert!(documents.replace_text(&uri, "b".into()));
        assert_eq!(documents.get(&uri).unwrap().text, "b");

        documents.close(&uri);
        assert!(documents.get(&uri).is_none());
        assert!(!documents.replace_text(&uri, "c".into()));
    }
}
