//! The header's data model, and its conversion to and from text.

use chrono::NaiveDateTime;

use crate::{
    style::HeaderStyle,
    template::{Field, HEIGHT, Template},
};

/// Format of the `Created:` and `Updated:` timestamps.
pub const TIMESTAMP_FORMAT: &str = "%Y/%m/%d %H:%M:%S";

/// Who did something to the file, and when.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signature {
    /// The user's login.
    pub login: String,
    /// Local date and time.
    pub at: NaiveDateTime,
}

/// The `shebang:` toggle carried by Python headers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ShebangToggle {
    /// `shebang: 1` — keep the file's shebang, or add one if missing.
    #[default]
    On,
    /// `shebang: 0` — remove the file's shebang.
    Off,
}

impl ShebangToggle {
    /// Parses the field's value. Anything but `0` means [`Self::On`], as in
    /// the original extension.
    #[must_use]
    pub fn parse(value: &str) -> Self {
        if value.trim() == "0" {
            Self::Off
        } else {
            Self::On
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::On => "1",
            Self::Off => "0",
        }
    }
}

/// Everything a header displays.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header {
    /// Base name of the file.
    pub filename: String,
    /// `login <email>` of the last author.
    pub author: String,
    /// Creation of the file.
    pub created: Signature,
    /// Last update of the file.
    pub updated: Signature,
    /// Shebang toggle; only rendered by [`HeaderStyle::Python`].
    pub shebang: ShebangToggle,
}

impl Header {
    /// Renders the header's lines, without line terminators.
    #[must_use]
    pub fn render(&self, style: HeaderStyle) -> [String; HEIGHT] {
        Template::new(style).render(|field| match field {
            Field::Filename => self.filename.clone(),
            Field::Author => self.author.clone(),
            Field::CreatedAt => self.created.at.format(TIMESTAMP_FORMAT).to_string(),
            Field::CreatedBy => self.created.login.clone(),
            Field::UpdatedAt => self.updated.at.format(TIMESTAMP_FORMAT).to_string(),
            Field::UpdatedBy => self.updated.login.clone(),
            Field::Shebang => self.shebang.as_str().to_owned(),
        })
    }
}

/// The parts of a header found in a document that survive a refresh.
///
/// Everything else (file name, author, update signature) is regenerated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExistingHeader {
    /// The style the header was written in, which may differ from the style
    /// of the document's language.
    pub style: HeaderStyle,
    /// Login of the creator; `None` if the field is blank.
    pub created_by: Option<String>,
    /// Creation timestamp; `None` if the field is blank or malformed.
    pub created_at: Option<NaiveDateTime>,
    /// The shebang toggle; headers without one default to [`ShebangToggle::On`].
    pub shebang: ShebangToggle,
}

impl ExistingHeader {
    /// Recognises a header in exactly [`HEIGHT`] `lines`, in any known style.
    #[must_use]
    pub fn parse(lines: &[&str]) -> Option<Self> {
        HeaderStyle::all().find_map(|style| {
            let template = Template::new(style);
            if !template.matches(lines) {
                return None;
            }
            let read = |field| {
                template
                    .read(lines, field)
                    .filter(|value| !value.is_empty())
            };

            Some(Self {
                style,
                created_by: read(Field::CreatedBy),
                created_at: read(Field::CreatedAt)
                    .and_then(|value| NaiveDateTime::parse_from_str(&value, TIMESTAMP_FORMAT).ok()),
                shebang: read(Field::Shebang)
                    .map_or_else(ShebangToggle::default, |value| ShebangToggle::parse(&value)),
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;

    use super::*;
    use crate::style::Delimiters;

    fn at(hour: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 1, 27)
            .and_then(|date| date.and_hms_opt(hour, 0, 0))
            .unwrap()
    }

    fn header(shebang: ShebangToggle) -> Header {
        Header {
            filename: "main.py".into(),
            author: "login <login@student.42.fr>".into(),
            created: Signature {
                login: "creator".into(),
                at: at(10),
            },
            updated: Signature {
                login: "login".into(),
                at: at(12),
            },
            shebang,
        }
    }

    fn parse(lines: &[String]) -> Option<ExistingHeader> {
        let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
        ExistingHeader::parse(&lines)
    }

    #[test]
    fn rendered_header_round_trips() {
        let style = HeaderStyle::Framed(Delimiters::SLASHES);
        let lines = header(ShebangToggle::On).render(style);
        assert_eq!(
            parse(&lines),
            Some(ExistingHeader {
                style,
                created_by: Some("creator".into()),
                created_at: Some(at(10)),
                shebang: ShebangToggle::On,
            })
        );
    }

    #[test]
    fn python_shebang_toggle_round_trips() {
        for toggle in [ShebangToggle::On, ShebangToggle::Off] {
            let lines = header(toggle).render(HeaderStyle::Python);
            let parsed = parse(&lines).unwrap();
            assert_eq!(parsed.style, HeaderStyle::Python);
            assert_eq!(parsed.shebang, toggle);
        }
    }

    #[test]
    fn shebang_toggle_treats_anything_but_zero_as_on() {
        assert_eq!(ShebangToggle::parse(" 0 "), ShebangToggle::Off);
        assert_eq!(ShebangToggle::parse("1"), ShebangToggle::On);
        assert_eq!(ShebangToggle::parse("yes"), ShebangToggle::On);
    }

    #[test]
    fn malformed_creation_date_is_dropped() {
        let style = HeaderStyle::Framed(Delimiters::HASHES);
        let mut lines = header(ShebangToggle::On).render(style);
        lines[7] = lines[7].replace("2026/01/27 10:00:00", "not a date at all  ");
        let parsed = parse(&lines).unwrap();
        assert_eq!(parsed.created_at, None);
        assert_eq!(parsed.created_by.as_deref(), Some("creator"));
    }

    #[test]
    fn non_header_lines_are_not_parsed() {
        let lines = vec!["int main(void);".to_owned(); HEIGHT];
        assert_eq!(parse(&lines), None);
    }
}
