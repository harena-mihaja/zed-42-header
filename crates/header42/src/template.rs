//! Header templates: the fixed ASCII art and the location of every field in it.
//!
//! Templates are expressed with placeholders such as `$FILENAME______`; the
//! placeholder's length is the width reserved for the field's value. All
//! positions and widths are counted in `char`s.

use crate::style::{Delimiters, HeaderStyle};

/// The 80-column template. Its one-column `*` frame is replaced by the
/// language's comment delimiters when rendered.
const FRAMED: [&str; HEIGHT] = [
    "********************************************************************************",
    "*                                                                              *",
    "*                                                         :::      ::::::::    *",
    "*    $FILENAME__________________________________        :+:      :+:    :+:    *",
    "*                                                     +:+ +:+         +:+      *",
    "*    By: $AUTHOR________________________________    +#+  +:+       +#+         *",
    "*                                                 +#+#+#+#+#+   +#+            *",
    "*    Created: $CREATEDAT_________ by $CREATEDBY_       #+#    #+#              *",
    "*    Updated: $UPDATEDAT_________ by $UPDATEDBY_      ###   ########.fr        *",
    "*                                                                              *",
    "********************************************************************************",
];

/// The 79-column, flake8-compliant Python template.
const PYTHON: [&str; HEIGHT] = [
    "# ########################################################################### #",
    "#   shebang: $SHEBANG_                                                        #",
    "#                                                          :::      ::::::::  #",
    "#   $FILENAME_____________________________________       :+:      :+:    :+:  #",
    "#                                                      +:+ +:+         +:+    #",
    "#   By: $AUTHOR___________________________________   +#+  +:+       +#+       #",
    "#                                                  +#+#+#+#+#+   +#+          #",
    "#   Created: $CREATEDAT_________ by $CREATEDBY_         #+#    #+#            #",
    "#   Updated: $UPDATEDAT_________ by $UPDATEDBY_        ###   ########.fr      #",
    "#                                                                             #",
    "# ########################################################################### #",
];

/// Width of the frame (comment markers) on each side of a Python header line.
const PYTHON_MARGIN: usize = 2;

/// Number of lines in every header.
pub const HEIGHT: usize = 11;

/// A value slot in a header template.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    /// Base name of the file.
    Filename,
    /// `login <email>` of the last author.
    Author,
    /// Creation timestamp.
    CreatedAt,
    /// Login of the creator.
    CreatedBy,
    /// Last update timestamp.
    UpdatedAt,
    /// Login of the last editor.
    UpdatedBy,
    /// Python only: `1` to keep a shebang above the header, `0` to drop it.
    Shebang,
}

impl Field {
    fn placeholder(self) -> &'static str {
        match self {
            Self::Filename => "$FILENAME",
            Self::Author => "$AUTHOR",
            Self::CreatedAt => "$CREATEDAT",
            Self::CreatedBy => "$CREATEDBY",
            Self::UpdatedAt => "$UPDATEDAT",
            Self::UpdatedBy => "$UPDATEDBY",
            Self::Shebang => "$SHEBANG",
        }
    }

    const ALL: [Self; 7] = [
        Self::Filename,
        Self::Author,
        Self::CreatedAt,
        Self::CreatedBy,
        Self::UpdatedAt,
        Self::UpdatedBy,
        Self::Shebang,
    ];
}

/// Where a field lives inside the template.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Span {
    line: usize,
    column: usize,
    width: usize,
}

/// A concrete template for one [`HeaderStyle`], ready to render and match.
#[derive(Debug, Clone)]
pub struct Template {
    /// Template lines with the frame already replaced by the comment markers
    /// and placeholders still in place.
    lines: [Vec<char>; HEIGHT],
    /// Number of `char`s occupied by the frame on each side of a line.
    margin: usize,
    fields: Vec<(Field, Span)>,
}

impl Template {
    /// Builds the template for `style`.
    #[must_use]
    pub fn new(style: HeaderStyle) -> Self {
        let (raw, margin, delimiters) = match style {
            HeaderStyle::Python => (&PYTHON, PYTHON_MARGIN, None),
            HeaderStyle::Framed(delimiters) => {
                debug_assert_eq!(
                    delimiters.left.chars().count(),
                    delimiters.right.chars().count(),
                    "delimiters must be symmetric"
                );
                (&FRAMED, delimiters.left.chars().count(), Some(delimiters))
            }
        };

        let lines = raw.map(|line| match delimiters {
            Some(delimiters) => frame(line, margin, delimiters),
            None => line.chars().collect(),
        });
        let fields = Field::ALL
            .into_iter()
            .filter_map(|field| locate(&lines, field).map(|span| (field, span)))
            .collect();

        Self {
            lines,
            margin,
            fields,
        }
    }

    /// Whether this template has a slot for `field`.
    #[must_use]
    pub fn has_field(&self, field: Field) -> bool {
        self.span(field).is_some()
    }

    /// Renders the header, filling each field with `value(field)`.
    ///
    /// Values are padded with spaces or truncated to fit their slot, so the
    /// frame is never broken.
    pub fn render(&self, mut value: impl FnMut(Field) -> String) -> [String; HEIGHT] {
        let mut lines = self.lines.clone();
        for &(field, span) in &self.fields {
            let value = value(field);
            let padded = value.chars().chain(std::iter::repeat(' ')).take(span.width);
            lines[span.line].splice(span.column..span.column + span.width, padded);
        }
        lines.map(|line| line.into_iter().collect())
    }

    /// Whether `lines` form a header drawn with this template.
    ///
    /// Each line must have the template's width, and its frame (the comment
    /// markers on both sides) must match. The top and bottom borders must
    /// match entirely. This is strict enough to never mistake ordinary code
    /// for a header, yet tolerant of any field content.
    #[must_use]
    pub fn matches(&self, lines: &[&str]) -> bool {
        if lines.len() != HEIGHT {
            return false;
        }

        lines
            .iter()
            .zip(&self.lines)
            .enumerate()
            .all(|(index, (line, expected))| {
                let actual: Vec<char> = line.chars().collect();
                if actual.len() != expected.len() {
                    return false;
                }
                if index == 0 || index == HEIGHT - 1 {
                    return actual == *expected;
                }
                let width = expected.len();
                let tail = width - self.margin;
                actual[..self.margin] == expected[..self.margin]
                    && actual[tail..] == expected[tail..]
            })
    }

    /// Reads `field` from header `lines` (as accepted by [`Self::matches`]),
    /// with trailing padding removed.
    ///
    /// Returns `None` if the template has no such field.
    #[must_use]
    pub fn read(&self, lines: &[&str], field: Field) -> Option<String> {
        let span = self.span(field)?;
        let value: String = lines
            .get(span.line)?
            .chars()
            .skip(span.column)
            .take(span.width)
            .collect();
        Some(value.trim_end().to_owned())
    }

    fn span(&self, field: Field) -> Option<Span> {
        self.fields
            .iter()
            .find_map(|&(candidate, span)| (candidate == field).then_some(span))
    }
}

/// Replaces the `margin` outermost columns of `line` with the delimiters.
fn frame(line: &str, margin: usize, delimiters: Delimiters) -> Vec<char> {
    let chars: Vec<char> = line.chars().collect();
    let inner = &chars[margin..chars.len() - margin];
    delimiters
        .left
        .chars()
        .chain(inner.iter().copied())
        .chain(delimiters.right.chars())
        .collect()
}

/// Finds the placeholder of `field` (its `$NAME` and trailing underscores).
fn locate(lines: &[Vec<char>; HEIGHT], field: Field) -> Option<Span> {
    let placeholder: Vec<char> = field.placeholder().chars().collect();
    lines.iter().enumerate().find_map(|(line, chars)| {
        let column = chars
            .windows(placeholder.len())
            .position(|window| window == placeholder.as_slice())?;
        let underscores = chars[column + placeholder.len()..]
            .iter()
            .take_while(|&&c| c == '_')
            .count();
        Some(Span {
            line,
            column,
            width: placeholder.len() + underscores,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slashes() -> Template {
        Template::new(HeaderStyle::Framed(Delimiters::SLASHES))
    }

    fn sample(field: Field) -> String {
        match field {
            Field::Filename => "main.c".into(),
            Field::Author => "login <login@student.42.fr>".into(),
            Field::CreatedAt => "2026/01/27 10:00:00".into(),
            Field::UpdatedAt => "2026/01/27 12:00:00".into(),
            Field::CreatedBy | Field::UpdatedBy => "login".into(),
            Field::Shebang => "1".into(),
        }
    }

    #[test]
    fn framed_template_renders_the_canonical_c_header() {
        let header = slashes().render(sample);
        assert_eq!(
            header,
            [
                "/* ************************************************************************** */",
                "/*                                                                            */",
                "/*                                                        :::      ::::::::   */",
                "/*   main.c                                             :+:      :+:    :+:   */",
                "/*                                                    +:+ +:+         +:+     */",
                "/*   By: login <login@student.42.fr>                +#+  +:+       +#+        */",
                "/*                                                +#+#+#+#+#+   +#+           */",
                "/*   Created: 2026/01/27 10:00:00 by login             #+#    #+#             */",
                "/*   Updated: 2026/01/27 12:00:00 by login            ###   ########.fr       */",
                "/*                                                                            */",
                "/* ************************************************************************** */",
            ]
        );
    }

    #[test]
    fn python_template_is_79_columns_with_shebang_field() {
        let template = Template::new(HeaderStyle::Python);
        let header = template.render(sample);
        assert!(header.iter().all(|line| line.chars().count() == 79));
        assert_eq!(
            header[1],
            "#   shebang: 1                                                                #"
        );
        assert!(template.has_field(Field::Shebang));
        assert!(!slashes().has_field(Field::Shebang));
    }

    #[test]
    fn every_framed_style_is_80_columns() {
        for style in HeaderStyle::all().filter(|s| *s != HeaderStyle::Python) {
            let header = Template::new(style).render(sample);
            assert!(
                header.iter().all(|line| line.chars().count() == 80),
                "{style:?}"
            );
        }
    }

    #[test]
    fn overlong_values_are_truncated_without_breaking_the_frame() {
        let header = slashes().render(|field| match field {
            Field::CreatedBy => "a-very-long-login-name".into(),
            other => sample(other),
        });
        assert!(header.iter().all(|line| line.chars().count() == 80));
        assert!(header[7].contains("by a-very-long "));
    }

    #[test]
    fn rendered_header_is_matched_and_read_back() {
        let template = slashes();
        let header = template.render(sample);
        let lines: Vec<&str> = header.iter().map(String::as_str).collect();
        assert!(template.matches(&lines));
        assert_eq!(template.read(&lines, Field::Filename).unwrap(), "main.c");
        assert_eq!(
            template.read(&lines, Field::CreatedAt).unwrap(),
            "2026/01/27 10:00:00"
        );
        assert_eq!(template.read(&lines, Field::Shebang), None);
    }

    #[test]
    fn templates_do_not_match_foreign_headers() {
        let header = slashes().render(sample);
        let lines: Vec<&str> = header.iter().map(String::as_str).collect();
        let hashes = Template::new(HeaderStyle::Framed(Delimiters::HASHES));
        assert!(!hashes.matches(&lines));
        assert!(!Template::new(HeaderStyle::Python).matches(&lines));
    }

    #[test]
    fn eighty_column_code_is_not_a_header() {
        let line = "x".repeat(80);
        let lines = vec![line.as_str(); HEIGHT];
        assert!(!slashes().matches(&lines));
    }

    #[test]
    fn non_ascii_values_keep_column_alignment() {
        let header = slashes().render(|field| match field {
            Field::CreatedBy | Field::UpdatedBy => "éloïse".into(),
            other => sample(other),
        });
        assert!(header.iter().all(|line| line.chars().count() == 80));
    }
}
