//! Parity with the original VS Code extension (`nopons.42next-header` 1.2.0).
//!
//! Every file in `fixtures/reference` was rendered by the original extension's
//! `renderHeader` for the language identifier in its name, with the field values
//! below. Our templates must reproduce them byte for byte.

use std::{fs, path::Path};

use header42::{
    HeaderStyle,
    template::{Field, Template},
};

fn reference_value(field: Field) -> String {
    match field {
        Field::Filename => "main.c",
        Field::Author => "login <login@student.42.fr>",
        Field::CreatedAt => "2026/01/27 10:00:00",
        Field::UpdatedAt => "2026/01/27 12:00:00",
        Field::CreatedBy | Field::UpdatedBy => "login",
        Field::Shebang => "1",
    }
    .to_owned()
}

#[test]
fn renders_exactly_like_the_original_extension_for_every_language() {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/reference");
    let mut checked = 0;

    for entry in fs::read_dir(&directory).expect("fixtures directory exists") {
        let path = entry.expect("readable fixture").path();
        let language_id = path
            .file_stem()
            .and_then(|s| s.to_str())
            .expect("utf-8 name");
        let expected = fs::read_to_string(&path).expect("readable fixture");

        let style = HeaderStyle::for_language_id(language_id)
            .unwrap_or_else(|| panic!("`{language_id}` must be supported"));
        let mut rendered = Template::new(style).render(reference_value).join("\n");
        // Each line ends with a newline, followed by an empty separator line.
        rendered.push_str("\n\n");

        assert_eq!(rendered, expected, "language `{language_id}`");
        checked += 1;
    }

    assert_eq!(
        checked, 37,
        "every language of the original extension is covered"
    );
}
