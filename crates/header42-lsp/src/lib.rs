//! A language server that inserts and updates the 42 school file header.
//!
//! It exposes two code actions, `source.header42.insert` and
//! `source.header42.update` (see [`actions`]). Editors that run code actions
//! on save, such as Zed with `code_actions_on_format`, get the header's
//! `Updated:` line refreshed automatically.

pub mod actions;
pub mod config;
pub mod documents;
mod server;
pub mod text;

pub use server::run;
