//! Core logic of the 42 header: language styles, header templates, parsing of
//! existing headers and planning of the text edits that insert or refresh them.
//!
//! The crate is editor-agnostic and performs no I/O; editors integrate it
//! through the [`header42-lsp`] language server.
//!
//! [`header42-lsp`]: https://github.com/harena-mihaja/zed-42-header

mod header;
mod style;
pub mod template;

pub use header::{ExistingHeader, Header, ShebangToggle, Signature, TIMESTAMP_FORMAT};
pub use style::{Delimiters, HeaderStyle};
