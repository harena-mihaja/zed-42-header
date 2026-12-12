//! Locating, or downloading, the `header42-lsp` executable.
//!
//! Resolution order:
//! 1. `lsp.header42.binary.path` from the user's settings;
//! 2. `header42-lsp` found on the worktree's `$PATH` (e.g. after
//!    `cargo install --path crates/header42-lsp`);
//! 3. the release asset matching this extension's version, downloaded from
//!    GitHub once and cached in the extension's working directory.

use std::fs;

use zed_extension_api::{
    self as zed, Architecture, DownloadedFileType, LanguageServerId,
    LanguageServerInstallationStatus, Os, Result, Worktree, settings::LspSettings,
};

/// Name of the server executable, without platform suffix.
const EXECUTABLE: &str = "header42-lsp";

/// GitHub repository publishing the server's release assets.
const REPOSITORY: &str = "harena-mihaja/zed-42-header";

/// The server version this extension is built for: they are released together.
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Resolves the command that starts the language server.
#[derive(Debug, Default)]
pub struct ServerBinary {
    /// Path of the downloaded executable, once known to exist.
    downloaded: Option<String>,
}

impl ServerBinary {
    /// Returns the command that starts the server for `worktree`.
    pub fn command(
        &mut self,
        language_server_id: &LanguageServerId,
        worktree: &Worktree,
    ) -> Result<zed::Command> {
        let configured = LspSettings::for_worktree(language_server_id.as_ref(), worktree)
            .ok()
            .and_then(|settings| settings.binary);
        let (configured_path, args, configured_env) = match configured {
            Some(binary) => (binary.path, binary.arguments, binary.env),
            None => (None, None, None),
        };

        let command = match configured_path.or_else(|| worktree.which(EXECUTABLE)) {
            Some(path) => path,
            None => self.download(language_server_id)?,
        };

        // The shell environment provides `$USER`, the default login.
        let mut env = worktree.shell_env();
        env.extend(configured_env.into_iter().flatten());

        Ok(zed::Command {
            command,
            args: args.unwrap_or_default(),
            env,
        })
    }

    /// Returns the cached executable, downloading it first if needed.
    fn download(&mut self, language_server_id: &LanguageServerId) -> Result<String> {
        if let Some(path) = &self.downloaded
            && is_file(path)
        {
            return Ok(path.clone());
        }

        let asset = ReleaseAsset::for_current_platform()?;
        let directory = format!("{EXECUTABLE}-{VERSION}");
        let executable = format!("{directory}/{}", asset.executable);

        if !is_file(&executable) {
            let status = |status| {
                zed::set_language_server_installation_status(language_server_id, &status);
            };
            status(LanguageServerInstallationStatus::CheckingForUpdate);
            let release = zed::github_release_by_tag_name(REPOSITORY, &format!("v{VERSION}"))
                .map_err(|error| {
                    format!("cannot find release v{VERSION} of {REPOSITORY}: {error}")
                })?;
            let download_url = release
                .assets
                .iter()
                .find(|candidate| candidate.name == asset.name)
                .map(|candidate| candidate.download_url.clone())
                .ok_or_else(|| {
                    format!(
                        "release v{VERSION} of {REPOSITORY} has no asset `{}`",
                        asset.name
                    )
                })?;

            status(LanguageServerInstallationStatus::Downloading);
            zed::download_file(&download_url, &directory, asset.file_type)
                .map_err(|error| format!("cannot download `{}`: {error}", asset.name))?;
            zed::make_file_executable(&executable)?;
            remove_other_versions(&directory);
            status(LanguageServerInstallationStatus::None);
        }

        self.downloaded = Some(executable.clone());
        Ok(executable)
    }
}

/// The release archive built for one platform.
#[derive(Debug, PartialEq, Eq)]
struct ReleaseAsset {
    /// Asset file name, e.g. `header42-lsp-x86_64-unknown-linux-musl.tar.gz`.
    name: String,
    file_type: DownloadedFileType,
    /// Executable file name inside the archive.
    executable: String,
}

impl ReleaseAsset {
    fn for_current_platform() -> Result<Self> {
        let (os, architecture) = zed::current_platform();
        Self::for_platform(os, architecture)
    }

    fn for_platform(os: Os, architecture: Architecture) -> Result<Self> {
        let arch = match architecture {
            Architecture::Aarch64 => "aarch64",
            Architecture::X8664 => "x86_64",
            Architecture::X86 => return Err("32-bit x86 is not supported".to_owned()),
        };
        let (target, extension, file_type, executable) = match os {
            Os::Mac => (
                "apple-darwin",
                "tar.gz",
                DownloadedFileType::GzipTar,
                EXECUTABLE.to_owned(),
            ),
            Os::Linux => (
                "unknown-linux-musl",
                "tar.gz",
                DownloadedFileType::GzipTar,
                EXECUTABLE.to_owned(),
            ),
            Os::Windows => (
                "pc-windows-msvc",
                "zip",
                DownloadedFileType::Zip,
                format!("{EXECUTABLE}.exe"),
            ),
        };
        Ok(Self {
            name: format!("{EXECUTABLE}-{arch}-{target}.{extension}"),
            file_type,
            executable,
        })
    }
}

fn is_file(path: &str) -> bool {
    fs::metadata(path).is_ok_and(|metadata| metadata.is_file())
}

/// Deletes executables downloaded for other versions of the extension.
fn remove_other_versions(current: &str) {
    let Ok(entries) = fs::read_dir(".") else {
        return;
    };
    let prefix = format!("{EXECUTABLE}-");
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if name.starts_with(&prefix) && name != current {
            // Best effort: a leftover directory only wastes disk space.
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asset_names_match_the_release_workflow() {
        let cases = [
            (
                Os::Linux,
                Architecture::X8664,
                "header42-lsp-x86_64-unknown-linux-musl.tar.gz",
            ),
            (
                Os::Linux,
                Architecture::Aarch64,
                "header42-lsp-aarch64-unknown-linux-musl.tar.gz",
            ),
            (
                Os::Mac,
                Architecture::X8664,
                "header42-lsp-x86_64-apple-darwin.tar.gz",
            ),
            (
                Os::Mac,
                Architecture::Aarch64,
                "header42-lsp-aarch64-apple-darwin.tar.gz",
            ),
            (
                Os::Windows,
                Architecture::X8664,
                "header42-lsp-x86_64-pc-windows-msvc.zip",
            ),
        ];
        for (os, architecture, name) in cases {
            let asset = ReleaseAsset::for_platform(os, architecture).unwrap();
            assert_eq!(asset.name, name);
        }
    }

    #[test]
    fn windows_executable_has_exe_suffix() {
        let asset = ReleaseAsset::for_platform(Os::Windows, Architecture::X8664).unwrap();
        assert_eq!(asset.executable, "header42-lsp.exe");
        assert_eq!(asset.file_type, DownloadedFileType::Zip);
    }

    #[test]
    fn extension_manifest_version_matches_the_crate() {
        // The server is downloaded from the release tagged with this
        // version, so both manifests must be bumped together.
        let manifest = include_str!("../extension.toml");
        let declared = manifest
            .lines()
            .find_map(|line| line.strip_prefix("version = "))
            .map(|value| value.trim_matches('"'));
        assert_eq!(declared, Some(VERSION));
    }

    #[test]
    fn x86_is_unsupported() {
        assert!(ReleaseAsset::for_platform(Os::Linux, Architecture::X86).is_err());
    }
}
