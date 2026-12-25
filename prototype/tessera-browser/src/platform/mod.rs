//! Platform services boundary. Windows-specific path resolution lives here so
//! the rest of the shell stays portable.

pub mod accessibility;
pub mod browser_detect;
pub mod browser_import;
pub mod dll_hardening;
pub mod job_object;
pub mod profile_acl;
pub mod session_watch;
pub mod single_instance;

use directories::BaseDirs;
use std::path::PathBuf;

pub const APP_NAME: &str = "Tessera";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone)]
pub struct PlatformInfo {
    pub os: &'static str,
    pub arch: &'static str,
}

impl PlatformInfo {
    pub fn detect() -> Self {
        Self {
            os: std::env::consts::OS,
            arch: std::env::consts::ARCH,
        }
    }

    pub fn os_label(&self) -> String {
        match self.os {
            "windows" => "Windows".to_owned(),
            "macos" => "macOS".to_owned(),
            "linux" => "Linux".to_owned(),
            other => other.to_owned(),
        }
    }
}

/// Environment override for the per-user profile directory
/// (isolated live checks / E2E harness). KnownFolder resolution
/// (BaseDirs) ignores `APPDATA` overrides, so without this the
/// only way to run isolated was a separate Windows user.
pub const PROFILE_DIR_ENV: &str = "TESSERA_PROFILE_DIR";

fn profile_dir_from(
    override_dir: Option<PathBuf>,
    fallback: Option<PathBuf>,
) -> Result<PathBuf, String> {
    if let Some(dir) = override_dir.filter(|dir| !dir.as_os_str().is_empty()) {
        return Ok(dir);
    }
    fallback.ok_or_else(|| "Could not resolve the user profile directory.".to_owned())
}

/// Per-user profile directory: `TESSERA_PROFILE_DIR` when set,
/// else `%APPDATA%\Tessera` via KnownFolder config dir.
pub fn profile_dir() -> Result<PathBuf, String> {
    let override_dir = std::env::var_os(PROFILE_DIR_ENV).map(PathBuf::from);
    let fallback = BaseDirs::new().map(|dirs| dirs.config_dir().join(APP_NAME));
    profile_dir_from(override_dir, fallback)
}

/// Returns the full path of the per-user settings file:
/// `%APPDATA%\Tessera\settings.json` on Windows (or
/// `$TESSERA_PROFILE_DIR\settings.json` when overridden).
pub fn settings_path() -> Result<PathBuf, String> {
    Ok(profile_dir()?.join("settings.json"))
}

/// Returns the full path of the SQLite profile database, beside the
/// settings file: `%APPDATA%\Tessera\profile.db` on Windows (or
/// `$TESSERA_PROFILE_DIR\profile.db` when overridden).
pub fn profile_db_path() -> Result<PathBuf, String> {
    Ok(profile_dir()?.join("profile.db"))
}

/// Installed WebExtensions directory (`profile/extensions`), one
/// subdir per extension host (Ren layout).
pub fn extensions_dir() -> Result<PathBuf, String> {
    Ok(profile_dir()?.join("extensions"))
}

/// Extension `storage.local`/`sync` data directory
/// (`profile/extension-storage`).
pub fn extension_storage_dir() -> Result<PathBuf, String> {
    Ok(profile_dir()?.join("extension-storage"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_dir_override_wins_over_base_dirs() {
        // TESSERA_PROFILE_DIR is the isolated-profile escape hatch
        // (E2E harness / live checks): it must beat the KnownFolder
        // config dir so env-isolated launches never touch the real DB.
        let custom = std::path::Path::new(r"C:\Temp\tessera-test-profile");
        let resolved = profile_dir_from(Some(custom.to_path_buf()), None);
        assert_eq!(resolved, Ok(custom.to_path_buf()));
        assert_eq!(
            profile_dir_from(None, Some(custom.to_path_buf())),
            Ok(custom.to_path_buf()),
            "empty/blank override values fall through"
        );
    }

    #[test]
    fn settings_path_is_inside_the_tessera_folder() -> Result<(), String> {
        let path = settings_path()?;
        assert_eq!(
            path.file_name().and_then(|name| name.to_str()),
            Some("settings.json")
        );
        assert_eq!(
            path.parent()
                .and_then(|parent| parent.file_name())
                .and_then(|name| name.to_str()),
            Some(APP_NAME)
        );
        Ok(())
    }
}
