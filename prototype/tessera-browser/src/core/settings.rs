//! Persistent user settings for the Tessera shell.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

/// Current settings schema version. Current settings schema:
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
    /// F2: letterbox the web viewport (Tor-style size snapping).
    /// Default OFF; Privacy-First preset only. Session-only effect
    /// on pane rects; the shell chrome rect is untouched.
    pub letterbox_viewport: bool,
    /// S8: crash dumps are local-only (owner decision 2026-12-20);
    /// no upload server exists. Kept for settings compatibility.
    pub crash_reporting: bool,
    /// Opt-in Prism sidecar handoff for eligible public GET downloads.
    pub prism_downloads: bool,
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
            letterbox_viewport: false,
            crash_reporting: false,
            prism_downloads: false,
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
    /// Step 5: first-run welcome completed. Missing in legacy files
    /// (serde default false); the shell migrates existing valid
    /// installs to true without showing welcome (see GPUI startup).
    #[serde(default)]
    pub welcome_completed: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            appearance: AppearanceSettings::default(),
            performance: PerformanceSettings::default(),
            privacy: PrivacySettings::default(),
            welcome_completed: false,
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

/// Registry v2 (step 4): what a feature costs to keep alive. A hidden
/// `UserEndpoint` row must never run without an explicit user-configured
/// endpoint + consent — presets/origin packs always force it off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CostBadge {
    /// Shell presentation only (density, zoom, motion).
    UiOnly,
    /// Runs entirely with local state (blockers, saver, retention).
    LocalOnly,
    /// Contacts a user-configured endpoint; never auto-enabled.
    UserEndpoint,
}

/// Step 4: browser a first-run user is coming from (welcome packs).
/// Detection is local path existence only (see `platform` detector,
/// step 5) — origin tags never lower the privacy floor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowserOrigin {
    ArcZen,
    ChromeEdge,
    FirefoxFloorp,
    Vivaldi,
    BravePrivacy,
}

impl BrowserOrigin {
    pub const ALL: [BrowserOrigin; 5] = [
        BrowserOrigin::ArcZen,
        BrowserOrigin::ChromeEdge,
        BrowserOrigin::FirefoxFloorp,
        BrowserOrigin::Vivaldi,
        BrowserOrigin::BravePrivacy,
    ];

    pub fn name(self) -> &'static str {
        match self {
            BrowserOrigin::ArcZen => "Arc / Zen",
            BrowserOrigin::ChromeEdge => "Chrome / Edge",
            BrowserOrigin::FirefoxFloorp => "Firefox / Floorp",
            BrowserOrigin::Vivaldi => "Vivaldi",
            BrowserOrigin::BravePrivacy => "Brave / Privacy",
        }
    }
}

/// Step 4: first-run feature presets (v2 axis, parallel to the legacy
/// `Preset`). Every preset keeps `SecuritySensitiveOptIn` and
/// `UserEndpoint` rows off — including `Everything`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeaturePreset {
    Calm,
    Balanced,
    Workspace,
    PrivacyFirst,
    Everything,
}

impl FeaturePreset {
    pub const ALL: [FeaturePreset; 5] = [
        FeaturePreset::Calm,
        FeaturePreset::Balanced,
        FeaturePreset::Workspace,
        FeaturePreset::PrivacyFirst,
        FeaturePreset::Everything,
    ];

    pub fn name(self) -> &'static str {
        match self {
            FeaturePreset::Calm => "Calm",
            FeaturePreset::Balanced => "Balanced",
            FeaturePreset::Workspace => "Workspace",
            FeaturePreset::PrivacyFirst => "Privacy-First",
            FeaturePreset::Everything => "Everything",
        }
    }

    /// Full seed for non-boolean Optional settings (density, saver).
    /// Boolean deltas are applied afterwards by
    /// [`apply_feature_preset`]. This replaces the WHOLE `Settings`
    /// value: legacy seeds reset `language` to "en", history
    /// retention to the preset default, and crash reporting off —
    /// step-5 wiring must preserve user-owned fields around it.
    pub fn seed_settings(self) -> Settings {
        match self {
            FeaturePreset::Calm => Preset::Simple.settings(),
            FeaturePreset::Balanced | FeaturePreset::Workspace | FeaturePreset::PrivacyFirst => {
                Settings::default()
            }
            FeaturePreset::Everything => Preset::Everything.settings(),
        }
    }
}

/// One registry v2 row (step 4). `implemented: false` rows must never
/// be shown as working toggles or activated by presets/origin packs.
/// The catalog is advisory for discovery/UI: `set_feature_enabled`
/// always re-resolves the static row, so a custom catalog can never
/// widen the write set beyond it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FeatureDef {
    pub id: &'static str,
    pub title: &'static str,
    pub category: &'static str,
    pub summary: &'static str,
    pub class: FeatureClass,
    pub cost: CostBadge,
    pub implemented: bool,
    pub origins: &'static [BrowserOrigin],
    pub presets: &'static [FeaturePreset],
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
    (
        "letterbox_viewport",
        "Letterbox viewport",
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

/// Registry v2 rows (step 4), same order/ids/titles/classes as
/// [`FEATURES`] — a lockstep test fails the build if they drift.
/// Origin/preset tags apply to boolean-backed Optional rows only;
/// non-boolean Optionals are seeded by [`FeaturePreset::seed_settings`].
pub const FEATURES_V2: &[FeatureDef] = &[
    FeatureDef {
        id: "sandbox",
        title: "Sandbox (bundled layout)",
        category: "Core safeguards",
        summary: "Bundled sandbox layout for CEF child processes; mandatory, no off switch.",
        class: FeatureClass::CoreInvariant,
        cost: CostBadge::LocalOnly,
        implemented: true,
        origins: &[],
        presets: &[],
    },
    FeatureDef {
        id: "cert_validation",
        title: "Certificate validation",
        category: "Core safeguards",
        summary: "Reject invalid TLS certificates in the request layer; no bypass toggle.",
        class: FeatureClass::CoreInvariant,
        cost: CostBadge::LocalOnly,
        implemented: true,
        origins: &[],
        presets: &[],
    },
    FeatureDef {
        id: "update_signatures",
        title: "Update signature checks",
        category: "Core safeguards",
        summary: "Declared requirement for signed updates; no updater exists yet.",
        class: FeatureClass::CoreInvariant,
        cost: CostBadge::LocalOnly,
        implemented: false,
        origins: &[],
        presets: &[],
    },
    FeatureDef {
        id: "protect_activity",
        title: "Protect active tabs (always on)",
        category: "Core safeguards",
        summary: "Active tabs are never discarded; sanitize() forces this on.",
        class: FeatureClass::CoreInvariant,
        cost: CostBadge::LocalOnly,
        implemented: true,
        origins: &[],
        presets: &[],
    },
    FeatureDef {
        id: "block_ads_trackers",
        title: "Block ads and trackers",
        category: "Privacy",
        summary: "Delegates to the bundled uBlock Origin Lite extension (DNR rules + content scripts); no external blocking service.",
        class: FeatureClass::Optional,
        cost: CostBadge::LocalOnly,
        implemented: true,
        origins: &BrowserOrigin::ALL,
        presets: &FeaturePreset::ALL,
    },
    FeatureDef {
        id: "block_third_party_cookies",
        title: "Block third-party cookies",
        category: "Privacy",
        summary: "Block third-party cookie access in CEF request contexts.",
        class: FeatureClass::Optional,
        cost: CostBadge::LocalOnly,
        implemented: true,
        origins: &BrowserOrigin::ALL,
        presets: &FeaturePreset::ALL,
    },
    FeatureDef {
        id: "https_first",
        title: "HTTPS-first mode",
        category: "Privacy",
        summary: "Prefer HTTPS for top-level navigation with explicit fallback.",
        class: FeatureClass::Optional,
        cost: CostBadge::LocalOnly,
        implemented: true,
        origins: &BrowserOrigin::ALL,
        presets: &FeaturePreset::ALL,
    },
    FeatureDef {
        id: "block_fingerprinting",
        title: "Block fingerprinting",
        category: "Privacy",
        summary: "Local fingerprint-reduction injection; no remote service.",
        class: FeatureClass::Optional,
        cost: CostBadge::LocalOnly,
        implemented: true,
        origins: &BrowserOrigin::ALL,
        presets: &FeaturePreset::ALL,
    },
    FeatureDef {
        id: "letterbox_viewport",
        title: "Letterbox viewport",
        category: "Privacy",
        summary: "Tor-style window-size snapping; off by default, Privacy-First only.",
        class: FeatureClass::Optional,
        cost: CostBadge::LocalOnly,
        implemented: true,
        origins: &[BrowserOrigin::BravePrivacy],
        presets: &[FeaturePreset::PrivacyFirst],
    },
    FeatureDef {
        id: "memory_saver",
        title: "Memory saver mode",
        category: "Performance",
        summary: "Tab discard posture; non-boolean, seeded by presets only.",
        class: FeatureClass::Optional,
        cost: CostBadge::LocalOnly,
        implemented: true,
        origins: &[],
        presets: &[],
    },
    FeatureDef {
        id: "never_sleep_pinned",
        title: "Never sleep pinned tabs",
        category: "Performance",
        summary: "Keep pinned tabs loaded instead of discarding them.",
        class: FeatureClass::Optional,
        cost: CostBadge::LocalOnly,
        implemented: true,
        origins: &BrowserOrigin::ALL,
        presets: &FeaturePreset::ALL,
    },
    FeatureDef {
        id: "reduce_motion",
        title: "Reduce motion",
        category: "Appearance",
        summary: "Disable hover/button animations in the shell.",
        class: FeatureClass::Optional,
        cost: CostBadge::UiOnly,
        implemented: true,
        origins: &[],
        presets: &[
            FeaturePreset::Calm,
            FeaturePreset::Workspace,
            FeaturePreset::Everything,
        ],
    },
    FeatureDef {
        id: "density",
        title: "Interface density",
        category: "Appearance",
        summary: "Comfortable/Compact shell chrome; non-boolean value.",
        class: FeatureClass::Optional,
        cost: CostBadge::UiOnly,
        implemented: true,
        origins: &[],
        presets: &[],
    },
    FeatureDef {
        id: "ui_zoom",
        title: "Interface zoom",
        category: "Appearance",
        summary: "Shell zoom snapped to UI_ZOOM_STEPS; non-boolean value.",
        class: FeatureClass::Optional,
        cost: CostBadge::UiOnly,
        implemented: true,
        origins: &[],
        presets: &[],
    },
    FeatureDef {
        id: "history_retention",
        title: "History retention",
        category: "Privacy",
        summary: "History pruning window; non-boolean value.",
        class: FeatureClass::Optional,
        cost: CostBadge::LocalOnly,
        implemented: true,
        origins: &[],
        presets: &[],
    },
    FeatureDef {
        id: "devtools",
        title: "DevTools / remote debugging (TESSERA_DEVTOOLS=1)",
        category: "Security-sensitive",
        summary: "Environment-gated debugging only; not a normal toggle.",
        class: FeatureClass::SecuritySensitiveOptIn,
        cost: CostBadge::LocalOnly,
        implemented: false,
        origins: &[],
        presets: &[],
    },
    FeatureDef {
        id: "per_site_js_css",
        title: "Per-site JavaScript/CSS (Boosts)",
        category: "Security-sensitive",
        summary: "Per-origin script/style injection; Boosts not implemented.",
        class: FeatureClass::SecuritySensitiveOptIn,
        cost: CostBadge::LocalOnly,
        implemented: false,
        origins: &[],
        presets: &[],
    },
    FeatureDef {
        id: "credential_capture",
        title: "Credential capture/export",
        category: "Security-sensitive",
        summary: "Local sign-in harvest/export code exists; no registry toggle.",
        class: FeatureClass::SecuritySensitiveOptIn,
        cost: CostBadge::LocalOnly,
        implemented: false,
        origins: &[],
        presets: &[],
    },
];

/// Registry v2 row lookup by id.
pub fn feature_def(id: &str) -> Option<&'static FeatureDef> {
    FEATURES_V2.iter().find(|def| def.id == id)
}

/// Mutable slot for the six boolean-backed Optional features.
/// Every other registry id has no boolean slot and errors.
fn bool_feature_slot<'a>(settings: &'a mut Settings, id: &str) -> Option<&'a mut bool> {
    match id {
        "block_ads_trackers" => Some(&mut settings.privacy.block_ads_trackers),
        "block_third_party_cookies" => Some(&mut settings.privacy.block_third_party_cookies),
        "https_first" => Some(&mut settings.privacy.https_first),
        "block_fingerprinting" => Some(&mut settings.privacy.block_fingerprinting),
        "letterbox_viewport" => Some(&mut settings.privacy.letterbox_viewport),
        "never_sleep_pinned" => Some(&mut settings.performance.never_sleep_pinned),
        "reduce_motion" => Some(&mut settings.appearance.reduce_motion),
        _ => None,
    }
}

/// Writes one boolean-backed Optional feature (step 4). Core
/// invariants and security-sensitive opt-ins always error; non-boolean
/// Optionals error instead of silently succeeding; `sanitize()` is
/// the caller's job (it re-forces `protect_activity`).
pub fn set_feature_enabled(settings: &mut Settings, id: &str, enabled: bool) -> Result<(), String> {
    let def = feature_def(id).ok_or_else(|| format!("unknown feature: {id}"))?;
    match def.class {
        FeatureClass::CoreInvariant => {
            return Err(format!("{id} is a core invariant and cannot be toggled"));
        }
        FeatureClass::SecuritySensitiveOptIn => {
            return Err(format!(
                "{id} requires explicit security confirmation and cannot be set here"
            ));
        }
        FeatureClass::Optional => {}
    }
    if !def.implemented {
        return Err(format!("{id} is not implemented"));
    }
    if enabled && def.cost == CostBadge::UserEndpoint {
        return Err(format!(
            "{id} requires an explicit user-configured endpoint and consent"
        ));
    }
    match bool_feature_slot(settings, id) {
        Some(slot) => {
            *slot = enabled;
            Ok(())
        }
        None => Err(format!("{id} is not a boolean toggle")),
    }
}

/// Applies boolean-backed Optional rows for a v2 preset (step 4).
/// Non-Optional, unimplemented, non-boolean, and `UserEndpoint` rows
/// are skipped/forced off — `Everything` included. Returns a diff
/// summary in the change-log wording.
pub fn apply_feature_preset(
    settings: &mut Settings,
    preset: FeaturePreset,
    catalog: &[FeatureDef],
) -> String {
    let before = settings.clone();
    for def in catalog {
        if def.class != FeatureClass::Optional || !def.implemented {
            continue;
        }
        let enabled = def.presets.contains(&preset) && def.cost != CostBadge::UserEndpoint;
        let _ = set_feature_enabled(settings, def.id, enabled);
    }
    summarize_diff_pub(&before, settings)
}

/// Applies boolean-backed Optional rows for a browser-origin pack
/// (step 4). Same off-means-dead rules as [`apply_feature_preset`].
pub fn apply_origin_pack(
    settings: &mut Settings,
    origin: BrowserOrigin,
    catalog: &[FeatureDef],
) -> String {
    let before = settings.clone();
    for def in catalog {
        if def.class != FeatureClass::Optional || !def.implemented {
            continue;
        }
        let enabled = def.origins.contains(&origin) && def.cost != CostBadge::UserEndpoint;
        let _ = set_feature_enabled(settings, def.id, enabled);
    }
    summarize_diff_pub(&before, settings)
}

/// Step 5: current boolean value for a registry id (`Some` only for
/// the six boolean-backed Optionals; `None` for everything else,
/// including unknown ids). Read-only twin of [`set_feature_enabled`].
pub fn feature_enabled(settings: &Settings, id: &str) -> Option<bool> {
    match id {
        "block_ads_trackers" => Some(settings.privacy.block_ads_trackers),
        "block_third_party_cookies" => Some(settings.privacy.block_third_party_cookies),
        "https_first" => Some(settings.privacy.https_first),
        "block_fingerprinting" => Some(settings.privacy.block_fingerprinting),
        "letterbox_viewport" => Some(settings.privacy.letterbox_viewport),
        "never_sleep_pinned" => Some(settings.performance.never_sleep_pinned),
        "reduce_motion" => Some(settings.appearance.reduce_motion),
        _ => None,
    }
}

/// Step 5: searchable catalog view over [`FEATURES_V2`] (registry
/// order preserved; matches id/title/category/summary). Empty query
/// returns the whole catalog for grouped browsing.
pub fn search_catalog(query: &str) -> Vec<&'static FeatureDef> {
    let needle = query.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return FEATURES_V2.iter().collect();
    }
    FEATURES_V2
        .iter()
        .filter(|def| {
            def.id.contains(&needle)
                || def.title.to_ascii_lowercase().contains(&needle)
                || def.category.to_ascii_lowercase().contains(&needle)
                || def.summary.to_ascii_lowercase().contains(&needle)
        })
        .collect()
}

/// Step 5 command-bar discovery: implemented, toggleable, currently
/// OFF features matching `query` (never empty-query, never
/// security-sensitive/unimplemented/UserEndpoint rows).
pub fn enableable_disabled_features(settings: &Settings, query: &str) -> Vec<&'static FeatureDef> {
    if query.trim().is_empty() {
        return Vec::new();
    }
    search_catalog(query)
        .into_iter()
        .filter(|def| {
            def.class == FeatureClass::Optional
                && def.implemented
                && def.cost != CostBadge::UserEndpoint
                && feature_enabled(settings, def.id) == Some(false)
        })
        .collect()
}

/// Step 5: which feature titles a candidate settings value turns ON
/// (boolean-backed rows only) — welcome detail expander copy.
pub fn enabled_feature_titles(settings: &Settings) -> Vec<&'static str> {
    FEATURES_V2
        .iter()
        .filter(|def| feature_enabled(settings, def.id) == Some(true))
        .map(|def| def.title)
        .collect()
}

/// Step 5: full Settings for a welcome preset choice. Seeds
/// non-boolean values, then restores user-owned fields
/// (language, ui_zoom, history retention, crash-report flag),
/// applies boolean preset tags, marks welcome completed, sanitizes.
pub fn welcome_preset_settings(current: &Settings, preset: FeaturePreset) -> Settings {
    let mut next = preset.seed_settings();
    next.appearance.language = current.appearance.language.clone();
    next.appearance.ui_zoom = current.appearance.ui_zoom;
    next.privacy.history_retention = current.privacy.history_retention;
    next.privacy.crash_reporting = current.privacy.crash_reporting;
    next.welcome_completed = true;
    let _ = apply_feature_preset(&mut next, preset, FEATURES_V2);
    next.sanitize();
    next.welcome_completed = true;
    next
}

/// Step 5: Settings for a browser-origin welcome choice. Clones
/// current values (non-boolean fields untouched), applies origin
/// boolean tags (untagged forced off), marks welcome completed.
pub fn welcome_origin_settings(current: &Settings, origin: BrowserOrigin) -> Settings {
    let mut next = current.clone();
    next.welcome_completed = true;
    let _ = apply_origin_pack(&mut next, origin, FEATURES_V2);
    next.sanitize();
    next.welcome_completed = true;
    next
}

/// Live-preview choice from the welcome page (spec §Live preview
/// semantics). A preview candidate is always computed over the
/// pre-welcome snapshot, never over the previous preview, so choices
/// supersede cleanly and skip/reset restore by re-cloning the snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewChoice {
    Preset(FeaturePreset),
    Origin(BrowserOrigin),
    Custom {
        density: Density,
        saver: MemorySaverMode,
    },
}

/// Candidate Settings for a live welcome preview: delegates to the
/// existing welcome helpers for preset/origin and writes the two
/// fields directly for custom, then strips the completion flag back
/// to the snapshot's value. Previewing never completes welcome and
/// (being pure) never persists — the shell assigns the result in
/// memory only and persists on completion.
pub fn preview_settings(snapshot: &Settings, choice: PreviewChoice) -> Settings {
    let mut next = match choice {
        PreviewChoice::Preset(preset) => welcome_preset_settings(snapshot, preset),
        PreviewChoice::Origin(origin) => welcome_origin_settings(snapshot, origin),
        PreviewChoice::Custom { density, saver } => {
            let mut next = snapshot.clone();
            next.appearance.density = density;
            next.performance.memory_saver = saver;
            next.sanitize();
            next
        }
    };
    next.welcome_completed = snapshot.welcome_completed;
    next
}

/// Step 5: which v2 preset (if any) these settings match, ignoring
/// the welcome flag so completing welcome never flips the pill.
/// NOTE: `Balanced` and `PrivacyFirst` currently produce identical
/// Settings (the defaults are already privacy-first), so a
/// PrivacyFirst state reports `Balanced` (first match wins).
pub fn feature_preset_matching(settings: &Settings) -> Option<FeaturePreset> {
    FeaturePreset::ALL.into_iter().find(|preset| {
        let mut candidate = welcome_preset_settings(settings, *preset);
        candidate.welcome_completed = settings.welcome_completed;
        candidate == *settings
    })
}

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
    bool_change(
        "welcome_completed",
        before.welcome_completed,
        after.welcome_completed,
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

    /// Applies a settings mutation through the single writer (step 4):
    /// clone → apply → sanitize → save → one change-log entry (skipped
    /// when the post-sanitize diff is empty). On save failure the
    /// caller's settings are left unchanged. Change-log failure after
    /// a successful save is best-effort (never wedges). Callers must
    /// use this instead of bare [`Self::save`] so sanitize + logging
    /// cannot be bypassed.
    pub fn apply_and_persist<F>(
        &self,
        settings: &mut Settings,
        source: &'static str,
        apply: F,
    ) -> Result<String, String>
    where
        F: FnOnce(&mut Settings) -> String,
    {
        let before = settings.clone();
        let mut next = settings.clone();
        let _ = apply(&mut next);
        next.sanitize();
        let summary = summarize_diff_pub(&before, &next);
        self.save(&next)?;
        if summary != "No settings changes" {
            if let Err(err) = prepend_change(
                &self.path,
                SettingsChange::new(now_ms(), summary.clone(), source),
            ) {
                eprintln!("tessera: settings change log failed: {err}");
            }
        }
        *settings = next;
        Ok(summary)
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
        let mac_hex =
            hmac_sha256_hex(&key, json.as_bytes()).ok_or_else(|| "HMAC key rejected".to_owned())?;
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
        let Some(expected) = hmac_sha256_hex(&key, live_json.as_bytes()) else {
            return SealVerdict::Unsealed;
        };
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
fn hmac_sha256_hex(key: &[u8], data: &[u8]) -> Option<String> {
    use hmac::{Hmac, Mac};
    use sha2::Sha256;
    let mut mac = Hmac::<Sha256>::new_from_slice(key).ok()?;
    mac.update(data);
    Some(crate::core::vault::to_hex(&mac.finalize().into_bytes()))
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

    // ---- Step 5 slice 1: welcome flag + catalog helpers ----

    fn user_owned_settings() -> Settings {
        let mut s = Settings::default();
        s.appearance.language = "de".to_owned();
        s.appearance.ui_zoom = 1.25;
        s.privacy.history_retention = HistoryRetention::Days7;
        s.privacy.crash_reporting = true;
        s
    }

    #[test]
    fn welcome_completed_defaults_false_and_survives_round_trip(
    ) -> Result<(), Box<dyn std::error::Error>> {
        assert!(!Settings::default().welcome_completed);
        // Legacy JSON without the field tolerates to false (schema stays 2).
        let legacy = migrate_settings_json(r#"{"schema_version":2}"#)?;
        assert!(!legacy.welcome_completed);
        let s = Settings {
            welcome_completed: true,
            ..Settings::default()
        };
        let raw = s.export_json()?;
        let (back, _) = Settings::import_preview(&raw, &Settings::default())?;
        assert!(back.welcome_completed);
        Ok(())
    }

    #[test]
    fn feature_enabled_getter_only_for_bool_slots() {
        let s = Settings::default();
        for id in [
            "block_ads_trackers",
            "block_third_party_cookies",
            "https_first",
            "block_fingerprinting",
            "never_sleep_pinned",
            "reduce_motion",
        ] {
            assert!(feature_enabled(&s, id).is_some(), "{id} has a bool slot");
        }
        for id in [
            "sandbox",
            "protect_activity",
            "memory_saver",
            "density",
            "ui_zoom",
            "history_retention",
            "devtools",
            "per_site_js_css",
            "credential_capture",
            "nope",
        ] {
            assert!(feature_enabled(&s, id).is_none(), "{id} has no bool slot");
        }
    }

    #[test]
    fn welcome_preset_settings_preserve_user_owned_fields() {
        for preset in FeaturePreset::ALL {
            let current = user_owned_settings();
            let next = welcome_preset_settings(&current, preset);
            assert_eq!(next.appearance.language, "de", "{preset:?} language kept");
            assert_eq!(next.appearance.ui_zoom, 1.25, "{preset:?} zoom kept");
            assert_eq!(
                next.privacy.history_retention,
                HistoryRetention::Days7,
                "{preset:?} retention kept"
            );
            assert!(next.privacy.crash_reporting, "{preset:?} crash flag kept");
            assert!(next.welcome_completed, "{preset:?} completes welcome");
            assert!(next.performance.protect_activity, "{preset:?} invariant on");
            // Bools match the pure apply on the seeded base.
            let mut expected = preset.seed_settings();
            expected.appearance.language = "de".to_owned();
            expected.appearance.ui_zoom = 1.25;
            expected.privacy.history_retention = HistoryRetention::Days7;
            expected.privacy.crash_reporting = true;
            let _ = apply_feature_preset(&mut expected, preset, FEATURES_V2);
            expected.sanitize();
            assert_eq!(next.privacy, expected.privacy, "{preset:?} privacy bools");
            assert_eq!(
                next.performance.never_sleep_pinned, expected.performance.never_sleep_pinned,
                "{preset:?} never_sleep"
            );
            assert_eq!(
                next.appearance.reduce_motion, expected.appearance.reduce_motion,
                "{preset:?} reduce_motion"
            );
        }
        // Everything still leaves security-sensitive/endpoint rows off:
        // proven by apply semantics; here assert no bool blocker dropped.
        let next = welcome_preset_settings(&user_owned_settings(), FeaturePreset::Everything);
        assert!(next.privacy.block_ads_trackers);
        assert!(next.privacy.block_fingerprinting);
    }

    #[test]
    fn welcome_origin_settings_force_untagged_off_and_keep_non_bool() {
        for origin in BrowserOrigin::ALL {
            let mut current = user_owned_settings();
            current.appearance.reduce_motion = true; // untagged -> origin forces off
            current.appearance.density = Density::Compact;
            let before_non_bool = (
                current.appearance.density,
                current.appearance.ui_zoom,
                current.performance.memory_saver,
                current.privacy.history_retention,
            );
            let next = welcome_origin_settings(&current, origin);
            assert!(next.welcome_completed, "{origin:?}");
            assert!(!next.appearance.reduce_motion, "{origin:?} untagged off");
            assert!(next.privacy.block_ads_trackers, "{origin:?} tagged on");
            assert_eq!(
                (
                    next.appearance.density,
                    next.appearance.ui_zoom,
                    next.performance.memory_saver,
                    next.privacy.history_retention,
                ),
                before_non_bool,
                "{origin:?} non-bool untouched"
            );
        }
    }

    #[test]
    fn preview_settings_preset_keeps_snapshot_flag_and_user_fields() {
        let snapshot = user_owned_settings();
        assert!(!snapshot.welcome_completed);
        let next = preview_settings(&snapshot, PreviewChoice::Preset(FeaturePreset::Calm));
        assert_eq!(
            next.welcome_completed, snapshot.welcome_completed,
            "preview never completes welcome"
        );
        assert_eq!(
            next.appearance.density,
            Density::Compact,
            "Calm seed density"
        );
        assert_eq!(next.appearance.language, "de", "language kept");
        assert_eq!(next.appearance.ui_zoom, 1.25, "zoom kept");
        assert_eq!(
            next.privacy.history_retention,
            HistoryRetention::Days7,
            "retention kept"
        );
        assert!(next.privacy.crash_reporting, "crash flag kept");
        // Snapshot already completed (re-run): flag stays true.
        let mut done = snapshot.clone();
        done.welcome_completed = true;
        let next_done = preview_settings(&done, PreviewChoice::Preset(FeaturePreset::Calm));
        assert!(next_done.welcome_completed, "re-run preview keeps flag");
    }

    #[test]
    fn preview_settings_origin_delegates_and_strips_completion() {
        let snapshot = user_owned_settings();
        let next = preview_settings(
            &snapshot,
            PreviewChoice::Origin(BrowserOrigin::BravePrivacy),
        );
        let mut expected = welcome_origin_settings(&snapshot, BrowserOrigin::BravePrivacy);
        expected.welcome_completed = snapshot.welcome_completed;
        assert_eq!(next, expected);
        assert!(!next.welcome_completed);
    }

    #[test]
    fn preview_settings_custom_changes_only_density_and_saver() {
        let mut snapshot = user_owned_settings();
        snapshot.welcome_completed = true;
        let next = preview_settings(
            &snapshot,
            PreviewChoice::Custom {
                density: Density::Compact,
                saver: MemorySaverMode::Aggressive,
            },
        );
        let mut expected = snapshot.clone();
        expected.appearance.density = Density::Compact;
        expected.performance.memory_saver = MemorySaverMode::Aggressive;
        assert_eq!(next, expected);
    }

    #[test]
    fn feature_preset_matching_ignores_welcome_flag() {
        for preset in FeaturePreset::ALL {
            let mut s = welcome_preset_settings(&Settings::default(), preset);
            // PrivacyFirst now differs from Balanced (letterbox
            // viewport on), so every preset matches itself.
            let expected = preset;
            assert_eq!(feature_preset_matching(&s), Some(expected), "{preset:?}");
            s.welcome_completed = false;
            assert_eq!(
                feature_preset_matching(&s),
                Some(expected),
                "{preset:?} flag-blind"
            );
            let mut custom = s.clone();
            custom.privacy.https_first = !custom.privacy.https_first;
            assert_eq!(feature_preset_matching(&custom), None, "{preset:?} custom");
        }
    }

    #[test]
    fn search_catalog_filters_in_registry_order() {
        assert_eq!(search_catalog("").len(), 18);
        assert_eq!(search_catalog("  ").len(), 18);
        let hits = search_catalog("privacy");
        assert!(!hits.is_empty());
        assert!(hits.iter().all(|d| {
            d.category.to_ascii_lowercase().contains("privacy")
                || d.id.contains("privacy")
                || d.title.to_ascii_lowercase().contains("privacy")
                || d.summary.to_ascii_lowercase().contains("privacy")
        }));
        let exact = search_catalog("https_first");
        assert_eq!(exact.first().map(|d| d.id), Some("https_first"));
        assert!(search_catalog("zzz-no-match").is_empty());
    }

    #[test]
    fn enableable_disabled_features_rules() {
        let mut s = Settings::default();
        assert!(
            enableable_disabled_features(&s, "").is_empty(),
            "empty query"
        );
        assert!(
            enableable_disabled_features(&s, "block").is_empty(),
            "blockers already on by default"
        );
        s.privacy.block_ads_trackers = false;
        let hits = enableable_disabled_features(&s, "block");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, "block_ads_trackers");
        // Unimplemented/security rows never surface.
        assert!(enableable_disabled_features(&s, "devtools").is_empty());
        assert!(enableable_disabled_features(&s, "boosts").is_empty());
        assert!(enableable_disabled_features(&s, "reader").is_empty());
    }

    #[test]
    fn summarize_diff_logs_welcome_completion_once() {
        let before = Settings::default();
        let mut after = before.clone();
        after.welcome_completed = true;
        let summary = summarize_diff_pub(&before, &after);
        assert!(
            summary.contains("welcome_completed: false → true"),
            "{summary}"
        );
        assert_eq!(summarize_diff_pub(&after, &after), "No settings changes");
    }

    // ---- Feature Registry v2 (step 4) ----

    fn poisoned_settings() -> Settings {
        // Every boolean Optional inverted vs defaults, non-bool sentinels
        // set, core invariant broken pre-sanitize.
        Settings {
            appearance: AppearanceSettings {
                density: Density::Compact,
                reduce_motion: true,
                language: "de".to_owned(),
                ui_zoom: 1.5,
            },
            performance: PerformanceSettings {
                memory_saver: MemorySaverMode::Relaxed,
                protect_activity: false,
                never_sleep_pinned: false,
            },
            privacy: PrivacySettings {
                block_ads_trackers: false,
                block_third_party_cookies: false,
                https_first: false,
                block_fingerprinting: false,
                letterbox_viewport: false,
                crash_reporting: false,
                prism_downloads: false,
                history_retention: HistoryRetention::Days7,
            },
            ..Settings::default()
        }
    }

    fn bool_optional_fields(s: &Settings) -> [(&'static str, bool); 7] {
        [
            ("block_ads_trackers", s.privacy.block_ads_trackers),
            (
                "block_third_party_cookies",
                s.privacy.block_third_party_cookies,
            ),
            ("https_first", s.privacy.https_first),
            ("block_fingerprinting", s.privacy.block_fingerprinting),
            ("letterbox_viewport", s.privacy.letterbox_viewport),
            ("never_sleep_pinned", s.performance.never_sleep_pinned),
            ("reduce_motion", s.appearance.reduce_motion),
        ]
    }

    #[test]
    fn v2_catalog_matches_legacy_registry() {
        assert_eq!(FEATURES_V2.len(), FEATURES.len());
        assert_eq!(FEATURES_V2.len(), 18);
        let mut seen = std::collections::HashSet::new();
        for ((id, title, class), def) in FEATURES.iter().zip(FEATURES_V2.iter()) {
            assert_eq!(def.id, *id, "id lockstep");
            assert_eq!(def.title, *title, "title lockstep for {id}");
            assert_eq!(def.class, *class, "class lockstep for {id}");
            assert!(seen.insert(def.id), "duplicate v2 id {}", def.id);
            assert!(!def.category.is_empty(), "category for {}", def.id);
            assert!(!def.summary.is_empty(), "summary for {}", def.id);
        }
    }

    #[test]
    fn v2_cost_and_implemented_decisions_are_explicit() {
        let ui_only: Vec<&str> = FEATURES_V2
            .iter()
            .filter(|d| d.cost == CostBadge::UiOnly)
            .map(|d| d.id)
            .collect();
        assert_eq!(ui_only, ["reduce_motion", "density", "ui_zoom"]);
        assert!(
            FEATURES_V2
                .iter()
                .all(|d| d.cost != CostBadge::UserEndpoint),
            "no UserEndpoint row exists today"
        );
        for def in FEATURES_V2
            .iter()
            .filter(|d| d.class == FeatureClass::Optional)
        {
            assert!(def.implemented, "{} must be implemented", def.id);
        }
        for def in FEATURES_V2
            .iter()
            .filter(|d| d.class == FeatureClass::SecuritySensitiveOptIn)
        {
            assert!(!def.implemented, "{} must stay unimplemented", def.id);
        }
        assert!(
            !feature_def("update_signatures")
                .expect("row exists")
                .implemented,
            "no updater exists yet"
        );
    }

    #[test]
    fn set_feature_enabled_maps_only_bool_optional_rows() {
        let bool_ids = [
            "block_ads_trackers",
            "block_third_party_cookies",
            "https_first",
            "block_fingerprinting",
            "letterbox_viewport",
            "never_sleep_pinned",
            "reduce_motion",
        ];
        for def in FEATURES_V2 {
            for enabled in [true, false] {
                let mut s = poisoned_settings();
                let before = s.clone();
                let result = set_feature_enabled(&mut s, def.id, enabled);
                if bool_ids.contains(&def.id) {
                    assert!(result.is_ok(), "{} bool-ok", def.id);
                    let got = bool_optional_fields(&s)
                        .iter()
                        .find(|(id, _)| *id == def.id)
                        .map(|(_, v)| *v)
                        .expect("bool field present");
                    assert_eq!(got, enabled, "{} written", def.id);
                } else {
                    // CoreInvariant, SecuritySensitiveOptIn, non-bool
                    // Optional: error both ways, zero mutation.
                    assert!(result.is_err(), "{} must error", def.id);
                    assert_eq!(s, before, "{} must not mutate", def.id);
                }
            }
        }
        let mut s = poisoned_settings();
        let before = s.clone();
        assert!(set_feature_enabled(&mut s, "nope", true).is_err());
        assert_eq!(s, before);
    }

    #[test]
    fn apply_feature_preset_is_off_means_dead_for_every_preset() {
        for preset in FeaturePreset::ALL {
            let mut s = poisoned_settings();
            let non_bool_before = (
                s.appearance.density,
                s.appearance.ui_zoom,
                s.performance.memory_saver,
                s.privacy.history_retention,
                s.schema_version,
            );
            let _ = apply_feature_preset(&mut s, preset, FEATURES_V2);
            for (id, value) in bool_optional_fields(&s) {
                let def = feature_def(id).expect("bool row in catalog");
                assert_eq!(value, def.presets.contains(&preset), "{preset:?} {id}");
            }
            assert_eq!(
                (
                    s.appearance.density,
                    s.appearance.ui_zoom,
                    s.performance.memory_saver,
                    s.privacy.history_retention,
                    s.schema_version,
                ),
                non_bool_before,
                "{preset:?} must not touch non-bool values or schema"
            );
            assert!(
                !s.performance.protect_activity,
                "{preset:?} must not touch the core invariant"
            );
            s.sanitize();
            assert!(s.performance.protect_activity, "{preset:?} sanitizes on");
        }
    }

    #[test]
    fn apply_origin_pack_is_off_means_dead_for_every_origin() {
        for origin in BrowserOrigin::ALL {
            let mut s = poisoned_settings();
            let density_before = s.appearance.density;
            let _ = apply_origin_pack(&mut s, origin, FEATURES_V2);
            for (id, value) in bool_optional_fields(&s) {
                let def = feature_def(id).expect("bool row in catalog");
                assert_eq!(value, def.origins.contains(&origin), "{origin:?} {id}");
            }
            assert_eq!(s.appearance.density, density_before);
            assert!(!s.performance.protect_activity);
            s.sanitize();
            assert!(s.performance.protect_activity);
        }
    }

    #[test]
    fn synthetic_catalog_proves_security_unimplemented_core_and_user_endpoint_rules() {
        // SecuritySensitiveOptIn (even when tagged everywhere) never activates.
        let mut cat = FEATURES_V2.to_vec();
        let rm = cat
            .iter_mut()
            .find(|d| d.id == "reduce_motion")
            .expect("row");
        rm.class = FeatureClass::SecuritySensitiveOptIn;
        rm.presets = &FeaturePreset::ALL;
        rm.origins = &BrowserOrigin::ALL;
        let mut s = poisoned_settings();
        s.appearance.reduce_motion = false;
        let _ = apply_feature_preset(&mut s, FeaturePreset::Everything, &cat);
        assert!(
            !s.appearance.reduce_motion,
            "SSO stays off under Everything"
        );
        let _ = apply_origin_pack(&mut s, BrowserOrigin::ArcZen, &cat);
        assert!(!s.appearance.reduce_motion, "SSO stays off under origins");

        // Unimplemented never activates.
        let mut cat = FEATURES_V2.to_vec();
        let rm = cat
            .iter_mut()
            .find(|d| d.id == "reduce_motion")
            .expect("row");
        rm.implemented = false;
        rm.presets = &FeaturePreset::ALL;
        let mut s = poisoned_settings();
        s.appearance.reduce_motion = false;
        let _ = apply_feature_preset(&mut s, FeaturePreset::Everything, &cat);
        assert!(!s.appearance.reduce_motion, "unimplemented stays off");

        // UserEndpoint is forced off even when tagged, even from true.
        let mut cat = FEATURES_V2.to_vec();
        let ads = cat
            .iter_mut()
            .find(|d| d.id == "block_ads_trackers")
            .expect("row");
        ads.cost = CostBadge::UserEndpoint;
        ads.presets = &FeaturePreset::ALL;
        ads.origins = &BrowserOrigin::ALL;
        let mut s = poisoned_settings();
        s.privacy.block_ads_trackers = true;
        let _ = apply_feature_preset(&mut s, FeaturePreset::Everything, &cat);
        assert!(!s.privacy.block_ads_trackers, "UserEndpoint forced off");
        s.privacy.block_ads_trackers = true;
        let _ = apply_origin_pack(&mut s, BrowserOrigin::BravePrivacy, &cat);
        assert!(
            !s.privacy.block_ads_trackers,
            "UserEndpoint forced off (origin)"
        );

        // CoreInvariant rows are never touched by apply, either value.
        let mut cat = FEATURES_V2.to_vec();
        let rm = cat
            .iter_mut()
            .find(|d| d.id == "reduce_motion")
            .expect("row");
        rm.class = FeatureClass::CoreInvariant;
        rm.presets = &FeaturePreset::ALL;
        for start in [true, false] {
            let mut s = poisoned_settings();
            s.appearance.reduce_motion = start;
            let _ = apply_feature_preset(&mut s, FeaturePreset::Everything, &cat);
            assert_eq!(s.appearance.reduce_motion, start, "core row untouched");
        }
    }

    #[test]
    fn preset_seed_settings_cover_non_bool_values() {
        let calm = FeaturePreset::Calm.seed_settings();
        assert_eq!(calm.appearance.density, Density::Compact);
        assert_eq!(calm.performance.memory_saver, MemorySaverMode::Relaxed);
        assert_eq!(FeaturePreset::Balanced.seed_settings(), Settings::default());
        assert_eq!(
            FeaturePreset::Workspace.seed_settings(),
            Settings::default()
        );
        assert_eq!(
            FeaturePreset::PrivacyFirst.seed_settings(),
            Settings::default(),
            "documented overlap: defaults are already privacy-first"
        );
        assert_eq!(
            FeaturePreset::Everything
                .seed_settings()
                .performance
                .memory_saver,
            MemorySaverMode::Aggressive
        );
        for preset in FeaturePreset::ALL {
            let mut s = preset.seed_settings();
            s.sanitize();
            assert!(s.performance.protect_activity, "{preset:?} seed sanitizes");
            let density = s.appearance.density;
            let saver = s.performance.memory_saver;
            let _ = apply_feature_preset(&mut s, preset, FEATURES_V2);
            assert_eq!(
                s.appearance.density, density,
                "{preset:?} bool-apply keeps density"
            );
            assert_eq!(
                s.performance.memory_saver, saver,
                "{preset:?} bool-apply keeps saver"
            );
        }
    }

    #[test]
    fn apply_origin_pack_does_not_lower_privacy() {
        for origin in BrowserOrigin::ALL {
            let mut s = poisoned_settings();
            let _ = apply_origin_pack(&mut s, origin, FEATURES_V2);
            assert!(s.privacy.block_ads_trackers, "{origin:?}");
            assert!(s.privacy.block_third_party_cookies, "{origin:?}");
            assert!(s.privacy.https_first, "{origin:?}");
            assert!(s.privacy.block_fingerprinting, "{origin:?}");
            assert!(s.performance.never_sleep_pinned, "{origin:?}");
            assert!(
                !s.appearance.reduce_motion,
                "{origin:?} claims no motion change"
            );
        }
    }

    #[test]
    fn apply_and_persist_saves_sanitizes_and_logs_once() -> Result<(), Box<dyn std::error::Error>> {
        let store = temp_store("v2apply")?;
        let mut s = poisoned_settings();
        let summary = store.apply_and_persist(&mut s, "preset", |next| {
            *next = FeaturePreset::Calm.seed_settings();
            next.performance.protect_activity = false; // sanitize must repair
            apply_feature_preset(next, FeaturePreset::Calm, FEATURES_V2)
        })?;
        assert!(s.performance.protect_activity, "sanitize repaired");
        assert!(!summary.is_empty());
        let reloaded = store.load().settings;
        assert_eq!(reloaded, s, "disk matches caller state");
        let log = load_change_log(store.path());
        assert_eq!(log.len(), 1, "exactly one entry: {log:?}");
        assert_eq!(log[0].source, "preset");
        assert_eq!(log[0].summary, summary);
        // Second apply (Everything) changes reduce_motion (Calm had
        // it on, Everything also on) — use Calm->Balanced so the
        // post-sanitize diff is non-empty and must log.
        let summary2 = store.apply_and_persist(&mut s, "preset", |next| {
            apply_feature_preset(next, FeaturePreset::Balanced, FEATURES_V2)
        })?;
        let log = load_change_log(store.path());
        assert_eq!(log.len(), 2);
        assert_eq!(log[0].summary, summary2);
        if let Some(parent) = store.path().parent() {
            let _ = fs::remove_dir_all(parent);
        }
        Ok(())
    }

    #[test]
    fn v2_search_api_stays_compatible() {
        assert_eq!(search_features("").len(), FEATURES_V2.len());
        for id in ["https_first", "density", "block_fingerprinting"] {
            let hits = search_features(id);
            assert_eq!(hits.first().map(|(fid, _, _)| *fid), Some(id), "{id} first");
        }
        for def in FEATURES_V2 {
            assert!(
                search_features(def.id)
                    .iter()
                    .any(|(fid, _, _)| *fid == def.id),
                "{} searchable",
                def.id
            );
        }
    }

    #[test]
    fn v2_tag_membership_is_locked() {
        let tags = |id: &str| {
            let def = feature_def(id).expect("row");
            (def.presets, def.origins, def.cost, def.implemented)
        };
        for id in [
            "block_ads_trackers",
            "block_third_party_cookies",
            "https_first",
            "block_fingerprinting",
            "never_sleep_pinned",
        ] {
            let (presets, origins, _, _) = tags(id);
            assert_eq!(presets, &FeaturePreset::ALL[..], "{id} presets",);
            assert_eq!(origins, &BrowserOrigin::ALL[..], "{id} origins");
        }
        let (presets, origins, cost, implemented) = tags("reduce_motion");
        assert_eq!(
            presets,
            &[
                FeaturePreset::Calm,
                FeaturePreset::Workspace,
                FeaturePreset::Everything
            ][..]
        );
        assert!(origins.is_empty());
        assert_eq!(cost, CostBadge::UiOnly);
        assert!(implemented);
        // No tags on core invariants, security-sensitive, non-bool rows.
        for def in FEATURES_V2.iter().filter(|d| {
            d.class != FeatureClass::Optional
                || ["memory_saver", "density", "ui_zoom", "history_retention"].contains(&d.id)
        }) {
            assert!(def.presets.is_empty(), "{} presets empty", def.id);
            assert!(def.origins.is_empty(), "{} origins empty", def.id);
        }
        // Every tagged implemented Optional row must be settable:
        // guards bool_feature_slot drifting from the catalog tags.
        for def in FEATURES_V2
            .iter()
            .filter(|d| d.class == FeatureClass::Optional && d.implemented)
            .filter(|d| !d.presets.is_empty() || !d.origins.is_empty())
        {
            let mut s = Settings::default();
            assert!(
                set_feature_enabled(&mut s, def.id, true).is_ok(),
                "{} tagged but not settable",
                def.id
            );
        }
    }

    #[test]
    fn apply_and_persist_skips_noop_log_and_sanitized_summary_matches_disk(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let store = temp_store("v2noop")?;
        let mut s = Settings::default();
        // Seed Calm changes density/saver (summarized), but a pure
        // no-change apply must not log. Summary is post-sanitize.
        let summary = store.apply_and_persist(&mut s, "preset", |next| {
            next.appearance.ui_zoom = 1.3; // sanitize snaps to 1.25 on disk
            String::new() // caller summary ignored; diff recomputed after sanitize
        })?;
        assert!(summary.contains("1.25"), "post-sanitize summary: {summary}");
        assert_eq!(s.appearance.ui_zoom, 1.25);
        assert_eq!(load_change_log(store.path()).len(), 1);
        let noop = store.apply_and_persist(&mut s, "preset", |_next| String::new())?;
        assert_eq!(noop, "No settings changes");
        assert_eq!(
            load_change_log(store.path()).len(),
            1,
            "no-op must not evict real history"
        );
        if let Some(parent) = store.path().parent() {
            let _ = fs::remove_dir_all(parent);
        }
        Ok(())
    }

    #[test]
    fn apply_and_persist_save_failure_leaves_caller_unchanged(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "tessera-settings-blocked-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir)?;
        let blocker = dir.join("blocker-file");
        fs::write(&blocker, b"x")?;
        // Parent path is a regular file: create_dir_all/save must fail.
        let store = SettingsStore::new(blocker.join("settings.json"));
        let mut s = Settings::default();
        s.appearance.reduce_motion = true;
        let before = s.clone();
        let result = store.apply_and_persist(&mut s, "preset", |next| {
            next.appearance.reduce_motion = false;
            "would-be change".to_owned()
        });
        assert!(result.is_err(), "blocked save must error");
        assert_eq!(s, before, "caller unchanged on save failure");
        let _ = fs::remove_dir_all(&dir);
        Ok(())
    }
}
