//! First-run Browser-Origin Picker overlay (step 5 slice 4).
//!
//! Rendered in the page area ahead of internal pages while
//! `welcome` is `Some`. Detection is existence-only (see
//! `tessera_browser::platform::browser_detect`): no profile reads,
//! no network. Abandoning writes nothing (Skip/Esc); choosing a
//! preset/origin pack persists through the sealed single writer.

use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::theme::ActiveTheme;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement,
    Styled,
};
use tessera_browser::core::settings::{
    enabled_feature_titles, preview_settings, welcome_origin_settings, welcome_preset_settings,
    BrowserOrigin, Density, FeaturePreset, MemorySaverMode, PreviewChoice, Settings,
};
use tessera_browser::core::welcome_action::WelcomeAction;
use tessera_browser::platform::browser_detect::DetectedBrowser;
use tessera_browser::platform::browser_import::{
    apply_import, build_import_preview, import_error_payload, import_preview_payload,
    import_report_payload, BrowserProfileSource, ImportChoices, ImportPreview, ImportReport,
};

use super::{now_ms, BrowserShell};

/// One selectable starting point on the welcome surface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum WelcomeChoice {
    Preset(FeaturePreset),
    Origin(BrowserOrigin),
}

impl WelcomeChoice {
    fn label(self) -> &'static str {
        match self {
            WelcomeChoice::Preset(preset) => preset.name(),
            WelcomeChoice::Origin(origin) => origin.name(),
        }
    }

    fn button_id(self) -> String {
        match self {
            WelcomeChoice::Preset(preset) => format!("welcome-preset-{}", preset.name()),
            WelcomeChoice::Origin(origin) => format!("welcome-origin-{}", origin.name()),
        }
        .to_ascii_lowercase()
        .replace(['/', '-', ' '], "-")
    }
}

/// Overlay state held on the shell while welcome is open.
#[derive(Clone, Debug)]
pub(super) struct WelcomeState {
    /// Expanded detail choice (`None` = collapsed).
    pub details: Option<WelcomeChoice>,
    /// Existence-only detection snapshot taken when opened.
    pub browsers: Vec<DetectedBrowser>,
}

impl WelcomeState {
    pub(super) fn new() -> Self {
        Self {
            details: None,
            browsers: tessera_browser::platform::browser_detect::detect_installed_browsers_env(),
        }
    }
}

/// Live-preview state (spec §Live preview semantics): the settings
/// snapshot taken when welcome opens, plus any session tabs created
/// during preview (Essentials pinning, Task 5). Preview candidates
/// are computed over `snapshot`, applied in memory only, restored
/// on skip/reset, and persisted only on complete.
#[derive(Clone, Debug)]
pub(super) struct WelcomePreview {
    pub(super) snapshot: Settings,
    pub(super) created_tab_ids: Vec<u64>,
    /// Task 8: the built import preview for the current request
    /// (worker-built from snapshot copies; `None` until it lands).
    pub(super) import_preview: Option<ImportPreview>,
    /// Monotonic request id: worker results landing after a newer
    /// request (or a reset) are stale and discarded on poll.
    pub(super) import_generation: u64,
}

impl WelcomePreview {
    pub(super) fn new(snapshot: Settings) -> Self {
        Self {
            snapshot,
            created_tab_ids: Vec::new(),
            import_preview: None,
            import_generation: 0,
        }
    }
}

/// One finished preview build from the worker thread, delivered
/// over the shell's result channel and polled on the GPUI main
/// thread (`poll_welcome_import_results`).
pub(super) struct ImportPreviewOutcome {
    pub(super) generation: u64,
    pub(super) result: Result<ImportPreview, String>,
}

impl BrowserShell {
    /// Opens the welcome overlay as a manual re-run (Settings →
    /// Features). Pure state change: no settings/session writes.
    /// Caller reconciles the engine so CEF panes hide (see the
    /// Re-run Welcome click handler).
    pub(super) fn open_welcome_rerun(&mut self) {
        self.welcome = Some(WelcomeState::new());
        self.welcome_preview = Some(WelcomePreview::new(self.settings.clone()));
        self.welcome_failed = false;
        self.welcome_browser_requested = None;
        // Task 4: show the dedicated browser (reconcile requests it
        // at the measured rect on the next frame).
        self.reconcile_engine();
    }

    /// Removes tabs created during live preview (Essentials pinning)
    /// and sheds their cached icons.
    fn remove_preview_created_tabs(&mut self, ids: Vec<u64>) {
        for id in ids {
            self.session.close_tab_by_id(id);
            self.tab_icons.remove(&id);
            self.tab_icon_pngs.remove(&id);
        }
    }

    /// Dismisses welcome without persisting anything (Skip/Esc).
    /// Restores the pre-welcome settings snapshot in memory and
    /// re-syncs the engine privacy switches, so a previewed density
    /// or flag never leaks past the skip. A first-run skip
    /// reappears next launch by design. Restores the CEF seam
    /// (panes were hidden while open) and reasserts host focus so
    /// the restored page receives keyboard input.
    pub(super) fn abandon_welcome(&mut self) {
        if let Some(preview) = self.welcome_preview.take() {
            self.settings = preview.snapshot;
            self.remove_preview_created_tabs(preview.created_tab_ids);
        }
        self.welcome = None;
        self.welcome_failed = false;
        self.destroy_welcome_browser_if_any();
        self.sync_engine_privacy_switches();
        self.reconcile_engine();
        self.sync_engine_host_focus();
    }

    /// Restart-preview: restores the snapshot live while welcome
    /// stays open (the page resets its own form state likewise).
    pub(super) fn reset_welcome_preview(&mut self) {
        let (snapshot, created) = match &mut self.welcome_preview {
            Some(preview) => (
                preview.snapshot.clone(),
                std::mem::take(&mut preview.created_tab_ids),
            ),
            None => return,
        };
        self.settings = snapshot;
        self.remove_preview_created_tabs(created);
        if let Some(preview) = &mut self.welcome_preview {
            preview.import_preview = None;
            preview.import_generation += 1;
        }
        self.sync_engine_privacy_switches();
    }

    /// Applies one live-preview candidate: computed over the
    /// snapshot (choices supersede, never stack), assigned in
    /// memory, sanitized, and pushed to the engine privacy switches
    /// so density/flags change beside the page immediately. Never
    /// persists and never logs.
    pub(super) fn apply_welcome_preview(&mut self, choice: PreviewChoice) {
        let Some(preview) = &self.welcome_preview else {
            return;
        };
        self.settings = preview_settings(&preview.snapshot, choice);
        self.settings.sanitize();
        self.sync_engine_privacy_switches();
    }

    /// Persists the current (previewed) candidate through the sealed
    /// single writer with the completion flag set. On persist
    /// failure the welcome stays open (state and preview untouched,
    /// disk unchanged — `apply_and_persist` guarantees it) so the
    /// caller can toast/push and the user can retry or skip.
    /// Idempotent: a second call with no preview open re-persists
    /// the same completed settings.
    fn persist_welcome_candidate(&mut self) -> Result<(), String> {
        let mut candidate = self.settings.clone();
        candidate.welcome_completed = true;
        match &self.settings_store {
            Some(store) => {
                store.apply_and_persist(&mut self.settings, "welcome", |next| {
                    *next = candidate.clone();
                    String::new()
                })?;
            }
            None => {
                self.settings = candidate;
                self.settings.sanitize();
            }
        }
        Ok(())
    }

    /// Page Complete path: persist, then RETAIN the welcome state
    /// and browser so the page's done screen (shown from the host
    /// success push) stays alive until Indulge (`open_new_tab`)
    /// tears it down. On persist failure nothing changes and the
    /// caller pushes the failure for a visible retry.
    pub(super) fn complete_welcome_for_page(&mut self) -> Result<(), String> {
        self.persist_welcome_candidate()?;
        self.welcome_preview = None;
        self.welcome_failed = false;
        self.sync_engine_privacy_switches();
        self.sync_engine_host_focus();
        let now = now_ms();
        self.mark_session_dirty(now);
        self.reconcile_engine();
        Ok(())
    }

    /// Pushes one confirmed save outcome to the welcome page. No
    /// engine (tests/GPUI fallback) is a no-op — toasts remain the
    /// shell-side record there.
    fn push_welcome_save_result(&self, action: &str, ok: bool, message: &str) {
        if let Some(engine) = &self.engine {
            engine.push_welcome_save_result(action, ok, message);
        }
    }

    /// Pins one Essential host live: creates a pinned, unloaded
    /// session tab (tracked in `created_tab_ids` so Skip/Reset can
    /// remove it) unless a pinned tab for the host already exists —
    /// pre-existing pins are never duplicated or tracked. Always
    /// requests the host favicon (engine dedupes starter/cached/
    /// in-flight hosts). Memory-only: persistence rides the normal
    /// session save on Complete.
    pub(super) fn pin_welcome_essential(&mut self, host: &str) {
        if self.session.pinned_tab_id_for_host(host).is_none() {
            if let Some(id) = self.session.open_pinned_essential_tab(host) {
                if let Some(preview) = &mut self.welcome_preview {
                    if !preview.created_tab_ids.contains(&id) {
                        preview.created_tab_ids.push(id);
                    }
                }
            }
        }
        self.request_welcome_favicon(host);
    }

    /// Reconciles preview Essentials to the page's checked-host set
    /// (`toggle_essential`): pins every listed host, removes
    /// preview-created tabs the page unchecked. Pre-existing pins
    /// are untouched (they are not tracked).
    pub(super) fn set_welcome_essentials(&mut self, hosts: &[String]) {
        for host in hosts {
            self.pin_welcome_essential(host);
        }
        let stale: Vec<u64> = match &self.welcome_preview {
            Some(preview) => preview
                .created_tab_ids
                .iter()
                .copied()
                .filter(|id| {
                    self.session.tab_by_id(*id).is_none_or(|tab| {
                        !hosts
                            .iter()
                            .any(|host| host == &tessera_browser::core::host_of(&tab.url))
                    })
                })
                .collect(),
            None => Vec::new(),
        };
        if let Some(preview) = &mut self.welcome_preview {
            preview.created_tab_ids.retain(|id| !stale.contains(id));
        }
        self.remove_preview_created_tabs(stale);
    }

    /// Asks the engine to fetch+serve one host's favicon (no-op
    /// without an engine, e.g. tests; invalid hosts are refused
    /// engine-side before any fetch or script interpolation).
    fn request_welcome_favicon(&self, host: &str) {
        if let Some(engine) = &self.engine {
            engine.fetch_welcome_favicon(host);
        }
    }

    /// Pushes one import payload (preview/report/error JSON built
    /// from the importer model) to the welcome page. No engine
    /// (tests) is a no-op — the toast is the shell-side record.
    fn push_welcome_import_payload(&self, payload_json: String) {
        if let Some(engine) = &self.engine {
            engine.push_welcome_import_payload(&payload_json);
        }
    }

    /// Resolves a page browser-group id (`import_preview_request`)
    /// to the detected profile with that origin. `None` when the
    /// detector found no profile dir for it (nothing to snapshot).
    fn resolve_import_source(&self, browser_id: &str) -> Option<BrowserProfileSource> {
        // Exact stable id first (each detected browser is its own
        // source); legacy origin-group ids fall back to the first
        // detected browser in that group.
        let state = self.welcome.as_ref()?;
        let detected = state
            .browsers
            .iter()
            .find(|b| b.stable_id() == browser_id)
            .or_else(|| {
                let origin = welcome_origin_id(browser_id)?;
                state.browsers.iter().find(|b| b.origin == origin)
            })?;
        BrowserProfileSource::from_detected(detected)
    }

    /// Handles `import_preview_request`: builds the preview on a
    /// worker thread from temp snapshot copies (never the GPUI
    /// thread, never live profile files). The result is polled on
    /// the main thread via `poll_welcome_import_results`; counts
    /// shown are snapshot-at-preview values (history is re-read at
    /// confirm time, so they may drift — the page says so).
    pub(super) fn request_welcome_import_preview(&mut self, browser_id: &str) {
        // A new request supersedes any built preview: clear it with
        // the generation bump so a failed/pending rebuild can never
        // leave a stale preview confirmable. (After a confirm Err
        // the preview is retained for idempotent retry — that path
        // does not come through here.)
        let generation = match &mut self.welcome_preview {
            Some(preview) => {
                preview.import_generation += 1;
                preview.import_preview = None;
                preview.import_generation
            }
            None => return,
        };
        let Some(source) = self.resolve_import_source(browser_id) else {
            let message =
                "Import preview unavailable: no profile found for that browser on this PC."
                    .to_owned();
            self.push_welcome_import_payload(import_error_payload(&message).to_string());
            self.show_toast(message);
            return;
        };
        let cutoff_ms = self
            .welcome_preview
            .as_ref()
            .map(|preview| {
                preview
                    .snapshot
                    .privacy
                    .history_retention
                    .to_storage()
                    .cutoff_ms(now_ms())
            })
            .unwrap_or(None);
        let (sender, receiver) = std::sync::mpsc::channel::<ImportPreviewOutcome>();
        self.welcome_import_rx = Some(receiver);
        let waker = self.engine.as_ref().map(|engine| engine.shell_waker());
        let spawned = std::thread::Builder::new()
            .name("tessera-import-preview".to_owned())
            .spawn(move || {
                let result = build_import_preview(&source, &std::env::temp_dir(), cutoff_ms)
                    .map_err(|err| err.to_string());
                let _ = sender.send(ImportPreviewOutcome { generation, result });
                if let Some(waker) = waker {
                    waker.engine_wake();
                }
            });
        if let Err(err) = spawned {
            let message = format!("Import preview unavailable: {err}");
            self.push_welcome_import_payload(import_error_payload(&message).to_string());
            self.show_toast(message);
        }
    }

    /// Polls finished worker preview builds (main thread only).
    /// Stale generations (superseded request, reset, closed
    /// welcome) are discarded. A landed preview is stored for
    /// confirm and pushed to the page; a failed build pushes an
    /// error payload (no counts) and toasts.
    pub(super) fn poll_welcome_import_results(&mut self) {
        let Some(receiver) = self.welcome_import_rx.take() else {
            return;
        };
        let mut outcomes: Vec<ImportPreviewOutcome> = Vec::new();
        let mut disconnected = false;
        loop {
            match receiver.try_recv() {
                Ok(outcome) => outcomes.push(outcome),
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
        }
        if !disconnected {
            self.welcome_import_rx = Some(receiver);
        }
        for outcome in outcomes {
            let current = self
                .welcome_preview
                .as_ref()
                .map(|preview| preview.import_generation);
            if current != Some(outcome.generation) {
                continue;
            }
            match outcome.result {
                Ok(preview) => {
                    let json = import_preview_payload(&preview).to_string();
                    if let Some(state) = &mut self.welcome_preview {
                        state.import_preview = Some(preview);
                    }
                    self.push_welcome_import_payload(json);
                }
                Err(message) => {
                    // Current-generation build failed: clear any
                    // retained preview so confirm cannot apply it.
                    if let Some(state) = &mut self.welcome_preview {
                        state.import_preview = None;
                    }
                    self.push_welcome_import_payload(import_error_payload(&message).to_string());
                    self.show_toast(format!("Import preview unavailable: {message}"));
                }
            }
        }
    }

    /// Applies the ticked categories of the built preview through
    /// `apply_import` (the only writer; blocked categories write
    /// nothing and report their model reason). Synchronous on the
    /// shell thread like the other profile writes; the preview
    /// build is the off-thread part.
    ///
    /// # Errors
    ///
    /// Returns a user-facing message when no preview was built, no
    /// profile store is attached, or the apply failed. An apply
    /// `Err` means a partial apply may have landed (idempotent —
    /// retry is safe); the message says so and claims no counts.
    pub(super) fn confirm_welcome_import(
        &mut self,
        categories: &[String],
    ) -> Result<ImportReport, String> {
        let preview = self
            .welcome_preview
            .as_ref()
            .and_then(|state| state.import_preview.clone())
            .ok_or_else(|| {
                "Import preview not built yet — build the preview, then confirm.".to_owned()
            })?;
        let choices = ImportChoices {
            bookmarks: categories.iter().any(|c| c == "bookmarks"),
            history: categories.iter().any(|c| c == "history"),
            cookies: categories.iter().any(|c| c == "cookies"),
            passwords: categories.iter().any(|c| c == "passwords"),
        };
        let profile = self
            .profile
            .as_mut()
            .ok_or_else(|| "Profile store unavailable — nothing was imported.".to_owned())?;
        apply_import(profile, &preview, &choices).map_err(|err| {
            format!(
                "Import failed — some items may already have been imported. Retrying is safe: {err}"
            )
        })
    }

    /// Routes validated welcome-bridge actions (Task 2 queue) to
    /// their live-preview effects. Preview/select/essential actions
    /// are silent; terminal failures (complete/open_new_tab persist
    /// errors) toast and keep the welcome open.
    pub(super) fn handle_welcome_actions(&mut self, actions: Vec<WelcomeAction>) {
        for action in actions {
            match action {
                WelcomeAction::SelectBrowser(_) => {}
                WelcomeAction::PreviewPreset(id) => {
                    if let Some(preset) = welcome_preset_id(&id) {
                        self.apply_welcome_preview(PreviewChoice::Preset(preset));
                    }
                }
                WelcomeAction::PreviewOrigin(id) => {
                    if let Some(origin) = welcome_origin_id(&id) {
                        self.apply_welcome_preview(PreviewChoice::Origin(origin));
                    }
                }
                WelcomeAction::PreviewCustom { density, saver } => {
                    if let (Some(density), Some(saver)) =
                        (welcome_density_id(&density), welcome_saver_id(&saver))
                    {
                        self.apply_welcome_preview(PreviewChoice::Custom { density, saver });
                    }
                }
                WelcomeAction::ToggleEssential(hosts) => {
                    self.set_welcome_essentials(&hosts);
                }
                WelcomeAction::AddEssential(host) => {
                    self.pin_welcome_essential(&host);
                }
                WelcomeAction::ImportPreviewRequest(browser) => {
                    self.request_welcome_import_preview(&browser);
                }
                WelcomeAction::ImportConfirm(categories) => {
                    match self.confirm_welcome_import(&categories) {
                        Ok(report) => {
                            self.push_welcome_import_payload(
                                import_report_payload(&report).to_string(),
                            );
                            self.show_toast(import_report_toast(&report));
                        }
                        Err(message) => {
                            // No counts claimed: an apply error may
                            // have landed idempotent rows already.
                            // The built preview stays for retry.
                            self.push_welcome_import_payload(
                                import_error_payload(&message).to_string(),
                            );
                            self.show_toast(message);
                        }
                    }
                }
                WelcomeAction::Complete => {
                    // Confirmed completion: the page shows its done
                    // screen only from the success push below; a
                    // persist failure pushes an error instead (the
                    // page re-enables Finish for a visible retry).
                    match self.complete_welcome_for_page() {
                        Ok(()) => self.push_welcome_save_result("complete", true, ""),
                        Err(err) => {
                            let message = format!("Welcome choice not saved: {err}");
                            self.push_welcome_save_result("complete", false, &message);
                            self.show_toast(message);
                        }
                    }
                    // Ruling 3: terminal — stop draining this batch.
                    break;
                }
                WelcomeAction::OpenNewTab => {
                    // Ruling 2: after a successful Complete the choice
                    // is saved; short-circuit without re-persisting so
                    // a transient disk failure cannot suppress the tab.
                    // Indulge is also what finally tears down the
                    // retained welcome browser from the page path.
                    let already_done =
                        self.welcome_preview.is_none() && self.settings.welcome_completed;
                    if already_done {
                        self.welcome = None;
                        self.destroy_welcome_browser_if_any();
                        self.new_tab();
                    } else {
                        match self.complete_welcome_for_page() {
                            Ok(()) => {
                                self.welcome = None;
                                self.destroy_welcome_browser_if_any();
                                self.new_tab();
                            }
                            Err(err) => {
                                let message = format!("Welcome choice not saved: {err}");
                                self.push_welcome_save_result("complete", false, &message);
                                self.show_toast(message);
                            }
                        }
                    }
                    break;
                }
                WelcomeAction::Skip => {
                    // Page Skip rolls preview candidates back but
                    // keeps the welcome alive for the Essentials
                    // step; the push confirms before the page moves.
                    self.reset_welcome_preview();
                    self.push_welcome_save_result("skip", true, "");
                    break;
                }
                WelcomeAction::ResetPreview => self.reset_welcome_preview(),
            }
        }
    }

    /// Expands/collapses one choice's detail list.
    pub(super) fn toggle_welcome_detail(&mut self, choice: WelcomeChoice) {
        if let Some(state) = &mut self.welcome {
            state.details = if state.details == Some(choice) {
                None
            } else {
                Some(choice)
            };
        }
    }

    /// Candidate Settings for a welcome choice (core helpers, pure).
    /// Computed over the preview snapshot while one is open, so a
    /// live-previewed density never becomes the next candidate's base.
    pub(super) fn welcome_candidate(
        &self,
        choice: WelcomeChoice,
    ) -> tessera_browser::core::settings::Settings {
        let base = match &self.welcome_preview {
            Some(preview) => &preview.snapshot,
            None => &self.settings,
        };
        match choice {
            WelcomeChoice::Preset(preset) => welcome_preset_settings(base, preset),
            WelcomeChoice::Origin(origin) => welcome_origin_settings(base, origin),
        }
    }

    /// Applies a welcome choice through the sealed single writer.
    /// Without a store (tests) the candidate is applied locally.
    /// On persist failure the overlay stays open and settings are
    /// unchanged. On success: clear overlay, re-assert engine
    /// privacy switches, mark session dirty, reconcile panes.
    pub(super) fn apply_welcome_choice(&mut self, choice: WelcomeChoice) -> Result<String, String> {
        let candidate = self.welcome_candidate(choice);
        match &self.settings_store {
            Some(store) => {
                store.apply_and_persist(&mut self.settings, "preset", |next| {
                    *next = candidate.clone();
                    String::new()
                })?;
            }
            None => {
                self.settings = candidate;
                self.settings.sanitize();
            }
        }
        self.welcome = None;
        self.welcome_preview = None;
        self.welcome_failed = false;
        self.destroy_welcome_browser_if_any();
        self.sync_engine_privacy_switches();
        self.sync_engine_host_focus();
        let now = now_ms();
        self.mark_session_dirty(now);
        self.reconcile_engine();
        Ok(format!("Welcome choice applied: {}", choice.label()))
    }

    /// Pushes the four engine privacy switches to CEF after a
    /// preset/origin/catalog change (mirrors Privacy toggle wiring).
    pub(super) fn sync_engine_privacy_switches(&mut self) {
        if let Some(engine) = &mut self.engine {
            engine.set_ads_blocker_enabled(self.settings.privacy.block_ads_trackers);
            engine.set_block_third_party_cookies(self.settings.privacy.block_third_party_cookies);
            engine.set_https_first(self.settings.privacy.https_first);
            engine.set_block_fingerprinting(self.settings.privacy.block_fingerprinting);
        }
    }

    fn welcome_choice_row(
        &self,
        choice: WelcomeChoice,
        cx: &mut Context<Self>,
    ) -> impl gpui_kit::IntoElement {
        let theme = cx.theme();
        let expanded = self
            .welcome
            .as_ref()
            .is_some_and(|state| state.details == Some(choice));
        let mut row = v_flex()
            .gap_1()
            .px_3()
            .py_2()
            .rounded(px(crate::theme::RADIUS_PANEL))
            .border_1()
            .border_color(theme.border)
            .child(
                h_flex().items_center().gap_2().child(
                    div()
                        .id(choice.button_id())
                        .px_3()
                        .py_1()
                        .rounded_full()
                        .border_1()
                        .border_color(theme.border)
                        .cursor_pointer()
                        .hover(|style| style.bg(theme.sidebar_accent))
                        .on_click(cx.listener(move |this, _e, _w, cx| {
                            this.toggle_welcome_detail(choice);
                            cx.notify();
                        }))
                        .child(choice.label()),
                ),
            );
        if expanded {
            let candidate = self.welcome_candidate(choice);
            let titles = enabled_feature_titles(&candidate);
            row = row.child(
                div()
                    .text_size(px(12.0))
                    .text_color(theme.muted_foreground)
                    .child(format!(
                        "Enabled in this starting point: {}. Starting point only — untagged \
                         features stay off; security-sensitive and endpoint features stay \
                         off in every pack.",
                        if titles.is_empty() {
                            "nothing extra".to_owned()
                        } else {
                            titles.join(", ")
                        }
                    )),
            );
            if matches!(choice, WelcomeChoice::Origin(BrowserOrigin::ChromeEdge)) {
                row = row.child(
                    div()
                        .text_size(px(12.0))
                        .text_color(theme.muted_foreground)
                        .child("Horizontal tabs are not built yet — tabs stay in the sidebar."),
                );
            }
            row = row.child(
                div()
                    .id(format!("{}-apply", choice.button_id()))
                    .px_3()
                    .py_1()
                    .rounded_full()
                    .border_1()
                    .border_color(theme.border)
                    .when(true, |this| this.bg(theme.sidebar_primary))
                    .cursor_pointer()
                    .hover(|style| style.bg(theme.sidebar_accent))
                    .on_click(cx.listener(move |this, _e, _w, cx| {
                        match this.apply_welcome_choice(choice) {
                            Ok(summary) => this.show_toast(summary),
                            Err(err) => this.show_toast(format!("Welcome choice not saved: {err}")),
                        }
                        cx.notify();
                    }))
                    .child(format!("Use {}", choice.label())),
            );
        }
        row
    }

    /// Welcome overlay body (page-area surface; no modal primitive).
    pub(super) fn render_welcome_page(&self, cx: &mut Context<Self>) -> impl gpui_kit::IntoElement {
        let theme = cx.theme().clone();
        let foreground = theme.foreground;
        let muted = theme.muted_foreground;
        let Some(state) = &self.welcome else {
            return div().into_any_element();
        };
        let mut body = v_flex()
            .size_full()
            .p_5()
            .gap_3()
            .overflow_y_scrollbar()
            .text_color(foreground)
            .child(
                div()
                    .text_size(px(22.0))
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .child("Welcome to Tessera"),
            )
            .child(div().text_size(px(13.0)).text_color(muted).child(
                "Choose a starting point. Tessera reads no other browser's \
                         bookmarks, history, cookies, or passwords, and makes no \
                         network requests here.",
            ));
        // Detected browsers (existence only) + manual origin fallback.
        body = body.child(
            div()
                .text_size(px(16.0))
                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                .child("Coming from a browser"),
        );
        if state.browsers.is_empty() {
            body = body.child(
                div()
                    .text_size(px(12.0))
                    .text_color(muted)
                    .child("No other installed browser was detected on this PC."),
            );
        } else {
            let names: Vec<&str> = state.browsers.iter().map(|b| b.display_name).collect();
            body = body.child(
                div()
                    .text_size(px(12.0))
                    .text_color(muted)
                    .child(format!("Detected on this PC: {}.", names.join(", "))),
            );
        }
        for origin in BrowserOrigin::ALL {
            body = body.child(self.welcome_choice_row(WelcomeChoice::Origin(origin), cx));
        }
        body = body.child(
            div()
                .text_size(px(16.0))
                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                .child("Pick a preset"),
        );
        for preset in FeaturePreset::ALL {
            body = body.child(self.welcome_choice_row(WelcomeChoice::Preset(preset), cx));
        }
        body = body
            .child(
                h_flex().items_center().gap_3().child(
                    div()
                        .id("welcome-skip")
                        .px_3()
                        .py_1()
                        .rounded_full()
                        .border_1()
                        .border_color(theme.border)
                        .cursor_pointer()
                        .hover(|style| style.bg(theme.sidebar_accent))
                        .on_click(cx.listener(move |this, _e, _w, cx| {
                            this.abandon_welcome();
                            cx.notify();
                        }))
                        .child("Skip for now"),
                ),
            )
            .child(div().text_size(px(12.0)).text_color(muted).child(
                "Importing bookmarks and history from another browser \
                          is part of the setup wizard; nothing is imported \
                          automatically. The Feature Catalog lives in \
                          Settings → Features.",
            ));
        body.into_any_element()
    }
}

/// One-line toast for a finished import report: applied counts for
/// categories that landed, plus skipped-with-reason labels (model
/// reason text, verbatim) for categories that did not. "Not
/// selected" skips are omitted — nothing was promised for them.
fn import_report_toast(report: &ImportReport) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut skipped_labels: Vec<String> = Vec::new();
    for (label, applied_noun, category) in [
        ("Bookmarks", "bookmarks", &report.bookmarks),
        ("History", "history visits", &report.history),
        ("Cookies", "cookies", &report.cookies),
        ("Passwords", "passwords", &report.passwords),
    ] {
        if category.applied > 0 {
            parts.push(format!("{} {applied_noun}", category.applied));
        }
        if let Some(reason) = category.reason {
            if reason != tessera_browser::platform::browser_import::APPLY_NOT_SELECTED_REASON {
                skipped_labels.push(format!("{label} skipped — {reason}"));
            }
        }
    }
    let mut out = if parts.is_empty() {
        "Nothing imported.".to_owned()
    } else {
        format!("Imported {}.", parts.join(", "))
    };
    if !skipped_labels.is_empty() {
        out.push(' ');
        out.push_str(&skipped_labels.join("; "));
        out.push('.');
    }
    out
}

/// Page preset id (`preview_preset?preset=`) → preset. The bridge
/// parser already allowlists values; unknown ids simply never preview.
fn welcome_preset_id(id: &str) -> Option<FeaturePreset> {
    match id {
        "calm" => Some(FeaturePreset::Calm),
        "balanced" => Some(FeaturePreset::Balanced),
        "workspace" => Some(FeaturePreset::Workspace),
        "privacy" => Some(FeaturePreset::PrivacyFirst),
        "everything" => Some(FeaturePreset::Everything),
        _ => None,
    }
}

/// Page origin id (`preview_origin?origin=`) → browser origin pack.
fn welcome_origin_id(id: &str) -> Option<BrowserOrigin> {
    match id {
        "arczen" => Some(BrowserOrigin::ArcZen),
        "chromeedge" => Some(BrowserOrigin::ChromeEdge),
        "firefoxfloorp" => Some(BrowserOrigin::FirefoxFloorp),
        "vivaldi" => Some(BrowserOrigin::Vivaldi),
        "braveprivacy" => Some(BrowserOrigin::BravePrivacy),
        _ => None,
    }
}

/// Page density id (`preview_custom?density=`) → density.
fn welcome_density_id(id: &str) -> Option<Density> {
    match id {
        "comfortable" => Some(Density::Comfortable),
        "compact" => Some(Density::Compact),
        _ => None,
    }
}

/// Page saver id (`preview_custom?saver=`) → memory saver mode.
fn welcome_saver_id(id: &str) -> Option<MemorySaverMode> {
    match id {
        "relaxed" => Some(MemorySaverMode::Relaxed),
        "balanced" => Some(MemorySaverMode::Balanced),
        "aggressive" => Some(MemorySaverMode::Aggressive),
        _ => None,
    }
}

/// First-run predicate (step 5): show welcome only for a brand-new
/// profile with a writable store and no completion flag. Existing
/// valid files migrate silently; corrupt files show their notice
/// instead; no store means never.
pub(super) fn welcome_needed(
    settings_existed: bool,
    notice_present: bool,
    welcome_completed: bool,
    store_present: bool,
) -> bool {
    store_present && !settings_existed && !notice_present && !welcome_completed
}
