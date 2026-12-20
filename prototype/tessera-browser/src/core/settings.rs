//! Persistent user settings for the Tessera shell.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

/// Current settings schema version. Version 2 is the Pure Black edition:
/// the single pure-black visual language replaces the earlier theme/accent
/// choices, so those fields are no longer stored.
pub const SCHEMA_VERSION: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Density {
    Comfortable,
    Compact,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemorySaverMode {
    Relaxed,
    Balanced,
    Aggressive,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppearanceSettings {
    pub density: Density,
    pub reduce_motion: bool,
}

impl Default for AppearanceSettings {
    fn default() -> Self {
        Self {
            density: Density::Comfortable,
            reduce_motion: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PerformanceSettings {
    pub memory_saver: MemorySaverMode,
    /// Mandatory safeguard. Serialized for forward compatibility, but always
    /// forced to `true` by [`Settings::sanitize`].
    pub protect_activity: bool,
    pub never_sleep_pinned: bool,
}

impl Default for PerformanceSettings {
    fn default() -> Self {
        Self {
            memory_saver: MemorySaverMode::Balanced,
            protect_activity: true,
            never_sleep_pinned: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PrivacySettings {
    pub block_ads_trackers: bool,
    pub block_third_party_cookies: bool,
    pub https_first: bool,
    pub block_fingerprinting: bool,
}

impl Default for PrivacySettings {
    fn default() -> Self {
        Self {
            block_ads_trackers: true,
            block_third_party_cookies: true,
            https_first: true,
            block_fingerprinting: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub schema_version: u32,
    pub appearance: AppearanceSettings,
    pub performance: PerformanceSettings,
    pub privacy: PrivacySettings,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            appearance: AppearanceSettings::default(),
            performance: PerformanceSettings::default(),
            privacy: PrivacySettings::default(),
        }
    }
}

/// Feature class (F2, ADR-0003). Core invariants are never toggles;
/// optional features have a real off state; security-sensitive opt-ins
/// are off by default and need explicit confirmation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeatureClass {
    CoreInvariant,
    Optional,
    SecuritySensitiveOptIn,
}

/// The static registry: (settings id, display name, class). Every
/// user-facing toggle must appear here (unit-tested); F4 builds
/// presets/search on this table.
pub const FEATURES: &[(&str, &str, FeatureClass)] = &[
    (
        "sandbox",
        "Sandbox (bundled layout)",
        FeatureClass::CoreInvariant,
    ),
    (
        "cert_validation",
        "Certificate validation",
        FeatureClass::CoreInvariant,
    ),
    (
        "update_signatures",
        "Update signature checks",
        FeatureClass::CoreInvariant,
    ),
    (
        "protect_activity",
        "Protect active tabs (always on)",
        FeatureClass::CoreInvariant,
    ),
    (
        "block_ads_trackers",
        "Block ads and trackers",
        FeatureClass::Optional,
    ),
    (
        "block_third_party_cookies",
        "Block third-party cookies",
        FeatureClass::Optional,
    ),
    ("https_first", "HTTPS-first mode", FeatureClass::Optional),
    (
        "block_fingerprinting",
        "Block fingerprinting",
        FeatureClass::Optional,
    ),
    ("memory_saver", "Memory saver mode", FeatureClass::Optional),
    (
        "never_sleep_pinned",
        "Never sleep pinned tabs",
        FeatureClass::Optional,
    ),
    ("reduce_motion", "Reduce motion", FeatureClass::Optional),
    ("density", "Interface density", FeatureClass::Optional),
    (
        "devtools",
        "DevTools / remote debugging (TESSERA_DEVTOOLS=1)",
        FeatureClass::SecuritySensitiveOptIn,
    ),
    (
        "per_site_js_css",
        "Per-site JavaScript/CSS (Boosts)",
        FeatureClass::SecuritySensitiveOptIn,
    ),
    (
        "credential_capture",
        "Credential capture/export",
        FeatureClass::SecuritySensitiveOptIn,
    ),
];

/// Class of a registered feature id, or None if unregistered.
pub fn feature_class_of(id: &str) -> Option<FeatureClass> {
    FEATURES
        .iter()
        .find(|(fid, _, _)| *fid == id)
        .map(|(_, _, class)| *class)
}

impl Settings {
    /// Clamp and repair loaded values so invariants hold after deserialization.
    pub fn sanitize(&mut self) {
        self.schema_version = SCHEMA_VERSION;
        self.performance.protect_activity = true;
    }

    /// Search template used only to show the planned query URL on the
    /// engine-pending page. The prototype never sends a network request.
    pub fn search_template(&self) -> &'static str {
        "https://duckduckgo.com/?q=%s"
    }
}

/// Outcome of loading the settings file.
#[derive(Debug, Clone)]
pub struct LoadOutcome {
    pub settings: Settings,
    /// Human-readable notice when the file could not be read or parsed.
    pub notice: Option<String>,
}

/// Reads and atomically replaces the JSON settings file in the user profile.
#[derive(Debug, Clone)]
pub struct SettingsStore {
    path: PathBuf,
}

impl SettingsStore {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    #[cfg(test)]
    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    pub fn load(&self) -> LoadOutcome {
        let raw = match fs::read_to_string(&self.path) {
            Ok(raw) => raw,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                return LoadOutcome {
                    settings: Settings::default(),
                    notice: None,
                };
            }
            Err(err) => {
                return LoadOutcome {
                    settings: Settings::default(),
                    notice: Some(format!(
                        "Could not read settings ({err}). Using defaults for this session."
                    )),
                };
            }
        };

        match serde_json::from_str::<Settings>(&raw) {
            Ok(mut settings) => {
                settings.sanitize();
                LoadOutcome {
                    settings,
                    notice: None,
                }
            }
            Err(err) => LoadOutcome {
                settings: Settings::default(),
                notice: Some(format!(
                    "Settings file was invalid ({err}). Defaults are in use; saving will replace it."
                )),
            },
        }
    }

    pub fn save(&self, settings: &Settings) -> Result<(), String> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)
                .map_err(|err| format!("Could not create settings folder: {err}"))?;
        }
        let json = serde_json::to_string_pretty(settings)
            .map_err(|err| format!("Could not serialize settings: {err}"))?;
        let tmp = self.path.with_extension("json.tmp");
        fs::write(&tmp, json).map_err(|err| format!("Could not write settings: {err}"))?;
        fs::rename(&tmp, &self.path)
            .map_err(|err| format!("Could not replace settings file: {err}"))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_store(name: &str) -> Result<SettingsStore, Box<dyn std::error::Error>> {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "tessera-settings-test-{}-{}-{nanos}",
            std::process::id(),
            name
        ));
        Ok(SettingsStore::new(dir.join("settings.json")))
    }

    #[test]
    fn defaults_match_designed_policy() {
        let settings = Settings::default();
        assert_eq!(settings.schema_version, SCHEMA_VERSION);
        assert_eq!(settings.appearance.density, Density::Comfortable);
        assert!(!settings.appearance.reduce_motion);
        assert_eq!(settings.performance.memory_saver, MemorySaverMode::Balanced);
        assert!(settings.performance.protect_activity);
        assert!(settings.performance.never_sleep_pinned);
        assert!(settings.privacy.block_ads_trackers);
        assert!(settings.privacy.block_third_party_cookies);
        assert!(settings.privacy.https_first);
        assert!(settings.privacy.block_fingerprinting);
    }

    #[test]
    fn missing_file_yields_defaults_without_notice() -> Result<(), Box<dyn std::error::Error>> {
        let store = temp_store("missing")?;
        let outcome = store.load();
        assert_eq!(outcome.settings, Settings::default());
        assert!(outcome.notice.is_none());
        Ok(())
    }

    #[test]
    fn save_then_load_round_trips() -> Result<(), Box<dyn std::error::Error>> {
        let store = temp_store("roundtrip")?;
        let mut settings = Settings::default();
        settings.appearance.density = Density::Compact;
        settings.appearance.reduce_motion = true;
        settings.performance.memory_saver = MemorySaverMode::Aggressive;
        settings.privacy.block_fingerprinting = false;

        store.save(&settings).map_err(std::io::Error::other)?;
        let outcome = store.load();
        assert!(outcome.notice.is_none());
        assert_eq!(outcome.settings, settings);

        if let Some(parent) = store.path().parent() {
            let _ = fs::remove_dir_all(parent);
        }
        Ok(())
    }

    #[test]
    fn corrupt_file_falls_back_to_defaults_with_notice() -> Result<(), Box<dyn std::error::Error>> {
        let store = temp_store("corrupt")?;
        if let Some(parent) = store.path().parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(store.path(), "{ not valid json")?;
        let outcome = store.load();
        assert_eq!(outcome.settings, Settings::default());
        assert!(outcome.notice.is_some());
        if let Some(parent) = store.path().parent() {
            let _ = fs::remove_dir_all(parent);
        }
        Ok(())
    }

    #[test]
    fn feature_registry_classifies_every_toggle() {
        // F2: every shipped toggle resolves to a class; invariants are
        // never Optional; security-sensitive defaults stay opt-in.
        for id in [
            "block_ads_trackers",
            "block_third_party_cookies",
            "https_first",
            "block_fingerprinting",
            "memory_saver",
            "never_sleep_pinned",
            "reduce_motion",
            "density",
        ] {
            assert_eq!(
                feature_class_of(id),
                Some(FeatureClass::Optional),
                "{id} must be Optional"
            );
        }
        for id in [
            "sandbox",
            "cert_validation",
            "update_signatures",
            "protect_activity",
        ] {
            assert_eq!(
                feature_class_of(id),
                Some(FeatureClass::CoreInvariant),
                "{id} must be a core invariant"
            );
        }
        for id in ["devtools", "per_site_js_css", "credential_capture"] {
            assert_eq!(
                feature_class_of(id),
                Some(FeatureClass::SecuritySensitiveOptIn),
                "{id} must be security-sensitive opt-in"
            );
        }
        assert_eq!(feature_class_of("nope"), None);
        // Registry ids are unique.
        let mut seen = std::collections::HashSet::new();
        for (id, _, _) in FEATURES {
            assert!(seen.insert(*id), "duplicate feature id {id}");
        }
    }

    #[test]
    fn sanitize_forces_mandatory_safeguard_and_version() {
        let mut settings = Settings {
            schema_version: 99,
            performance: PerformanceSettings {
                protect_activity: false,
                ..PerformanceSettings::default()
            },
            ..Settings::default()
        };
        settings.sanitize();
        assert_eq!(settings.schema_version, SCHEMA_VERSION);
        assert!(settings.performance.protect_activity);
    }

    #[test]
    fn partial_json_uses_defaults_for_missing_fields() -> Result<(), Box<dyn std::error::Error>> {
        let parsed: Settings = serde_json::from_str(r#"{"appearance":{"density":"compact"}}"#)?;
        assert_eq!(parsed.appearance.density, Density::Compact);
        assert!(!parsed.appearance.reduce_motion);
        assert!(parsed.privacy.https_first);
        assert_eq!(parsed.performance.memory_saver, MemorySaverMode::Balanced);
        Ok(())
    }

    #[test]
    fn legacy_theme_and_accent_keys_are_ignored() -> Result<(), Box<dyn std::error::Error>> {
        let parsed: Settings = serde_json::from_str(
            r#"{"appearance":{"theme":"light","accent":"violet","density":"compact"}}"#,
        )?;
        assert_eq!(parsed.appearance.density, Density::Compact);
        assert!(!parsed.appearance.reduce_motion);
        Ok(())
    }
}
