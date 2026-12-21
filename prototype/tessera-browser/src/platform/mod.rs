//! Platform services boundary. Windows-specific path resolution lives here so
//! the rest of the shell stays portable.

pub mod accessibility;
pub mod browser_detect;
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

/// Returns the full path of the per-user settings file:
/// `%APPDATA%\Tessera\settings.json` on Windows.
pub fn settings_path() -> Result<PathBuf, String> {
    let dirs = BaseDirs::new()
        .ok_or_else(|| "Could not resolve the user profile directory.".to_owned())?;
    Ok(dirs.config_dir().join(APP_NAME).join("settings.json"))
}

/// Returns the full path of the SQLite profile database, beside the
/// settings file: `%APPDATA%\Tessera\profile.db` on Windows.
pub fn profile_db_path() -> Result<PathBuf, String> {
    let dirs = BaseDirs::new()
        .ok_or_else(|| "Could not resolve the user profile directory.".to_owned())?;
    Ok(dirs.config_dir().join(APP_NAME).join("profile.db"))
}

#[cfg(test)]
mod tests {
    use super::*;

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
