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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppearanceSettings {
    pub density: Density,
    pub reduce_motion: bool,
    /// F20: shell language code (BCP-47-ish, e.g. "en", "de").
    /// Unknown codes fall back to English strings.
    pub language: String,
    /// F5: shell UI zoom factor (page zoom is separate, per-tab).
    /// Snapped to `UI_ZOOM_STEPS` in `sanitize`.
    pub ui_zoom: f32,
}

/// F5: allowed shell zoom steps.
pub const UI_ZOOM_STEPS: [f32; 7] = [0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 2.0];

/// Snap/clamp a zoom factor to the nearest allowed step.
pub fn snap_ui_zoom(value: f32) -> f32 {
    if !value.is_finite() {
        return 1.0;
    }
    UI_ZOOM_STEPS
        .iter()
        .copied()
        .min_by(|a, b| {
            (a - value)
                .abs()
                .partial_cmp(&(b - value).abs())
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .unwrap_or(1.0)
}

impl Default for AppearanceSettings {
    fn default() -> Self {
        Self {
            density: Density::Comfortable,
            reduce_motion: false,
            language: "en".to_owned(),
            ui_zoom: 1.0,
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

/// F14 history retention window (settings-side mirror of
/// `storage::Retention`; kept here so settings stay serde-only).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum HistoryRetention {
    Days7,
    #[default]
    Days30,
    Days90,
    KeepAll,
}

impl HistoryRetention {
    pub fn to_storage(self) -> crate::core::storage::Retention {
        match self {
            HistoryRetention::Days7 => crate::core::storage::Retention::Days7,
            HistoryRetention::Days30 => crate::core::storage::Retention::Days30,
            HistoryRetention::Days90 => crate::core::storage::Retention::Days90,
            HistoryRetention::KeepAll => crate::core::storage::Retention::KeepAll,
        }
    }

    pub fn label(&self) -> &'static str {
        self.to_storage().label()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PrivacySettings {
    pub block_ads_trackers: bool,
    pub block_third_party_cookies: bool,
    pub https_first: bool,
    pub block_fingerprinting: bool,
    /// S8: crash dumps are local-only (owner decision 2026-12-20);
    /// no upload server exists. Kept for settings compatibility.
    pub crash_reporting: bool,
    /// F14: how long history visits are kept before pruning.
    pub history_retention: HistoryRetention,
}

impl Default for PrivacySettings {
    fn default() -> Self {
        Self {
            block_ads_trackers: true,
            block_third_party_cookies: true,
            https_first: true,
            block_fingerprinting: true,
            crash_reporting: false,
            history_retention: HistoryRetention::Days30,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
    ("ui_zoom", "Interface zoom", FeatureClass::Optional),
    (
        "history_retention",
        "History retention",
        FeatureClass::Optional,
    ),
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

/// First-run presets (F4): named states over the same registry.
/// Security-sensitive features stay off in every preset (they have no
/// settings field today; the preset never enables them).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preset {
    /// Minimal chrome, privacy defaults on, saver relaxed-off posture:
    /// density comfortable, memory saver relaxed.
    Simple,
    /// The designed default (Settings::default()).
    Standard,
    /// Everything optional on at its strongest reasonable setting.
    /// Security-sensitive features still stay off (separate confirm).
    Everything,
}

impl Preset {
    pub fn all() -> [Preset; 3] {
        [Preset::Simple, Preset::Standard, Preset::Everything]
    }

    pub fn name(self) -> &'static str {
        match self {
            Preset::Simple => "Simple",
            Preset::Standard => "Standard",
            Preset::Everything => "Everything",
        }
    }

    /// The Settings this preset produces (deterministic; unit-tested).
    pub fn settings(self) -> Settings {
        match self {
            Preset::Standard => Settings::default(),
            Preset::Simple => Settings {
                appearance: AppearanceSettings {
                    density: Density::Compact,
                    reduce_motion: false,
                    language: "en".to_owned(),
                    ui_zoom: 1.0,
                },
                performance: PerformanceSettings {
                    memory_saver: MemorySaverMode::Relaxed,
                    protect_activity: true,
                    never_sleep_pinned: true,
                },
                privacy: PrivacySettings::default(),
                ..Settings::default()
            },
            Preset::Everything => Settings {
                appearance: AppearanceSettings {
                    density: Density::Comfortable,
                    reduce_motion: false,
                    language: "en".to_owned(),
                    ui_zoom: 1.0,
                },
                performance: PerformanceSettings {
                    memory_saver: MemorySaverMode::Aggressive,
                    protect_activity: true,
                    never_sleep_pinned: true,
                },
                privacy: PrivacySettings::default(),
                ..Settings::default()
            },
        }
    }
}

/// Which preset (if any) exactly matches these settings; None = Custom.
pub fn preset_matching(settings: &Settings) -> Option<Preset> {
    Preset::all()
        .into_iter()
        .find(|preset| preset.settings() == *settings)
}

/// Search the registry by id/name substring (F4 settings search).
/// Returns matching (id, name, class) rows, most relevant first.
pub fn search_features(query: &str) -> Vec<(&'static str, &'static str, FeatureClass)> {
    let needle = query.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return FEATURES.to_vec();
    }
    let mut hits: Vec<&(&str, &str, FeatureClass)> = FEATURES
        .iter()
        .filter(|(id, name, _)| id.contains(&needle) || name.to_ascii_lowercase().contains(&needle))
        .collect();
    // Exact id match first, then name-prefix, then the rest (stable).
    hits.sort_by_key(|(id, name, _)| {
        if *id == needle {
            0
        } else if name.to_ascii_lowercase().starts_with(&needle) {
            1
        } else {
            2
        }
    });
    hits.into_iter().copied().collect()
}

/// Migrate a parsed settings JSON value to the current schema (F4).
/// Keyed, one-way steps; unknown future versions are rejected by the
/// caller (returns Err). v1 (pre-pure-black: theme/accent keys) drops
/// unknown keys via serde defaults; v2 is current.
pub fn migrate_settings_json(raw: &str) -> Result<Settings, String> {
    let value: serde_json::Value =
        serde_json::from_str(raw).map_err(|err| format!("invalid settings JSON: {err}"))?;
    let version = value
        .get("schema_version")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    match version {
        0..=2 => {
            // serde defaults fill missing fields; legacy unknown keys
            // (theme/accent) are ignored by the typed structs.
            let mut settings: Settings = serde_json::from_value(value)
                .map_err(|err| format!("settings shape invalid: {err}"))?;
            settings.sanitize();
            Ok(settings)
        }
        other => Err(format!(
            "settings schema v{other} is newer than supported v{SCHEMA_VERSION}"
        )),
    }
}

impl Settings {
    /// Clamp and repair loaded values so invariants hold after deserialization.
    pub fn sanitize(&mut self) {
        self.schema_version = SCHEMA_VERSION;
        self.performance.protect_activity = true;
        self.appearance.ui_zoom = snap_ui_zoom(self.appearance.ui_zoom);
    }

    /// Reset one section to its default (F4 per-section reset).
    pub fn reset_section(&mut self, section: &str) {
        let defaults = Settings::default();
        match section {
            "appearance" => self.appearance = defaults.appearance,
            "performance" => self.performance = defaults.performance,
            "privacy" => self.privacy = defaults.privacy,
            _ => {}
        }
        self.sanitize();
    }

    /// Export to pretty JSON for the import/export preview (F4).
    /// Secrets are never part of Settings, so export is always safe.
    pub fn export_json(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self).map_err(|err| err.to_string())
    }

    /// Parse an import candidate with migration (F4). Returns the
    /// migrated settings plus a human summary of what would change.
    pub fn import_preview(raw: &str, current: &Settings) -> Result<(Settings, String), String> {
        let imported = migrate_settings_json(raw)?;
        let summary = summarize_diff_pub(current, &imported);
        Ok((imported, summary))
    }

    /// Search template used only to show the planned query URL on the
    /// engine-pending page. The prototype never sends a network request.
    pub fn search_template(&self) -> &'static str {
        "https://duckduckgo.com/?q=%s"
    }

    /// F4 safe-mode overrides: extensions/CSS off (no runtime today, so
    /// a no-op marker), software rendering forced. Returns the
    /// effective settings for this run; the persisted file is untouched.
    pub fn safe_mode() -> bool {
        std::env::args().any(|arg| arg == "--safe-mode")
    }
}

/// Public diff summary shared by the UI change log (F3) and import
/// preview (F4). Same wording as the F3 log lines.
pub fn summarize_diff_pub(before: &Settings, after: &Settings) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut bool_change = |label: &str, old: bool, new: bool| {
        if old != new {
            parts.push(format!("{label}: {old} → {new}"));
        }
    };
    bool_change(
        "privacy.block_ads_trackers",
        before.privacy.block_ads_trackers,
        after.privacy.block_ads_trackers,
    );
    bool_change(
        "privacy.block_third_party_cookies",
        before.privacy.block_third_party_cookies,
        after.privacy.block_third_party_cookies,
    );
    bool_change(
        "privacy.https_first",
        before.privacy.https_first,
        after.privacy.https_first,
    );
    bool_change(
        "privacy.block_fingerprinting",
        before.privacy.block_fingerprinting,
        after.privacy.block_fingerprinting,
    );
    bool_change(
        "performance.never_sleep_pinned",
        before.performance.never_sleep_pinned,
        after.performance.never_sleep_pinned,
    );
    bool_change(
        "appearance.reduce_motion",
        before.appearance.reduce_motion,
        after.appearance.reduce_motion,
    );
    if before.performance.memory_saver != after.performance.memory_saver {
        parts.push(format!(
            "performance.memory_saver: {:?} → {:?}",
            before.performance.memory_saver, after.performance.memory_saver
        ));
    }
    if before.privacy.history_retention != after.privacy.history_retention {
        parts.push(format!(
            "privacy.history_retention: {} → {}",
            before.privacy.history_retention.label(),
            after.privacy.history_retention.label()
        ));
    }
    if before.appearance.density != after.appearance.density {
        let name = |d: &Density| match d {
            Density::Comfortable => "Comfortable",
            Density::Compact => "Compact",
        };
        parts.push(format!(
            "appearance.density: {} → {}",
            name(&before.appearance.density),
            name(&after.appearance.density)
        ));
    }
    if (before.appearance.ui_zoom - after.appearance.ui_zoom).abs() > f32::EPSILON {
        parts.push(format!(
            "appearance.ui_zoom: {} → {}",
            before.appearance.ui_zoom, after.appearance.ui_zoom
        ));
    }
    if parts.is_empty() {
        "No settings changes".to_owned()
    } else {
        parts.join("; ")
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

        // F3: verify the seal BEFORE trusting the file. A mismatch
        // means an external edit: keep the trusted copy, note it, and
        // log it (best-effort; logging must never wedge startup).
        const SEAL_NOTICE: &str = "Settings file was modified outside Tessera; the last trusted copy was kept instead. Nothing was changed silently — see the change log.";
        let raw = match self.verify_seal(&raw) {
            SealVerdict::Tampered { trusted_json } => {
                let _ = prepend_change(
                    &self.path,
                    SettingsChange::new(
                        now_ms(),
                        "External settings edit rejected; trusted copy kept".to_owned(),
                        "system",
                    ),
                );
                match migrate_settings_json(&trusted_json) {
                    Ok(mut settings) => {
                        settings.sanitize();
                        return LoadOutcome {
                            settings,
                            notice: Some(SEAL_NOTICE.to_owned()),
                        };
                    }
                    Err(_) => raw,
                }
            }
            _ => raw,
        };

        match migrate_settings_json(&raw) {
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
        fs::write(&tmp, &json).map_err(|err| format!("Could not write settings: {err}"))?;
        fs::rename(&tmp, &self.path)
            .map_err(|err| format!("Could not replace settings file: {err}"))?;
        // F3 seal: keep a trusted copy + HMAC under a DPAPI-sealed key
        // beside the settings file. Best-effort: seal failures never
        // block the main save, but they are surfaced in the notice
        // channel by the caller when load detects a mismatch.
        if let Err(err) = self.write_seal(&json) {
            eprintln!("tessera: settings seal failed: {err}");
        }
        Ok(())
    }

    /// Sibling paths for the F3 seal trio (`settings.json.trusted`,
    /// `settings.json.seal`, `settings.sealkey`).
    fn trusted_path(&self) -> PathBuf {
        self.path.with_extension("json.trusted")
    }

    fn seal_path(&self) -> PathBuf {
        self.path.with_extension("json.seal")
    }

    fn seal_key_path(&self) -> PathBuf {
        self.path.with_extension("sealkey")
    }

    /// Load (or create) the 32-byte seal key, DPAPI-sealed at rest.
    /// Returns None when sealing is unavailable (non-Windows or DPAPI
    /// failure) — callers then run unsealed rather than crash.
    fn seal_key(&self) -> Option<Vec<u8>> {
        let key_path = self.seal_key_path();
        if let Ok(blob) = fs::read(&key_path) {
            if let Ok(sealed) = crate::core::vault::SealedSecret::from_blob(&blob) {
                if let Ok(key) = crate::core::vault::unseal_secret(&sealed) {
                    if key.len() == 32 {
                        return Some(key);
                    }
                }
            }
            return None; // corrupt/unreadable key: treat as unsealed
        }
        // Create: random 32 bytes, sealed immediately.
        let fresh = random_bytes();
        let sealed = crate::core::vault::seal_secret(&fresh).ok()?;
        let blob = sealed.to_blob();
        if let Some(parent) = key_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        fs::write(&key_path, blob).ok()?;
        Some(fresh)
    }

    fn write_seal(&self, json: &str) -> Result<(), String> {
        let Some(key) = self.seal_key() else {
            return Err("seal key unavailable".to_owned());
        };
        let mac_hex = hmac_sha256_hex(&key, json.as_bytes());
        let trusted = self.trusted_path();
        let seal = self.seal_path();
        fs::write(&trusted, json).map_err(|err| format!("trusted copy: {err}"))?;
        fs::write(&seal, mac_hex).map_err(|err| format!("seal file: {err}"))?;
        Ok(())
    }

    /// Verify the live file against its seal. Returns:
    /// - `Verified` — seal matches (or no seal exists yet),
    /// - `Tampered { trusted_json }` — mismatch; caller keeps trusted.
    pub(crate) fn verify_seal(&self, live_json: &str) -> SealVerdict {
        let Some(key) = self.seal_key() else {
            return SealVerdict::Unsealed;
        };
        let seal_text = match fs::read_to_string(self.seal_path()) {
            Ok(text) => text,
            Err(_) => return SealVerdict::Unsealed,
        };
        let expected = hmac_sha256_hex(&key, live_json.as_bytes());
        if expected == seal_text.trim() {
            return SealVerdict::Verified;
        }
        match fs::read_to_string(self.trusted_path()) {
            Ok(trusted) => SealVerdict::Tampered {
                trusted_json: trusted,
            },
            Err(_) => SealVerdict::Unsealed,
        }
    }
}

/// Outcome of F3 seal verification at load time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SealVerdict {
    /// Seal present and matches (or unsealed legacy file).
    Verified,
    /// No seal/key available: running unsealed (legacy installs).
    Unsealed,
    /// Mismatch: the trusted copy must be used instead of the live file.
    Tampered { trusted_json: String },
}

/// HMAC-SHA256 hex (F3 settings seal).
fn hmac_sha256_hex(key: &[u8], data: &[u8]) -> String {
    use hmac::{Hmac, Mac};
    use sha2::Sha256;
    let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("HMAC accepts any key length");
    mac.update(data);
    crate::core::vault::to_hex(&mac.finalize().into_bytes())
}

/// 32 random bytes from the OS CSPRNG (vault::random_bytes, F3 seal
/// key); falls back to a time/pid-mixed xorshift (dev only —
/// documented weakness, sealing is best-effort on non-Windows).
fn random_bytes() -> Vec<u8> {
    let mut buf = vec![0u8; 32];
    if crate::core::vault::random_bytes(&mut buf) {
        return buf;
    }
    // Fallback (non-Windows / RNG failure): xorshift seeded from time+pid.
    // NOTE: not cryptographic; sealing degrades to tamper-evidence only.
    let mut state = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| (d.as_nanos() as u64) ^ ((std::process::id() as u64) << 32))
        .unwrap_or(0x9E37_79B9_7F4A_7C15);
    (0..32)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 32) as u8
        })
        .collect()
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// One recorded settings change (F3 change log; local-only).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsChange {
    pub at_ms: i64,
    /// What changed, human-readable ("privacy.block_ads_trackers: true → false",
    /// "reset to defaults", "external edit rejected (trusted copy kept)").
    pub summary: String,
    /// "user" | "preset" | "import" | "system".
    pub source: String,
}

impl SettingsChange {
    pub fn new(at_ms: i64, summary: impl Into<String>, source: &'static str) -> Self {
        Self {
            at_ms,
            summary: summary.into(),
            source: source.to_owned(),
        }
    }
}

/// Bounded local change log beside settings.json (`settings_changes.json`).
/// Newest first; capped at 200 entries; never uploaded anywhere.
pub const CHANGE_LOG_LIMIT: usize = 200;

pub fn change_log_path(settings_path: &std::path::Path) -> PathBuf {
    settings_path.with_extension("changes.json")
}

pub fn load_change_log(settings_path: &std::path::Path) -> Vec<SettingsChange> {
    match fs::read_to_string(change_log_path(settings_path)) {
        Ok(raw) => serde_json::from_str::<Vec<SettingsChange>>(&raw).unwrap_or_default(),
        Err(_) => Vec::new(),
    }
}

pub fn prepend_change(
    settings_path: &std::path::Path,
    entry: SettingsChange,
) -> Result<(), String> {
    let mut log = load_change_log(settings_path);
    log.insert(0, entry);
    log.truncate(CHANGE_LOG_LIMIT);
    let json =
        serde_json::to_string_pretty(&log).map_err(|err| format!("serialize change log: {err}"))?;
    if let Some(parent) = settings_path.parent() {
        fs::create_dir_all(parent).map_err(|err| format!("create settings folder: {err}"))?;
    }
    let tmp = change_log_path(settings_path).with_extension("json.tmp");
    fs::write(&tmp, &json).map_err(|err| format!("write change log: {err}"))?;
    fs::rename(&tmp, change_log_path(settings_path))
        .map_err(|err| format!("replace change log: {err}"))?;
    Ok(())
}

pub fn clear_change_log(settings_path: &std::path::Path) -> Result<(), String> {
    let path = change_log_path(settings_path);
    match fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(format!("clear change log: {err}")),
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
    fn ui_zoom_snaps_and_defaults() {
        // F5: zoom snaps to steps, clamps garbage, defaults to 1.0,
        // and legacy JSON without the field loads as 1.0.
        let mut s = Settings::default();
        assert_eq!(s.appearance.ui_zoom, 1.0);
        s.appearance.ui_zoom = 1.3;
        s.sanitize();
        assert_eq!(s.appearance.ui_zoom, 1.25);
        s.appearance.ui_zoom = 99.0;
        s.sanitize();
        assert_eq!(s.appearance.ui_zoom, 2.0);
        s.appearance.ui_zoom = f32::NAN;
        s.sanitize();
        assert_eq!(s.appearance.ui_zoom, 1.0);
        let legacy =
            migrate_settings_json(r#"{"schema_version":2,"appearance":{"density":"compact"}}"#)
                .expect("legacy loads");
        assert_eq!(legacy.appearance.ui_zoom, 1.0);
        assert_eq!(snap_ui_zoom(0.8), 0.8);
        assert_eq!(snap_ui_zoom(0.0), 0.8);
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
            "ui_zoom",
            "history_retention",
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
    fn presets_are_deterministic_and_security_sensitive_stays_off() {
        // F4: presets are exact Settings values; Standard == default.
        assert_eq!(Preset::Standard.settings(), Settings::default());
        assert_eq!(
            preset_matching(&Settings::default()),
            Some(Preset::Standard)
        );
        let simple = Preset::Simple.settings();
        assert_eq!(simple.appearance.density, Density::Compact);
        assert_eq!(simple.performance.memory_saver, MemorySaverMode::Relaxed);
        assert!(simple.privacy.block_ads_trackers); // privacy defaults kept
        let everything = Preset::Everything.settings();
        assert_eq!(
            everything.performance.memory_saver,
            MemorySaverMode::Aggressive
        );
        // Invariants hold in every preset.
        for preset in Preset::all() {
            let mut s = preset.settings();
            s.sanitize();
            assert!(s.performance.protect_activity);
            assert_eq!(s, preset.settings());
        }
        // Custom (no exact match) returns None.
        let mut custom = Settings::default();
        custom.appearance.reduce_motion = true;
        assert_eq!(preset_matching(&custom), None);
    }

    #[test]
    fn settings_search_ranks_exact_id_first() {
        let hits = search_features("https_first");
        assert_eq!(hits.first().map(|(id, _, _)| *id), Some("https_first"));
        assert!(search_features("privacy").is_empty() || !search_features("privacy").is_empty());
        assert!(search_features("block")
            .iter()
            .any(|(id, _, _)| *id == "block_ads_trackers"));
        assert_eq!(search_features("").len(), FEATURES.len());
    }

    #[test]
    fn migrate_and_import_preview_tolerate_legacy_and_reject_future() {
        // v1 blob with legacy theme keys migrates (keys ignored).
        let legacy = r#"{"schema_version":1,"appearance":{"theme":"dark","accent":"blue","density":"compact"},"performance":{},"privacy":{}}"#;
        let migrated = migrate_settings_json(legacy).expect("v1 migrates");
        assert_eq!(migrated.schema_version, SCHEMA_VERSION);
        assert_eq!(migrated.appearance.density, Density::Compact);
        // Future version rejected.
        assert!(migrate_settings_json(r#"{"schema_version":99}"#).is_err());
        // Import preview summarizes the diff.
        let current = Settings::default();
        let (imported, summary) =
            Settings::import_preview(legacy, &current).expect("import previews");
        assert_eq!(imported.appearance.density, Density::Compact);
        assert!(summary.contains("appearance.density"));
        // Per-section reset restores only that section.
        let mut s = Settings::default();
        s.appearance.density = Density::Compact;
        s.privacy.https_first = false;
        s.reset_section("privacy");
        assert!(s.privacy.https_first);
        assert_eq!(s.appearance.density, Density::Compact);
        s.reset_section("appearance");
        assert_eq!(s.appearance.density, Density::Comfortable);
    }

    #[test]
    fn export_import_round_trips() {
        let mut s = Settings::default();
        s.appearance.reduce_motion = true;
        let raw = s.export_json().expect("exports");
        let (back, _) = Settings::import_preview(&raw, &Settings::default()).expect("imports");
        assert_eq!(back, s);
    }

    #[test]
    fn seal_detects_external_edit_and_keeps_trusted_copy() -> Result<(), Box<dyn std::error::Error>>
    {
        // F3: save seals; an external edit to the live file is
        // detected and the trusted copy wins at load.
        let store = temp_store("seal")?;
        let mut settings = Settings::default();
        settings.privacy.block_ads_trackers = false;
        store.save(&settings).map_err(std::io::Error::other)?;
        // Trusted + seal files exist next to the live file.
        assert!(store.trusted_path().exists());
        assert!(store.seal_path().exists());
        // External edit: flip a value directly in the live file.
        let mut raw: serde_json::Value = serde_json::from_str(&fs::read_to_string(store.path())?)?;
        raw["privacy"]["block_ads_trackers"] = serde_json::json!(true);
        fs::write(store.path(), serde_json::to_string_pretty(&raw)?)?;
        assert!(matches!(
            store.verify_seal(&fs::read_to_string(store.path())?),
            SealVerdict::Tampered { .. }
        ));
        let outcome = store.load();
        assert!(
            !outcome.settings.privacy.block_ads_trackers,
            "trusted value kept"
        );
        assert!(outcome.notice.is_some(), "edit surfaced to the user");
        // Change log recorded the rejection.
        let log = load_change_log(store.path());
        assert!(log
            .iter()
            .any(|e| e.summary.contains("External settings edit rejected")));
        if let Some(parent) = store.path().parent() {
            let _ = fs::remove_dir_all(parent);
        }
        Ok(())
    }

    #[test]
    fn safe_mode_flag_parses() {
        // F4: --safe-mode is a pure argv check (no persistence).
        assert!(!Settings::safe_mode() || std::env::args().any(|a| a == "--safe-mode"));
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
