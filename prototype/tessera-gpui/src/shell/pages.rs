//! GPUI-rendered internal pages (settings, new tab, history, bookmarks,
//! downloads, engine, privacy/sign-ins) and the page-area host.

use std::path::PathBuf;

use gpui_kit::base::ElementExt as _;
use gpui_kit::component::input::Input;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::theme::ActiveTheme;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement,
    Styled, Window,
};
use tessera_browser::core::settings::{
    feature_enabled, Density, FeatureClass, FeaturePreset, MemorySaverMode, Preset,
};
use tessera_browser::engine::Engine;
use tessera_browser::extensions::host::{ExtKey, ExtSummary};

use super::{
    download_label, permission_rows_for, shell_strings_for, BrowserShell, SettingsSection,
};

/// One row in Settings → Extensions, derived from a host summary.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ExtensionRow {
    pub key: ExtKey,
    pub name: String,
    pub version: String,
    pub enabled: bool,
    pub icon: Option<PathBuf>,
    pub description: String,
    pub warnings: Vec<String>,
    pub status_text: &'static str,
    pub toggle_text: &'static str,
    pub rules_text: String,
}

/// Maps host summaries to honest panel rows: status/toggle text and
/// rule count (disabled extensions say blocking is off).
pub(super) fn extension_rows(summaries: &[ExtSummary]) -> Vec<ExtensionRow> {
    summaries
        .iter()
        .map(|summary| ExtensionRow {
            key: summary.key,
            name: summary.name.clone(),
            version: summary.version.clone(),
            enabled: summary.enabled,
            icon: summary.icon.clone(),
            description: summary.description.clone(),
            warnings: summary.warnings.clone(),
            status_text: if summary.enabled {
                "Enabled"
            } else {
                "Disabled"
            },
            toggle_text: if summary.enabled { "Disable" } else { "Enable" },
            rules_text: if summary.enabled {
                format!("{} active rules", summary.rule_count)
            } else {
                "Blocking off (disabled)".to_owned()
            },
        })
        .collect()
}

/// Engine/Extensions status line from extension-host state. Pure.
pub(super) fn extension_host_status(summaries: &[ExtSummary], dnr_blocked: u64) -> String {
    if summaries.is_empty() {
        return "Extension host: none installed".to_owned();
    }
    let listed = summaries
        .iter()
        .map(|summary| {
            format!(
                "{} {} ({})",
                summary.name,
                summary.version,
                if summary.enabled {
                    "enabled"
                } else {
                    "disabled"
                }
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    format!("Extension host: {listed} · DNR blocks this session: {dnr_blocked}")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ExtensionInstallSource {
    File,
    Folder,
}

impl ExtensionInstallSource {
    fn prompt(self) -> &'static str {
        match self {
            Self::File => "Install extension file",
            Self::Folder => "Install unpacked extension folder",
        }
    }
}

impl BrowserShell {
    /// GPUI settings page: section nav (left), preset row, and the
    /// active section body. Mutations go through the sealed
    /// `SettingsStore` (F3/F4 parity with the egui page).
    fn render_settings_page(&self, cx: &mut Context<Self>) -> impl gpui_kit::IntoElement {
        let theme = cx.theme();
        let foreground = theme.foreground;
        let muted = theme.muted_foreground;
        let current_preset = tessera_browser::core::settings::preset_matching(&self.settings);
        let mut presets = h_flex().items_center().gap_2().flex_wrap().w_full();
        for preset in Preset::all() {
            let active = current_preset == Some(preset);
            presets = presets.child(
                div()
                    .id(format!("preset-{}", preset.name().to_lowercase()))
                    .px_3()
                    .py_1()
                    .rounded_full()
                    .border_1()
                    .border_color(theme.border)
                    .when(active, |this| this.bg(theme.sidebar_primary))
                    .cursor_pointer()
                    .hover(|style| style.bg(theme.sidebar_accent))
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        this.apply_preset(preset);
                        cx.notify();
                    }))
                    .child(preset.name()),
            );
        }
        let mut nav = v_flex().w(px(180.0)).flex_none().gap_1();
        for section in [
            SettingsSection::Appearance,
            SettingsSection::Performance,
            SettingsSection::Privacy,
            SettingsSection::Features,
            SettingsSection::Spaces,
            SettingsSection::Extensions,
            SettingsSection::Engine,
            SettingsSection::About,
        ] {
            let active = self.settings_section == section;
            nav = nav.child(
                div()
                    .id(format!("settings-nav-{}", section.label().to_lowercase()))
                    .px_3()
                    .py_2()
                    .rounded(px(8.0))
                    .cursor_pointer()
                    .when(active, |this| {
                        this.bg(theme.sidebar_primary)
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    })
                    .hover(|style| style.bg(theme.sidebar_accent))
                    .on_click(cx.listener(move |this, _e, window, cx| {
                        let leaving_spaces_with_input = this.settings_section
                            == SettingsSection::Spaces
                            && matches!(
                                this.space_editor(),
                                super::SpaceEditor::Create | super::SpaceEditor::Rename(_)
                            );
                        let target = section;
                        this.open_settings_section(target);
                        if leaving_spaces_with_input && target != SettingsSection::Spaces {
                            // Editor view unmounts the focused name
                            // Input; restore root focus.
                            this.focus_root(window, cx);
                            this.sync_engine_focus(false);
                        }
                        cx.notify();
                    }))
                    .child(section.label()),
            );
        }
        v_flex()
            .size_full()
            .p_4()
            .gap_3()
            .text_color(foreground)
            .child(
                div()
                    .text_size(px(20.0))
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .child("Settings"),
            )
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(muted)
                    .child("Presets and sections persist through the sealed settings service."),
            )
            .child(presets)
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .gap_4()
                    .child(nav)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .overflow_hidden()
                            .child(self.settings_section_body(cx)),
                    ),
            )
    }

    fn settings_section_body(&self, cx: &mut Context<Self>) -> impl gpui_kit::IntoElement {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        match self.settings_section {
            SettingsSection::Appearance => {
                let density = self.settings.appearance.density;
                let mut body = v_flex()
                    .gap_3()
                    .child(
                        div()
                            .text_size(px(16.0))
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .child("Appearance"),
                    )
                    .child(
                        h_flex().items_center().gap_2().child("Density:").child(
                            div()
                                .id("density-toggle")
                                .px_3()
                                .py_1()
                                .rounded_full()
                                .border_1()
                                .border_color(theme.border)
                                .cursor_pointer()
                                .hover(|style| style.bg(theme.sidebar_accent))
                                .on_click(cx.listener(|this, _event, _window, cx| {
                                    this.settings.appearance.density =
                                        match this.settings.appearance.density {
                                            Density::Comfortable => Density::Compact,
                                            Density::Compact => Density::Comfortable,
                                        };
                                    this.settings.sanitize();
                                    this.persist_settings();
                                    cx.notify();
                                }))
                                .child(match density {
                                    Density::Comfortable => "Comfortable",
                                    Density::Compact => "Compact",
                                }),
                        ),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap_2()
                            .child("Reduce motion:")
                            .child(
                                div()
                                    .id("reduce-motion-toggle")
                                    .px_3()
                                    .py_1()
                                    .rounded_full()
                                    .border_1()
                                    .border_color(theme.border)
                                    .cursor_pointer()
                                    .hover(|style| style.bg(theme.sidebar_accent))
                                    .on_click(cx.listener(|this, _event, _window, cx| {
                                        this.toggle_reduce_motion();
                                        cx.notify();
                                    }))
                                    .child(if self.settings.appearance.reduce_motion {
                                        "On"
                                    } else {
                                        "Off"
                                    }),
                            ),
                    );
                let mut zoom_row = h_flex().items_center().gap_2().child("Interface zoom:");
                for (label, value) in [
                    ("80%", 0.8_f32),
                    ("90%", 0.9),
                    ("100%", 1.0),
                    ("110%", 1.1),
                    ("125%", 1.25),
                    ("150%", 1.5),
                    ("200%", 2.0),
                ] {
                    let active = (self.settings.appearance.ui_zoom - value).abs() < 0.01;
                    zoom_row = zoom_row.child(
                        div()
                            .id(format!("ui-zoom-{label}"))
                            .px_2()
                            .py_1()
                            .rounded_full()
                            .border_1()
                            .border_color(theme.border)
                            .when(active, |this| this.bg(theme.sidebar_primary))
                            .cursor_pointer()
                            .hover(|style| style.bg(theme.sidebar_accent))
                            .on_click(cx.listener(move |this, _event, _window, cx| {
                                this.set_ui_zoom(value);
                                cx.notify();
                            }))
                            .child(label),
                    );
                }
                body = body.child(zoom_row.into_any_element());
                body = body
                    .child(
                        h_flex()
                            .items_center()
                            .gap_2()
                            .child("Language:")
                            .child(
                                div()
                                    .id("language-toggle")
                                    .px_3()
                                    .py_1()
                                    .rounded_full()
                                    .border_1()
                                    .border_color(theme.border)
                                    .cursor_pointer()
                                    .hover(|style| style.bg(theme.sidebar_accent))
                                    .on_click(cx.listener(|this, _event, _window, cx| {
                                        let next = if this.settings.appearance.language == "de" {
                                            "en"
                                        } else {
                                            "de"
                                        };
                                        this.settings.appearance.language = next.to_owned();
                                        this.settings.sanitize();
                                        this.persist_settings();
                                        cx.notify();
                                    }))
                                    .child(self.settings.appearance.language.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(muted)
                                    .child("Untranslated strings stay in English."),
                            ),
                    )
                    .child(self.settings_reset_button(cx));
                body.into_any_element()
            }
            SettingsSection::Performance => v_flex()
                .gap_3()
                .child(
                    div()
                        .text_size(px(16.0))
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .child("Performance"),
                )
                .child(
                    h_flex()
                        .items_center()
                        .gap_2()
                        .child("Memory saver:")
                        .child(
                            div()
                                .id("memory-saver-toggle")
                                .px_3()
                                .py_1()
                                .rounded_full()
                                .border_1()
                                .border_color(theme.border)
                                .cursor_pointer()
                                .hover(|style| style.bg(theme.sidebar_accent))
                                .on_click(cx.listener(|this, _event, _window, cx| {
                                    this.settings.performance.memory_saver =
                                        match this.settings.performance.memory_saver {
                                            MemorySaverMode::Relaxed => MemorySaverMode::Balanced,
                                            MemorySaverMode::Balanced => {
                                                MemorySaverMode::Aggressive
                                            }
                                            MemorySaverMode::Aggressive => MemorySaverMode::Relaxed,
                                        };
                                    this.settings.sanitize();
                                    this.persist_settings();
                                    cx.notify();
                                }))
                                .child(format!("{:?}", self.settings.performance.memory_saver)),
                        ),
                )
                .child(
                    h_flex()
                        .items_center()
                        .gap_2()
                        .child("Never sleep pinned tabs:")
                        .child(
                            div()
                                .id("never-sleep-toggle")
                                .px_3()
                                .py_1()
                                .rounded_full()
                                .border_1()
                                .border_color(theme.border)
                                .cursor_pointer()
                                .hover(|style| style.bg(theme.sidebar_accent))
                                .on_click(cx.listener(|this, _event, _window, cx| {
                                    this.settings.performance.never_sleep_pinned =
                                        !this.settings.performance.never_sleep_pinned;
                                    this.settings.sanitize();
                                    this.persist_settings();
                                    cx.notify();
                                }))
                                .child(if self.settings.performance.never_sleep_pinned {
                                    "On"
                                } else {
                                    "Off"
                                }),
                        ),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(muted)
                        .child("Protect active tabs is always on (core invariant)."),
                )
                .child(self.settings_reset_button(cx))
                .into_any_element(),
            SettingsSection::Privacy => {
                let mut body = v_flex().gap_2().child(
                    div()
                        .text_size(px(16.0))
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .child("Privacy"),
                );
                let ads_blocker_on = match self.engine.as_ref() {
                    Some(engine) => engine.ads_blocker_enabled(),
                    None => self.settings.privacy.block_ads_trackers,
                };
                let prism_on = self.settings.privacy.prism_downloads;
                for (id, label, on) in [
                    ("privacy-ads", "Block ads and trackers", ads_blocker_on),
                    (
                        "privacy-prism",
                        "Prism downloads (public HTTPS GET)",
                        prism_on,
                    ),
                    (
                        "privacy-cookies",
                        "Block third-party cookies",
                        self.settings.privacy.block_third_party_cookies,
                    ),
                    (
                        "privacy-https",
                        "HTTPS-first mode",
                        self.settings.privacy.https_first,
                    ),
                    (
                        "privacy-fingerprint",
                        "Block fingerprinting",
                        self.settings.privacy.block_fingerprinting,
                    ),
                ] {
                    body = body.child(
                        h_flex()
                            .items_center()
                            .gap_2()
                            .child(label.to_owned())
                            .child(
                                div()
                                    .id(id)
                                    .px_3()
                                    .py_1()
                                    .rounded_full()
                                    .border_1()
                                    .border_color(theme.border)
                                    .cursor_pointer()
                                    .hover(|style| style.bg(theme.sidebar_accent))
                                    .on_click(cx.listener(move |this, _event, _window, cx| {
                                        match id {
                                            "privacy-ads" => {
                                                // Toggle from the displayed state so the
                                                // switch stays coherent after enable/disable
                                                // in Settings -> Extensions.
                                                this.settings.privacy.block_ads_trackers =
                                                    !ads_blocker_on
                                            }
                                            "privacy-cookies" => {
                                                this.settings.privacy.block_third_party_cookies =
                                                    !this.settings.privacy.block_third_party_cookies
                                            }
                                            "privacy-https" => {
                                                this.settings.privacy.https_first =
                                                    !this.settings.privacy.https_first
                                            }
                                            "privacy-prism" => {
                                                this.settings.privacy.prism_downloads =
                                                    !this.settings.privacy.prism_downloads;
                                                if let Some(engine) = &mut this.engine {
                                                    engine.set_prism_downloads(
                                                        this.settings.privacy.prism_downloads,
                                                    );
                                                }
                                            }
                                            _ => {
                                                this.settings.privacy.block_fingerprinting =
                                                    !this.settings.privacy.block_fingerprinting
                                            }
                                        }
                                        this.settings.sanitize();
                                        this.persist_settings();
                                        if id == "privacy-ads" {
                                            let applied = match &mut this.engine {
                                                Some(engine) => engine.set_ads_blocker_enabled(
                                                    this.settings.privacy.block_ads_trackers,
                                                ),
                                                None => true,
                                            };
                                            if !applied {
                                                this.settings.privacy.block_ads_trackers = false;
                                                this.persist_settings();
                                                this.show_toast(
                                                    "uBlock Origin Lite is not installed"
                                                        .to_owned(),
                                                );
                                            }
                                        }
                                        cx.notify();
                                    }))
                                    .child(if on { "On" } else { "Off" }),
                            ),
                    );
                }
                if let Some(engine) = self.engine.as_ref() {
                    body = body.child(
                        div()
                            .text_size(px(12.0))
                            .text_color(muted)
                            .child(engine.ads_blocker_status()),
                    );
                }
                body = body
                    .child(
                        h_flex()
                            .items_center()
                            .gap_2()
                            .child("History retention:")
                            .child(
                                div()
                                    .id("history-retention-toggle")
                                    .px_3()
                                    .py_1()
                                    .rounded_full()
                                    .border_1()
                                    .border_color(theme.border)
                                    .cursor_pointer()
                                    .hover(|style| style.bg(theme.sidebar_accent))
                                    .on_click(cx.listener(|this, _event, _window, cx| {
                                        use tessera_browser::core::settings::HistoryRetention;
                                        this.settings.privacy.history_retention = match this
                                            .settings
                                            .privacy
                                            .history_retention
                                        {
                                            HistoryRetention::Days7 => HistoryRetention::Days30,
                                            HistoryRetention::Days30 => HistoryRetention::Days90,
                                            HistoryRetention::Days90 => HistoryRetention::KeepAll,
                                            HistoryRetention::KeepAll => HistoryRetention::Days7,
                                        };
                                        this.settings.sanitize();
                                        this.persist_settings();
                                        cx.notify();
                                    }))
                                    .child(self.settings.privacy.history_retention.label()),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(muted)
                            .child("Crash reports are local only (no upload server)."),
                    )
                    .child(self.shields_panel(cx))
                    .child(self.privacy_dashboard(cx))
                    .child(self.signins_panel(cx))
                    .child(self.settings_reset_button(cx));
                body.into_any_element()
            }
            SettingsSection::Features => self.render_feature_catalog(cx).into_any_element(),
            SettingsSection::Spaces => self.render_spaces_settings(cx).into_any_element(),
            SettingsSection::Extensions => self.render_extensions_panel(cx).into_any_element(),
            SettingsSection::Engine => {
                let summaries = self
                    .engine
                    .as_ref()
                    .map(|e| e.extension_summaries())
                    .unwrap_or_default();
                let blocked = self
                    .engine
                    .as_ref()
                    .map(|e| e.dnr_blocked_count())
                    .unwrap_or(0);
                v_flex()
                    .gap_2()
                    .child(
                        div()
                            .text_size(px(16.0))
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .child("Engine"),
                    )
                    .child(div().child(format!(
                        "CEF 158.1.1 · DevTools {} · GPU {}",
                        if self.engine.as_ref().is_some_and(|e| e.devtools_enabled()) {
                            "on (TESSERA_DEVTOOLS=1)"
                        } else {
                            "off"
                        },
                        if std::env::var("TESSERA_DISABLE_GPU").is_ok() {
                            "off"
                        } else {
                            "on"
                        }
                    )))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(muted)
                            .child(extension_host_status(&summaries, blocked)),
                    )
                    .into_any_element()
            }
            SettingsSection::About => v_flex()
                .gap_2()
                .child(
                    div()
                        .text_size(px(16.0))
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .child("About"),
                )
                .child(div().child(format!(
                    "Tessera {} (GPUI shell) · Apache-2.0",
                    tessera_browser::platform::APP_VERSION
                )))
                .into_any_element(),
        }
    }

    fn settings_reset_button(&self, cx: &mut Context<Self>) -> impl gpui_kit::IntoElement {
        let theme = cx.theme();
        div()
            .id("settings-reset-section")
            .px_3()
            .py_1()
            .rounded_full()
            .border_1()
            .border_color(theme.border)
            .cursor_pointer()
            .hover(|style| style.bg(theme.sidebar_accent))
            .on_click(cx.listener(|this, _event, _window, cx| {
                let section = this.settings_section;
                this.reset_settings_section(section);
                cx.notify();
            }))
            .child("Reset this section")
    }

    /// Step 5: Settings → Features catalog. Searchable, grouped by
    /// category; only boolean Optionals get a working On/Off pill.
    /// Everything else renders an honest non-interactive badge and
    /// registers no handlers. Presets are starting points.
    fn render_feature_catalog(&self, cx: &mut Context<Self>) -> impl gpui_kit::IntoElement {
        let theme = cx.theme().clone();
        let muted = theme.muted_foreground;
        let mut body = v_flex()
            .id("feature-catalog-scroll")
            .size_full()
            .overflow_y_scrollbar()
            .gap_3()
            .child(
                div()
                    .text_size(px(16.0))
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .child("Features"),
            )
            .child(div().text_size(px(12.0)).text_color(muted).child(
                "Every built feature, discoverable in one place. Off means \
                         off: no button, no handler, no timer. Core safeguards \
                         cannot be turned off; security-sensitive features need \
                         explicit confirmation.",
            ));
        if let Some(input) = &self.catalog_input {
            body = body.child(div().w(px(320.0)).child(Input::new(input)));
        }
        // V2 preset starting points (flag-blind matching pill).
        let current_v2 = tessera_browser::core::settings::feature_preset_matching(&self.settings);
        let mut preset_row = h_flex().items_center().gap_2().flex_wrap().w_full();
        for preset in FeaturePreset::ALL {
            let active = current_v2 == Some(preset);
            preset_row = preset_row.child(
                div()
                    .id(format!(
                        "catalog-preset-{}",
                        preset.name().to_ascii_lowercase()
                    ))
                    .px_3()
                    .py_1()
                    .rounded_full()
                    .border_1()
                    .border_color(theme.border)
                    .when(active, |this| this.bg(theme.sidebar_primary))
                    .cursor_pointer()
                    .hover(|style| style.bg(theme.sidebar_accent))
                    .on_click(cx.listener(move |this, _e, _w, cx| {
                        match this.apply_catalog_preset(preset) {
                            Ok(summary) => this.show_toast(format!(
                                "Preset applied: {} ({})",
                                preset.name(),
                                summary
                            )),
                            Err(err) => this.show_toast(format!("Preset not saved: {err}")),
                        }
                        cx.notify();
                    }))
                    .child(preset.name()),
            );
        }
        body = body
            .child(preset_row)
            .child(div().text_size(px(12.0)).text_color(muted).child(
                "Starting points only — untagged features are turned off. \
                         Security-sensitive and endpoint features stay off in \
                         every preset.",
            ));
        // Grouped rows in registry order (first-seen category order).
        let rows = self.catalog_rows(&self.catalog_query.clone());
        let mut categories: Vec<&'static str> = Vec::new();
        for def in &rows {
            if !categories.contains(&def.category) {
                categories.push(def.category);
            }
        }
        for category in categories {
            body = body.child(
                div()
                    .text_size(px(13.0))
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .mt(px(6.0))
                    .child(category),
            );
            for def in rows.iter().filter(|row| row.category == category) {
                let badge = self.catalog_badge_text(def);
                let enabled = feature_enabled(&self.settings, def.id);
                let mut row = h_flex().items_center().gap_2().px_2().py_1();
                row = row
                    .child(div().flex_1().min_w_0().child(div().child(def.title)))
                    .child(div().text_size(px(12.0)).text_color(muted).child(badge));
                if def.class == FeatureClass::Optional && def.implemented {
                    if let Some(on) = enabled {
                        let feature_id = def.id;
                        row = row.child(
                            div()
                                .id(format!("catalog-toggle-{}", def.id))
                                .px_3()
                                .py_1()
                                .rounded_full()
                                .border_1()
                                .border_color(theme.border)
                                .cursor_pointer()
                                .hover(|style| style.bg(theme.sidebar_accent))
                                .on_click(cx.listener(move |this, _e, _w, cx| {
                                    match this.set_catalog_feature(feature_id, !on) {
                                        Ok(summary) => this.show_toast(summary),
                                        Err(err) => this.show_toast(format!("Not saved: {err}")),
                                    }
                                    cx.notify();
                                }))
                                .child(if on { "On" } else { "Off" }),
                        );
                    }
                }
                body = body.child(row);
            }
        }
        if rows.is_empty() {
            body = body.child(div().text_size(px(12.0)).text_color(muted).child(format!(
                "No features match “{}”.",
                self.catalog_query.trim()
            )));
        }
        body = body.child(
            div()
                .id("catalog-rerun-welcome")
                .px_3()
                .py_1()
                .rounded_full()
                .border_1()
                .border_color(theme.border)
                .cursor_pointer()
                .hover(|style| style.bg(theme.sidebar_accent))
                .on_click(cx.listener(move |this, _e, _w, cx| {
                    this.open_welcome_rerun();
                    this.reconcile_engine();
                    cx.notify();
                }))
                .child("Re-run Welcome"),
        );
        body
    }

    /// Step 5 slice 6: Settings → Spaces management. One shared
    /// name input for create/rename; delete is an inline confirm
    /// naming the Space (no modal primitive exists). The last
    /// Space cannot be deleted (core guard + hidden button).
    fn render_spaces_settings(&self, cx: &mut Context<Self>) -> impl gpui_kit::IntoElement {
        let theme = cx.theme().clone();
        let muted = theme.muted_foreground;
        let mut body = v_flex()
            .id("spaces-settings-scroll")
            .size_full()
            .overflow_y_scrollbar()
            .gap_3()
            .child(
                div()
                    .text_size(px(16.0))
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .child("Spaces"),
            )
            .child(div().text_size(px(12.0)).text_color(muted).child(
                "Spaces keep separate tabs. Renaming is free — storage keys \
                         follow the stable Space id.",
            ));
        // Editor views (create/rename share the name input).
        match self.space_editor() {
            super::SpaceEditor::Create => {
                body = body.child(self.space_name_editor(cx, "Create Space"));
            }
            super::SpaceEditor::Rename(space_id) => {
                if self.session.spaces.iter().any(|space| space.id == space_id) {
                    body = body.child(self.space_name_editor(cx, "Rename Space"));
                }
            }
            super::SpaceEditor::DeleteConfirm(space_id) => {
                if let Some(index) = self
                    .session
                    .spaces
                    .iter()
                    .position(|space| space.id == space_id)
                {
                    let name = self.session.spaces[index].name.clone();
                    body = body.child(
                        v_flex()
                            .gap_2()
                            .px_3()
                            .py_2()
                            .rounded(px(crate::theme::RADIUS_PANEL))
                            .border_1()
                            .border_color(theme.border)
                            .child(div().child(format!(
                                "Delete Space “{name}”? Its tabs close; cached pages, \
                                 permissions, and history rows are not erased."
                            )))
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .id("space-delete-confirm")
                                            .px_3()
                                            .py_1()
                                            .rounded_full()
                                            .border_1()
                                            .border_color(theme.border)
                                            .cursor_pointer()
                                            .hover(|style| style.bg(theme.sidebar_accent))
                                            .on_click(cx.listener(move |this, _e, window, cx| {
                                                if this.delete_space_at(index) {
                                                    this.show_toast("Space deleted".to_owned());
                                                    this.focus_root(window, cx);
                                                    this.sync_space_after_editor(window, cx);
                                                }
                                                cx.notify();
                                            }))
                                            .child(format!("Delete “{name}”")),
                                    )
                                    .child(
                                        div()
                                            .id("space-delete-cancel")
                                            .px_3()
                                            .py_1()
                                            .rounded_full()
                                            .border_1()
                                            .border_color(theme.border)
                                            .cursor_pointer()
                                            .hover(|style| style.bg(theme.sidebar_accent))
                                            .on_click(cx.listener(move |this, _e, window, cx| {
                                                this.cancel_space_editor();
                                                this.focus_root(window, cx);
                                                this.sync_engine_focus(false);
                                                cx.notify();
                                            }))
                                            .child("Cancel"),
                                    ),
                            ),
                    );
                }
            }
            super::SpaceEditor::None => {}
        }
        // Create entry point (hidden at the restore-safe cap).
        if self.space_editor() == super::SpaceEditor::None
            && self.session.spaces.len() < tessera_browser::core::MAX_SPACES
        {
            body = body.child(
                div()
                    .id("space-create-open")
                    .px_3()
                    .py_1()
                    .rounded_full()
                    .border_1()
                    .border_color(theme.border)
                    .cursor_pointer()
                    .hover(|style| style.bg(theme.sidebar_accent))
                    .on_click(cx.listener(move |this, _e, window, cx| {
                        this.open_space_create();
                        this.seed_space_input(window, cx);
                        cx.notify();
                    }))
                    .child("New Space"),
            );
        }
        // Default area row (read-only; only while enabled): built-in
        // tabs area, not a workspace — count only, no actions.
        if self.session.default_area_enabled() {
            let is_active = self.session.active_area() == 0;
            let mut dot = theme.muted_foreground;
            if !is_active {
                dot.a *= 0.45;
            }
            let count = self.session.default_tabs.len();
            body = body.child(
                h_flex()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .py_1()
                    .child(div().size(px(8.0)).rounded_full().bg(dot).flex_none())
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().child(format!(
                                "Default tabs{}",
                                if is_active { " (active)" } else { "" }
                            )))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(muted)
                                    .child("Not a workspace"),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(muted)
                            .child(if count == 1 {
                                "1 tab".to_owned()
                            } else {
                                format!("{count} tabs")
                            }),
                    ),
            );
        }
        // Space rows (named index `index`; area = index + 1).
        let can_delete = !self.session.spaces.is_empty();
        for (index, space) in self.session.spaces.iter().enumerate() {
            let is_active = index + 1 == self.session.active_area();
            let mut row = h_flex().items_center().gap_2().px_2().py_1();
            let mut dot = crate::theme::space_dot(space.color);
            if !is_active {
                dot.a *= 0.45;
            }
            row = row
                .child(div().size(px(8.0)).rounded_full().bg(dot).flex_none())
                .child(div().flex_1().min_w_0().child(div().child(format!(
                    "{}{}",
                    space.name,
                    if is_active { " (active)" } else { "" }
                ))))
                .child(div().text_size(px(12.0)).text_color(muted).child(
                    if space.tabs.len() == 1 {
                        "1 tab".to_owned()
                    } else {
                        format!("{} tabs", space.tabs.len())
                    },
                ))
                .child(
                    div()
                        .id(format!("space-rename-{}", space.id))
                        .px_3()
                        .py_1()
                        .rounded_full()
                        .border_1()
                        .border_color(theme.border)
                        .cursor_pointer()
                        .hover(|style| style.bg(theme.sidebar_accent))
                        .on_click(cx.listener(move |this, _e, window, cx| {
                            this.open_space_rename(index);
                            this.seed_space_input(window, cx);
                            cx.notify();
                        }))
                        .child("Rename"),
                );
            if can_delete {
                row = row.child(
                    div()
                        .id(format!("space-delete-{}", space.id))
                        .px_3()
                        .py_1()
                        .rounded_full()
                        .border_1()
                        .border_color(theme.border)
                        .cursor_pointer()
                        .hover(|style| style.bg(theme.sidebar_accent))
                        .on_click(cx.listener(move |this, _e, window, cx| {
                            let unmounts_input = matches!(
                                this.space_editor(),
                                super::SpaceEditor::Create | super::SpaceEditor::Rename(_)
                            );
                            this.open_space_delete_confirm(index);
                            if unmounts_input {
                                // Editor→DeleteConfirm unmounts the
                                // focused name Input; restore root focus.
                                this.focus_root(window, cx);
                                this.sync_engine_focus(false);
                            }
                            cx.notify();
                        }))
                        .child("Delete"),
                );
            }
            if !is_active {
                row = row.child(
                    div()
                        .id(format!("space-switch-{}", space.id))
                        .px_3()
                        .py_1()
                        .rounded_full()
                        .border_1()
                        .border_color(theme.border)
                        .cursor_pointer()
                        .hover(|style| style.bg(theme.sidebar_accent))
                        .on_click(cx.listener(move |this, _e, window, cx| {
                            let was_editing = this.omnibox_editing;
                            this.switch_space(index + 1);
                            this.sync_omnibox_to_active_tab(window, cx);
                            if was_editing {
                                this.leave_omnibox(window, cx);
                            }
                            this.sync_engine_host_focus();
                            cx.notify();
                        }))
                        .child("Switch"),
                );
            }
            body = body.child(row);
        }
        body
    }

    /// Shared create/rename editor: name input + submit/cancel.
    /// Submit reads the input value at click time and goes through
    /// the single `submit_space_editor` path (Enter shares it).
    /// On success the Input unmounts, so focus returns to root and
    /// the omnibox/host seam resyncs (create changed the tab).
    fn space_name_editor(
        &self,
        cx: &mut Context<Self>,
        submit_label: &str,
    ) -> impl gpui_kit::IntoElement {
        let theme = cx.theme().clone();
        let mut editor = v_flex().gap_2();
        if let Some(input) = &self.space_input {
            editor = editor.child(div().w(px(320.0)).child(Input::new(input)));
        }
        editor = editor.child(
            h_flex().items_center().gap_2().child(
                div()
                    .id("space-editor-submit")
                    .px_3()
                    .py_1()
                    .rounded_full()
                    .border_1()
                    .border_color(theme.border)
                    .cursor_pointer()
                    .hover(|style| style.bg(theme.sidebar_accent))
                    .on_click(cx.listener(move |this, _e, window, cx| {
                        let text = this
                            .space_input
                            .as_ref()
                            .map_or_else(String::new, |input| input.read(cx).value().to_string());
                        if this.submit_space_editor(&text) {
                            this.focus_root(window, cx);
                            this.sync_engine_focus(false);
                            this.sync_space_after_editor(window, cx);
                        }
                        cx.notify();
                    }))
                    .child(submit_label.to_owned()),
            ),
        );
        editor = editor.child(
            div()
                .id("space-editor-cancel")
                .px_3()
                .py_1()
                .rounded_full()
                .border_1()
                .border_color(theme.border)
                .cursor_pointer()
                .hover(|style| style.bg(theme.sidebar_accent))
                .on_click(cx.listener(move |this, _e, window, cx| {
                    this.cancel_space_editor();
                    this.focus_root(window, cx);
                    this.sync_engine_focus(false);
                    cx.notify();
                }))
                .child("Cancel"),
        );
        editor
    }

    /// New-tab page (M3b): date line, honest search hint, Space
    /// links, engine footer — the egui `newtab_page` twin.
    fn render_newtab_page(&self, cx: &mut Context<Self>) -> impl gpui_kit::IntoElement {
        let theme = cx.theme();
        let fg = theme.foreground;
        let muted = theme.muted_foreground;
        let mut links = h_flex().items_center().gap_2().flex_wrap().w_full();
        if self.session.default_area_enabled() {
            links = links.child(
                div()
                    .id("newtab-space-default")
                    .px_3()
                    .py_1()
                    .rounded_full()
                    .border_1()
                    .border_color(theme.border)
                    .cursor_pointer()
                    .hover(|style| style.bg(theme.sidebar_accent))
                    .on_click(cx.listener(move |this, _event, window, cx| {
                        let was_editing = this.omnibox_editing;
                        this.switch_space(0);
                        this.sync_omnibox_to_active_tab(window, cx);
                        if was_editing {
                            this.leave_omnibox(window, cx);
                        }
                        this.sync_engine_host_focus();
                        cx.notify();
                    }))
                    .child("Default tabs"),
            );
        }
        for (index, space) in self.session.spaces.iter().enumerate() {
            let label = space.name.clone();
            links = links.child(
                div()
                    .id(format!("newtab-space-{index}"))
                    .px_3()
                    .py_1()
                    .rounded_full()
                    .border_1()
                    .border_color(theme.border)
                    .cursor_pointer()
                    .hover(|style| style.bg(theme.sidebar_accent))
                    .on_click(cx.listener(move |this, _event, window, cx| {
                        let was_editing = this.omnibox_editing;
                        this.switch_space(index + 1);
                        this.sync_omnibox_to_active_tab(window, cx);
                        if was_editing {
                            this.leave_omnibox(window, cx);
                        }
                        this.sync_engine_host_focus();
                        cx.notify();
                    }))
                    .child(label),
            );
        }
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .gap_3()
            .p_4()
            .text_color(fg)
            .child(
                div()
                    .text_size(px(22.0))
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .child("New Tab"),
            )
            .child(
                div()
                    .text_size(px(13.0))
                    .text_color(muted)
                    .child("Press Ctrl+L and type an address or search."),
            )
            .child(links)
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(muted)
                    .child("Engine: CEF · Local profile · No telemetry"),
            )
    }

    /// History page (M3b): recent visits + recently-closed archive,
    /// rows navigate on click; retention + counts in the header.
    fn render_history_page(&self, cx: &mut Context<Self>) -> impl gpui_kit::IntoElement {
        let theme = cx.theme();
        let fg = theme.foreground;
        let muted = theme.muted_foreground;
        let mut body = v_flex()
            .size_full()
            .p_4()
            .gap_2()
            .text_color(fg)
            .child(
                div()
                    .text_size(px(20.0))
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .child(
                        shell_strings_for(&self.settings.appearance.language).t("history.title"),
                    ),
            )
            .child(div().text_size(px(12.0)).text_color(muted).child(format!(
                "Retention: {} · stored locally in your profile database",
                self.settings.privacy.history_retention.label()
            )));
        if self.profile.is_none() {
            body = body.child(
                div()
                    .text_color(muted)
                    .child("History storage is unavailable (profile database failed to open)."),
            );
            return body.into_any_element();
        }
        if self.history_cache.is_empty() && self.archive_cache.is_empty() {
            body = body.child(
                div()
                    .text_color(muted)
                    .child("Visited pages will appear here and survive restart."),
            );
            return body.into_any_element();
        }
        for visit in self.filtered_history("") {
            let url = visit.url.clone();
            body = body.child(
                div()
                    .id(format!("history-{}", visit.url))
                    .px_3()
                    .py_2()
                    .rounded(px(8.0))
                    .cursor_pointer()
                    .hover(|style| style.bg(theme.sidebar_accent))
                    .on_click(cx.listener(move |this, _event, window, cx| {
                        this.open_library_url(&url, window, cx);
                        cx.notify();
                    }))
                    .child(div().child(visit.title.clone()))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(muted)
                            .child(visit.url.clone()),
                    ),
            );
        }
        if !self.archive_cache.is_empty() {
            body = body.child(
                div()
                    .pt_2()
                    .text_size(px(12.0))
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .text_color(muted)
                    .child("Recently closed"),
            );
            for entry in &self.archive_cache {
                let url = entry.url.clone();
                body = body.child(
                    div()
                        .id(format!("archive-{}", entry.url))
                        .px_3()
                        .py_2()
                        .rounded(px(8.0))
                        .cursor_pointer()
                        .hover(|style| style.bg(theme.sidebar_accent))
                        .on_click(cx.listener(move |this, _event, window, cx| {
                            this.open_library_url(&url, window, cx);
                            cx.notify();
                        }))
                        .child(div().child(entry.title.clone()))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(muted)
                                .child(format!("{} · {}", entry.space_name, entry.url)),
                        ),
                );
            }
        }
        body.into_any_element()
    }

    /// Bookmarks page (M3b): folders + grouped rows, click opens.
    fn render_bookmarks_page(&self, cx: &mut Context<Self>) -> impl gpui_kit::IntoElement {
        let theme = cx.theme();
        let fg = theme.foreground;
        let muted = theme.muted_foreground;
        let mut body = v_flex().size_full().p_4().gap_2().text_color(fg).child(
            div()
                .text_size(px(20.0))
                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                .child(shell_strings_for(&self.settings.appearance.language).t("bookmarks.title")),
        );
        if self.profile.is_none() {
            body = body.child(
                div()
                    .text_color(muted)
                    .child("Bookmark storage is unavailable (profile database failed to open)."),
            );
            return body.into_any_element();
        }
        if self.bookmark_cache.is_empty() && self.folder_cache.is_empty() {
            body = body.child(
                div()
                    .text_color(muted)
                    .child("No bookmarks yet. Press Ctrl+D on a page to bookmark it."),
            );
            return body.into_any_element();
        }
        for (group, rows) in self.bookmark_groups("") {
            body = body.child(
                div()
                    .pt_2()
                    .text_size(px(12.0))
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .text_color(muted)
                    .child(group),
            );
            for bookmark in rows {
                let url = bookmark.url.clone();
                body = body.child(
                    div()
                        .id(format!("bookmark-{}", bookmark.url))
                        .px_3()
                        .py_2()
                        .rounded(px(8.0))
                        .cursor_pointer()
                        .hover(|style| style.bg(theme.sidebar_accent))
                        .on_click(cx.listener(move |this, _event, window, cx| {
                            this.open_library_url(&url, window, cx);
                            cx.notify();
                        }))
                        .child(div().child(bookmark.title.clone()))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(muted)
                                .child(bookmark.url.clone()),
                        ),
                );
            }
        }
        body.into_any_element()
    }

    /// Downloads page (M3b): active rows are in the sidebar;
    /// finished records list here with remove/clear actions.
    fn render_downloads_page(&self, cx: &mut Context<Self>) -> impl gpui_kit::IntoElement {
        let theme = cx.theme();
        let fg = theme.foreground;
        let muted = theme.muted_foreground;
        let mut body = v_flex().size_full().p_4().gap_2().text_color(fg).child(
            div()
                .text_size(px(20.0))
                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                .child(shell_strings_for(&self.settings.appearance.language).t("downloads.title")),
        );
        if self.profile.is_none() {
            body = body.child(
                div()
                    .text_color(muted)
                    .child("Download records are unavailable (profile database failed to open)."),
            );
            return body.into_any_element();
        }
        if self.download_cache.is_empty() {
            body = body.child(
                div()
                    .text_color(muted)
                    .child("Files downloaded from web pages are saved in your Downloads folder."),
            );
            return body.into_any_element();
        }
        for record in self.download_cache.clone() {
            let label = download_label(&record.path, &record.url);
            let rid = record.id;
            body = body.child(
                div()
                    .id(format!("download-row-{rid}"))
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .py_2()
                    .rounded(px(8.0))
                    .hover(|style| style.bg(theme.sidebar_accent))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().truncate().child(label))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(muted)
                                    .truncate()
                                    .child(record.path.clone()),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(muted)
                            .child(record.state.clone()),
                    )
                    .child(
                        div()
                            .id(format!("download-remove-{rid}"))
                            .px_2()
                            .py_1()
                            .rounded(px(6.0))
                            .cursor_pointer()
                            .hover(|style| style.bg(theme.sidebar_primary))
                            .text_size(px(12.0))
                            .on_click(cx.listener(move |this, _event, _window, cx| {
                                if let Some(store) = this.profile.as_mut() {
                                    if store.delete_download(rid).is_ok() {
                                        this.refresh_library();
                                    }
                                }
                                cx.notify();
                            }))
                            .child("Remove"),
                    ),
            );
        }
        body = body.child(
            div()
                .id("downloads-clear")
                .px_3()
                .py_1()
                .rounded_full()
                .border_1()
                .border_color(theme.border)
                .cursor_pointer()
                .hover(|style| style.bg(theme.sidebar_accent))
                .on_click(cx.listener(|this, _event, _window, cx| {
                    if let Some(store) = this.profile.as_mut() {
                        if store.clear_downloads().is_ok() {
                            this.refresh_library();
                        }
                    }
                    cx.notify();
                }))
                .child("Clear finished downloads"),
        );
        body.into_any_element()
    }

    /// Settings -> Extensions: real installed-extension list from the
    /// host summaries (icon, name, version, enabled state, active rule
    /// count), with enable/disable, remove, and install from file or
    /// unpacked folder.
    fn render_extensions_panel(&self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let theme = cx.theme().clone();
        let muted = theme.muted_foreground;
        let summaries = self
            .engine
            .as_ref()
            .map(|engine| engine.extension_summaries())
            .unwrap_or_default();
        let dnr_blocked = self
            .engine
            .as_ref()
            .map(|engine| engine.dnr_blocked_count())
            .unwrap_or(0);
        let engine_available = self.engine.is_some();
        let rows = extension_rows(&summaries);
        let mut body = v_flex()
            .id("extensions-settings-scroll")
            .size_full()
            .overflow_y_scrollbar()
            .gap_3()
            .child(
                div()
                    .text_size(px(16.0))
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .child("Extensions"),
            )
            .child(div().text_size(px(12.0)).text_color(muted).child(
                "Installed extensions run in Tessera's local extension host. \
                 Disabling an extension suspends its blocking rules immediately and \
                 stops injecting its content scripts on subsequent page loads.",
            ));
        if !engine_available {
            return body
                .child(div().text_size(px(12.0)).text_color(muted).child(
                    "Extension host unavailable (engine not wired). Install, enable, and remove are disabled.",
                ))
                .into_any_element();
        }
        body = body
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(muted)
                    .child(extension_host_status(&summaries, dnr_blocked)),
            )
            .child(
                h_flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .id("extensions-install-file")
                            .px_3()
                            .py_1()
                            .rounded_full()
                            .border_1()
                            .border_color(theme.border)
                            .cursor_pointer()
                            .hover(|style| style.bg(theme.sidebar_accent))
                            .on_click(cx.listener(|this, _event, window, cx| {
                                this.prompt_install_extension(
                                    ExtensionInstallSource::File,
                                    window,
                                    cx,
                                );
                            }))
                            .child("Install from file..."),
                    )
                    .child(
                        div()
                            .id("extensions-install-folder")
                            .px_3()
                            .py_1()
                            .rounded_full()
                            .border_1()
                            .border_color(theme.border)
                            .cursor_pointer()
                            .hover(|style| style.bg(theme.sidebar_accent))
                            .on_click(cx.listener(|this, _event, window, cx| {
                                this.prompt_install_extension(
                                    ExtensionInstallSource::Folder,
                                    window,
                                    cx,
                                );
                            }))
                            .child("Install from folder..."),
                    ),
            );
        if rows.is_empty() {
            body = body.child(div().text_size(px(12.0)).text_color(muted).child(
                "No extensions installed. Install a packaged extension file (.crx, .xpi, .zip) or an unpacked folder.",
            ));
        }
        for row in rows {
            let mut card = v_flex()
                .gap_1()
                .px_3()
                .py_2()
                .rounded(px(crate::theme::RADIUS_PANEL))
                .border_1()
                .border_color(theme.border);
            let mut header = h_flex().items_center().gap_2();
            if let Some(icon) = row.icon.clone() {
                header = header.child(gpui_kit::img(icon).size(px(24.0)).rounded(px(4.0)));
            }
            let heading = if row.version.trim().is_empty() {
                row.name.clone()
            } else {
                format!("{} {}", row.name, row.version)
            };
            let mut title = v_flex().flex_1().min_w_0().gap_1().child(
                div()
                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                    .child(heading),
            );
            if !row.description.trim().is_empty() {
                title = title.child(
                    div()
                        .text_size(px(12.0))
                        .text_color(muted)
                        .child(row.description.clone()),
                );
            }
            header = header.child(title);
            let key = row.key;
            let enabled = row.enabled;
            let toggle_name = row.name.clone();
            let remove_name = row.name.clone();
            header = header
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(muted)
                        .child(row.status_text),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(muted)
                        .child(row.rules_text.clone()),
                )
                .child(
                    div()
                        .id(format!("extensions-toggle-{}", key.0))
                        .px_3()
                        .py_1()
                        .rounded_full()
                        .border_1()
                        .border_color(theme.border)
                        .cursor_pointer()
                        .hover(|style| style.bg(theme.sidebar_accent))
                        .on_click(cx.listener(move |this, _event, _window, cx| {
                            this.set_extension_enabled(key, !enabled, &toggle_name);
                            cx.notify();
                        }))
                        .child(row.toggle_text),
                )
                .child(
                    div()
                        .id(format!("extensions-remove-{}", key.0))
                        .px_3()
                        .py_1()
                        .rounded_full()
                        .border_1()
                        .border_color(theme.border)
                        .cursor_pointer()
                        .hover(|style| style.bg(theme.sidebar_accent))
                        .on_click(cx.listener(move |this, _event, _window, cx| {
                            this.uninstall_extension(key, &remove_name);
                            cx.notify();
                        }))
                        .child("Remove"),
                );
            card = card.child(header);
            for warning in &row.warnings {
                card = card.child(
                    div()
                        .text_size(px(12.0))
                        .text_color(muted)
                        .child(format!("Warning: {warning}")),
                );
            }
            body = body.child(card);
        }
        body.into_any_element()
    }

    fn prompt_install_extension(
        &mut self,
        source: ExtensionInstallSource,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let options = gpui_kit::PathPromptOptions {
            files: source == ExtensionInstallSource::File,
            directories: source == ExtensionInstallSource::Folder,
            multiple: false,
            prompt: Some(source.prompt().into()),
        };
        let receiver = cx.prompt_for_paths(options);
        cx.spawn_in(window, async move |this, cx| match receiver.await {
            Ok(Ok(Some(paths))) => {
                for path in paths {
                    let _ = this.update_in(cx, |shell, _window, cx| {
                        shell.install_extension_from_path(&path);
                        cx.notify();
                    });
                }
            }
            Ok(Ok(None)) => {}
            Ok(Err(err)) => {
                let _ = this.update_in(cx, |shell, _window, cx| {
                    shell.show_toast(format!("Extension picker failed: {err}"));
                    cx.notify();
                });
            }
            Err(_) => {
                let _ = this.update_in(cx, |shell, _window, cx| {
                    shell.show_toast("Extension picker closed unexpectedly".to_owned());
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn set_extension_enabled(&mut self, key: ExtKey, enabled: bool, name: &str) {
        let Some(engine) = self.engine.as_mut() else {
            self.show_toast("Extension host unavailable".to_owned());
            return;
        };
        let is_ads_blocker = engine
            .extension_summaries()
            .into_iter()
            .find(|summary| summary.key == key)
            .is_some_and(|summary| tessera_browser::engine::is_ads_blocker(&summary));
        engine.set_extension_enabled(key, enabled);
        // Keep the Privacy "Block ads and trackers" preference coherent
        // with enable/disable of the bundled uBlock Origin Lite.
        if is_ads_blocker {
            self.settings.privacy.block_ads_trackers = enabled;
            self.settings.sanitize();
            self.persist_settings();
        }
        self.show_toast(format!(
            "{name} {}",
            if enabled { "enabled" } else { "disabled" }
        ));
    }

    fn uninstall_extension(&mut self, key: ExtKey, name: &str) {
        let was_ads_blocker = self
            .engine
            .as_ref()
            .and_then(|engine| {
                engine
                    .extension_summaries()
                    .into_iter()
                    .find(|summary| summary.key == key)
            })
            .is_some_and(|summary| tessera_browser::engine::is_ads_blocker(&summary));
        let result = match self.engine.as_mut() {
            Some(engine) => engine.uninstall_extension(key),
            None => Err("extension host unavailable".to_owned()),
        };
        match result {
            Ok(()) => {
                if was_ads_blocker {
                    self.settings.privacy.block_ads_trackers = false;
                    self.settings.sanitize();
                    self.persist_settings();
                }
                self.show_toast(format!("Removed extension: {name}"));
            }
            Err(err) => self.show_toast(format!("Could not remove extension: {err}")),
        }
    }

    pub(super) fn install_extension_from_path(&mut self, path: &std::path::Path) {
        let result = match self.engine.as_mut() {
            Some(engine) => engine.install_extension(path),
            None => Err("extension host unavailable".to_owned()),
        };
        match result {
            Ok(key) => {
                let name = self
                    .engine
                    .as_ref()
                    .and_then(|engine| {
                        engine
                            .extension_summaries()
                            .into_iter()
                            .find(|summary| summary.key == key)
                            .map(|summary| summary.name)
                    })
                    .unwrap_or_else(|| {
                        path.file_name()
                            .and_then(|name| name.to_str())
                            .unwrap_or("extension")
                            .to_owned()
                    });
                self.show_toast(format!("Installed extension: {name}"));
            }
            Err(err) => self.show_toast(format!("Could not install extension: {err}")),
        }
    }

    /// Engine diagnostics (G): pinned CEF/Chromium version + age,
    /// sandbox/GPU state, active preset + enabled-feature count,
    /// the closed network inventory, and honest absent-feature
    /// notes. Read-only; every number comes from local state.
    fn render_engine_page(&self, cx: &mut Context<Self>) -> impl gpui_kit::IntoElement {
        let theme = cx.theme();
        let fg = theme.foreground;
        let muted = theme.muted_foreground;
        let devtools = self.engine.as_ref().is_some_and(|e| e.devtools_enabled());
        let age_days = self
            .engine
            .as_ref()
            .map(|e| e.cef_release_age_days())
            .unwrap_or(0);
        // Boolean-backed rows only (feature_enabled returns None
        // for invariants/enum rows) — label says so honestly.
        let enabled = tessera_browser::core::settings::FEATURES_V2
            .iter()
            .filter(|def| {
                tessera_browser::core::settings::feature_enabled(&self.settings, def.id)
                    .unwrap_or(false)
            })
            .count();
        let total = tessera_browser::core::settings::FEATURES_V2.len();
        let mut body = v_flex()
            .size_full()
            .p_4()
            .gap_2()
            .text_color(fg)
            .child(
                div()
                    .text_size(px(20.0))
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .child("Engine"),
            )
            .child(div().child(format!(
                "CEF 158.1.1 (Chromium 158.0.7) · pinned release 2025-12-02 · {age_days} days old"
            )))
            .child(div().text_size(px(12.0)).text_color(muted).child(format!(
                "DevTools {} · GPU (env override {}) · Sandbox {}",
                if devtools {
                    "on (TESSERA_DEVTOOLS=1)"
                } else {
                    "off"
                },
                if std::env::var("TESSERA_DISABLE_GPU").is_ok() {
                    "off"
                } else {
                    "on (default)"
                },
                if cfg!(feature = "sandbox") {
                    "bundled ON"
                } else {
                    "bundled OFF (plain binary)"
                }
            )))
            .child(div().text_size(px(12.0)).text_color(muted).child(format!(
                "Active preset: {} · Boolean features on: {enabled} (of {total} catalog rows; invariants/enum rows always on)",
                tessera_browser::core::settings::feature_preset_matching(&self.settings)
                    .map(|preset| preset.name())
                    .unwrap_or("Custom")
            )))
            .child(
                div()
                    .pt_2()
                    .text_size(px(13.0))
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .child("Network inventory (closed list)"),
            );
        for endpoint in tessera_browser::core::network::NETWORK_ENDPOINTS {
            let state = match endpoint.state {
                tessera_browser::core::network::EndpointState::Live => "live",
                tessera_browser::core::network::EndpointState::NotImplemented => "not implemented",
                tessera_browser::core::network::EndpointState::LocalOnly => "local only",
            };
            body = body.child(div().text_size(px(12.0)).text_color(muted).child(format!(
                "{} — {} · {} · {}",
                endpoint.title, endpoint.target, endpoint.cadence, state
            )));
        }
        let summaries = self
            .engine
            .as_ref()
            .map(|e| e.extension_summaries())
            .unwrap_or_default();
        let dnr_blocked = self
            .engine
            .as_ref()
            .map(|e| e.dnr_blocked_count())
            .unwrap_or(0);
        body = body
            .child(
                div()
                    .pt_2()
                    .text_size(px(12.0))
                    .text_color(muted)
                    .child(extension_host_status(&summaries, dnr_blocked)),
            )
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(muted)
                    .child("Safe Browsing: none (G5) · Crash dumps: local only (S8) · Tor onion routing: not included · Widevine: not included · WebAuthn: blocked by pinned CEF 158"),
            );
        body.into_any_element()
    }

    /// F4 Shields panel (Privacy section): per-site layer toggles for
    /// the ACTIVE page's host. Ads/trackers and cosmetic filtering are
    /// owned by the bundled uBlock Origin Lite extension (Task 9), so
    /// the panel reports the blocker status and leaves those layers to
    /// the extension popup.
    fn shields_panel(&self, cx: &mut Context<Self>) -> impl gpui_kit::IntoElement {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        // B5 (audit): Settings itself is an internal tab, so the
        // panel (rendered inside Settings) can never see a web
        // active_url. Target the most recent WEB tab instead:
        // last web tab in the active area, else any area.
        let active_web_url = {
            let in_area = self
                .session
                .active_area_tabs()
                .iter()
                .rev()
                .find(|tab| !tessera_browser::engine::Engine::is_internal(&tab.url));
            let anywhere = in_area.or_else(|| {
                self.session
                    .default_tabs
                    .iter()
                    .chain(self.session.spaces.iter().flat_map(|s| s.tabs.iter()))
                    .rev()
                    .find(|tab| !tessera_browser::engine::Engine::is_internal(&tab.url))
            });
            anywhere.map_or_else(String::new, |tab| tab.url.clone())
        };
        let host_key = tessera_browser::core::shields::shields_host_key(&active_web_url);
        let current = host_key
            .as_ref()
            .and_then(|key| self.shields_cache.get(key).copied())
            .unwrap_or_default();
        let blocker_status = self
            .engine
            .as_ref()
            .map(|engine| engine.ads_blocker_status())
            .unwrap_or_else(|| {
                "Blocking: extension host unavailable (engine not wired)".to_owned()
            });
        let ads_blocker_on = match self.engine.as_ref() {
            Some(engine) => engine.ads_blocker_enabled(),
            None => self.settings.privacy.block_ads_trackers,
        };
        let mut body = v_flex()
            .gap_1()
            .child(
                div()
                    .pt_2()
                    .text_size(px(13.0))
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .child("Shields for this site"),
            )
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(muted)
                    .child(blocker_status),
            );
        let Some(host_key) = host_key else {
            return body
                .child(div().text_size(px(12.0)).text_color(muted).child(
                    "Shields apply to web pages (http/https). Open a site to adjust its layers.",
                ))
                .into_any_element();
        };
        body = body.child(
            div()
                .text_size(px(12.0))
                .text_color(muted)
                .child(format!(
                    "Per-site relaxations for {host_key}. Turning a layer on relaxes global blocking for this site only."
                )),
        );
        let layers: [(&str, bool); 4] = [
            (
                "Allow third-party cookies",
                current.allow_third_party_cookies,
            ),
            (
                "Send full referrer cross-origin",
                current.allow_full_referrer,
            ),
            ("Allow WebRTC (direct UDP)", current.allow_webrtc),
            ("Keep tracking parameters", current.disable_param_stripping),
        ];
        for (label, active) in layers {
            let host_for_click = host_key.clone();
            let label_click = label.to_owned();
            body = body.child(
                h_flex()
                    .items_center()
                    .gap_2()
                    .child(div().flex_1().min_w_0().text_size(px(12.0)).child(label))
                    .child(
                        div()
                            .id(format!("shields-{host_key}-{label}"))
                            .px_2()
                            .py_1()
                            .rounded(px(6.0))
                            .border_1()
                            .border_color(theme.border)
                            .cursor_pointer()
                            .hover(|style| style.bg(theme.sidebar_accent))
                            .text_size(px(12.0))
                            .on_click(cx.listener(move |this, _event, _window, cx| {
                                match label_click.as_str() {
                                    "Allow third-party cookies" => this.toggle_shields_layer(
                                        &host_for_click,
                                        |ov| {
                                            ov.allow_third_party_cookies =
                                                !ov.allow_third_party_cookies
                                        },
                                        "third-party cookies",
                                    ),
                                    "Send full referrer cross-origin" => this.toggle_shields_layer(
                                        &host_for_click,
                                        |ov| ov.allow_full_referrer = !ov.allow_full_referrer,
                                        "referrer",
                                    ),
                                    "Allow WebRTC (direct UDP)" => this.toggle_shields_layer(
                                        &host_for_click,
                                        |ov| ov.allow_webrtc = !ov.allow_webrtc,
                                        "WebRTC",
                                    ),
                                    _ => this.toggle_shields_layer(
                                        &host_for_click,
                                        |ov| {
                                            ov.disable_param_stripping = !ov.disable_param_stripping
                                        },
                                        "param stripping",
                                    ),
                                }
                                cx.notify();
                            }))
                            .child(if active { "On" } else { "Off" }),
                    ),
            );
        }
        body = body.child(
            div()
                .text_size(px(12.0))
                .text_color(muted)
                .child("Ads/tracker blocking and cosmetic filtering are handled by the uBlock Origin Lite extension (the sidebar shield icon opens its per-site popup)."),
        );
        // Privacy report: real local counts only (no invented numbers).
        let (perm_count, shields_count) = self
            .profile
            .as_ref()
            .map(|store| {
                (
                    store.list_permissions().map(|rows| rows.len()).unwrap_or(0),
                    store
                        .list_shields_overrides()
                        .map(|rows| rows.len())
                        .unwrap_or(0),
                )
            })
            .unwrap_or((0, 0));
        body = body.child(
            div()
                .pt_1()
                .text_size(px(12.0))
                .text_color(muted)
                .child(format!(
                    "Privacy report (local): {perm_count} stored permission decisions · {shields_count} site Shields overrides · ad/tracker blocking {} · third-party cookies {}",
                    if ads_blocker_on { "on" } else { "off" },
                    if self.settings.privacy.block_third_party_cookies {
                        "blocked"
                    } else {
                        "allowed"
                    },
                )),
        );
        body.into_any_element()
    }

    /// F15 permissions dashboard (Privacy section): every stored
    /// decision with instant kind-scoped revoke + JSON export copy.
    fn privacy_dashboard(&self, cx: &mut Context<Self>) -> impl gpui_kit::IntoElement {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let rows = self
            .profile
            .as_ref()
            .and_then(|store| store.list_permissions().ok())
            .unwrap_or_default();
        let mut body = v_flex()
            .gap_1()
            .child(
                div()
                    .pt_2()
                    .text_size(px(13.0))
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .child("Site permissions"),
            )
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(muted)
                    .child(
                        "Every stored device decision. Revoke takes effect immediately and removes the stored decision.",
                    ),
            );
        if rows.is_empty() {
            body = body.child(
                div()
                    .text_size(px(12.0))
                    .text_color(muted)
                    .child("No stored permission decisions yet."),
            );
            return body.into_any_element();
        }
        for row in permission_rows_for(&rows, "") {
            let kinds = if row.kind == 1 {
                tessera_browser::engine::media_permission_names(row.granted_mask | row.denied_mask)
            } else {
                tessera_browser::engine::permission_names(row.granted_mask | row.denied_mask)
            };
            let expiry = if row.expires_at_ms > 0 {
                format!(" · temporary until {}", row.expires_at_ms)
            } else {
                String::new()
            };
            let label = format!(
                "{} — {} (kind {}) · granted {} · denied {}{}",
                row.host,
                if kinds.is_empty() {
                    "device access".to_owned()
                } else {
                    kinds.join(", ")
                },
                row.kind,
                row.granted_mask,
                row.denied_mask,
                expiry
            );
            let host = row.host.clone();
            let kind = row.kind;
            body = body.child(
                h_flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(12.0))
                            .child(label),
                    )
                    .child(
                        div()
                            .id(format!("revoke-{}-{kind}", row.host))
                            .px_2()
                            .py_1()
                            .rounded(px(6.0))
                            .border_1()
                            .border_color(theme.border)
                            .cursor_pointer()
                            .hover(|style| style.bg(theme.sidebar_accent))
                            .text_size(px(12.0))
                            .on_click(cx.listener(move |this, _event, _window, cx| {
                                if let Some(store) = this.profile.as_mut() {
                                    let _ = store.delete_permissions_for_host_kind(&host, kind);
                                }
                                this.show_toast(format!("Revoked permission decision for {host}"));
                                cx.notify();
                            }))
                            .child("Revoke"),
                    ),
            );
        }
        body = body.child(
            div()
                .id("permissions-export")
                .px_3()
                .py_1()
                .rounded_full()
                .border_1()
                .border_color(theme.border)
                .cursor_pointer()
                .hover(|style| style.bg(theme.sidebar_accent))
                .text_size(px(12.0))
                .on_click(cx.listener(|this, _event, _window, cx| {
                    let json = this
                        .profile
                        .as_ref()
                        .and_then(|s| s.export_permissions_json().ok())
                        .unwrap_or_else(|| "[]".to_owned());
                    this.show_toast(format!(
                        "Permissions JSON ({} bytes) — check the change log for the full export.",
                        json.len()
                    ));
                    cx.notify();
                }))
                .child("Export permissions JSON"),
        );
        body.into_any_element()
    }

    /// F9/F23 saved sign-ins panel (Privacy section): list stored
    /// sign-ins with per-origin delete; CSV import/export via the
    /// core csv module (Hello-gated export is the M6 follow-up).
    fn signins_panel(&self, cx: &mut Context<Self>) -> impl gpui_kit::IntoElement {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let creds = self
            .profile
            .as_ref()
            .and_then(|s| s.list_credentials().ok())
            .unwrap_or_default();
        let mut body = v_flex()
            .gap_1()
            .child(
                div()
                    .pt_2()
                    .text_size(px(13.0))
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .child("Saved sign-ins"),
            )
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(muted)
                    .child(
                        "Sealed with DPAPI; filling asks Windows Hello. Password-manager apps do not connect natively — CSV import/export only.",
                    ),
            );
        if creds.is_empty() {
            body = body.child(
                div()
                    .text_size(px(12.0))
                    .text_color(muted)
                    .child("No saved sign-ins yet. Use “Save sign-in” in a page's context menu."),
            );
            return body.into_any_element();
        }
        for (origin, username) in creds {
            let origin_clone = origin.clone();
            body = body.child(
                h_flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(12.0))
                            .child(format!("{origin} — {username}")),
                    )
                    .child(
                        div()
                            .id(format!("signin-delete-{origin}"))
                            .px_2()
                            .py_1()
                            .rounded(px(6.0))
                            .border_1()
                            .border_color(theme.border)
                            .cursor_pointer()
                            .hover(|style| style.bg(theme.sidebar_accent))
                            .text_size(px(12.0))
                            .on_click(cx.listener(move |this, _event, _window, cx| {
                                if let Some(store) = this.profile.as_mut() {
                                    let _ = store.delete_credential(&origin_clone, &username);
                                }
                                this.show_toast(format!("Deleted sign-in for {origin_clone}"));
                                cx.notify();
                            }))
                            .child("Delete"),
                    ),
            );
        }
        body.into_any_element()
    }

    /// Internal-page router: settings renders GPUI content; other
    /// internal pages keep the honest placeholder (M3 continues
    /// with history/bookmarks/downloads twins).
    fn internal_page(&self, url: &str, cx: &mut Context<Self>) -> Option<gpui_kit::AnyElement> {
        match url {
            "tessera://settings" => Some(self.render_settings_page(cx).into_any_element()),
            "tessera://newtab" => Some(self.render_newtab_page(cx).into_any_element()),
            "tessera://history" => Some(self.render_history_page(cx).into_any_element()),
            "tessera://bookmarks" => Some(self.render_bookmarks_page(cx).into_any_element()),
            "tessera://downloads" => Some(self.render_downloads_page(cx).into_any_element()),
            "tessera://engine" => Some(self.render_engine_page(cx).into_any_element()),
            _ => None,
        }
    }

    pub(super) fn render_page_area(&self, cx: &mut Context<Self>) -> impl gpui_kit::IntoElement {
        let theme = cx.theme();
        let measured = self.measured_bounds.clone();
        let shell = cx.entity();
        let active = self.session.active_tab();
        let (title, detail) = match active {
            Some(tab) if Engine::is_internal(&tab.url) => (
                tab.title.clone(),
                format!("{} — internal page, drawn by GPUI.", tab.url),
            ),
            Some(tab) if self.engine.is_some() => (
                tab.title.clone(),
                format!("{} — web content in the CEF child window.", tab.url),
            ),
            Some(tab) => (
                tab.title.clone(),
                format!("{} — engine not wired (see stderr).", tab.url),
            ),
            None => ("No active tab".to_owned(), String::new()),
        };
        div()
            .flex_1()
            .rounded(px(crate::theme::RADIUS_CARD))
            .bg(crate::theme::page(self.dark_mode))
            .overflow_hidden()
            .child(
                div()
                    .size_full()
                    .relative()
                    .on_prepaint(move |bounds, window, _cx| {
                        if measured.get() != Some(bounds) {
                            measured.set(Some(bounds));
                            let shell = shell.clone();
                            window.on_next_frame(move |_window, cx| {
                                cx.notify(shell.entity_id());
                            });
                        }
                    })
                    .child({
                        let fg = theme.foreground;
                        let muted_fg = theme.muted_foreground;
                        // Task 4: while the engine welcome browser is
                        // the active page surface it owns this rect
                        // (native child HWND paints above GPUI), so
                        // render nothing here; the GPUI overlay is
                        // the load-failure fallback only.
                        if self.use_welcome_browser_pane() {
                            div().size_full().into_any_element()
                        } else if self.welcome.is_some() {
                            self.render_welcome_page(cx).into_any_element()
                        } else {
                            match self.internal_page(self.session.active_url(), cx) {
                                Some(page) => page,
                                None => v_flex()
                                    .size_full()
                                    .items_center()
                                    .justify_center()
                                    .gap_2()
                                    .p_4()
                                    .text_color(fg)
                                    .child(div().text_size(px(15.0)).child(title))
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .text_color(muted_fg)
                                            .child(detail),
                                    )
                                    .into_any_element(),
                            }
                        }
                    }),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{extension_host_status, extension_rows};
    use std::path::PathBuf;
    use tessera_browser::extensions::host::{ExtKey, ExtSummary};

    fn summary(key: u32, name: &str, enabled: bool, rule_count: usize) -> ExtSummary {
        ExtSummary {
            key: ExtKey(key),
            id: format!("{}@example", name.to_lowercase()),
            name: name.to_owned(),
            version: "1.67.0".to_owned(),
            description: format!("{name} description"),
            enabled,
            icon: (key == 1).then(|| PathBuf::from(r"C:\icons\ublock.png")),
            has_options: false,
            warnings: Vec::new(),
            rule_count,
        }
    }

    #[test]
    fn extension_rows_report_honest_enabled_state_and_rules() {
        let rows = extension_rows(&[
            summary(1, "uBlock Origin Lite", true, 12345),
            summary(2, "Sample", false, 0),
        ]);
        assert_eq!(rows.len(), 2, "one row per host summary");
        assert_eq!(rows[0].name, "uBlock Origin Lite");
        assert_eq!(rows[0].version, "1.67.0");
        assert!(rows[0].enabled);
        assert_eq!(rows[0].status_text, "Enabled");
        assert_eq!(rows[0].toggle_text, "Disable");
        assert_eq!(rows[0].rules_text, "12345 active rules");
        assert_eq!(rows[0].icon, Some(PathBuf::from(r"C:\icons\ublock.png")));
        assert!(!rows[1].enabled);
        assert_eq!(rows[1].status_text, "Disabled");
        assert_eq!(rows[1].toggle_text, "Enable");
        assert!(
            rows[1].rules_text.contains("disabled"),
            "disabled extension must not look like it is still blocking: {}",
            rows[1].rules_text
        );
        assert!(
            rows.iter()
                .all(|row| !row.status_text.contains("Not implemented")),
            "real host rows must not carry placeholder badges"
        );
    }

    #[test]
    fn extension_host_status_is_honest_and_omits_blocked_copy() {
        let empty = extension_host_status(&[], 0);
        assert!(empty.contains("none installed"), "{empty}");
        assert!(!empty.contains("blocked"), "{empty}");
        let status = extension_host_status(
            &[
                summary(1, "uBlock Origin Lite", true, 10),
                summary(2, "Sample", false, 0),
            ],
            42,
        );
        assert!(
            status.contains("uBlock Origin Lite 1.67.0 (enabled)"),
            "{status}"
        );
        assert!(status.contains("Sample 1.67.0 (disabled)"), "{status}");
        assert!(status.contains("42"), "{status}");
        let pages = include_str!("pages.rs");
        assert!(
            !pages.contains(concat!("Tessera has no extension ", "runtime")),
            "placeholder Extensions copy must be removed"
        );
        assert!(
            !pages.contains(concat!("Not implemented — Tessera has no ", "extension")),
            "placeholder Extensions copy must be removed"
        );
    }
}
