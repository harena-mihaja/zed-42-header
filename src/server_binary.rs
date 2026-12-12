//! Locating, or downloading, the `header42-lsp` executable.
//!
//! Resolution order:
//! 1. `lsp.header42.binary.path` from the user's settings;
//! 2. `header42-lsp` found on the worktree's `$PATH` (e.g. after
//!    `cargo install --path crates/header42-lsp`);
//! 3. the release asset matching this extension's version, downloaded from
//!    its direct GitHub release link once and cached in the extension's
//!    working directory.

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
        let (configured_path, args, configured_env) =
            LspSettings::for_worktree(language_server_id.as_ref(), worktree)
                .ok()
                .and_then(|settings| settings.binary)
                .map(|binary| (binary.path, binary.arguments, binary.env))
                .unwrap_or_default();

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
            status(LanguageServerInstallationStatus::Downloading);
            let url = asset.download_url();
            zed::download_file(&url, &directory, asset.file_type)
                .map_err(|error| format!("cannot download {url}: {error}"))?;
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
        let target = match os {
            Os::Mac => "apple-darwin",
            Os::Linux => "unknown-linux-musl",
            Os::Windows => "pc-windows-msvc",
        };
        let (archive, file_type, executable) = if matches!(os, Os::Windows) {
            ("zip", DownloadedFileType::Zip, format!("{EXECUTABLE}.exe"))
        } else {
            ("tar.gz", DownloadedFileType::GzipTar, EXECUTABLE.to_owned())
        };
        Ok(Self {
            name: format!("{EXECUTABLE}-{arch}-{target}.{archive}"),
            file_type,
            executable,
        })
    }

    /// Direct download link of the asset in the release tagged `v{VERSION}`.
    ///
    /// Release downloads are not subject to the GitHub API's rate limit
    /// (60 unauthenticated requests per hour per IP), which shared networks
    /// such as a campus exhaust quickly; looking the release up through the
    /// API first would make installation fail there.
    fn download_url(&self) -> String {
        format!(
            "https://github.com/{REPOSITORY}/releases/download/v{VERSION}/{}",
            self.name
        )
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
    fn download_url_points_at_the_versioned_release() {
        let asset = ReleaseAsset::for_platform(Os::Linux, Architecture::X8664).unwrap();
        assert_eq!(
            asset.download_url(),
            format!(
                "https://github.com/harena-mihaja/zed-42-header/releases/download/v{VERSION}/\
                 header42-lsp-x86_64-unknown-linux-musl.tar.gz"
            )
        );
    }

    #[test]
    fn x86_is_unsupported() {
        assert!(ReleaseAsset::for_platform(Os::Linux, Architecture::X86).is_err());
    }
}
