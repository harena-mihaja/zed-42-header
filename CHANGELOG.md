# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Changed

- A newly inserted header's `Created:` date is the file's creation date on
  disk, falling back to the current date when it is unknown.

### Fixed

- The server is downloaded from the release's direct link instead of through
  the GitHub API, whose rate limit made installation fail on shared networks.

## [0.1.0]

### Added

- Port of the VS Code extension `nopons.42next-header` 1.2.0 to Zed. The
  rendered headers are byte-for-byte identical.
- `header42-lsp` language server with the `source.header42.insert` and
  `source.header42.update` code actions.
- Header update on save through Zed's `code_actions_on_format`.
- Python header (79 columns, flake8) with the `shebang: 1|0` toggle.
- 32 Zed languages, plus a file-name fallback for unknown language identifiers.
- Server binary resolution from settings, `$PATH`, or GitHub releases.

### Fixed (compared with the VS Code extension)

- Updating a header that is not followed by a blank line no longer deletes code.
- Inserting a header below an existing shebang no longer duplicates it.
- Ordinary 79/80-column code is no longer mistaken for a header.
- CRLF line endings are preserved.
