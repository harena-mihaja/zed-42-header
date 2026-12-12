//! Conversions between core types and LSP text coordinates.

use std::path::PathBuf;

use lsp_types::{Position, Uri};
use percent_encoding::percent_decode_str;

/// Converts a byte offset in `text` into an LSP position, whose `character`
/// counts UTF-16 code units (the protocol's default encoding).
///
/// Offsets past the end of the text, or inside a character, are clamped to the
/// preceding character boundary.
#[must_use]
pub fn position_at(text: &str, offset: usize) -> Position {
    let mut offset = offset.min(text.len());
    while !text.is_char_boundary(offset) {
        offset -= 1;
    }
    let before = &text[..offset];
    let line_start = before.rfind('\n').map_or(0, |index| index + 1);
    let line = before.bytes().filter(|&byte| byte == b'\n').count();
    let character = before[line_start..].encode_utf16().count();
    Position::new(saturate(line), saturate(character))
}

fn saturate(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

/// Decodes the path of a `file:` URI. Returns `None` for other schemes.
#[must_use]
pub fn file_path(uri: &Uri) -> Option<PathBuf> {
    let is_file = uri
        .scheme()
        .is_some_and(|scheme| scheme.as_str().eq_ignore_ascii_case("file"));
    if !is_file {
        return None;
    }
    let decoded = percent_decode_str(uri.path().as_str()).decode_utf8().ok()?;
    // Windows paths are encoded as `/C:/dir/file`.
    let path = match decoded.as_bytes() {
        [b'/', drive, b':', ..] if drive.is_ascii_alphabetic() => &decoded[1..],
        _ => &decoded[..],
    };
    Some(PathBuf::from(path))
}

/// Base name of the file behind `uri`.
#[must_use]
pub fn file_name(uri: &Uri) -> Option<String> {
    file_path(uri)?.file_name()?.to_str().map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use super::*;

    #[test]
    fn positions_count_lines_and_utf16_units() {
        let text = "ab\nçé𝄞x\n";
        assert_eq!(position_at(text, 0), Position::new(0, 0));
        assert_eq!(position_at(text, 3), Position::new(1, 0));
        // `ç` and `é` are one UTF-16 unit each, `𝄞` is two.
        let before_x = text.find('x').unwrap();
        assert_eq!(position_at(text, before_x), Position::new(1, 4));
        assert_eq!(position_at(text, text.len()), Position::new(2, 0));
    }

    #[test]
    fn positions_are_clamped() {
        assert_eq!(position_at("ab", 99), Position::new(0, 2));
        // Offset 1 is inside the two-byte `é`.
        assert_eq!(position_at("é", 1), Position::new(0, 0));
    }

    #[test]
    fn decodes_file_uris() {
        let uri = Uri::from_str("file:///home/me/my%20project/main.c").unwrap();
        assert_eq!(
            file_path(&uri),
            Some(PathBuf::from("/home/me/my project/main.c"))
        );
        assert_eq!(file_name(&uri).as_deref(), Some("main.c"));
    }

    #[test]
    fn decodes_windows_drive_paths() {
        let uri = Uri::from_str("file:///C:/src/main.c").unwrap();
        assert_eq!(file_path(&uri), Some(PathBuf::from("C:/src/main.c")));
    }

    #[test]
    fn ignores_non_file_uris() {
        let uri = Uri::from_str("untitled:Untitled-1").unwrap();
        assert_eq!(file_path(&uri), None);
    }
}
