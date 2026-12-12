//! Zed extension for the 42 school file header.
//!
//! Zed extensions cannot edit buffers themselves, so all the work is done by
//! the `header42-lsp` language server; this extension only locates (or
//! downloads) the server and forwards the user's settings to it.
//!
//! Users configure it under `lsp.header42` in their Zed settings:
//!
//! ```json
//! "lsp": {
//!   "header42": {
//!     "settings": { "username": "jdoe", "email": "jdoe@student.42.fr" }
//!   }
//! }
//! ```

// `register_extension!` generates an undocumented public entry point.
#![allow(missing_docs)]

mod server_binary;

use zed_extension_api::{
    self as zed, LanguageServerId, Result, Worktree, serde_json::Value, settings::LspSettings,
};

use crate::server_binary::ServerBinary;

struct Header42Extension {
    server_binary: ServerBinary,
}

impl Header42Extension {
    /// The user's `settings` object for the server, falling back on
    /// `initialization_options` for users who put it there instead.
    fn user_settings(language_server_id: &LanguageServerId, worktree: &Worktree) -> Option<Value> {
        let settings = LspSettings::for_worktree(language_server_id.as_ref(), worktree).ok()?;
        settings.settings.or(settings.initialization_options)
    }
}

impl zed::Extension for Header42Extension {
    fn new() -> Self {
        Self {
            server_binary: ServerBinary::default(),
        }
    }

    fn language_server_command(
        &mut self,
        language_server_id: &LanguageServerId,
        worktree: &Worktree,
    ) -> Result<zed::Command> {
        self.server_binary.command(language_server_id, worktree)
    }

    fn language_server_initialization_options(
        &mut self,
        language_server_id: &LanguageServerId,
        worktree: &Worktree,
    ) -> Result<Option<Value>> {
        Ok(Self::user_settings(language_server_id, worktree))
    }

    fn language_server_workspace_configuration(
        &mut self,
        language_server_id: &LanguageServerId,
        worktree: &Worktree,
    ) -> Result<Option<Value>> {
        Ok(Self::user_settings(language_server_id, worktree))
    }
}

zed::register_extension!(Header42Extension);
