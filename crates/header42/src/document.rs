//! Planning of the text edits that insert or refresh a document's header.
//!
//! A document starts with an optional *preamble*:
//!
//! ```text
//! #!/usr/bin/env python3      <- optional shebang
//!                             <- optional blank line
//! # ####### … ####### #       <- optional header (11 lines)
//!                             <- optional blank line
//! ```
//!
//! Inserting or refreshing a header replaces the whole preamble with its
//! normalised form: shebang (if any), blank line, header, blank line. Text
//! after the preamble is never touched.

use std::ops::Range;

use chrono::NaiveDateTime;

use crate::{
    header::{ExistingHeader, Header, ShebangToggle, Signature},
    style::HeaderStyle,
    template::HEIGHT,
};

/// Shebang added above Python headers whose toggle is on.
pub const PYTHON_SHEBANG: &str = "#!/usr/bin/env python3";

/// The person editing the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Author {
    /// 42 login, e.g. `jdoe`.
    pub login: String,
    /// E-mail address, e.g. `jdoe@student.42.fr`.
    pub email: String,
}

/// What is needed to (re)generate a header.
#[derive(Debug, Clone, Copy)]
pub struct Context<'a> {
    /// Style for the document's language.
    pub style: HeaderStyle,
    /// Base name of the file.
    pub filename: &'a str,
    /// The person editing the file.
    pub author: &'a Author,
    /// Local date and time to stamp.
    pub now: NaiveDateTime,
    /// Creation date to write when the document has no readable one yet,
    /// e.g. when the file was created on disk.
    pub created: NaiveDateTime,
}

/// Replace the bytes in `range` with `new_text`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextEdit {
    /// Byte range of the original text to replace.
    pub range: Range<usize>,
    /// Replacement text.
    pub new_text: String,
}

/// The beginning of a document, analysed for an existing header.
#[derive(Debug, Clone)]
pub struct Document<'a> {
    text: &'a str,
    line_ending: &'static str,
    shebang: Option<&'a str>,
    header: Option<ExistingHeader>,
    /// Byte offset where the preamble (shebang, header and the blank lines
    /// around them) ends.
    preamble_end: usize,
}

impl<'a> Document<'a> {
    /// Analyses `text`.
    #[must_use]
    pub fn new(text: &'a str) -> Self {
        // Shebang, blank line, header and blank line: nothing further matters.
        let lines: Vec<Line> = lines(text).take(HEIGHT + 3).collect();
        let is_blank = |index: usize| lines.get(index).is_some_and(|line| line.content.is_empty());
        let mut cursor = 0;

        let shebang = lines
            .first()
            .map(|line| line.content)
            .filter(|content| content.starts_with("#!"));
        if shebang.is_some() {
            cursor += if is_blank(1) { 2 } else { 1 };
        }

        let header = lines.get(cursor..cursor + HEIGHT).and_then(|candidate| {
            let contents: Vec<&str> = candidate.iter().map(|line| line.content).collect();
            ExistingHeader::parse(&contents)
        });
        if header.is_some() {
            cursor += HEIGHT;
            if is_blank(cursor) {
                cursor += 1;
            }
        }

        Self {
            text,
            line_ending: if text.contains("\r\n") { "\r\n" } else { "\n" },
            shebang,
            header,
            preamble_end: cursor.checked_sub(1).map_or(0, |last| lines[last].end),
        }
    }

    /// Whether the document starts with a header (after an optional shebang).
    #[must_use]
    pub fn has_header(&self) -> bool {
        self.header.is_some()
    }

    /// Byte range of the preamble: the shebang, the header and the blank
    /// lines around them. Empty if the document has neither shebang nor
    /// header.
    #[must_use]
    pub fn preamble(&self) -> Range<usize> {
        0..self.preamble_end
    }

    /// Inserts a header, or refreshes the existing one.
    ///
    /// Returns `None` if the document would not change.
    #[must_use]
    pub fn upsert_header(&self, context: &Context) -> Option<TextEdit> {
        let header = self.next_header(context);
        let shebang = match context.style {
            HeaderStyle::Python => match header.shebang {
                ShebangToggle::On => Some(self.shebang.unwrap_or(PYTHON_SHEBANG)),
                ShebangToggle::Off => None,
            },
            HeaderStyle::Framed(_) => self.shebang,
        };

        let mut new_text = String::new();
        let mut push_line = |line: &str| {
            new_text.push_str(line);
            new_text.push_str(self.line_ending);
        };
        if let Some(shebang) = shebang {
            push_line(shebang);
            push_line("");
        }
        for line in header.render(context.style) {
            push_line(&line);
        }
        push_line("");

        let range = 0..self.preamble_end;
        (self.text[range.clone()] != new_text).then_some(TextEdit { range, new_text })
    }

    /// The header to write: the existing creation signature and shebang
    /// toggle are kept, everything else describes the current edit.
    fn next_header(&self, context: &Context) -> Header {
        let existing = self.header.as_ref();
        Header {
            filename: context.filename.to_owned(),
            author: format!("{} <{}>", context.author.login, context.author.email),
            created: Signature {
                login: existing
                    .and_then(|header| header.created_by.clone())
                    .unwrap_or_else(|| context.author.login.clone()),
                at: existing
                    .and_then(|header| header.created_at)
                    .unwrap_or(context.created),
            },
            updated: Signature {
                login: context.author.login.clone(),
                at: context.now,
            },
            shebang: existing.map(|header| header.shebang).unwrap_or_default(),
        }
    }
}

/// A line of text, without its terminator.
#[derive(Debug, Clone, Copy)]
struct Line<'a> {
    content: &'a str,
    /// Byte offset just past the line's terminator.
    end: usize,
}

/// Splits `text` into lines terminated by `\n` or `\r\n`.
fn lines(text: &str) -> impl Iterator<Item = Line<'_>> {
    text.split_inclusive('\n').scan(0, |end, raw| {
        *end += raw.len();
        let content = raw.strip_suffix('\n').unwrap_or(raw);
        Some(Line {
            content: content.strip_suffix('\r').unwrap_or(content),
            end: *end,
        })
    })
}

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;

    use super::*;
    use crate::style::Delimiters;

    const C: HeaderStyle = HeaderStyle::Framed(Delimiters::SLASHES);
    const SHELL: HeaderStyle = HeaderStyle::Framed(Delimiters::HASHES);

    fn at(hour: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 1, 27)
            .and_then(|date| date.and_hms_opt(hour, 0, 0))
            .unwrap()
    }

    fn author(login: &str) -> Author {
        Author {
            login: login.into(),
            email: format!("{login}@student.42.fr"),
        }
    }

    fn apply(text: &str, edit: Option<TextEdit>) -> String {
        let mut text = text.to_owned();
        if let Some(edit) = edit {
            text.replace_range(edit.range, &edit.new_text);
        }
        text
    }

    /// Inserts or refreshes the header as `login` at `hour` o'clock.
    fn upsert(text: &str, style: HeaderStyle, login: &str, hour: u32) -> String {
        let author = author(login);
        let context = Context {
            style,
            filename: "main.c",
            author: &author,
            now: at(hour),
            created: at(hour),
        };
        apply(text, Document::new(text).upsert_header(&context))
    }

    /// Refreshes an existing header, as done on save.
    fn update(text: &str, style: HeaderStyle, login: &str, hour: u32) -> String {
        assert!(Document::new(text).has_header(), "{text}");
        upsert(text, style, login, hour)
    }

    fn lines(text: &str) -> Vec<&str> {
        text.split('\n').collect()
    }

    #[test]
    fn inserts_header_followed_by_blank_line() {
        let text = upsert("int main(void);\n", C, "alice", 10);
        let lines = lines(&text);
        assert_eq!(lines.len(), HEIGHT + 3);
        assert!(lines[0].starts_with("/* ****"));
        assert!(lines[7].contains("Created: 2026/01/27 10:00:00 by alice"));
        assert_eq!(lines[HEIGHT], "");
        assert_eq!(lines[HEIGHT + 1], "int main(void);");
    }

    #[test]
    fn inserts_into_empty_document() {
        let text = upsert("", C, "alice", 10);
        assert!(text.ends_with(" */\n\n"));
        assert_eq!(lines(&text).len(), HEIGHT + 2);
    }

    #[test]
    fn refresh_keeps_creation_and_updates_author() {
        let original = upsert("int x;\n", C, "alice", 10);
        let text = upsert(&original, C, "bob", 12);
        let lines = lines(&text);
        assert!(lines[5].contains("By: bob <bob@student.42.fr>"));
        assert!(lines[7].contains("Created: 2026/01/27 10:00:00 by alice"));
        assert!(lines[8].contains("Updated: 2026/01/27 12:00:00 by bob"));
        assert_eq!(lines[HEIGHT + 1], "int x;");
        assert_eq!(lines.len(), HEIGHT + 3, "no header duplication");
    }

    #[test]
    fn insert_stamps_the_given_creation_date_but_refresh_keeps_the_header_s() {
        let author = author("alice");
        let context = |created| Context {
            style: C,
            filename: "main.c",
            author: &author,
            now: at(12),
            created,
        };
        let text = apply(
            "int x;\n",
            Document::new("int x;\n").upsert_header(&context(at(9))),
        );
        assert!(text.contains("Created: 2026/01/27 09:00:00 by alice"));
        assert!(text.contains("Updated: 2026/01/27 12:00:00 by alice"));

        let refreshed = apply(&text, Document::new(&text).upsert_header(&context(at(11))));
        assert!(refreshed.contains("Created: 2026/01/27 09:00:00 by alice"));
    }

    #[test]
    fn plain_code_has_no_header() {
        assert!(!Document::new("int x;\n").has_header());
    }

    #[test]
    fn up_to_date_header_yields_no_edit() {
        let text = upsert("int x;\n", C, "alice", 10);
        let author = author("alice");
        let context = Context {
            style: C,
            filename: "main.c",
            author: &author,
            now: at(10),
            created: at(10),
        };
        assert_eq!(Document::new(&text).upsert_header(&context), None);
    }

    #[test]
    fn update_never_eats_code_when_blank_line_is_missing() {
        let with_header = upsert("int x;\n", C, "alice", 10);
        let squashed = with_header.replacen(" */\n\nint x;", " */\nint x;", 1);
        let text = update(&squashed, C, "bob", 12);
        assert!(text.ends_with(" */\n\nint x;\n"), "{text}");
    }

    #[test]
    fn header_without_trailing_newline_is_refreshed() {
        let with_header = upsert("", C, "alice", 10);
        let bare = with_header.trim_end_matches('\n');
        let text = update(bare, C, "bob", 12);
        assert!(text.contains("Updated: 2026/01/27 12:00:00 by bob"));
        assert_eq!(lines(&text).len(), HEIGHT + 2);
    }

    #[test]
    fn python_insert_adds_shebang_and_blank_line() {
        let text = upsert("print(42)\n", HeaderStyle::Python, "alice", 10);
        let lines = lines(&text);
        assert_eq!(lines[0], PYTHON_SHEBANG);
        assert_eq!(lines[1], "");
        assert!(lines[2].starts_with("# ####"));
        assert!(lines[3].contains("shebang: 1"));
        assert_eq!(lines[HEIGHT + 3], "print(42)");
    }

    #[test]
    fn python_insert_keeps_existing_shebang_without_duplicating_it() {
        let text = upsert(
            "#!/usr/bin/python3\nprint(42)\n",
            HeaderStyle::Python,
            "alice",
            10,
        );
        assert_eq!(text.matches("#!").count(), 1);
        assert!(text.starts_with("#!/usr/bin/python3\n\n# ####"));
        assert!(text.ends_with("#\n\nprint(42)\n"));
    }

    #[test]
    fn python_shebang_off_removes_shebang_on_save() {
        let original = upsert("print(42)\n", HeaderStyle::Python, "alice", 10);
        let toggled = original.replacen("shebang: 1", "shebang: 0", 1);
        let text = update(&toggled, HeaderStyle::Python, "bob", 12);
        assert!(text.starts_with("# ####"), "{text}");
        assert!(text.contains("shebang: 0"));
        assert!(!text.contains("#!"));
        assert!(text.ends_with("#\n\nprint(42)\n"));

        let toggled_back = text.replacen("shebang: 0", "shebang: 1", 1);
        let text = update(&toggled_back, HeaderStyle::Python, "bob", 13);
        assert!(text.starts_with(&format!("{PYTHON_SHEBANG}\n\n# ####")));
    }

    #[test]
    fn python_files_with_legacy_framed_header_are_migrated() {
        let legacy = upsert("print(42)\n", SHELL, "alice", 10);
        let text = update(&legacy, HeaderStyle::Python, "bob", 12);
        assert!(text.starts_with(&format!("{PYTHON_SHEBANG}\n\n# ####")));
        assert!(text.contains("Created: 2026/01/27 10:00:00 by alice"));
        assert_eq!(text.matches("# ####").count(), 2, "only the new borders");
    }

    #[test]
    fn non_python_shebang_is_preserved_above_header() {
        let text = upsert("#!/bin/sh\necho hi\n", SHELL, "alice", 10);
        assert!(text.starts_with("#!/bin/sh\n\n# ****"));
        assert!(text.ends_with("#\n\necho hi\n"));
        let refreshed = update(&text, SHELL, "bob", 12);
        assert!(refreshed.starts_with("#!/bin/sh\n\n# ****"));
        assert_eq!(refreshed.matches("#!").count(), 1);
    }

    #[test]
    fn crlf_documents_keep_crlf() {
        let text = upsert("int x;\r\n", C, "alice", 10);
        assert_eq!(text.matches('\n').count(), text.matches("\r\n").count());
        let refreshed = update(&text, C, "bob", 12);
        assert!(refreshed.contains("by bob"));
        assert!(refreshed.ends_with(" */\r\n\r\nint x;\r\n"));
    }

    #[test]
    fn preamble_spans_shebang_header_and_blank_lines() {
        assert_eq!(Document::new("int x;\n").preamble(), 0..0);
        assert_eq!(Document::new("#!/bin/sh\n\necho\n").preamble(), 0..11);

        let text = upsert("#!/bin/sh\necho\n", SHELL, "alice", 10);
        let preamble = Document::new(&text).preamble();
        assert_eq!(&text[preamble.end..], "echo\n");
    }

    #[test]
    fn header_is_only_recognised_at_the_top() {
        let header = upsert("", C, "alice", 10);
        let text = format!("int x;\n{header}");
        assert!(!Document::new(&text).has_header());
    }

    #[test]
    fn edit_range_never_exceeds_the_preamble() {
        let original = upsert("int x;\nint y;\n", C, "alice", 10);
        let author = author("bob");
        let context = Context {
            style: C,
            filename: "main.c",
            author: &author,
            now: at(12),
            created: at(12),
        };
        let edit = Document::new(&original).upsert_header(&context).unwrap();
        assert_eq!(&original[edit.range.end..], "int x;\nint y;\n");
    }
}
