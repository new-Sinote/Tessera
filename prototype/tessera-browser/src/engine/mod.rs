//! Web content engine facade: Tessera renders pages with CEF.
//!
//! The GPUI shell (`prototype/tessera-gpui`) and tab model delegate web-page
//! rendering to the Chromium Embedded Framework (CEF), one windowed native
//! child HWND per web tab (see `cef`). Internal `tessera://` pages are always
//! drawn by the shell and never reach the engine. Servo and WebView2 backends were removed on 2026-12-18
//! when CEF became the only engine; `--engine` now accepts only `cef`
//! (or omission), for compatibility with older launch scripts.
//!
//! No `unsafe` code lives in this module; FFI glue is isolated in the CEF
//! backend module with `// SAFETY:` comments.

pub mod cef;
pub mod cef_state;
mod focus;
pub mod geometry;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use url::Url;

/// Pinned CEF release date (UTC) for the `tessera://engine`
/// diagnostics age line: the 158 branch's official build date for
/// the `158.1.1+158.0.7` crate pin. Update when the pin bumps.
pub const CEF_RELEASE_UNIX_MS: i64 = 1_764_700_800_000; // 2025-12-02T18:40:00Z

/// Whole days between the pinned CEF release and `now_ms`
/// (0 when the clock is at/before the release). Pure.
pub fn cef_release_age_days(now_ms: i64) -> i64 {
    ((now_ms - CEF_RELEASE_UNIX_MS).max(0)) / 86_400_000
}

/// Manifest id of the bundled ads/tracker blocker (uBlock Origin Lite).
pub const ADS_BLOCKER_EXTENSION_ID: &str = "uBOLiteRedux@raymondhill.net";

/// State of the bundled ads/tracker blocker, derived from installed
/// extension summaries (Task 9: uBlock Origin Lite is the only blocker).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdsBlockerState {
    Missing,
    Disabled,
    Enabled,
}

/// True when `summary` is the bundled ads/tracker blocker extension.
pub fn is_ads_blocker(summary: &tessera_extensions::host::ExtSummary) -> bool {
    summary.id == ADS_BLOCKER_EXTENSION_ID
        || summary.name.eq_ignore_ascii_case("uBlock Origin Lite")
}

/// Derive the blocker state from the host's installed-extension list.
pub fn ads_blocker_state(summaries: &[tessera_extensions::host::ExtSummary]) -> AdsBlockerState {
    match summaries.iter().find(|summary| is_ads_blocker(summary)) {
        None => AdsBlockerState::Missing,
        Some(summary) if summary.enabled => AdsBlockerState::Enabled,
        Some(_) => AdsBlockerState::Disabled,
    }
}

/// Honest one-line blocker status for Shields/Settings copy.
pub fn ads_blocker_status(summaries: &[tessera_extensions::host::ExtSummary]) -> String {
    match ads_blocker_state(summaries) {
        AdsBlockerState::Enabled => "Blocking: uBlock Origin Lite".to_owned(),
        AdsBlockerState::Disabled => "Blocking: uBlock Origin Lite (disabled)".to_owned(),
        AdsBlockerState::Missing => "Blocking: off (uBlock Origin Lite not installed)".to_owned(),
    }
}

#[cfg(test)]
mod ads_blocker_status_tests {
    use super::{
        ads_blocker_state, ads_blocker_status, is_ads_blocker, AdsBlockerState,
        ADS_BLOCKER_EXTENSION_ID,
    };
    use tessera_extensions::host::{ExtKey, ExtSummary};

    fn summary(id: &str, name: &str, enabled: bool) -> ExtSummary {
        ExtSummary {
            key: ExtKey(1),
            id: id.to_owned(),
            name: name.to_owned(),
            version: "1.67.0".to_owned(),
            description: String::new(),
            enabled,
            icon: None,
            has_options: false,
            warnings: Vec::new(),
            rule_count: usize::from(enabled),
        }
    }

    #[test]
    fn engine_status_reports_ubo_lite_as_blocker() {
        let ubo = summary(ADS_BLOCKER_EXTENSION_ID, "uBlock Origin Lite", true);
        assert!(is_ads_blocker(&ubo));
        assert_eq!(
            ads_blocker_state(std::slice::from_ref(&ubo)),
            AdsBlockerState::Enabled
        );
        assert_eq!(
            ads_blocker_status(std::slice::from_ref(&ubo)),
            "Blocking: uBlock Origin Lite"
        );
        let disabled = ExtSummary {
            enabled: false,
            rule_count: 0,
            ..ubo.clone()
        };
        assert_eq!(
            ads_blocker_state(std::slice::from_ref(&disabled)),
            AdsBlockerState::Disabled
        );
        assert!(ads_blocker_status(&[disabled]).contains("disabled"));
        let other = summary("other@example", "Other", true);
        assert!(!is_ads_blocker(&other));
        assert_eq!(ads_blocker_state(&[other]), AdsBlockerState::Missing);
        assert!(ads_blocker_status(&[]).contains("not installed"));
    }
}

#[cfg(test)]
mod release_age_tests {
    use super::{cef_release_age_days, CEF_RELEASE_UNIX_MS};

    #[test]
    fn release_age_counts_whole_days_and_clamps() {
        assert_eq!(cef_release_age_days(CEF_RELEASE_UNIX_MS), 0);
        assert_eq!(cef_release_age_days(CEF_RELEASE_UNIX_MS + 86_399_999), 0);
        assert_eq!(cef_release_age_days(CEF_RELEASE_UNIX_MS + 86_400_000), 1);
        assert_eq!(cef_release_age_days(CEF_RELEASE_UNIX_MS - 1_000), 0);
    }
}

/// Snapshot of the active web view, synced back into the shell tab model.
pub struct ActiveViewState {
    pub url: Option<String>,
    pub title: Option<String>,
    pub pending: bool,
    /// Find-in-page: active match ordinal (1-based, 0 = none) and total.
    pub find_active_ordinal: i32,
    pub find_count: i32,
    /// Zoom level last applied to the live browser (None = not yet).
    pub zoom_applied: Option<f64>,
    /// Page is producing sound (discard exemption, R4a).
    pub audible: bool,
    /// F15: microphone/camera currently in use on this tab.
    pub media_audio: bool,
    pub media_video: bool,
    /// Typed load failure for this tab (F7 error page), if any.
    pub failure: Option<cef::LoadFailure>,
    /// D2: active tab currently loading (internal pages never).
    pub loading: bool,
    /// D3: active tab muted by the user.
    pub muted: bool,
}

/// Per-tab live feedback snapshot (Slice D): loading / audible /
/// muted / favicon PNG bytes, drained from the engine each frame
/// into the session tabs and sidebar. Favicons are memory-only
/// (never written to disk).
#[derive(Debug, Clone, PartialEq)]
pub struct TabFeedback {
    pub tab_id: u64,
    pub loading: bool,
    pub audible: bool,
    pub muted: bool,
    /// Favicon PNG bytes (<= 64px source, capped on store).
    pub icon_png: Option<Vec<u8>>,
}

/// Compare two URL strings by parsed value, falling back to exact text.
pub fn same_url(a: &str, b: &str) -> bool {
    match (Url::parse(a), Url::parse(b)) {
        (Ok(left), Ok(right)) => left == right,
        _ => a == b,
    }
}

/// Reject removed-engine selections early. CEF is the only engine now, so an
/// omitted or `cef` selection passes and anything else is a startup error
/// that names the replacement instead of silently substituting an engine.
pub fn validate_engine_selection() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let mut requested: Option<String> = None;
    while let Some(arg) = args.next() {
        if let Some(value) = arg.strip_prefix("--engine=") {
            requested = Some(value.to_owned());
        } else if arg == "--engine" {
            match args.next() {
                Some(value) => requested = Some(value),
                None => return Err("--engine needs a value: cef".to_owned()),
            }
        }
    }
    if requested.is_none() {
        if let Ok(value) = std::env::var("TESSERA_ENGINE") {
            if !value.trim().is_empty() {
                requested = Some(value);
            }
        }
    }
    match requested {
        Some(value) => check_engine_name(&value),
        None => Ok(()),
    }
}

fn check_engine_name(value: &str) -> Result<(), String> {
    match value.trim().to_ascii_lowercase().as_str() {
        "cef" | "chromium" => Ok(()),
        "servo" => Err("Servo was removed from Tessera; the engine is now CEF \
             (omit --engine or pass --engine=cef)"
            .to_owned()),
        "webview2" | "wv2" | "edge" => {
            Err("WebView2 was removed from Tessera; the engine is now CEF \
             (omit --engine or pass --engine=cef)"
                .to_owned())
        }
        _ => Err(format!("unknown engine \"{value}\": expected cef")),
    }
}

/// Events delivered from engine callbacks to the shell host. The GPUI
/// shell receives these over its channel transport (see [`UiWaker`]).
#[derive(Debug, Clone)]
pub enum UserEvent {
    EngineWake,
    EngineShortcut(ShellShortcut),
    OpenPopupTab {
        tab_id: u64,
        opener_tab_id: u64,
        url: String,
        activate: bool,
        private: bool,
    },
    /// A regular extension-created tab (`tabs.create` /
    /// `runtime.openOptionsPage`): the shell adopts a fresh session tab
    /// and the engine creates its browser on the next reconcile.
    OpenExtensionTab {
        tab_id: u64,
        opener_tab_id: u64,
        url: String,
        activate: bool,
        pinned: bool,
        private: bool,
    },
    PageClosedTab(u64),
    JsDialog(JsDialogEvent),
    JsDialogCancelled(u64),
    PermissionPrompt(PermissionPromptEvent),
    PermissionCancelled(u64),
    ContextMenu(ContextMenuEvent),
    ContextMenuCancelled(u64),
    ProtocolConsent(ProtocolConsentEvent),
}

/// Erased event transport behind [`UiWaker`]: delivers one shell user
/// event to the host event loop and reports whether delivery succeeded
/// (`false` = loop gone; callers roll back per the method contracts).
/// The GPUI host wraps a channel whose receiver feeds a main-thread
/// listener task (GPUI's `AsyncApp` is `!Send`/`!Sync`, so it cannot be
/// captured by a sender called from CEF threads directly).
pub type WakeSender = Arc<dyn Fn(UserEvent) -> bool + Send + Sync>;

/// Waker and shortcut dispatcher handed to the engine.
///
/// The engine calls these from whatever thread receives its callbacks; the
/// transport is `Send + Sync`, so shortcut and wake notifications always
/// land on the host event loop thread.
#[derive(Clone)]
pub struct UiWaker {
    sender: WakeSender,
    shutting_down: Arc<AtomicBool>,
}

impl UiWaker {
    /// Build a waker over a custom transport (the GPUI host's channel
    /// sender): `send` logs failures unless `shutting_down` is set.
    pub fn with_sender(sender: WakeSender, shutting_down: Arc<AtomicBool>) -> Self {
        Self {
            sender,
            shutting_down,
        }
    }

    fn send(&self, event: UserEvent) -> bool {
        let sent = (self.sender)(event);
        if !sent && !self.shutting_down.load(Ordering::Acquire) {
            eprintln!("tessera: failed to wake event loop");
        }
        sent
    }

    pub fn shutdown_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.shutting_down)
    }

    pub fn engine_wake(&self) {
        self.send(UserEvent::EngineWake);
    }

    pub fn shortcut(&self, shortcut: ShellShortcut) {
        self.send(UserEvent::EngineShortcut(shortcut));
    }

    /// Tell the shell to adopt a CEF-created popup browser as a new tab.
    /// Called from CEF's UI thread inside `on_before_popup`.
    /// Returns false when the event loop is already gone.
    pub fn open_popup_tab(
        &self,
        tab_id: u64,
        opener_tab_id: u64,
        url: String,
        activate: bool,
        private: bool,
    ) -> bool {
        self.send(UserEvent::OpenPopupTab {
            tab_id,
            opener_tab_id,
            url,
            activate,
            private,
        })
    }

    /// Tell the shell to adopt a regular extension-created tab.
    /// Called from CEF's UI thread inside the extension host's
    /// `tabs.create` / `runtime.openOptionsPage` handling. Returns
    /// false when the event loop is already gone.
    pub fn open_extension_tab(
        &self,
        tab_id: u64,
        opener_tab_id: u64,
        url: String,
        activate: bool,
        pinned: bool,
        private: bool,
    ) -> bool {
        self.send(UserEvent::OpenExtensionTab {
            tab_id,
            opener_tab_id,
            url,
            activate,
            pinned,
            private,
        })
    }

    /// Tell the shell a page closed its own tab (popup `window.close()`).
    /// Called from CEF's UI thread inside `on_before_close` when the shell
    /// did not initiate the close.
    pub fn page_closed_tab(&self, tab_id: u64) {
        self.send(UserEvent::PageClosedTab(tab_id));
    }

    /// Hand a custom JS dialog request to the shell. Called from CEF's UI
    /// thread inside `on_jsdialog`/`on_before_unload_dialog` (returns 1).
    /// Returns false when the event loop is already gone, so the caller
    /// can roll back the registration instead of stranding the dialog.
    pub fn js_dialog(&self, event: JsDialogEvent) -> bool {
        self.send(UserEvent::JsDialog(event))
    }

    /// Tell the shell CEF cancelled a pending JS dialog (tab navigation /
    /// dialog-state reset) so its prompt UI can be dismissed.
    pub fn js_dialog_cancelled(&self, request_id: u64) {
        self.send(UserEvent::JsDialogCancelled(request_id));
    }

    /// Hand a permission prompt request to the shell. Called from CEF's UI
    /// thread inside the permission/media handlers (which return 1).
    /// Returns false when the event loop is already gone (rollback path).
    pub fn permission_prompt(&self, event: PermissionPromptEvent) -> bool {
        self.send(UserEvent::PermissionPrompt(event))
    }

    /// Tell the shell CEF dismissed a pending permission prompt
    /// (navigation/browser closure) so its prompt UI can be dismissed.
    pub fn permission_cancelled(&self, request_id: u64) {
        self.send(UserEvent::PermissionCancelled(request_id));
    }

    /// Hand a custom context-menu request to the shell. Called from CEF's
    /// UI thread inside `run_context_menu` (which returns 1 for custom
    /// display). Returns false when the event loop is already gone.
    pub fn context_menu(&self, event: ContextMenuEvent) -> bool {
        self.send(UserEvent::ContextMenu(event))
    }

    /// Tell the shell CEF dismissed a context menu (navigation/closure).
    pub fn context_menu_cancelled(&self, request_id: u64) {
        self.send(UserEvent::ContextMenuCancelled(request_id));
    }

    /// Hand an external-protocol consent request to the shell (S6).
    /// Called from CEF's UI thread after the OS execution was already
    /// denied; only the user's explicit approval relaunches. Returns
    /// false when the event loop is already gone.
    pub fn protocol_consent(&self, event: ProtocolConsentEvent) -> bool {
        self.send(UserEvent::ProtocolConsent(event))
    }
}

/// Snapshot of the page context a custom context menu was requested for.
/// Plain `Send` data; the CEF callback stays engine-side.
#[derive(Debug, Clone)]
pub struct ContextMenuEvent {
    pub request_id: u64,
    pub tab_id: u64,
    pub x: i32,
    pub y: i32,
    pub link_url: String,
    /// Unfiltered link URL (CEF's intended value for copy actions).
    pub unfiltered_link_url: String,
    pub source_url: String,
    pub page_url: String,
    pub selection_text: String,
    pub is_editable: bool,
    pub can_undo: bool,
    pub can_redo: bool,
    pub can_cut: bool,
    pub can_copy: bool,
    pub can_paste: bool,
    pub can_delete: bool,
    pub can_select_all: bool,
}

/// Human-readable names for `cef_permission_request_types_t` bits set in a
/// requested-permissions mask. Unknown bits are skipped.
/// F15 coverage: this table carries camera, microphone, geolocation,
/// notifications, clipboard, MIDI devices and file-system access;
/// screen-capture/desktop kinds live in `media_permission_names`
/// (desktop audio/video). Location is the geolocation bit; USB/
/// Bluetooth/serial/HID/motion/autoplay-with-sound have no CEF 158
/// prompt bit in this build, so no prompt is ever fabricated for them
/// — they are named here only if CEF delivers the bit.
pub fn permission_names(mask: u32) -> Vec<&'static str> {
    const NAMES: [(u32, &str); 31] = [
        (1, "AR session"),
        (2, "camera pan/tilt/zoom"),
        (4, "camera"),
        (8, "captured surface control"),
        (16, "clipboard"),
        (32, "top-level storage access"),
        (64, "disk quota"),
        (128, "local fonts"),
        (256, "geolocation"),
        (512, "hand tracking"),
        (1024, "identity provider"),
        (2048, "idle detection"),
        (4096, "microphone"),
        (8192, "MIDI devices"),
        (16384, "multiple downloads"),
        (32768, "notifications"),
        (65536, "keyboard lock"),
        (131072, "pointer lock"),
        (262144, "protected media"),
        (524288, "register protocol handler"),
        (1048576, "storage access"),
        (2097152, "VR session"),
        (4194304, "web app installation"),
        (8388608, "window management"),
        (16777216, "file system access"),
        (33554432, "local network"),
        (67108864, "local network"),
        (134217728, "loopback network"),
        (268435456, "sensors"),
        (536870912, "ambient sign-in"),
        (0, "device access"),
    ];
    NAMES
        .into_iter()
        .filter(|(bit, _)| *bit != 0 && mask & bit != 0)
        .map(|(_, name)| name)
        .collect()
}

/// Human-readable names for `cef_media_access_permission_types_t` bits
/// (the media-access callback uses a different mask space than general
/// permission prompts: 1=audio capture, 2=video capture, 4/8=desktop).
pub fn media_permission_names(mask: u32) -> Vec<&'static str> {
    const NAMES: [(u32, &str); 4] = [
        (1, "microphone"),
        (2, "camera"),
        (4, "desktop audio"),
        (8, "desktop video"),
    ];
    NAMES
        .into_iter()
        .filter(|(bit, _)| mask & bit != 0)
        .map(|(_, name)| name)
        .collect()
}

/// An external-protocol handoff request handed from CEF's UI thread
/// to the shell (S6). Carries the exact page-requested URL plus the
/// human label of the OS app that would run, resolved at request
/// time. There is no CEF continuation: execution was denied first,
/// and approval relaunches the stored URL verbatim from the shell.
#[derive(Debug, Clone)]
pub struct ProtocolConsentEvent {
    pub tab_id: u64,
    pub url: String,
    pub scheme: String,
    pub app_label: String,
}

/// A permission prompt request handed from CEF's UI thread to the shell.
/// `media` distinguishes getUserMedia-style media-access callbacks from
/// general permission prompts (different CEF continuation types).
#[derive(Debug, Clone)]
pub struct PermissionPromptEvent {
    pub request_id: u64,
    pub tab_id: u64,
    pub origin: String,
    pub permissions: u32,
    pub media: bool,
}

/// Which kind of page dialog the shell should present.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JsDialogKind {
    Alert,
    Confirm,
    Prompt,
    BeforeUnload { is_reload: bool },
}

/// A JS dialog request handed from CEF's UI thread to the shell UI thread.
/// Plain `Send` data; the CEF callback itself stays engine-side.
#[derive(Debug, Clone)]
pub struct JsDialogEvent {
    pub request_id: u64,
    pub tab_id: u64,
    pub kind: JsDialogKind,
    pub message: String,
    pub default_text: String,
    pub origin: String,
}

/// Shell-level keyboard shortcuts forwarded by the native engine while the
/// page itself holds keyboard focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellShortcut {
    NewTab,
    CloseTab,
    FocusOmnibox,
    ToggleSidebar,
    OpenSettings,
    PrevTab,
    NextTab,
    Reload,
    Back,
    Forward,
    Find,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    Print,
    CloseFind,
    CloseExtPopup,
    NewPrivateTab,
    ReopenClosedTab,
}

impl ShellShortcut {
    /// Map a shortcut from modifiers and Windows virtual-key / winit key data.
    ///
    /// `ctrl`, `alt` and `shift` are the modifier states; `key` is an
    /// uppercase virtual-key code on Windows or a physical key code.
    pub fn from_virtual_key(ctrl: bool, alt: bool, shift: bool, virtual_key: u32) -> Option<Self> {
        const VK_TAB: u32 = 0x09;
        const VK_F5: u32 = 0x74;
        const VK_LEFT: u32 = 0x25;
        const VK_RIGHT: u32 = 0x27;
        const VK_L: u32 = 0x4C;
        const VK_T: u32 = 0x54;
        const VK_W: u32 = 0x57;
        const VK_R: u32 = 0x52;
        const VK_B: u32 = 0x42;
        const VK_OEM_COMMA: u32 = 0xBC;
        const VK_F: u32 = 0x46;
        const VK_N: u32 = 0x4E;
        const VK_P: u32 = 0x50;
        const VK_0: u32 = 0x30;
        const VK_OEM_PLUS: u32 = 0xBB;
        const VK_OEM_MINUS: u32 = 0xBD;

        if ctrl && !alt {
            return match virtual_key {
                VK_TAB if shift => Some(Self::PrevTab),
                VK_TAB => Some(Self::NextTab),
                VK_N if shift => Some(Self::NewPrivateTab),
                VK_T if shift => Some(Self::ReopenClosedTab),
                VK_L => Some(Self::FocusOmnibox),
                VK_T => Some(Self::NewTab),
                VK_W => Some(Self::CloseTab),
                VK_R => Some(Self::Reload),
                VK_B => Some(Self::ToggleSidebar),
                VK_OEM_COMMA => Some(Self::OpenSettings),
                VK_F => Some(Self::Find),
                VK_P => Some(Self::Print),
                VK_0 => Some(Self::ZoomReset),
                VK_OEM_PLUS => Some(Self::ZoomIn),
                VK_OEM_MINUS => Some(Self::ZoomOut),
                _ => None,
            };
        }
        if alt && !ctrl {
            return match virtual_key {
                VK_LEFT => Some(Self::Back),
                VK_RIGHT => Some(Self::Forward),
                _ => None,
            };
        }
        if !ctrl && !alt && !shift && virtual_key == VK_F5 {
            return Some(Self::Reload);
        }
        None
    }
}

/// The embedded web content engine (CEF).
pub struct Engine {
    inner: cef::CefEngine,
}

impl Engine {
    pub fn with_parent_hwnd(parent_hwnd: isize, waker: &UiWaker) -> Result<Self, String> {
        cef::CefEngine::with_parent_hwnd(parent_hwnd, waker.clone())
            .map(|inner| Self { inner })
            .map_err(|error| format!("CEF could not start: {error}"))
    }

    pub fn display_name(&self) -> &'static str {
        "CEF"
    }

    /// Product release of the embedded engine.
    pub fn cef_release_age_days(&self) -> i64 {
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(CEF_RELEASE_UNIX_MS);
        cef_release_age_days(now_ms)
    }

    pub fn display_version(&self) -> String {
        self.inner.display_version()
    }

    /// Short status phrase such as "CEF 158.1.1 attached".
    pub fn status_label(&self) -> String {
        format!("CEF {} attached", self.inner.display_version())
    }

    pub fn web_rendering_available(&self) -> bool {
        self.inner.web_rendering_available()
    }

    /// True for shell-drawn `tessera://` pages, which never reach the engine.
    pub fn is_internal(url: &str) -> bool {
        url.starts_with("tessera://")
    }

    pub fn spin(&mut self) {
        self.inner.spin();
    }

    pub fn on_engine_wake(&mut self) {
        self.inner.on_engine_wake();
    }

    /// Drop every web view and shut down engine-specific runtime state.
    pub fn shutdown(&mut self) {
        self.inner.shutdown();
    }

    pub fn reconcile(
        &mut self,
        valid_tabs: &[u64],
        active: Option<(u64, &str)>,
        panes: &[cef::PaneSpec],
    ) -> bool {
        self.inner.reconcile(valid_tabs, active, panes)
    }

    /// Create (or reposition) the dedicated welcome browser serving
    /// `tessera://welcome` in the given physical page rect. `dark`
    /// is the shell's current appearance; it selects the first-frame
    /// background that matches the page card ground. Not a session
    /// tab: never persisted, never reconciled by tab id.
    pub fn create_welcome_browser(&mut self, bounds: (i32, i32, i32, i32), dark: bool) -> bool {
        self.inner.create_welcome_browser(bounds, dark)
    }

    /// Destroy the dedicated welcome browser (existing close-task path).
    pub fn destroy_welcome_browser(&mut self) {
        self.inner.destroy_welcome_browser();
    }

    /// Whether a welcome browser entry currently exists.
    pub fn welcome_browser_exists(&self) -> bool {
        self.inner.welcome_browser_exists()
    }

    /// Whether the welcome browser recorded a load/creation failure
    /// the shell has not consumed (spec: load failure falls back to
    /// the GPUI overlay).
    pub fn welcome_load_failed(&self) -> bool {
        self.inner.welcome_load_failed()
    }

    /// Consume the welcome load-failure flag (returns `true` once per
    /// failure so the shell toasts exactly once).
    pub fn take_welcome_load_failure(&mut self) -> bool {
        self.inner.take_welcome_load_failure()
    }

    pub fn sync_active_view(&mut self) -> Option<ActiveViewState> {
        self.inner.sync_active_view()
    }

    /// Drain terminal download records queued by CEF threads for the
    /// shell to persist into the profile DB on the main thread.
    pub fn take_download_records(&mut self) -> Vec<crate::core::storage::DownloadRecord> {
        self.inner.take_download_records()
    }

    /// Drain validated welcome-page bridge actions (origin-locked at
    /// the scheme factory) for the shell to apply on its wake path.
    pub fn take_welcome_actions(&mut self) -> Vec<crate::core::welcome_action::WelcomeAction> {
        self.inner.take_welcome_actions()
    }

    /// Fetch a welcome Essential's favicon from the host itself via
    /// CEF `download_image` on the welcome browser (never a
    /// third-party favicon API); bytes are cached engine-side and
    /// served at `/favicon/<host>`, then pushed to the page. Invalid
    /// hosts are refused before any fetch.
    pub fn fetch_welcome_favicon(&self, host: &str) {
        self.inner.fetch_welcome_favicon(host)
    }

    /// Clone of the shell waker for off-thread shell work (import
    /// preview builds): the worker wakes the GPUI main thread,
    /// which polls its result channel there.
    pub fn shell_waker(&self) -> UiWaker {
        self.inner.shell_waker()
    }

    /// Push one import preview/report/error JSON payload to the
    /// welcome page; validated + re-serialized engine-side before
    /// interpolation (see `CefEngine::push_welcome_import_payload`).
    pub fn push_welcome_import_payload(&self, payload_json: &str) {
        self.inner.push_welcome_import_payload(payload_json);
    }

    /// Push one confirmed save outcome to the welcome page (see
    /// `CefEngine::push_welcome_save_result`); the page advances only
    /// on this confirmation.
    pub fn push_welcome_save_result(&self, action: &str, ok: bool, message: &str) {
        self.inner.push_welcome_save_result(action, ok, message);
    }

    pub fn find_active(&mut self, text: &str, forward: bool, find_next: bool) {
        self.inner.find_active(text, forward, find_next);
    }

    pub fn stop_finding_active(&mut self) {
        self.inner.stop_finding_active();
    }

    /// Seed a tab's expected URL before its browser is created
    /// (secondary split panes; the active-tab path does this itself).
    pub fn seed_expected_url(&mut self, tab_id: u64, url: &str) {
        self.inner.seed_expected_url(tab_id, url);
    }

    pub fn discard_tab(&mut self, tab_id: u64) {
        self.inner.discard_tab(tab_id);
    }

    /// D3: mute/unmute one tab's audio (user speaker button).
    pub fn set_tab_audio_muted(&mut self, tab_id: u64, muted: bool) {
        self.inner.set_tab_audio_muted(tab_id, muted);
    }

    /// D1-D3: drain per-tab feedback (loading/audible/muted/icon).
    pub fn take_tab_feedback(&mut self) -> Vec<TabFeedback> {
        self.inner.take_tab_feedback()
    }

    pub fn tab_has_browser(&self, tab_id: u64) -> bool {
        self.inner.tab_has_browser(tab_id)
    }

    pub fn set_zoom_active(&mut self, level: f64) {
        self.inner.set_zoom_active(level);
    }

    pub fn print_active(&mut self) -> bool {
        self.inner.print_active()
    }

    /// G2 probe: queue JS in the active tab; poll `take_js_eval_result`.
    pub fn eval_active_js(&mut self, script: String) -> Option<u64> {
        self.inner.eval_active_js(script)
    }

    pub fn take_js_eval_result(&mut self, request_id: u64) -> Option<String> {
        self.inner.take_js_eval_result(request_id)
    }

    /// Raw active-tab title peek for the G2 probe channel.
    pub fn peek_active_title(&mut self) -> Option<String> {
        self.inner.peek_active_title()
    }

    /// Whether DevTools is enabled for this process (R5): only when
    /// `TESSERA_DEVTOOLS=1`/`true` was set at startup (read once).
    pub fn devtools_enabled(&self) -> bool {
        cef::devtools_enabled()
    }

    /// Open DevTools for the active tab in a new OS window (R5).
    /// Returns false when DevTools is disabled, when there is no
    /// active live browser, or when the CEF UI task cannot be queued;
    /// the actual `BrowserHost` call always runs on CEF's UI thread.
    pub fn show_dev_tools_active(&mut self) -> bool {
        self.inner.show_dev_tools_active()
    }

    /// Close the active tab's DevTools window (R5), via a CEF UI task.
    pub fn close_dev_tools_active(&mut self) -> bool {
        self.inner.close_dev_tools_active()
    }

    /// Whether DevTools is open for the active tab (R5): last-known
    /// state refreshed by a CEF UI query task; false when disabled.
    pub fn dev_tools_open_active(&self) -> bool {
        self.inner.dev_tools_open_active()
    }

    /// Whether the bundled ads/tracker blocker extension (uBlock
    /// Origin Lite) is installed and enabled (Task 9: the built-in
    /// request blocker was removed; the extension is the only blocker).
    pub fn ads_blocker_enabled(&self) -> bool {
        self.inner.ads_blocker_enabled()
    }

    /// Honest blocker status line derived from the extension host.
    pub fn ads_blocker_status(&self) -> String {
        self.inner.ads_blocker_status()
    }

    /// Enable or disable the bundled ads/tracker blocker extension.
    /// Returns false when no blocker extension is installed.
    pub fn set_ads_blocker_enabled(&mut self, enabled: bool) -> bool {
        self.inner.set_ads_blocker_enabled(enabled)
    }

    /// R6 privacy switches (synced from PrivacySettings each frame).
    /// Delete CEF-side cookies for one origin (R6 step 10).
    pub fn clear_site_data(&mut self, origin: &str, space_key: &str) -> bool {
        self.inner.clear_site_data(origin, space_key)
    }

    pub fn set_block_third_party_cookies(&self, enabled: bool) {
        cef::set_block_third_party_cookies(enabled);
    }

    pub fn set_https_first(&self, enabled: bool) {
        cef::set_https_first(enabled);
    }

    pub fn set_block_fingerprinting(&self, enabled: bool) {
        cef::set_block_fingerprinting(enabled);
    }

    /// Requests blocked by extension DNR rules this session.
    pub fn dnr_blocked_count(&self) -> u64 {
        self.inner.dnr_blocked_count()
    }

    /// Installed-extension summaries for the settings panel (Task 8).
    pub fn extension_summaries(&self) -> Vec<tessera_extensions::host::ExtSummary> {
        self.inner.extension_summaries()
    }

    /// Whether the extension host has any installed extension.
    pub fn extensions_installed(&self) -> bool {
        self.inner.extensions_installed()
    }

    /// Install or update an extension from a file or unpacked folder.
    pub fn install_extension(
        &mut self,
        path: &std::path::Path,
    ) -> Result<tessera_extensions::host::ExtKey, String> {
        self.inner.install_extension(path)
    }

    /// Enable or disable one installed extension.
    pub fn set_extension_enabled(&mut self, key: tessera_extensions::host::ExtKey, enabled: bool) {
        self.inner.set_extension_enabled(key, enabled)
    }

    /// Uninstall one installed extension and its stored data.
    pub fn uninstall_extension(
        &mut self,
        key: tessera_extensions::host::ExtKey,
    ) -> Result<(), String> {
        self.inner.uninstall_extension(key)
    }

    /// Open the first enabled extension's action popup (Task 7).
    /// Returns false honestly when none is available.
    pub fn open_extension_popup(&mut self) -> bool {
        self.inner.open_extension_popup()
    }

    /// Hide the extension popup child (Task 7).
    pub fn close_extension_popup(&mut self) {
        self.inner.close_extension_popup()
    }

    /// Snapshot of in-progress downloads for the downloads page.
    pub fn active_downloads(&self) -> Vec<cef::ActiveDownload> {
        self.inner.active_downloads()
    }

    pub fn download_cancel(&self, tab_id: u64, id: u32) {
        self.inner
            .download_action(tab_id, id, cef::DownloadAction::Cancel);
    }

    pub fn download_pause(&self, tab_id: u64, id: u32) {
        self.inner
            .download_action(tab_id, id, cef::DownloadAction::Pause);
    }

    pub fn download_resume(&self, tab_id: u64, id: u32) {
        self.inner
            .download_action(tab_id, id, cef::DownloadAction::Resume);
    }

    /// Mark a tab private before its browser is created (R1 #10).
    pub fn set_tab_private(&mut self, tab_id: u64) {
        self.inner.set_tab_private(tab_id);
    }

    /// Phase 6E: sync the startup Shields snapshot into the CEF
    /// UI-thread state read by `on_before_browse` stripping.
    pub fn set_shields_overrides(
        &mut self,
        overrides: &std::collections::HashMap<String, crate::core::shields::SiteShieldsOverride>,
    ) {
        self.inner.set_shields_overrides(overrides);
    }

    /// Opt-in Prism sidecar handoff for eligible public GET downloads.
    pub fn set_prism_downloads(&mut self, enabled: bool) {
        self.inner.set_prism_downloads(enabled);
    }

    /// Sync tab-id -> owning Space name for per-Space request contexts
    /// (R4d). Called from shell reconcile with every tab's Space.
    pub fn sync_space_keys(&mut self, keys: &[(u64, String)]) {
        self.inner.sync_space_keys(keys);
    }

    pub fn set_find_bar_open(&mut self, open: bool) {
        self.inner.set_find_bar_open(open);
    }

    pub fn reload_tab(&mut self, tab_id: u64) {
        self.inner.reload_tab(tab_id);
    }

    /// Answer a pending custom JS dialog. Called on the shell thread; the
    /// CEF callback continuation runs on CEF's UI thread via a posted task.
    pub fn answer_js_dialog(
        &mut self,
        request_id: u64,
        tab_id: u64,
        success: bool,
        user_input: Option<String>,
    ) {
        self.inner
            .answer_js_dialog(request_id, tab_id, success, user_input);
    }

    pub fn on_address_submitted(&mut self) {
        self.inner.on_address_submitted();
    }

    /// Host-focus seam for the GPUI host (no legacy focus events):
    /// `window_focused` is the effective focus
    /// (parent window foreground, incl. a CEF child holding OS
    /// focus) and `chrome_focused` says whether shell chrome holds
    /// the keyboard. See `CefEngine::host_focus_changed`.
    pub fn host_focus_changed(&mut self, window_focused: bool, chrome_focused: bool) {
        self.inner
            .host_focus_changed(window_focused, chrome_focused);
    }

    /// A press landed in the page content area (hosts that detect
    /// page clicks outside CEF; see `CefEngine::on_page_click`).
    pub fn on_page_click(&mut self) {
        self.inner.on_page_click();
    }

    /// Move OS keyboard focus to the shell window (see CEF impl). Called on
    /// the shell thread when a JS dialog opens.
    pub fn focus_shell(&self) {
        self.inner.focus_shell();
    }

    /// Hand keyboard ownership back to the page after a prompt dialog.
    pub fn restore_page_focus(&mut self) {
        self.inner.restore_page_focus();
    }

    /// Answer a custom context menu: `Some(command_id)` continues with
    /// that command (0 = no command, shell already acted; standard
    /// MENU_ID_* values run CEF's default implementation), `None`
    /// cancels the menu. Continuation runs on CEF's UI thread via task.
    pub fn answer_context_menu(&mut self, request_id: u64, tab_id: u64, command: Option<i32>) {
        self.inner.answer_context_menu(request_id, tab_id, command);
    }

    /// Answer a pending permission prompt. Called on the shell thread;
    /// the CEF continuation runs on CEF's UI thread via a posted task.
    pub fn answer_permission_prompt(
        &mut self,
        request_id: u64,
        tab_id: u64,
        allowed: bool,
        requested_permissions: u32,
    ) {
        self.inner
            .answer_permission_prompt(request_id, tab_id, allowed, requested_permissions);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[test]
    fn permission_names_decodes_known_bits_only() {
        assert_eq!(permission_names(0), Vec::<&str>::new());
        assert_eq!(permission_names(4096), vec!["microphone"]);
        assert_eq!(permission_names(4096 | 4), vec!["camera", "microphone"]);
        assert_eq!(
            permission_names(32768 | 256),
            vec!["geolocation", "notifications"]
        );
        // Unknown bits are skipped, not mislabeled.
        assert_eq!(permission_names(1 << 30), Vec::<&str>::new());
        // Media masks live in a different bit space (1=audio, 2=video).
        assert_eq!(media_permission_names(1), vec!["microphone"]);
        assert_eq!(media_permission_names(3), vec!["microphone", "camera"]);
        assert_eq!(media_permission_names(4096), Vec::<&str>::new());
    }

    #[test]
    fn validate_parent_hwnd_rejects_null_handle() {
        assert!(cef::validate_parent_hwnd(0).is_err());
        assert!(cef::validate_parent_hwnd(1).is_ok());
    }

    #[test]
    fn engine_selection_is_cef_only() {
        assert!(check_engine_name("cef").is_ok());
        assert!(check_engine_name(" CEF ").is_ok());
        assert!(check_engine_name("chromium").is_ok());
        assert!(check_engine_name("servo").is_err());
        assert!(check_engine_name("webview2").is_err());
        assert!(check_engine_name("gecko").is_err());
    }

    #[test]
    fn same_url_compares_parsed_values() {
        assert!(same_url("https://example.com", "https://example.com/"));
        assert!(!same_url("https://example.com/", "https://example.com/a"));
        assert!(same_url("weird", "weird"));
        assert!(!same_url("weird", "other"));
    }

    #[test]
    fn internal_urls_are_tessera_pages() {
        assert!(Engine::is_internal("tessera://newtab"));
        assert!(Engine::is_internal("tessera://settings"));
        assert!(!Engine::is_internal("https://example.com/"));
        assert!(!Engine::is_internal("file:///C:/temp/page.html"));
    }

    #[test]
    fn shell_shortcuts_map_virtual_keys() {
        assert_eq!(
            ShellShortcut::from_virtual_key(true, false, false, 0x4C),
            Some(ShellShortcut::FocusOmnibox)
        );
        assert_eq!(
            ShellShortcut::from_virtual_key(true, false, true, 0x09),
            Some(ShellShortcut::PrevTab)
        );
        assert_eq!(
            ShellShortcut::from_virtual_key(true, false, false, 0x09),
            Some(ShellShortcut::NextTab)
        );
        assert_eq!(
            ShellShortcut::from_virtual_key(false, true, false, 0x25),
            Some(ShellShortcut::Back)
        );
        assert_eq!(
            ShellShortcut::from_virtual_key(false, false, false, 0x74),
            Some(ShellShortcut::Reload)
        );
        assert_eq!(
            ShellShortcut::from_virtual_key(true, true, false, 0x4C),
            None
        );
        assert_eq!(
            ShellShortcut::from_virtual_key(false, false, false, 0x41),
            None
        );
        // R2 page-focus chords.
        assert_eq!(
            ShellShortcut::from_virtual_key(true, false, false, 0x46),
            Some(ShellShortcut::Find)
        );
        assert_eq!(
            ShellShortcut::from_virtual_key(true, false, false, 0x50),
            Some(ShellShortcut::Print)
        );
        // Ctrl+Shift+T reopens; plain Ctrl+T still opens a new tab.
        assert_eq!(
            ShellShortcut::from_virtual_key(true, false, true, 0x54),
            Some(ShellShortcut::ReopenClosedTab)
        );
        assert_eq!(
            ShellShortcut::from_virtual_key(true, false, false, 0x54),
            Some(ShellShortcut::NewTab)
        );
        assert_eq!(
            ShellShortcut::from_virtual_key(true, false, false, 0x30),
            Some(ShellShortcut::ZoomReset)
        );
        assert_eq!(
            ShellShortcut::from_virtual_key(true, false, true, 0xBB),
            Some(ShellShortcut::ZoomIn)
        );
        assert_eq!(
            ShellShortcut::from_virtual_key(true, false, false, 0xBD),
            Some(ShellShortcut::ZoomOut)
        );
    }

    fn sample_js_dialog() -> JsDialogEvent {
        JsDialogEvent {
            request_id: 7,
            tab_id: 3,
            kind: JsDialogKind::Alert,
            message: "hi".to_owned(),
            default_text: String::new(),
            origin: "https://example.com".to_owned(),
        }
    }

    #[test]
    fn ui_waker_with_sender_delivers_events_in_order() {
        let received = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&received);
        let sender: WakeSender = Arc::new(move |event| {
            sink.lock()
                .expect("test sink lock must not be poisoned")
                .push(event);
            true
        });
        let waker = UiWaker::with_sender(sender, Arc::new(AtomicBool::new(false)));
        waker.engine_wake();
        assert!(waker.js_dialog(sample_js_dialog()), "sender accepted");
        let received = received
            .lock()
            .expect("test sink lock must not be poisoned");
        assert_eq!(received.len(), 2);
        assert!(matches!(received[0], UserEvent::EngineWake));
        assert!(matches!(received[1], UserEvent::JsDialog(_)));
    }

    #[test]
    fn ui_waker_with_sender_false_propagates_for_rollback() {
        let sender: WakeSender = Arc::new(|_event| false);
        // shutting_down=true suppresses the failure log in send().
        let waker = UiWaker::with_sender(sender, Arc::new(AtomicBool::new(true)));
        assert!(
            !waker.js_dialog(sample_js_dialog()),
            "a gone event loop must report false so callers roll back"
        );
        assert!(!waker.open_popup_tab(1, 2, "https://example.com".to_owned(), true, false));
        assert!(!waker.open_extension_tab(
            3,
            1,
            "tessera-extension://abc/dashboard.html".to_owned(),
            true,
            false,
            false
        ));
    }

    #[test]
    fn ui_waker_delivers_open_extension_tab_event() {
        let received = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&received);
        let sender: WakeSender = Arc::new(move |event| {
            sink.lock()
                .expect("test sink lock must not be poisoned")
                .push(event);
            true
        });
        let waker = UiWaker::with_sender(sender, Arc::new(AtomicBool::new(false)));
        assert!(waker.open_extension_tab(
            9,
            4,
            "tessera-extension://host/dashboard.html".to_owned(),
            true,
            false,
            false
        ));
        let received = received
            .lock()
            .expect("test sink lock must not be poisoned");
        match &received[0] {
            UserEvent::OpenExtensionTab {
                tab_id,
                opener_tab_id,
                url,
                activate,
                pinned,
                private,
            } => {
                assert_eq!(*tab_id, 9);
                assert_eq!(*opener_tab_id, 4);
                assert_eq!(url, "tessera-extension://host/dashboard.html");
                assert!(*activate);
                assert!(!*pinned);
                assert!(!*private);
            }
            other => panic!("unexpected event: {other:?}"),
        }
    }
}
