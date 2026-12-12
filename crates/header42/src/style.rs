//! Header styles: which comment syntax frames the header for a given language.

use std::path::Path;

/// The comment markers that open and close every line of a framed header.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Delimiters {
    /// Marker written at the start of each line, e.g. `"/* "`.
    pub left: &'static str,
    /// Marker written at the end of each line, e.g. `" */"`.
    pub right: &'static str,
}

impl Delimiters {
    /// `/* … */` — C family, CSS, Rust, …
    pub const SLASHES: Self = Self::new("/* ", " */");
    /// `# … #` — shell, Makefile, YAML, Ruby, …
    pub const HASHES: Self = Self::new("# ", " #");
    /// `;; … ;;` — INI files.
    pub const SEMICOLONS: Self = Self::new(";; ", " ;;");
    /// `(* … *)` — OCaml, F#.
    pub const PARENS: Self = Self::new("(* ", " *)");
    /// `-- … --` — Haskell, Lua.
    pub const DASHES: Self = Self::new("-- ", " --");
    /// `%% … %%` — LaTeX.
    pub const PERCENTS: Self = Self::new("%% ", " %%");

    const ALL: [Self; 6] = [
        Self::SLASHES,
        Self::HASHES,
        Self::SEMICOLONS,
        Self::PARENS,
        Self::DASHES,
        Self::PERCENTS,
    ];

    const fn new(left: &'static str, right: &'static str) -> Self {
        Self { left, right }
    }
}

/// The visual flavour of a header.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HeaderStyle {
    /// The classic 80-column header, framed by a language's comment delimiters.
    Framed(Delimiters),
    /// The 79-column, flake8-compliant Python header, which carries a
    /// `shebang` toggle on its second line.
    Python,
}

impl HeaderStyle {
    /// Every style a header found in a document may have been written in.
    ///
    /// Used to recognise existing headers regardless of the language they were
    /// originally generated for (e.g. an 80-column `#` header in a Python file
    /// written by an older plugin).
    pub fn all() -> impl Iterator<Item = Self> {
        std::iter::once(Self::Python).chain(Delimiters::ALL.into_iter().map(Self::Framed))
    }

    /// Resolves the style for an LSP / VS Code language identifier.
    #[must_use]
    pub fn for_language_id(language_id: &str) -> Option<Self> {
        use Delimiters as D;

        let delimiters = match language_id {
            "python" => return Some(Self::Python),
            "c" | "cpp" | "css" | "go" | "groovy" | "jade" | "java" | "javascript"
            | "javascriptreact" | "less" | "objective-c" | "php" | "rust" | "scss" | "swift"
            | "typescript" | "typescriptreact" | "xsl" => D::SLASHES,
            "coffeescript" | "dockerfile" | "makefile" | "perl" | "perl6" | "plaintext"
            | "powershell" | "r" | "ruby" | "shellscript" | "sql" | "yaml" => D::HASHES,
            "ini" => D::SEMICOLONS,
            "fsharp" | "ocaml" => D::PARENS,
            "haskell" | "lua" => D::DASHES,
            "latex" => D::PERCENTS,
            _ => return None,
        };
        Some(Self::Framed(delimiters))
    }

    /// Infers the style from a file name, for editors that send an unknown
    /// language identifier.
    #[must_use]
    pub fn for_path(path: &Path) -> Option<Self> {
        let file_name = path.file_name()?.to_str()?;
        if matches!(
            file_name,
            "Makefile" | "makefile" | "GNUmakefile" | "Dockerfile"
        ) {
            return Some(Self::Framed(Delimiters::HASHES));
        }

        let extension = path.extension()?.to_str()?.to_ascii_lowercase();
        let language_id = match extension.as_str() {
            "py" | "pyi" => "python",
            "c" | "h" => "c",
            "cc" | "cpp" | "cxx" | "hh" | "hpp" | "hxx" | "ipp" | "tpp" => "cpp",
            "mk" => "makefile",
            "sh" | "bash" | "zsh" => "shellscript",
            "js" | "mjs" | "cjs" => "javascript",
            "jsx" => "javascriptreact",
            "ts" | "mts" | "cts" => "typescript",
            "tsx" => "typescriptreact",
            "rs" => "rust",
            "go" => "go",
            "java" => "java",
            "css" => "css",
            "scss" => "scss",
            "less" => "less",
            "php" => "php",
            "swift" => "swift",
            "lua" => "lua",
            "hs" => "haskell",
            "ml" | "mli" => "ocaml",
            "fs" | "fsi" | "fsx" => "fsharp",
            "rb" => "ruby",
            "pl" | "pm" => "perl",
            "r" => "r",
            "sql" => "sql",
            "yml" | "yaml" => "yaml",
            "ini" => "ini",
            "tex" => "latex",
            "ps1" => "powershell",
            _ => return None,
        };
        Self::for_language_id(language_id)
    }

    /// Resolves the style from the language identifier, falling back to the
    /// file name when the identifier is unknown.
    #[must_use]
    pub fn resolve(language_id: &str, path: &Path) -> Option<Self> {
        Self::for_language_id(language_id).or_else(|| Self::for_path(path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn python_has_its_own_style() {
        assert_eq!(
            HeaderStyle::for_language_id("python"),
            Some(HeaderStyle::Python)
        );
    }

    #[test]
    fn c_family_uses_slashes() {
        for id in ["c", "cpp", "rust", "typescript"] {
            assert_eq!(
                HeaderStyle::for_language_id(id),
                Some(HeaderStyle::Framed(Delimiters::SLASHES)),
                "{id}"
            );
        }
    }

    #[test]
    fn unknown_language_is_unsupported() {
        assert_eq!(HeaderStyle::for_language_id("brainfuck"), None);
    }

    #[test]
    fn path_fallback_recognises_makefiles_and_extensions() {
        let hashes = Some(HeaderStyle::Framed(Delimiters::HASHES));
        assert_eq!(HeaderStyle::for_path(Path::new("/p/Makefile")), hashes);
        assert_eq!(HeaderStyle::for_path(Path::new("rules.mk")), hashes);
        assert_eq!(
            HeaderStyle::for_path(Path::new("main.PY")),
            Some(HeaderStyle::Python)
        );
        assert_eq!(HeaderStyle::for_path(Path::new("README")), None);
    }

    #[test]
    fn resolve_prefers_language_id() {
        let style = HeaderStyle::resolve("python", Path::new("weird.c"));
        assert_eq!(style, Some(HeaderStyle::Python));
        let style = HeaderStyle::resolve("unknown", Path::new("main.c"));
        assert_eq!(style, Some(HeaderStyle::Framed(Delimiters::SLASHES)));
    }

    #[test]
    fn all_styles_are_distinct() {
        let styles: Vec<_> = HeaderStyle::all().collect();
        let unique: std::collections::HashSet<_> = styles.iter().collect();
        assert_eq!(styles.len(), unique.len());
    }
}
