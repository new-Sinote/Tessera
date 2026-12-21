//! Orbit-pattern shell frame wired to Tessera's `Session` (spike Task 3).
//!
//! The frame renders Spaces and tabs in a left sidebar, a top strip
//! with navigation controls and the address pill, and a rounded page
//! area whose laid-out bounds are measured during prepaint. Session
//! actions are pure state transitions on [`BrowserShell`] so they are
//! unit-testable without a GPUI window or a CEF engine.
//!
//! The CEF engine is constructed in `create_engine` against the GPUI
//! window's Win32 HWND. Engine callbacks reach this shell through a
//! channel: `UiWaker::with_sender` captures an `async-channel` sender
//! (GPUI's `AsyncApp` is `!Send`/`!Sync`, so CEF threads cannot call
//! it directly), and a foreground listener task spawned on the GPUI
//! main thread receives each `UserEvent` and updates this entity via
//! `update_in`. Delivery is real end to end; a closed/full channel
//! reports `false` so engine callers roll back per their contracts.

use std::cell::Cell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use gpui_kit::actions;
use gpui_kit::base::ElementExt as _;
use gpui_kit::component::button::Button;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::theme::ActiveTheme;
use gpui_kit::component::{h_flex, v_flex, Sizable};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, AppContext, Bounds, Context, Entity, FocusHandle, InteractiveElement, IntoElement,
    KeyBinding, ParentElement, Pixels, Render, StatefulInteractiveElement, Styled, Subscription,
    Window,
};
use tessera_browser::core::settings::{
    snap_ui_zoom, Density, MemorySaverMode, Preset, Settings, SettingsStore,
};
use tessera_browser::core::storage::{Bookmark, ProfileStore, Visit};
use tessera_browser::core::{
    omnibox_suggestions, parse_omnibox, protocol, restore_session_policy, serialize_session,
    shell_url_for_target, Session, Space,
};
use tessera_browser::engine::cef::PaneSpec;
use tessera_browser::engine::{
    ContextMenuEvent, Engine, JsDialogEvent, JsDialogKind, PermissionPromptEvent,
    ProtocolConsentEvent, ShellShortcut, UiWaker, WakeSender,
};
use tessera_browser::UserEvent;

/// Search template matching the Settings default
/// (`prototype/tessera-browser/src/core/settings.rs`).
const SEARCH_TEMPLATE: &str = "https://duckduckgo.com/?q=%s";

/// Sidebar width in logical pixels (Tarn SIDEBAR_WIDTH).
const SIDEBAR_WIDTH: f32 = crate::theme::SIDEBAR_WIDTH;

actions!(
    browser_shell,
    [
        /// Focus the address field (Ctrl+L).
        FocusOmnibox,
        /// Open a new tab (Ctrl+T).
        NewBrowserTab,
        /// Close the active tab (Ctrl+W).
        CloseBrowserTab,
        /// Toggle the sidebar (Ctrl+B).
        ToggleSidebar,
        /// Go back in the active tab's history.
        GoBack,
        /// Go forward in the active tab's history.
        GoForward,
        /// Reload the active tab (Ctrl+R / F5).
        ReloadTab,
        /// Toggle the find bar (Ctrl+F).
        ToggleFind,
        /// Open Settings (Ctrl+,).
        OpenSettingsAction,
        /// Previous tab (Ctrl+Shift+Tab).
        PrevTab,
        /// Next tab (Ctrl+Tab).
        NextTab,
        /// Toggle the active page's bookmark (Ctrl+D).
        ToggleBookmark,
        /// Zoom in (Ctrl+=).
        ZoomIn,
        /// Zoom out (Ctrl+-).
        ZoomOut,
        /// Reset zoom (Ctrl+0).
        ZoomReset,
        /// Print the active page (Ctrl+P).
        PrintPage,
        /// Open a private tab (Ctrl+Shift+N).
        NewPrivateWindow,
        /// Cycle pane focus (F6).
        CyclePane,
        /// Close find (Esc while find is open).
        CloseFindAction,
    ]
);

/// One ranked command-bar row (Zen palette classes: open tabs
/// switch, bookmarks/links navigate, history navigates).
#[derive(Clone, Debug, PartialEq)]
enum CommandKind {
    SwitchTab,
    Bookmark,
    History,
    Search,
}

/// Data for one command-bar row.
#[derive(Clone, Debug)]
#[allow(dead_code)] // detail/tab_id consumed by the M2 palette render.
struct CommandRow {
    kind: CommandKind,
    title: String,
    detail: String,
    /// Navigation URL (empty for SwitchTab rows resolved by id).
    url: String,
    /// Tab id for SwitchTab rows.
    tab_id: Option<u64>,
}

/// Settings page sections (GPUI twin of the egui settings page).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SettingsSection {
    Appearance,
    Performance,
    Privacy,
    Extensions,
    Engine,
    About,
}

impl SettingsSection {
    /// Slug used by `Settings::reset_section`.
    fn slug(self) -> &'static str {
        match self {
            Self::Appearance => "appearance",
            Self::Performance => "performance",
            Self::Privacy => "privacy",
            Self::Extensions | Self::Engine | Self::About => "",
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Appearance => "Appearance",
            Self::Performance => "Performance",
            Self::Privacy => "Privacy",
            Self::Extensions => "Extensions",
            Self::Engine => "Engine",
            Self::About => "About",
        }
    }
}

/// Outcome of a Ctrl+D bookmark toggle (mirrors the egui shell's
/// user-visible branches).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BookmarkToggle {
    Added,
    Removed,
    Skipped,
    PrivateRefused,
    NoStore,
}

/// One context-menu choice (egui `paint_context_menu` MenuAction
/// twin): navigation, pin/split, link/image, edit commands (CEF
/// ids 110-117), and F9 sign-in rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ContextMenuChoice {
    Back,
    Forward,
    Reload,
    OpenLink,
    CopyLink,
    OpenImage,
    CopyImage,
    ViewSource,
    TogglePin,
    ToggleSplit,
    FillSaved,
    GenerateFill,
    SaveSignIn,
    Command(i32),
}

impl ContextMenuChoice {
    fn label(self) -> &'static str {
        match self {
            Self::Back => "Back",
            Self::Forward => "Forward",
            Self::Reload => "Reload",
            Self::OpenLink => "Open link in new tab",
            Self::CopyLink => "Copy link address",
            Self::OpenImage => "Open image in new tab",
            Self::CopyImage => "Copy image address",
            Self::ViewSource => "View source",
            Self::TogglePin => "Pin tab",
            Self::ToggleSplit => "Open in split view",
            Self::FillSaved => "Fill saved sign-in",
            Self::GenerateFill => "Generate password & fill",
            Self::SaveSignIn => "Save sign-in",
            Self::Command(110) => "Undo",
            Self::Command(111) => "Redo",
            Self::Command(112) => "Cut",
            Self::Command(113) => "Copy",
            Self::Command(114) => "Paste",
            Self::Command(116) => "Delete",
            Self::Command(117) => "Select all",
            Self::Command(_) => "Command",
        }
    }
}

/// Context-menu rows for one request (egui row-building rules):
/// page rows always; link/image rows when present; editable rows
/// get the 7 edit commands + 3 F9 rows; selection-only gets Copy.
fn context_menu_rows(
    has_link: bool,
    has_image: bool,
    has_selection: bool,
    is_editable: bool,
    has_page: bool,
) -> Vec<ContextMenuChoice> {
    let mut rows = vec![
        ContextMenuChoice::Back,
        ContextMenuChoice::Forward,
        ContextMenuChoice::Reload,
        ContextMenuChoice::TogglePin,
        ContextMenuChoice::ToggleSplit,
    ];
    if has_link {
        rows.push(ContextMenuChoice::OpenLink);
        rows.push(ContextMenuChoice::CopyLink);
    }
    if has_image {
        rows.push(ContextMenuChoice::OpenImage);
        rows.push(ContextMenuChoice::CopyImage);
    }
    if is_editable {
        for id in [110, 111, 112, 113, 114, 116, 117] {
            rows.push(ContextMenuChoice::Command(id));
        }
        rows.push(ContextMenuChoice::FillSaved);
        rows.push(ContextMenuChoice::GenerateFill);
        rows.push(ContextMenuChoice::SaveSignIn);
    } else if has_selection {
        rows.push(ContextMenuChoice::Command(113));
    }
    if has_page {
        rows.push(ContextMenuChoice::ViewSource);
    }
    rows
}

/// Recursive split layout (egui `split_rects` twin) over logical
/// bounds: returns `(tab id, physical rect, focused)` per leaf in
/// layout order. Two-child nodes honour `ratio` (clamped 5..95%);
/// wider nodes split evenly.
type PaneRect = (i32, i32, i32, i32);
fn split_specs(
    tree: &tessera_browser::core::SplitTree,
    bounds: gpui_kit::Bounds<gpui_kit::Pixels>,
    scale: f64,
    focused: u64,
) -> Vec<(u64, PaneRect, bool)> {
    use tessera_browser::core::SplitTree;
    match tree {
        SplitTree::Leaf(id) => {
            let x = (bounds.origin.x.to_f64() * scale).round() as i32;
            let y = (bounds.origin.y.to_f64() * scale).round() as i32;
            let w = (bounds.size.width.to_f64() * scale).round() as i32;
            let h = (bounds.size.height.to_f64() * scale).round() as i32;
            vec![(*id, (x, y, w, h), *id == focused)]
        }
        SplitTree::Node {
            vertical,
            ratio,
            children,
        } => {
            let span = if *vertical {
                bounds.size.height.to_f64()
            } else {
                bounds.size.width.to_f64()
            };
            let mut cursor = if *vertical {
                bounds.origin.y.to_f64()
            } else {
                bounds.origin.x.to_f64()
            };
            let mut out = Vec::new();
            for (index, child) in children.iter().enumerate() {
                let fraction = if children.len() == 2 {
                    if index == 0 {
                        (*ratio as f64).clamp(0.05, 0.95)
                    } else {
                        1.0 - (*ratio as f64).clamp(0.05, 0.95)
                    }
                } else {
                    1.0 / children.len().max(1) as f64
                };
                let size = span * fraction;
                let sub = if *vertical {
                    gpui_kit::Bounds {
                        origin: gpui_kit::point(bounds.origin.x, gpui_kit::px(cursor as f32)),
                        size: gpui_kit::size(bounds.size.width, gpui_kit::px(size as f32)),
                    }
                } else {
                    gpui_kit::Bounds {
                        origin: gpui_kit::point(gpui_kit::px(cursor as f32), bounds.origin.y),
                        size: gpui_kit::size(gpui_kit::px(size as f32), bounds.size.height),
                    }
                };
                out.extend(split_specs(child, sub, scale, focused));
                cursor += size;
            }
            out
        }
    }
}

/// F9: fill script twin (egui `fill_script`): sets the password
/// field (and username when given) via the native value setter so
/// framework bindings observe input/change. Values are
/// JSON-escaped — never interpolated raw.
/// Minimal JSON string escaping (the spike crate has no
/// `serde_json` dep; harvest/fill values are short credentials).
fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn fill_script(username: Option<&str>, password: &str) -> String {
    let user_js = username.map_or_else(|| "null".to_owned(), json_escape);
    let pass_js = json_escape(password);
    format!(
        "(()=>{{const U={user_js},P={pass_js};\
        const set=(el,v)=>{{if(!el)return false;\
        const s=Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value')?.set;\
        if(s){{s.call(el,v);}}else{{el.value=v;}}\
        el.dispatchEvent(new Event('input',{{bubbles:true}}));\
        el.dispatchEvent(new Event('change',{{bubbles:true}}));return true;}};\
        const pw=document.querySelector('input[type=password],input[autocomplete=current-password],input[autocomplete=new-password]')\
        ||document.activeElement;\
        let ok=false;\
        if(pw&&pw.tagName==='INPUT'){{\
        if(U!==null){{const form=pw.form||document;\
        let un=form.querySelector('input[autocomplete=username]');\
        if(!un){{const inputs=[...form.querySelectorAll('input')];const i=inputs.indexOf(pw);\
        un=inputs.slice(0,i).reverse().find(el=>['text','email','tel',''].includes(el.type));}}\
        if(un)ok=set(un,U)||ok;}}\
        ok=set(pw,P)||ok;}}\
        return ok;}})()"
    )
}

/// Parses a harvest eval result (`{"u":..,"p":..}`); blank
/// passwords are rejected (egui `save_harvested_credential` twin).
fn parse_harvest(text: &str) -> Option<(String, String)> {
    // Minimal extractor for the harvest JSON `{"u":..,"p":..}`
    // (no serde_json in this crate; values are JSON-escaped by
    // the page script's JSON.stringify).
    fn field(text: &str, key: &str) -> Option<String> {
        let pat = format!("\"{key}\"");
        let after_key = text.split(&pat).nth(1)?;
        let colon = after_key.find(':')?;
        let rest = after_key[colon + 1..].trim_start();
        let rest = rest.strip_prefix('"')?;
        let mut out = String::new();
        let mut chars = rest.chars();
        while let Some(ch) = chars.next() {
            match ch {
                '"' => return Some(out),
                '\\' => match chars.next()? {
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    other => out.push(other),
                },
                c => out.push(c),
            }
        }
        None
    }
    let user = field(text, "u")?;
    let pass = field(text, "p")?;
    if pass.is_empty() {
        None
    } else {
        Some((user, pass))
    }
}

/// Credential-operation gate (egui F9 rules, pure).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CredentialGate {
    Allowed,
    PrivateRefused,
    NotWebPage,
}

fn credential_gate(private: bool, page_url: &str) -> CredentialGate {
    if private {
        CredentialGate::PrivateRefused
    } else if tessera_browser::core::vault::origin_of(page_url).is_none() {
        CredentialGate::NotWebPage
    } else {
        CredentialGate::Allowed
    }
}

/// Permission dashboard rows for one host (`""` = all).
fn permission_rows_for(
    rows: &[tessera_browser::core::storage::PermissionRow],
    host: &str,
) -> Vec<tessera_browser::core::storage::PermissionRow> {
    if host.trim().is_empty() {
        return rows.to_vec();
    }
    rows.iter().filter(|r| r.host == host).cloned().collect()
}

/// Density-dependent chrome metrics: Comfortable matches the
/// measured Zen row height; Compact tightens rows/title. There is
/// no top toolbar strip in either mode (`toolbar` stays zero).
#[derive(Clone, Copy, Debug, PartialEq)]
struct DensityMetrics {
    tab_row: f32,
    toolbar: f32,
    sidebar_title: f32,
}

fn density_metrics(density: Density) -> DensityMetrics {
    match density {
        Density::Comfortable => DensityMetrics {
            tab_row: crate::theme::TAB_ROW_HEIGHT,
            toolbar: 0.0,
            sidebar_title: 13.0,
        },
        Density::Compact => DensityMetrics {
            tab_row: 28.0,
            toolbar: 0.0,
            sidebar_title: 12.0,
        },
    }
}

/// Effective shell zoom factor: snapped settings value clamped to
/// the supported range (NaN falls back to 1.0).
fn ui_zoom_factor(value: f32) -> f32 {
    if !value.is_finite() {
        return 1.0;
    }
    snap_ui_zoom(value).clamp(0.8, 2.0)
}

/// Shell strings for a settings language code (F20 parity):
/// unknown codes resolve to English, missing keys fall back.
fn shell_strings_for(code: &str) -> tessera_browser::core::i18n::Strings {
    tessera_browser::core::i18n::Language::from_code(code).strings()
}

/// Sidebar sections for one Space (Echo/Orbit Pinned + Today
/// model): pinned tab ids first-class at the top, every other tab
/// in the "Today" list. Stored order is preserved in both lists;
/// identity is by tab id, never by position.
fn sidebar_sections(space: &Space) -> (Vec<u64>, Vec<u64>) {
    let mut pinned = Vec::new();
    let mut today = Vec::new();
    for tab in &space.tabs {
        if tab.pinned {
            pinned.push(tab.id);
        } else {
            today.push(tab.id);
        }
    }
    (pinned, today)
}

/// Download row percentage (Orbit `downloads_ui` pattern): `None`
/// renders an indeterminate row. Zero/negative totals (unknown
/// sizes) never divide.
fn download_percent(received: i64, total: i64) -> Option<u64> {
    if total <= 0 || received < 0 {
        return None;
    }
    Some(((received as u128 * 100) / total as u128) as u64)
}

/// File name for a download row/toast: the record path's final
/// component, else the URL's final segment, else "Download".
fn download_label(path: &str, url: &str) -> String {
    for candidate in [path, url] {
        let tail = candidate.rsplit(['/', '\\']).find(|s| !s.is_empty());
        if let Some(tail) = tail {
            return tail.to_owned();
        }
    }
    "Download".to_owned()
}

/// Max toast strips shown at once (Orbit toast pattern); older
/// toasts drop off the front.
const MAX_TOASTS: usize = 3;

/// Session save debounce in ms (egui F13: ~500 ms of quiet).
const SESSION_SAVE_DEBOUNCE_MS: i64 = 500;

/// Pure session-save debounce state machine (F13 parity): the
/// shell marks the session dirty on changes and saves after
/// [`SESSION_SAVE_DEBOUNCE_MS`] of quiet. Private-tab changes do
/// not dirty the save (`serialize_session` excludes them).
#[derive(Default)]
struct SessionSaver {
    dirty_since: Option<i64>,
}

impl SessionSaver {
    fn new() -> Self {
        Self::default()
    }

    fn mark_dirty(&mut self, now_ms: i64) {
        self.dirty_since = Some(now_ms);
    }

    fn due(&self, now_ms: i64) -> bool {
        self.dirty_since
            .is_some_and(|since| now_ms.saturating_sub(since) >= SESSION_SAVE_DEBOUNCE_MS)
    }

    fn clear(&mut self) {
        self.dirty_since = None;
    }
}

/// Current time in unix ms (mirrors the egui shell's `now_ms`).
fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Opens the writable profile store exactly like the egui shell:
/// refuse a world-writable directory, quarantine a corrupt DB,
/// checkpoint, purge expired grants + pruned history, set the
/// crash marker, and restore the session (primary, rolling
/// backups, starter) under `ActiveOnly`. Returns the store, the
/// session, and an optional user-visible notice; the store is
/// `None` (session-only operation) when the DB cannot be opened.
fn open_profile() -> (Option<ProfileStore>, Session, Option<String>) {
    let mut notice: Option<String> = None;
    let Ok(path) = tessera_browser::platform::profile_db_path() else {
        return (None, Session::starter(), notice);
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
        if tessera_browser::platform::profile_acl::is_world_writable(parent) {
            let msg = tessera_browser::platform::profile_acl::refusal_message(parent);
            eprintln!("tessera-gpui: {msg}");
            notice = Some(msg);
            return (None, Session::starter(), notice);
        }
    }
    match ProfileStore::open_with_quarantine(&path) {
        Ok(opened) => {
            let mut store = opened.store;
            if let Some(quarantined) = &opened.quarantined {
                eprintln!(
                    "tessera-gpui: profile database was corrupt; quarantined to {} and started fresh",
                    quarantined.display()
                );
                if notice.is_none() {
                    notice = Some(
                        "Your profile database was damaged and has been moved aside; Tessera started with a fresh profile.".to_owned(),
                    );
                }
            }
            let _ = store.checkpoint_and_optimize();
            let _ = store.purge_expired_permissions(now_ms());
            let crashed = store.get_meta("clean_exit").ok().flatten().as_deref() == Some("0");
            let _ = store.set_meta("clean_exit", "0");
            if crashed && notice.is_none() {
                notice = Some(
                    "The previous run did not exit cleanly. Your session was restored where possible.".to_owned(),
                );
            }
            let policy = tessera_browser::core::RestorePolicy::ActiveOnly;
            let mut session = Session::starter();
            let mut candidates: Vec<String> = Vec::new();
            if let Ok(Some(blob)) = store.load_session() {
                candidates.push(blob);
            }
            for backup in store.load_session_backups().unwrap_or_default() {
                candidates.push(backup);
            }
            for blob in &candidates {
                if let Some(restored) = restore_session_policy(blob, policy) {
                    session = restored;
                    break;
                }
            }
            (Some(store), session, notice)
        }
        Err(err) => {
            eprintln!("tessera-gpui: profile database unavailable: {err}");
            if notice.is_none() {
                notice = Some(
                    "Your browsing profile could not be opened. Tabs work for this session only."
                        .to_owned(),
                );
            }
            (None, Session::starter(), notice)
        }
    }
}

/// Who currently owns keyboard focus: GPUI chrome or the CEF page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocusOwner {
    Chrome,
    Page,
}

/// Pure focus-transfer state machine mirroring the egui shell's rules
/// (`engine/focus.rs`): the omnibox takes ownership for Chrome, submit
/// and page clicks hand it to the Page, a dialog remembers the prior
/// owner and dismissing it restores the Page only when the prior owner
/// was the Page, and a bare blur changes nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FocusTransfer {
    owner: FocusOwner,
    prior_owner_before_dialog: Option<FocusOwner>,
    chrome_had_focus: bool,
}

impl FocusTransfer {
    pub fn new() -> Self {
        Self {
            owner: FocusOwner::Chrome,
            prior_owner_before_dialog: None,
            chrome_had_focus: false,
        }
    }

    #[cfg(test)]
    pub fn owner(&self) -> FocusOwner {
        self.owner
    }

    /// The omnibox (or FocusOmnibox) took keyboard focus.
    pub fn omnibox_focused(&mut self) {
        self.owner = FocusOwner::Chrome;
        self.chrome_had_focus = true;
    }

    /// Enter was pressed in the omnibox: the page owns the keyboard now.
    pub fn submitted(&mut self) {
        self.owner = FocusOwner::Page;
        self.prior_owner_before_dialog = None;
        self.chrome_had_focus = false;
    }

    /// A click landed in the page (detected via the native-child focus
    /// signal in `render`): the page owns the keyboard now.
    pub fn page_clicked(&mut self) {
        self.submitted();
    }

    /// A prompt dialog opened: remember the prior owner (first dialog
    /// wins for nested prompts) and move ownership to Chrome.
    pub fn dialog_opened(&mut self) {
        if self.prior_owner_before_dialog.is_none() {
            self.prior_owner_before_dialog = Some(self.owner);
        }
        self.owner = FocusOwner::Chrome;
        self.chrome_had_focus = false;
    }

    /// The last prompt was answered/cancelled. Returns true when the
    /// prior owner was the Page and page focus must be restored.
    pub fn dialog_dismissed(&mut self) -> bool {
        let restore_page = self.prior_owner_before_dialog == Some(FocusOwner::Page);
        self.owner = if restore_page {
            FocusOwner::Page
        } else {
            FocusOwner::Chrome
        };
        self.prior_owner_before_dialog = None;
        self.chrome_had_focus = false;
        restore_page
    }

    /// Losing GPUI focus alone never changes ownership; handing the
    /// keyboard back always takes an explicit submit/click/dialog path.
    pub fn on_blur(&mut self) {}

    /// True when a GPUI-focused element existed, ownership is Chrome,
    /// and an OS-focus change to the CEF child would mean a page click.
    pub fn may_be_page_click(&self) -> bool {
        self.chrome_had_focus && self.owner == FocusOwner::Chrome
    }
}

impl Default for FocusTransfer {
    fn default() -> Self {
        Self::new()
    }
}

/// Extracts the Win32 HWND from a GPUI window. Any other platform or
/// an unavailable handle is an error raised before CEF initializes.
fn extract_win32_hwnd(window: &Window) -> Result<isize, String> {
    // UFCS: `Window` also has an inherent `window_handle()` returning
    // GPUI's `AnyWindowHandle`, which shadows the trait method.
    let handle = HasWindowHandle::window_handle(window)
        .map_err(|err| format!("GPUI window handle unavailable: {err}"))?;
    match handle.as_raw() {
        RawWindowHandle::Win32(win32) => Ok(win32.hwnd.get()),
        other => Err(format!(
            "GPUI window handle is not Win32 ({other:?}); refusing to start CEF"
        )),
    }
}

/// True when the OS foreground window is our top-level window (the CEF
/// child holding keyboard focus keeps the top window foreground).
/// Mirrors the check in `engine/cef.rs` `handle_window_event`.
fn foreground_is_parent(hwnd: isize) -> bool {
    // SAFETY: `GetForegroundWindow` takes no pointers and returns the
    // current foreground top-level HWND or null; the comparison is
    // pure integer equality against our own window handle.
    unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow() as isize == hwnd }
}

/// One queued engine prompt (spike-minimal rendering; the egui shell's
/// full dialog/menu parity is out of scope for the spike).
enum PendingPrompt {
    Js(JsDialogEvent),
    Permission(PermissionPromptEvent),
    ContextMenu(ContextMenuEvent),
    Protocol(ProtocolConsentEvent),
}

impl PendingPrompt {
    /// Owning tab id (active-tab visibility rule, egui parity).
    fn tab_id(&self) -> u64 {
        match self {
            Self::Js(e) => e.tab_id,
            Self::Permission(e) => e.tab_id,
            Self::ContextMenu(e) => e.tab_id,
            Self::Protocol(e) => e.tab_id,
        }
    }
}

/// Strip buttons for one prompt: a primary button and an optional
/// dismiss button, each with its `answer_front_prompt` polarity.
/// Pure so the mapping is unit-testable without a window (finding C).
struct PromptButtons {
    primary_label: &'static str,
    primary_approve: bool,
    dismiss_label: Option<&'static str>,
}

/// Button mapping per prompt kind. The context menu has no affirmative
/// item choice in the spike, so its single "Dismiss" button must
/// cancel (`approve = false` → `answer_context_menu(.., None)`),
/// never send command 0.
fn prompt_buttons(prompt: &PendingPrompt) -> PromptButtons {
    match prompt {
        PendingPrompt::Js(event) => PromptButtons {
            primary_label: if matches!(event.kind, JsDialogKind::BeforeUnload { .. }) {
                "Leave"
            } else {
                "OK"
            },
            primary_approve: true,
            dismiss_label: Some(if matches!(event.kind, JsDialogKind::Alert) {
                "Dismiss"
            } else {
                "Cancel"
            }),
        },
        PendingPrompt::Permission(_) => PromptButtons {
            primary_label: "Allow",
            primary_approve: true,
            dismiss_label: Some("Block"),
        },
        PendingPrompt::ContextMenu(_) => PromptButtons {
            primary_label: "Dismiss",
            primary_approve: false,
            dismiss_label: None,
        },
        PendingPrompt::Protocol(_) => PromptButtons {
            primary_label: "Open",
            primary_approve: true,
            dismiss_label: Some("Block"),
        },
    }
}

/// The GPUI shell: session state, sidebar visibility, omnibox entity,
/// measured page-area bounds, prompts, focus transfer, and the CEF
/// engine (constructed in `create_engine`; `None` when wiring failed).
pub struct BrowserShell {
    sidebar_visible: bool,
    session: Session,
    engine: Option<Engine>,
    omnibox: Option<Entity<InputState>>,
    omnibox_editing: bool,
    /// Find bar (Orbit `render_find_bar` pattern): its own input
    /// entity + visibility flag; engine find calls go through
    /// `Engine::find_active`/`stop_finding_active`.
    find_input: Option<Entity<InputState>>,
    find_visible: bool,
    _find_subscription: Option<Subscription>,
    /// Toast strips (Orbit `show_toast`/`render_toast` pattern),
    /// rendered under the toolbar like the prompt strip — a true
    /// overlay over the native CEF child is impossible.
    toasts: VecDeque<String>,
    /// Download keys seen in the last active snapshot, for the
    /// finish toast (a key that vanishes ended — completed,
    /// canceled, or interrupted; the toast says so honestly).
    seen_downloads: HashMap<(u64, u32), String>,
    /// Read-only history/bookmark caches for omnibox suggestions
    /// (Orbit command-bar ranking via Tessera's
    /// `omnibox_suggestions`). Loaded opportunistically on
    /// omnibox focus; empty when the profile DB is absent.
    suggestion_visits: Vec<Visit>,
    suggestion_bookmarks: Vec<Bookmark>,
    /// Sidebar downloads section visibility (Tarn footer button).
    downloads_visible: bool,
    /// Last window appearance, for Tarn token selection in
    /// sub-renders that have no &Window (sidebar tint, page).
    dark_mode: bool,
    content_bounds: Option<Bounds<Pixels>>,
    /// Written by the page area's prepaint callback; synced into
    /// `content_bounds` on the next frame's render.
    measured_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    window_scale_factor: f32,
    _omnibox_subscription: Option<Subscription>,
    /// Keeps the `on_app_quit` observer registered (finding B): engine
    /// shutdown runs there, before GPUI clears its windows.
    _on_app_quit_subscription: Option<Subscription>,
    focus: FocusTransfer,
    /// Root focus handle: gives the shell a focused element in the
    /// `BrowserShell` key context even when no chrome widget is
    /// focused, so keybindings (Ctrl+L etc.) dispatch. Without it,
    /// GPUI drops shell shortcuts whenever nothing holds focus.
    root_focus: Option<FocusHandle>,
    parent_hwnd: Option<isize>,
    engine_shutting_down: Arc<AtomicBool>,
    pending_prompts: VecDeque<PendingPrompt>,
    /// Writable profile store (M0): `None` degrades to session-only.
    profile: Option<ProfileStore>,
    saver: SessionSaver,
    /// Startup storage notice, shown as a toast once.
    storage_notice: Option<String>,
    /// Settings state (M3): loaded via the sealed `SettingsStore`.
    settings: Settings,
    settings_store: Option<SettingsStore>,
    settings_section: SettingsSection,
    /// Prompt text entry (M4): typed `prompt()` answer, `None`
    /// until the user types (falls back to the dialog default).
    prompt_text: Option<String>,
    prompt_input: Option<Entity<InputState>>,
    _prompt_subscription: Option<Subscription>,
    /// Pending F9 harvest eval (request id, origin, poll count).
    pending_credential_harvest: Option<(u64, String, u32)>,
    /// Library caches (M3b): loaded on page open from the writable
    /// profile store; empty when unavailable.
    history_cache: Vec<Visit>,
    bookmark_cache: Vec<Bookmark>,
    folder_cache: Vec<tessera_browser::core::storage::BookmarkFolder>,
    archive_cache: Vec<tessera_browser::core::storage::ArchivedTab>,
    download_cache: Vec<tessera_browser::core::storage::DownloadRecord>,
}

impl BrowserShell {
    /// App constructor: creates the omnibox input entity, binds shell
    /// keybindings, and subscribes to input events.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (profile, session, storage_notice) = open_profile();
        let (settings, settings_store) = match tessera_browser::platform::settings_path() {
            Ok(path) => {
                let store = SettingsStore::new(path);
                let outcome = store.load();
                (outcome.settings, Some(store))
            }
            Err(_) => (Settings::default(), None),
        };
        let omnibox = cx.new(|cx| InputState::new(window, cx));
        let find_input = cx.new(|cx| InputState::new(window, cx));
        let initial_url = session.active_url().to_owned();

        cx.bind_keys([
            KeyBinding::new("ctrl-l", FocusOmnibox, Some("BrowserShell")),
            KeyBinding::new("ctrl-t", NewBrowserTab, Some("BrowserShell")),
            KeyBinding::new("ctrl-w", CloseBrowserTab, Some("BrowserShell")),
            KeyBinding::new("ctrl-b", ToggleSidebar, Some("BrowserShell")),
            KeyBinding::new("ctrl-r", ReloadTab, Some("BrowserShell")),
            KeyBinding::new("f5", ReloadTab, Some("BrowserShell")),
            KeyBinding::new("ctrl-f", ToggleFind, Some("BrowserShell")),
            KeyBinding::new("escape", CloseFindAction, Some("BrowserShell")),
            KeyBinding::new("ctrl-,", OpenSettingsAction, Some("BrowserShell")),
            KeyBinding::new("ctrl-tab", NextTab, Some("BrowserShell")),
            KeyBinding::new("ctrl-shift-tab", PrevTab, Some("BrowserShell")),
            KeyBinding::new("ctrl-d", ToggleBookmark, Some("BrowserShell")),
            KeyBinding::new("ctrl-=", ZoomIn, Some("BrowserShell")),
            KeyBinding::new("ctrl-+", ZoomIn, Some("BrowserShell")),
            KeyBinding::new("ctrl--", ZoomOut, Some("BrowserShell")),
            KeyBinding::new("ctrl-0", ZoomReset, Some("BrowserShell")),
            KeyBinding::new("ctrl-p", PrintPage, Some("BrowserShell")),
            KeyBinding::new("ctrl-shift-n", NewPrivateWindow, Some("BrowserShell")),
            KeyBinding::new("f6", CyclePane, Some("BrowserShell")),
            KeyBinding::new("alt-left", GoBack, Some("BrowserShell")),
            KeyBinding::new("alt-right", GoForward, Some("BrowserShell")),
        ]);

        // Find input: Enter repeats the search forward; typing
        // searches as-is (each Change re-runs from the top, like
        // the egui find bar's text-change path).
        let find_subscription =
            cx.subscribe_in(&find_input, window, |this, _input, event, _window, cx| {
                match event {
                    InputEvent::PressEnter { .. } => {
                        let text = this
                            .find_input
                            .as_ref()
                            .map_or_else(String::new, |input| input.read(cx).value().to_string());
                        this.run_find(&text, true, true);
                    }
                    InputEvent::Change => {
                        let text = this
                            .find_input
                            .as_ref()
                            .map_or_else(String::new, |input| input.read(cx).value().to_string());
                        this.run_find(&text, true, false);
                    }
                    InputEvent::Focus | InputEvent::Blur => {}
                }
                cx.notify();
            });

        let subscription = cx.subscribe_in(&omnibox, window, |this, _input, event, window, cx| {
            match event {
                InputEvent::Focus => {
                    this.omnibox_editing = true;
                    this.focus.omnibox_focused();
                    if let Some(engine) = &this.engine {
                        engine.focus_shell();
                    }
                    this.sync_engine_focus(true);
                    cx.notify();
                }
                InputEvent::Blur => {
                    this.omnibox_editing = false;
                    this.focus.on_blur();
                    // Focus fell off the (about to unmount) Input;
                    // land it on the root handle so shell keybindings
                    // keep dispatching, and mirror chrome-unfocused
                    // into the engine seam. A click into the CEF
                    // child blurs the same way — `detect_page_click`
                    // then hands the page its keyboard explicitly.
                    this.focus_root(window, cx);
                    this.sync_engine_focus(false);
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => {
                    let text = this
                        .omnibox
                        .as_ref()
                        .map_or_else(String::new, |input| input.read(cx).value().to_string());
                    // `enter_omnibox` leaves edit mode on success AND
                    // on blank input; either way the Input unmounts,
                    // so GPUI focus would fall to nothing and shell
                    // shortcuts would stop dispatching. Hand focus
                    // back to the root handle and re-assert
                    // chrome-unfocused through the engine seam
                    // (success already ran `on_address_submitted`).
                    this.enter_omnibox(&text);
                    this.leave_omnibox(window, cx);
                    this.sync_engine_focus(false);
                    cx.notify();
                }
                InputEvent::Change => {}
            }
        });

        let mut shell = Self {
            sidebar_visible: true,
            session,
            engine: None,
            omnibox: Some(omnibox.clone()),
            omnibox_editing: false,
            find_input: Some(find_input.clone()),
            find_visible: false,
            _find_subscription: Some(find_subscription),
            toasts: VecDeque::new(),
            seen_downloads: HashMap::new(),
            suggestion_visits: Vec::new(),
            suggestion_bookmarks: Vec::new(),
            downloads_visible: true,
            dark_mode: true,
            profile,
            saver: SessionSaver::new(),
            storage_notice,
            settings,
            settings_store,
            settings_section: SettingsSection::Appearance,
            prompt_text: None,
            prompt_input: Some(cx.new(|cx| InputState::new(window, cx))),
            _prompt_subscription: None,
            pending_credential_harvest: None,
            history_cache: Vec::new(),
            bookmark_cache: Vec::new(),
            folder_cache: Vec::new(),
            archive_cache: Vec::new(),
            download_cache: Vec::new(),
            content_bounds: None,
            measured_bounds: Rc::new(Cell::new(None)),
            window_scale_factor: 1.0,
            _omnibox_subscription: Some(subscription),
            _on_app_quit_subscription: None,
            focus: FocusTransfer::new(),
            root_focus: Some(cx.focus_handle()),
            parent_hwnd: None,
            engine_shutting_down: Arc::new(AtomicBool::new(false)),
            pending_prompts: VecDeque::new(),
        };
        if let Err(err) = shell.create_engine(window, cx) {
            eprintln!("tessera-gpui-spike: {err}");
        }
        omnibox.update(cx, |state, cx| {
            state.set_value(initial_url, window, cx);
        });
        // Focus the root handle so shell keybindings dispatch from
        // startup (GPUI does not auto-focus the first tab stop).
        shell.focus_root(window, cx);
        shell
    }

    /// Test constructor: session logic only, no window, input entity,
    /// or engine.
    #[cfg(test)]
    pub fn new_for_test(session: Session) -> Self {
        Self {
            sidebar_visible: true,
            session,
            engine: None,
            omnibox: None,
            omnibox_editing: false,
            find_input: None,
            find_visible: false,
            _find_subscription: None,
            toasts: VecDeque::new(),
            seen_downloads: HashMap::new(),
            suggestion_visits: Vec::new(),
            suggestion_bookmarks: Vec::new(),
            downloads_visible: true,
            dark_mode: true,
            profile: None,
            saver: SessionSaver::new(),
            storage_notice: None,
            settings: Settings::default(),
            settings_store: None,
            settings_section: SettingsSection::Appearance,
            prompt_text: None,
            prompt_input: None,
            _prompt_subscription: None,
            pending_credential_harvest: None,
            history_cache: Vec::new(),
            bookmark_cache: Vec::new(),
            folder_cache: Vec::new(),
            archive_cache: Vec::new(),
            download_cache: Vec::new(),
            content_bounds: None,
            measured_bounds: Rc::new(Cell::new(None)),
            window_scale_factor: 1.0,
            _omnibox_subscription: None,
            _on_app_quit_subscription: None,
            focus: FocusTransfer::new(),
            root_focus: None,
            parent_hwnd: None,
            engine_shutting_down: Arc::new(AtomicBool::new(false)),
            pending_prompts: VecDeque::new(),
        }
    }

    /// Marks the persisted session dirty unless the active tab is
    /// private (private tabs are never written; F13/F21 parity).
    fn mark_session_dirty(&mut self, now: i64) {
        if self.session.active_tab().is_some_and(|t| t.private) {
            return;
        }
        self.saver.mark_dirty(now);
    }

    /// Deadline check (tests + `flush_session_if_due` share it).
    #[allow(dead_code)]
    fn save_due(&self, now: i64) -> bool {
        self.saver.due(now)
    }

    /// Persists the session now when the debounce fired: rotate
    /// the previous primary blob into the backups, then write the
    /// new one. No-op without a profile store.
    fn flush_session_if_due(&mut self) {
        if !self.saver.due(now_ms()) {
            return;
        }
        let Some(store) = self.profile.as_mut() else {
            self.saver.clear();
            return;
        };
        if let Ok(Some(previous)) = store.load_session() {
            let _ = store.save_session_backup_rotated(&previous, now_ms());
        }
        let blob = serialize_session(&self.session);
        if let Err(err) = store.save_session(&blob, now_ms()) {
            eprintln!("tessera-gpui: session save failed: {err}");
        }
        self.saver.clear();
    }

    /// Opens a settings section and marks the session dirty so the
    /// exit save persists the last-viewed section context.
    pub(crate) fn open_settings_section(&mut self, section: SettingsSection) -> bool {
        self.settings_section = section;
        let now = now_ms();
        self.mark_session_dirty(now);
        true
    }

    /// Navigates the active tab to an internal page, refreshing
    /// library caches first (history/bookmarks/downloads twins).
    fn open_internal_page(&mut self, url: &str, window: &mut Window, cx: &mut Context<Self>) {
        let was_editing = self.omnibox_editing;
        self.refresh_library();
        self.session.navigate_active(url.to_owned());
        if was_editing {
            self.leave_omnibox(window, cx);
        }
        let now = now_ms();
        self.mark_session_dirty(now);
        self.reconcile_engine();
        self.sync_omnibox_to_active_tab(window, cx);
        self.sync_engine_host_focus();
        cx.notify();
    }

    /// Persists settings through the sealed store + change log
    /// (best-effort; failures surface as toasts, never wedge).
    fn persist_settings(&mut self) {
        let Some(store) = &self.settings_store else {
            return;
        };
        if let Err(err) = store.save(&self.settings) {
            eprintln!("tessera-gpui: settings save failed: {err}");
            self.show_toast(format!("Settings could not be saved: {err}"));
        }
    }

    /// Flips Reduce motion (Appearance).
    pub fn toggle_reduce_motion(&mut self) {
        self.settings.appearance.reduce_motion = !self.settings.appearance.reduce_motion;
        self.settings.sanitize();
        self.persist_settings();
        let now = now_ms();
        self.mark_session_dirty(now);
    }

    /// Sets interface zoom, snapped to the F5 steps.
    pub fn set_ui_zoom(&mut self, value: f32) {
        self.settings.appearance.ui_zoom = snap_ui_zoom(value);
        self.settings.sanitize();
        self.persist_settings();
        let now = now_ms();
        self.mark_session_dirty(now);
    }

    /// Applies a named preset (sanitize keeps invariants on).
    pub fn apply_preset(&mut self, preset: Preset) {
        self.settings = preset.settings();
        self.settings.sanitize();
        self.persist_settings();
        let now = now_ms();
        self.mark_session_dirty(now);
        self.show_toast(format!("Preset applied: {}", preset.name()));
    }

    /// Resets one section to defaults (others untouched).
    pub(crate) fn reset_settings_section(&mut self, section: SettingsSection) {
        self.settings.reset_section(section.slug());
        self.persist_settings();
        let now = now_ms();
        self.mark_session_dirty(now);
        self.show_toast(format!("{} reset to defaults", section.label()));
    }

    /// F4 settings search over the feature registry (ids only;
    /// empty query returns nothing so the page shows sections).
    #[allow(dead_code)] // consumed by the settings search box (M3 wire-up).
    pub fn search_settings(&self, query: &str) -> Vec<&'static str> {
        if query.trim().is_empty() {
            return Vec::new();
        }
        tessera_browser::core::settings::search_features(query)
            .into_iter()
            .map(|(id, _, _)| id)
            .collect()
    }

    /// Loads library caches from the writable profile store
    /// (history recent 100, bookmarks + folders, archive 50,
    /// downloads 100). No-op without a store.
    fn refresh_library(&mut self) {
        let Some(store) = self.profile.as_ref() else {
            return;
        };
        if let Ok(v) = store.recent_visits(100) {
            self.history_cache = v;
        }
        if let Ok(b) = store.list_bookmarks() {
            self.bookmark_cache = b;
        }
        if let Ok(f) = store.list_bookmark_folders() {
            self.folder_cache = f;
        }
        if let Ok(a) = store.list_archive(50) {
            self.archive_cache = a;
        }
        if let Ok(d) = store.list_downloads(100) {
            self.download_cache = d;
        }
    }

    /// History rows matching `query` (case-insensitive substring
    /// over URL + title; empty query = recent list).
    fn filtered_history(&self, query: &str) -> Vec<Visit> {
        let q = query.trim().to_ascii_lowercase();
        if q.is_empty() {
            return self.history_cache.clone();
        }
        self.history_cache
            .iter()
            .filter(|v| {
                v.url.to_ascii_lowercase().contains(&q) || v.title.to_ascii_lowercase().contains(&q)
            })
            .cloned()
            .collect()
    }

    /// Bookmarks grouped by folder name (root last): returns
    /// `(group name, rows)` pairs filtered by `query`.
    fn bookmark_groups(&self, query: &str) -> Vec<(String, Vec<Bookmark>)> {
        let q = query.trim().to_ascii_lowercase();
        let matches = |b: &Bookmark| {
            q.is_empty()
                || b.url.to_ascii_lowercase().contains(&q)
                || b.title.to_ascii_lowercase().contains(&q)
        };
        let mut groups: Vec<(String, Vec<Bookmark>)> = Vec::new();
        let mut by_folder: std::collections::HashMap<Option<i64>, Vec<Bookmark>> =
            std::collections::HashMap::new();
        for b in self.bookmark_cache.iter().filter(|b| matches(b)) {
            by_folder.entry(b.folder_id).or_default().push(b.clone());
        }
        for folder in &self.folder_cache {
            if let Some(rows) = by_folder.remove(&Some(folder.id)) {
                groups.push((folder.name.clone(), rows));
            }
        }
        if let Some(rows) = by_folder.remove(&None) {
            groups.push(("Bookmarks".to_owned(), rows));
        }
        for (id, rows) in by_folder {
            groups.push((
                id.map_or_else(|| "Bookmarks".to_owned(), |i| i.to_string()),
                rows,
            ));
        }
        groups
    }

    /// Split pane specs for the current bounds (egui
    /// `split_rects` twin over logical px): every leaf in layout
    /// order with physical-pixel rects; exactly one focused pane
    /// (the split-focus tab, else the first leaf). Web tabs only —
    /// internal tabs render shell pages instead of CEF panes.
    fn split_pane_specs(&self) -> Vec<PaneSpec> {
        let Some(tree) = self.session.split.as_ref() else {
            return Vec::new();
        };
        let Some(bounds) = self.content_bounds else {
            return Vec::new();
        };
        let scale = f64::from(self.window_scale_factor.max(0.01));
        let focused = self
            .session
            .split_focus
            .filter(|id| tree.contains(*id))
            .unwrap_or_else(|| tree.leaves().first().copied().unwrap_or(0));
        split_specs(tree, bounds, scale, focused)
            .into_iter()
            .filter_map(|(id, rect, is_focused)| {
                let url = self.session.tab_by_id(id).map(|t| t.url.clone())?;
                if Engine::is_internal(&url) {
                    None
                } else {
                    Some((id, rect, is_focused))
                }
            })
            .collect()
    }

    /// Toggles `tab_id` in/out of the active Space's split (egui
    /// `toggle_split_for_tab` twin). Returns false at the 4-pane cap.
    pub fn toggle_split_for_tab(&mut self, tab_id: u64) -> bool {
        let active = self.session.active_tab().map(|t| t.id);
        let Some(tree) = self.session.split.as_mut() else {
            // Start a split: active leaf + target on the right.
            let (Some(a), av) = (active, self.session.tab_by_id(tab_id).is_some()) else {
                return false;
            };
            if !av || a == tab_id {
                return false;
            }
            self.session.split = Some(tessera_browser::core::SplitTree::Node {
                vertical: false,
                ratio: 0.5,
                children: vec![
                    tessera_browser::core::SplitTree::Leaf(a),
                    tessera_browser::core::SplitTree::Leaf(tab_id),
                ],
            });
            self.session.split_focus = Some(tab_id);
            let now = now_ms();
            self.mark_session_dirty(now);
            self.reconcile_engine();
            return true;
        };
        let changed = if tree.contains(tab_id) {
            tree.remove(tab_id)
        } else {
            let anchor = self
                .session
                .split_focus
                .filter(|id| tree.contains(*id))
                .unwrap_or_else(|| tree.leaves().first().copied().unwrap_or(0));
            tree.add_right(anchor, tab_id)
        };
        if self
            .session
            .split
            .as_ref()
            .is_some_and(|t| t.leaves().len() <= 1)
        {
            self.session.split = None;
            self.session.split_focus = None;
        }
        if changed {
            let now = now_ms();
            self.mark_session_dirty(now);
            self.reconcile_engine();
        }
        changed
    }

    /// Idle background tabs past `threshold_ms` (egui lifecycle
    /// policy twin via `lifecycle_snapshot` + `should_discard`).
    /// Applied by the lifecycle pass in `render`.
    fn lifecycle_candidates(&self, now: i64, threshold_ms: i64) -> Vec<u64> {
        self.session
            .lifecycle_snapshot()
            .into_iter()
            .filter(|(_, lc)| tessera_browser::core::should_discard(*lc, now, threshold_ms))
            .map(|(id, _)| id)
            .collect()
    }

    /// F9: fills the saved sign-in for the active page (Hello
    /// consent, origin-checked, private tabs refused).
    pub fn fill_saved_credential(&mut self, page_url: &str) {
        let private = self.session.active_tab().is_some_and(|t| t.private);
        match credential_gate(private, page_url) {
            CredentialGate::PrivateRefused => {
                self.show_toast("Sign-ins are not used in private tabs.".to_owned())
            }
            CredentialGate::NotWebPage => {
                self.show_toast("Saved sign-ins only fill on web pages.".to_owned())
            }
            CredentialGate::Allowed => {}
        }
        if credential_gate(private, page_url) != CredentialGate::Allowed {
            return;
        }
        let Some(store) = self.profile.as_ref() else {
            self.show_toast("Profile store unavailable.".to_owned());
            return;
        };
        let saved = store
            .list_credentials()
            .unwrap_or_default()
            .into_iter()
            .find(|(saved_origin, _)| {
                tessera_browser::core::vault::autofill_allowed(saved_origin, page_url)
            });
        let Some((saved_origin, username)) = saved else {
            self.show_toast("No saved sign-in for this site.".to_owned());
            return;
        };
        if !tessera_browser::core::vault::platform::hello_consent() {
            self.show_toast("Sign-in denied (verification failed).".to_owned());
            return;
        }
        let Some(store) = self.profile.as_ref() else {
            return;
        };
        let Some(blob) = store
            .load_credential(&saved_origin, &username)
            .ok()
            .flatten()
        else {
            return;
        };
        let Ok(sealed) = tessera_browser::core::vault::SealedSecret::from_blob(&blob) else {
            return;
        };
        let Ok(plaintext) = tessera_browser::core::vault::unseal_secret(&sealed) else {
            return;
        };
        let Ok(text) = String::from_utf8(plaintext) else {
            return;
        };
        let Some((user, pass)) = text.split_once('\n') else {
            return;
        };
        let script = fill_script(Some(user), pass);
        if self
            .engine
            .as_mut()
            .is_some_and(|e| e.eval_active_js(script).is_some())
        {
            self.show_toast("Sign-in filled.".to_owned());
        }
    }

    /// F9: generates a fresh password and fills it (no save).
    pub fn generate_and_fill_password(&mut self, page_url: &str) {
        let private = self.session.active_tab().is_some_and(|t| t.private);
        if credential_gate(private, page_url) == CredentialGate::PrivateRefused {
            self.show_toast("Sign-ins are not used in private tabs.".to_owned());
            return;
        }
        let Some(generated) = tessera_browser::core::vault::generate_password(20) else {
            self.show_toast("Secure random generator unavailable.".to_owned());
            return;
        };
        let Ok(password) = std::str::from_utf8(generated.as_slice()).map(str::to_owned) else {
            return;
        };
        let script = fill_script(None, &password);
        if self
            .engine
            .as_mut()
            .is_some_and(|e| e.eval_active_js(script).is_some())
        {
            self.show_toast("Generated password filled — use Save sign-in to store it.".to_owned());
        }
    }

    /// F9 harvest: reads the active form via eval and seals it for
    /// the exact page origin (polled in `render`).
    pub fn harvest_sign_in_for_save(&mut self, page_url: &str) {
        let private = self.session.active_tab().is_some_and(|t| t.private);
        match credential_gate(private, page_url) {
            CredentialGate::PrivateRefused => {
                self.show_toast("Sign-ins are not saved from private tabs.".to_owned());
                return;
            }
            CredentialGate::NotWebPage => {
                self.show_toast("Sign-ins save only on web pages.".to_owned());
                return;
            }
            CredentialGate::Allowed => {}
        }
        let Some(origin) = tessera_browser::core::vault::origin_of(page_url) else {
            return;
        };
        const HARVEST: &str = "(()=>{const pw=document.querySelector('input[type=password]')||document.activeElement;\
            if(!pw||!pw.value||pw.tagName!=='INPUT')return '';const form=pw.form||document;\
            let un=form.querySelector('input[autocomplete=username]');\
            if(!un){const inputs=[...form.querySelectorAll('input')];const i=inputs.indexOf(pw);\
            un=inputs.slice(0,i).reverse().find(el=>['text','email','tel',''].includes(el.type));}\
            return JSON.stringify({u:un?un.value:'',p:pw.value});})()";
        match self
            .engine
            .as_mut()
            .and_then(|e| e.eval_active_js(HARVEST.to_owned()))
        {
            Some(id) => {
                self.pending_credential_harvest = Some((id, origin, 0));
            }
            None => self.show_toast("Could not read this form for saving.".to_owned()),
        }
    }

    /// Polls a pending F9 harvest; seals + stores on answer
    /// (capped at 50 polls ~7.5s, egui cadence twin).
    fn poll_credential_harvest(&mut self) {
        let Some((id, origin, polls)) = self.pending_credential_harvest.clone() else {
            return;
        };
        if polls >= 50 {
            self.pending_credential_harvest = None;
            return;
        }
        let result = self.engine.as_mut().and_then(|e| e.take_js_eval_result(id));
        match result {
            Some(text) => {
                self.pending_credential_harvest = None;
                self.save_harvested_credential(&origin, &text);
            }
            None => {
                self.pending_credential_harvest = Some((id, origin, polls + 1));
            }
        }
    }

    /// Seals + stores a harvested sign-in (egui twin).
    fn save_harvested_credential(&mut self, origin: &str, text: &str) {
        let Some((user, pass)) = parse_harvest(text) else {
            self.show_toast("No completed sign-in found in this form.".to_owned());
            return;
        };
        let plaintext = format!("{user}\n{pass}");
        let sealed = match tessera_browser::core::vault::seal_secret(plaintext.as_bytes()) {
            Ok(sealed) => sealed,
            Err(_) => {
                self.show_toast("Could not seal this sign-in for storage.".to_owned());
                return;
            }
        };
        let blob = sealed.to_blob();
        let saved = self.profile.as_mut().is_some_and(|store| {
            store
                .save_credential(origin, &user, &blob, now_ms())
                .is_ok()
        });
        if saved {
            self.show_toast(format!("Sign-in saved for {origin}."));
        } else {
            self.show_toast("Could not save this sign-in.".to_owned());
        }
    }

    /// Opens a web URL in the active tab (library row click).
    fn open_library_url(&mut self, url: &str, window: &mut Window, cx: &mut Context<Self>) {
        let was_editing = self.omnibox_editing;
        self.session.navigate_active(url.to_owned());
        if was_editing {
            self.leave_omnibox(window, cx);
        }
        let now = now_ms();
        self.mark_session_dirty(now);
        self.reconcile_engine();
        self.sync_omnibox_to_active_tab(window, cx);
        self.sync_engine_host_focus();
    }

    /// Exit-time save: rotate the previous blob, write the current
    /// one, and clear the crash marker (mirrors egui `Drop` order:
    /// session first, then engine shutdown).
    fn save_session_on_exit(&mut self) {
        let Some(store) = self.profile.as_mut() else {
            return;
        };
        if let Ok(Some(previous)) = store.load_session() {
            let _ = store.save_session_backup_rotated(&previous, now_ms());
        }
        let blob = serialize_session(&self.session);
        let _ = store.save_session(&blob, now_ms());
        let _ = store.set_meta("clean_exit", "1");
    }

    /// Single wiring point for the CEF engine.
    ///
    /// Extracts the GPUI top-level HWND (`HasWindowHandle for Window`,
    /// `gpui-0.3.0/src/window.rs:8607`), builds the `UiWaker` over a
    /// channel sender, spawns the main-thread listener task that
    /// forwards each delivered `UserEvent` into
    /// [`Self::handle_user_event`] via `update_in`, then constructs
    /// the engine against that HWND. Any failure returns `Err` before
    /// CEF is initialized and leaves `engine` as `None` (the shell
    /// still shows honestly without web content).
    pub fn create_engine(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if self.engine.is_some() {
            return Ok(());
        }
        let hwnd = extract_win32_hwnd(window)?;
        let (sender, receiver) = async_channel::bounded::<UserEvent>(256);
        let shutting_down = Arc::new(AtomicBool::new(false));
        self.engine_shutting_down = Arc::clone(&shutting_down);
        let wake_sender: WakeSender = Arc::new(move |event| sender.try_send(event).is_ok());
        let waker = UiWaker::with_sender(wake_sender, shutting_down);

        // Foreground listener: spawned here on the GPUI main thread, so
        // the task may hold the receiver and the weak entity handle;
        // CEF-thread sends wake it through the GPUI dispatcher
        // (PostMessage on Windows). The loop ends when every sender is
        // dropped (engine gone) or this shell entity is released.
        cx.spawn_in(window, async move |this, awcx| {
            while let Ok(event) = receiver.recv().await {
                let delivered = this.update_in(awcx, |shell, window, cx| {
                    shell.handle_user_event(event, window, cx);
                });
                if delivered.is_err() {
                    break;
                }
            }
        })
        .detach();

        self.engine = Some(Engine::with_parent_hwnd(hwnd, &waker)?);
        self.parent_hwnd = Some(hwnd);
        self.reconcile_engine();
        // Startup assertion through the host-focus seam: the window
        // is effectively focused and no chrome widget holds the
        // keyboard yet (root focus only).
        self.sync_engine_host_focus();

        // Finding B (graceful shutdown): GPUI destroys the platform
        // window before the root entity drops, so a Drop-time
        // `engine.shutdown()` would `DestroyWindow` an already-dead
        // HWND and CEF's `on_before_close` (which clears
        // `open_browsers`) would never fire — the 5s fallback exit.
        // Mirror the egui runtime instead: run engine shutdown from
        // hooks that fire while the top-level window is still alive:
        // `on_window_should_close` for a window close (WM_CLOSE) and
        // `on_app_quit` for an app quit (GPUI runs quit observers
        // before clearing windows; the observer body runs
        // synchronously, the 200ms SHUTDOWN_TIMEOUT only bounds the
        // returned future). `Drop` remains the last-resort path.
        let weak = cx.weak_entity();
        window.on_window_should_close(cx, {
            let weak = weak.clone();
            move |_window, app| {
                let _ = weak.update(app, |shell, _cx| shell.shutdown_engine());
                true
            }
        });
        self._on_app_quit_subscription = Some(cx.on_app_quit(|shell, _cx| {
            shell.shutdown_engine();
            std::future::ready(())
        }));
        Ok(())
    }

    /// Applies one engine `UserEvent` on the GPUI main thread. Mirrors
    /// the egui runtime's `user_event` routing in `app.rs`: wakes sync
    /// the active view, shortcuts run the same actions as keybindings,
    /// popups/page-closes go through `Session`, and dialog/permission/
    /// context-menu/protocol events queue as prompts (first prompt
    /// takes shell focus; answering restores per `FocusTransfer`).
    pub fn handle_user_event(
        &mut self,
        event: UserEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            UserEvent::EngineWake => {
                if let Some(engine) = &mut self.engine {
                    engine.on_engine_wake();
                }
                self.sync_from_engine(window, cx);
            }
            UserEvent::EngineShortcut(shortcut) => {
                self.handle_engine_shortcut(shortcut, window, cx);
            }
            UserEvent::OpenPopupTab {
                tab_id,
                opener_tab_id,
                url,
                activate,
                private,
            } => {
                let was_editing = self.omnibox_editing;
                self.session
                    .open_popup_tab(tab_id, opener_tab_id, url, activate, private);
                if private {
                    if let Some(engine) = &mut self.engine {
                        engine.set_tab_private(tab_id);
                    }
                }
                if activate && was_editing {
                    self.leave_omnibox(window, cx);
                }
                self.reconcile_engine();
                self.sync_omnibox_to_active_tab(window, cx);
                if activate {
                    self.sync_engine_host_focus();
                }
            }
            UserEvent::PageClosedTab(tab_id) => {
                let was_editing = self.omnibox_editing;
                self.session.close_tab_by_id(tab_id);
                if was_editing {
                    self.leave_omnibox(window, cx);
                }
                self.reconcile_engine();
                self.sync_omnibox_to_active_tab(window, cx);
                self.sync_engine_host_focus();
            }
            UserEvent::JsDialog(event) => self.queue_prompt(PendingPrompt::Js(event)),
            UserEvent::JsDialogCancelled(request_id) => {
                self.retain_prompts(
                    |prompt| !matches!(prompt, PendingPrompt::Js(e) if e.request_id == request_id),
                );
            }
            UserEvent::PermissionPrompt(event) => {
                self.queue_prompt(PendingPrompt::Permission(event));
            }
            UserEvent::PermissionCancelled(request_id) => {
                self.retain_prompts(|prompt| {
                    !matches!(prompt, PendingPrompt::Permission(e) if e.request_id == request_id)
                });
            }
            UserEvent::ContextMenu(event) => {
                self.queue_prompt(PendingPrompt::ContextMenu(event));
            }
            UserEvent::ContextMenuCancelled(request_id) => {
                self.retain_prompts(|prompt| {
                    !matches!(prompt, PendingPrompt::ContextMenu(e) if e.request_id == request_id)
                });
            }
            UserEvent::ProtocolConsent(event) => {
                if self.pending_prompts.iter().any(
                    |prompt| matches!(prompt, PendingPrompt::Protocol(e) if e.url == event.url),
                ) {
                    return;
                }
                self.queue_prompt(PendingPrompt::Protocol(event));
            }
        }
        cx.notify();
    }

    /// Pulls the active web view's committed URL/title into the session
    /// (the spike's half of `ui/mod.rs` `sync_engine_to_session`; the
    /// egui shell's history/persistence writes stay egui-side).
    fn sync_from_engine(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if Engine::is_internal(self.session.active_url()) {
            return;
        }
        let Some(state) = self
            .engine
            .as_mut()
            .and_then(|engine| engine.sync_active_view())
        else {
            return;
        };
        let Some(url) = state.url.as_deref() else {
            return;
        };
        // Copy out before borrowing the session mutably again.
        let url = url.to_owned();
        let title = state.title.clone();
        if self
            .session
            .sync_active_tab_from_engine(&url, title.as_deref(), state.pending)
        {
            if !self.omnibox_editing {
                self.sync_omnibox_to_active_tab(window, cx);
            }
            self.reconcile_engine();
        }
    }

    /// Spike subset of the egui shell's engine-shortcut table: the
    /// chords the spike UI implements run the same actions as the
    /// keybindings; Find/Zoom/Print need surfaces the spike does not
    /// draw yet and are logged no-ops (documented divergence).
    fn handle_engine_shortcut(
        &mut self,
        shortcut: ShellShortcut,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match shortcut {
            ShellShortcut::FocusOmnibox => self.focus_omnibox(window, cx),
            ShellShortcut::NewTab => {
                let was_editing = self.omnibox_editing;
                self.new_tab();
                self.sync_omnibox_to_active_tab(window, cx);
                if was_editing {
                    self.leave_omnibox(window, cx);
                }
                self.sync_engine_host_focus();
            }
            ShellShortcut::NewPrivateTab => {
                let was_editing = self.omnibox_editing;
                self.new_private_tab();
                self.sync_omnibox_to_active_tab(window, cx);
                if was_editing {
                    self.leave_omnibox(window, cx);
                }
                self.sync_engine_host_focus();
            }
            ShellShortcut::CloseTab => {
                if let Some(id) = self.session.active_tab().map(|tab| tab.id) {
                    let was_editing = self.omnibox_editing;
                    self.close_tab_by_id(id);
                    self.sync_omnibox_to_active_tab(window, cx);
                    if was_editing {
                        self.leave_omnibox(window, cx);
                    }
                    self.sync_engine_host_focus();
                }
            }
            ShellShortcut::ToggleSidebar => self.toggle_sidebar(),
            ShellShortcut::Find => self.open_find(window, cx),
            ShellShortcut::CloseFind => self.close_find(window, cx),
            ShellShortcut::OpenSettings => {
                self.open_internal_page("tessera://settings", window, cx);
            }
            ShellShortcut::PrevTab => {
                self.session.cycle_tab(false);
                self.reconcile_engine();
                self.sync_omnibox_to_active_tab(window, cx);
                self.sync_engine_host_focus();
            }
            ShellShortcut::NextTab => {
                self.session.cycle_tab(true);
                self.reconcile_engine();
                self.sync_omnibox_to_active_tab(window, cx);
                self.sync_engine_host_focus();
            }
            ShellShortcut::Reload => self.reload_active(),
            ShellShortcut::Back => {
                if self.go_back() {
                    self.sync_omnibox_to_active_tab(window, cx);
                }
            }
            ShellShortcut::Forward => {
                if self.go_forward() {
                    self.sync_omnibox_to_active_tab(window, cx);
                }
            }
            ShellShortcut::ZoomIn => {
                self.adjust_zoom(true);
            }
            ShellShortcut::ZoomOut => {
                self.adjust_zoom(false);
            }
            ShellShortcut::ZoomReset => {
                self.reset_zoom();
            }
            ShellShortcut::Print => {
                self.print_active();
            }
        }
        cx.notify();
    }

    /// Queues a prompt. Only prompts for the **active tab** take
    /// focus (egui parity): a background tab's dialog stays queued
    /// without stealing focus or hiding the active tab's prompt.
    fn queue_prompt(&mut self, prompt: PendingPrompt) {
        let was_visible = self.visible_prompt().is_some();
        self.pending_prompts.push_back(prompt);
        let now_visible = self.visible_prompt().is_some();
        if now_visible && !was_visible {
            self.focus.dialog_opened();
            if let Some(engine) = &self.engine {
                engine.focus_shell();
            }
            self.sync_engine_focus(true);
        }
    }

    /// The prompt presented right now: the first queued prompt for
    /// the active tab. Background-tab prompts stay queued.
    fn visible_prompt(&self) -> Option<&PendingPrompt> {
        let active_id = self.session.active_tab().map(|t| t.id);
        self.pending_prompts
            .iter()
            .find(|p| Some(p.tab_id()) == active_id)
    }

    /// The `prompt()` answer to send: the user's typed text when
    /// present, else the dialog default (approve only).
    fn prompt_answer_input(&self, approve: bool) -> Option<String> {
        if !approve {
            return None;
        }
        match self.visible_prompt() {
            Some(PendingPrompt::Js(event)) if matches!(event.kind, JsDialogKind::Prompt) => Some(
                self.prompt_text
                    .clone()
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| event.default_text.clone()),
            ),
            _ => None,
        }
    }

    /// Answers the visible prompt (not necessarily the FIFO front)
    /// and removes it from the queue.
    fn answer_visible_prompt(&mut self, approve: bool) {
        let input = self.prompt_answer_input(approve);
        let Some(active_id) = self.session.active_tab().map(|t| t.id) else {
            return;
        };
        let Some(pos) = self
            .pending_prompts
            .iter()
            .position(|p| p.tab_id() == active_id)
        else {
            return;
        };
        let prompt = self.pending_prompts.remove(pos).expect("visible prompt");
        self.dispatch_prompt_answer(prompt, approve, input);
        self.prompt_text = None;
        if self.visible_prompt().is_none() {
            self.after_prompts_drained();
        }
    }

    /// Sends one prompt's answer to the engine (or protocol policy).
    fn dispatch_prompt_answer(
        &mut self,
        prompt: PendingPrompt,
        approve: bool,
        input: Option<String>,
    ) {
        if let Some(engine) = &mut self.engine {
            match &prompt {
                PendingPrompt::Js(event) => {
                    engine.answer_js_dialog(event.request_id, event.tab_id, approve, input);
                }
                PendingPrompt::Permission(event) => {
                    engine.answer_permission_prompt(
                        event.request_id,
                        event.tab_id,
                        approve,
                        event.permissions,
                    );
                }
                PendingPrompt::ContextMenu(event) => {
                    let command = if approve { Some(0) } else { None };
                    engine.answer_context_menu(event.request_id, event.tab_id, command);
                }
                PendingPrompt::Protocol(event) => {
                    if approve && !protocol::launch_approved(&event.url) {
                        eprintln!(
                            "tessera-gpui-spike: approved protocol launch rejected for {}",
                            event.url
                        );
                    }
                }
            }
        }
    }

    /// Runs one context-menu choice on its tab and answers the
    /// engine with the CEF command id (edit commands) or `None`
    /// for shell-handled rows (pin/split/link/image/sign-in).
    #[allow(dead_code)] // wired into the M4 menu render.
    fn run_context_menu_choice(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        choice: ContextMenuChoice,
    ) {
        let Some(PendingPrompt::ContextMenu(event)) = self
            .pending_prompts
            .iter()
            .position(|p| matches!(p, PendingPrompt::ContextMenu(_)))
            .map(|pos| self.pending_prompts.remove(pos).expect("context menu"))
        else {
            return;
        };
        let tab_id = event.tab_id;
        let command: Option<i32> = match choice {
            ContextMenuChoice::Back => {
                self.go_back();
                None
            }
            ContextMenuChoice::Forward => {
                self.go_forward();
                None
            }
            ContextMenuChoice::Reload => {
                self.reload_active();
                None
            }
            ContextMenuChoice::TogglePin => {
                self.session.toggle_pinned(tab_id);
                let now = now_ms();
                self.mark_session_dirty(now);
                self.reconcile_engine();
                None
            }
            ContextMenuChoice::ToggleSplit => {
                // Shell-handled (no CEF command): toggle in the split tree.
                let _ = self.toggle_split_for_tab(tab_id);
                None
            }
            ContextMenuChoice::OpenLink => {
                if !event.link_url.is_empty() {
                    // Open in a new tab beside the opener (egui twin).
                    let _ = tab_id;
                }
                None
            }
            ContextMenuChoice::OpenImage => None,
            ContextMenuChoice::CopyLink | ContextMenuChoice::CopyImage => None,
            ContextMenuChoice::ViewSource => None,
            ContextMenuChoice::FillSaved => {
                let url = event.page_url.clone();
                self.fill_saved_credential(&url);
                None
            }
            ContextMenuChoice::GenerateFill => {
                let url = event.page_url.clone();
                self.generate_and_fill_password(&url);
                None
            }
            ContextMenuChoice::SaveSignIn => {
                let url = event.page_url.clone();
                self.harvest_sign_in_for_save(&url);
                None
            }
            ContextMenuChoice::Command(id) => Some(id),
        };
        if let Some(engine) = &mut self.engine {
            engine.answer_context_menu(event.request_id, event.tab_id, command);
        }
        let _ = (window, cx);
        if self.visible_prompt().is_none() {
            self.after_prompts_drained();
        }
    }

    /// Drops CEF-cancelled prompts without answering (the engine
    /// already completed those callbacks). Emptying the queue runs
    /// the same focus-restore rule as an answer.
    fn retain_prompts(&mut self, keep: impl Fn(&PendingPrompt) -> bool) {
        let before = self.pending_prompts.len();
        self.pending_prompts.retain(keep);
        if before > 0 && self.pending_prompts.is_empty() {
            self.after_prompts_drained();
        }
    }

    /// Focus rule for "no prompt is pending anymore".
    fn after_prompts_drained(&mut self) {
        if self.focus.dialog_dismissed() {
            if let Some(engine) = &mut self.engine {
                engine.restore_page_focus();
            }
        }
        // Re-assert the drained chrome state through the seam
        // (chrome-unfocused in the prior-Page restore case).
        self.sync_engine_host_focus();
    }

    /// Answers and pops the front prompt. Retained for the strip's
    /// approve/dismiss buttons (M4 delegates to `answer_visible_prompt`
    /// for the presented prompt; this front-pop path stays FIFO-safe).
    #[allow(dead_code)]
    fn answer_front_prompt(&mut self, approve: bool) {
        let Some(prompt) = self.pending_prompts.pop_front() else {
            return;
        };
        if let Some(engine) = &mut self.engine {
            match &prompt {
                PendingPrompt::Js(event) => {
                    let input = if matches!(event.kind, JsDialogKind::Prompt) && approve {
                        Some(event.default_text.clone())
                    } else {
                        None
                    };
                    engine.answer_js_dialog(event.request_id, event.tab_id, approve, input);
                }
                PendingPrompt::Permission(event) => {
                    engine.answer_permission_prompt(
                        event.request_id,
                        event.tab_id,
                        approve,
                        event.permissions,
                    );
                }
                PendingPrompt::ContextMenu(event) => {
                    let command = if approve { Some(0) } else { None };
                    engine.answer_context_menu(event.request_id, event.tab_id, command);
                }
                PendingPrompt::Protocol(event) => {
                    if approve && !protocol::launch_approved(&event.url) {
                        eprintln!(
                            "tessera-gpui-spike: approved protocol launch rejected for {}",
                            event.url
                        );
                    }
                }
            }
        }
        if self.pending_prompts.is_empty() {
            self.after_prompts_drained();
        }
    }

    pub fn toggle_sidebar(&mut self) {
        self.sidebar_visible = !self.sidebar_visible;
    }

    /// Selects the tab with `id` in whichever Space owns it.
    /// Returns false when the id is unknown.
    pub fn activate_tab_by_id(&mut self, id: u64) -> bool {
        for (space_index, space) in self.session.spaces.iter().enumerate() {
            if let Some(tab_index) = space.tabs.iter().position(|tab| tab.id == id) {
                self.session.active_space = space_index;
                self.session.spaces[space_index].active_tab = tab_index;
                let now = now_ms();
                self.mark_session_dirty(now);
                self.reconcile_engine();
                return true;
            }
        }
        false
    }

    pub fn close_tab_by_id(&mut self, id: u64) {
        self.session.close_tab_by_id(id);
        self.omnibox_editing = false;
        let now = now_ms();
        self.mark_session_dirty(now);
        self.reconcile_engine();
    }

    pub fn new_tab(&mut self) -> u64 {
        let id = self.session.new_tab();
        self.omnibox_editing = false;
        let now = now_ms();
        self.mark_session_dirty(now);
        self.reconcile_engine();
        id
    }

    /// Opens a genuinely private tab (finding D): session marks it
    /// private and the engine is told before reconcile can create its
    /// browser (mirrors the popup path's `set_tab_private` ordering).
    pub fn new_private_tab(&mut self) -> u64 {
        let id = self.session.new_private_tab();
        if let Some(engine) = &mut self.engine {
            engine.set_tab_private(id);
        }
        self.omnibox_editing = false;
        self.reconcile_engine();
        id
    }

    pub fn switch_space(&mut self, index: usize) {
        self.session.switch_space(index);
        let now = now_ms();
        self.mark_session_dirty(now);
        self.reconcile_engine();
    }

    pub fn go_back(&mut self) -> bool {
        let moved = self.session.go_back();
        if moved {
            let now = now_ms();
            self.mark_session_dirty(now);
            self.reconcile_engine();
        }
        moved
    }

    pub fn go_forward(&mut self) -> bool {
        let moved = self.session.go_forward();
        if moved {
            let now = now_ms();
            self.mark_session_dirty(now);
            self.reconcile_engine();
        }
        moved
    }

    pub fn reload_active(&mut self) {
        // Mirrors the egui shell: session flag plus a direct engine
        // reload for web tabs (reconcile alone does not reload).
        self.session.reload_active();
        if !Engine::is_internal(self.session.active_url()) {
            if let (Some(engine), Some(tab_id)) = (
                &mut self.engine,
                self.session.active_tab().map(|tab| tab.id),
            ) {
                engine.reload_tab(tab_id);
            }
        }
        self.reconcile_engine();
    }

    /// Enter-key path shared by the input handler: navigates on
    /// non-blank text (the page takes keyboard ownership) and
    /// ALWAYS leaves edit mode — on failure too — so the handler
    /// can land focus on the root handle instead of stranding
    /// GPUI keybindings on the unmounted Input (final-review
    /// Important 2; blank Enter used to unmount without restoring).
    /// Returns true when a navigation was submitted.
    pub fn enter_omnibox(&mut self, text: &str) -> bool {
        let submitted = self.submit_omnibox_text(text);
        if submitted {
            self.focus.submitted();
            if let Some(engine) = &mut self.engine {
                engine.on_address_submitted();
            }
        }
        self.omnibox_editing = false;
        self.reconcile_engine();
        submitted
    }

    /// Parses `text` with the shared omnibox parser and navigates the
    /// active tab. Returns false for blank input (no navigation).
    pub fn submit_omnibox_text(&mut self, text: &str) -> bool {
        let Some(target) = parse_omnibox(text, SEARCH_TEMPLATE) else {
            return false;
        };
        let url = shell_url_for_target(&target);
        self.session.navigate_active(url);
        let now = now_ms();
        self.mark_session_dirty(now);
        self.reconcile_engine();
        true
    }

    /// Hands GPUI focus to the root handle (see `root_focus`).
    fn focus_root(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(handle) = &self.root_focus {
            handle.focus(window, cx);
        }
    }

    /// Leaves omnibox edit mode (unmounting the Input) and lands
    /// GPUI focus on the root handle, so shell keybindings keep
    /// dispatching afterwards (final-review Important 2: every
    /// path that clears `omnibox_editing` in response to a user
    /// action must end with a focused element — the root handle
    /// or a still-mounted Input).
    fn leave_omnibox(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.omnibox_editing = false;
        self.focus_root(window, cx);
    }

    /// Feeds the engine's host-focus seam (final-review
    /// Important 1). Order contract: shell `FocusTransfer`
    /// transitions run FIRST at every call site; this seam runs
    /// second so the engine's `apply_page_focus` sees the final
    /// chrome state. `window_focused` is the effective test —
    /// parent-is-foreground including a CEF child holding OS
    /// focus — mirroring `cef.rs handle_window_event`.
    fn sync_engine_focus(&mut self, chrome_focused: bool) {
        let parent_hwnd = self.parent_hwnd;
        if let Some(engine) = &mut self.engine {
            engine.host_focus_changed(
                parent_hwnd.is_some_and(foreground_is_parent),
                chrome_focused,
            );
        }
    }

    /// Re-asserts the current chrome state (omnibox editing or a
    /// pending prompt) through the engine seam; used on tab
    /// activation/switch and prompt-drain paths.
    fn sync_engine_host_focus(&mut self) {
        let chrome_focused =
            self.omnibox_editing || self.find_visible || !self.pending_prompts.is_empty();
        self.sync_engine_focus(chrome_focused);
    }

    /// Reloads the read-only suggestion caches (Orbit command-bar
    /// pattern over Tessera's store). Never creates or mutates the
    /// profile DB: `open_read_only` fails on a missing file and the
    /// caches simply stay empty. Private tabs get no suggestions
    /// (their queries must not touch stored history — F21 rule).
    fn refresh_suggestions(&mut self) {
        if self.session.active_tab().is_some_and(|tab| tab.private) {
            self.suggestion_visits.clear();
            self.suggestion_bookmarks.clear();
            return;
        }
        let Ok(path) = tessera_browser::platform::profile_db_path() else {
            return;
        };
        let Ok(store) = tessera_browser::core::storage::ProfileStore::open_read_only(&path) else {
            return;
        };
        if let Ok(visits) = store.recent_visits(200) {
            self.suggestion_visits = visits;
        }
        if let Ok(bookmarks) = store.list_bookmarks() {
            self.suggestion_bookmarks = bookmarks;
        }
    }

    /// Ranked omnibox suggestions for the current input text:
    /// store-backed matches first (bookmarks, then recency — the
    /// shared `omnibox_suggestions` contract), then other open
    /// tabs. Empty while editing nothing or on a private tab.
    fn current_suggestions(&self, query: &str) -> Vec<tessera_browser::core::OmniboxSuggestion> {
        self.command_rows(query)
            .into_iter()
            .filter_map(|row| match row.kind {
                CommandKind::Search => None,
                _ => Some(tessera_browser::core::OmniboxSuggestion {
                    insert: row.url.clone(),
                    title: row.title.clone(),
                    kind: match row.kind {
                        CommandKind::SwitchTab => "tab",
                        CommandKind::Bookmark => "bookmark",
                        CommandKind::History => "history",
                        CommandKind::Search => "search",
                    },
                }),
            })
            .take(6)
            .collect()
    }

    /// Zen command-bar ranking for `query`: open tabs first
    /// ("Switch to Tab"), then bookmarks, then history, then the
    /// search fallback. Private tabs suppress stored-data rows
    /// (F21 rule) and never produce history/bookmark rows.
    fn command_rows(&self, query: &str) -> Vec<CommandRow> {
        let needle = query.trim().to_ascii_lowercase();
        if needle.is_empty() {
            return Vec::new();
        }
        let private = self.session.active_tab().is_some_and(|t| t.private);
        let mut rows: Vec<CommandRow> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        // 1. Open tabs (all spaces) — switching beats duplicating.
        for space in &self.session.spaces {
            for tab in &space.tabs {
                let matches = tab.url.to_ascii_lowercase().contains(&needle)
                    || tab.title.to_ascii_lowercase().contains(&needle);
                if matches && seen.insert(tab.url.clone()) {
                    rows.push(CommandRow {
                        kind: CommandKind::SwitchTab,
                        title: tab.title.clone(),
                        detail: tessera_browser::core::host_of(&tab.url),
                        url: tab.url.clone(),
                        tab_id: Some(tab.id),
                    });
                }
            }
        }
        if !private {
            // 2+3. Bookmarks, then history (shared ranking helper).
            for s in omnibox_suggestions(
                query,
                &self.suggestion_visits,
                &self.suggestion_bookmarks,
                8,
            ) {
                if !seen.insert(s.insert.clone()) {
                    continue;
                }
                rows.push(CommandRow {
                    kind: if s.kind == "bookmark" {
                        CommandKind::Bookmark
                    } else {
                        CommandKind::History
                    },
                    title: s.title.clone(),
                    detail: tessera_browser::core::host_of(&s.insert),
                    url: s.insert.clone(),
                    tab_id: None,
                });
            }
        }
        // 4. Search fallback.
        rows.push(CommandRow {
            kind: CommandKind::Search,
            title: format!("Search for \"{}\"", query.trim()),
            detail: "Search".to_owned(),
            url: query.trim().to_owned(),
            tab_id: None,
        });
        rows
    }

    /// Ctrl+=/- on web tabs (egui `adjust_zoom` parity): steps the
    /// active tab's zoom level and marks the session dirty.
    /// Returns false on internal tabs / no active tab.
    pub fn adjust_zoom(&mut self, increase: bool) -> bool {
        let Some(tab) = self.session.active_tab_mut() else {
            return false;
        };
        if Engine::is_internal(&tab.url) {
            return false;
        }
        tab.zoom_level = tessera_browser::core::zoom_step_level(tab.zoom_level, increase);
        let level = tab.zoom_level;
        let percent = tessera_browser::core::zoom_percent_for_level(level);
        let now = now_ms();
        self.mark_session_dirty(now);
        self.show_toast(format!("Zoom {percent:.0}%"));
        if let Some(engine) = &mut self.engine {
            engine.set_zoom_active(level);
        }
        true
    }

    /// Ctrl+0: reset the active tab's zoom to 100%.
    pub fn reset_zoom(&mut self) -> bool {
        let Some(tab) = self.session.active_tab_mut() else {
            return false;
        };
        if Engine::is_internal(&tab.url) {
            return false;
        }
        tab.zoom_level = 0.0;
        let now = now_ms();
        self.mark_session_dirty(now);
        self.show_toast("Zoom 100%".to_owned());
        if let Some(engine) = &mut self.engine {
            engine.set_zoom_active(0.0);
        }
        true
    }

    /// Ctrl+D: add/remove the active page's bookmark (egui
    /// `toggle_bookmark_active` parity, store-backed).
    pub(crate) fn toggle_bookmark_active(&mut self) -> BookmarkToggle {
        let Some(tab) = self.session.active_tab().cloned() else {
            return BookmarkToggle::Skipped;
        };
        if tab.url.starts_with("tessera://") || tab.url.is_empty() || tab.url == "about:blank" {
            return BookmarkToggle::Skipped;
        }
        if tab.private {
            self.show_toast("Private tabs are not bookmarked.".to_owned());
            return BookmarkToggle::PrivateRefused;
        }
        let Some(store) = self.profile.as_mut() else {
            self.show_toast("Bookmarks unavailable (profile database failed to open).".to_owned());
            return BookmarkToggle::NoStore;
        };
        let existing = store.list_bookmarks().ok().and_then(|list| {
            list.iter()
                .find(|b| tessera_browser::engine::same_url(&b.url, &tab.url))
                .map(|b| b.url.clone())
        });
        if let Some(url) = existing {
            match store.remove_bookmark(&url) {
                Ok(_) => {
                    self.show_toast(format!("Removed bookmark: {}", tab.title));
                    BookmarkToggle::Removed
                }
                Err(_) => BookmarkToggle::Skipped,
            }
        } else {
            match store.add_bookmark(&tab.url, &tab.title, now_ms()) {
                Ok(_) => {
                    self.show_toast(format!("Bookmarked: {}", tab.title));
                    self.refresh_suggestions();
                    BookmarkToggle::Added
                }
                Err(_) => BookmarkToggle::Skipped,
            }
        }
    }

    /// Ctrl+P: print the active web page (honest toast when the
    /// engine has nothing printable).
    pub fn print_active(&mut self) -> bool {
        if Engine::is_internal(self.session.active_url()) {
            return false;
        }
        let printed = self.engine.as_mut().is_some_and(|e| e.print_active());
        if !printed {
            self.show_toast("Nothing to print yet.".to_owned());
        }
        printed
    }

    /// Shows a toast strip (Orbit pattern). Toasts stack newest
    /// last and drop off the front past `MAX_TOASTS`.
    pub fn show_toast(&mut self, text: String) {
        self.toasts.push_back(text);
        while self.toasts.len() > MAX_TOASTS {
            self.toasts.pop_front();
        }
    }

    /// Dismisses the oldest toast.
    pub fn dismiss_oldest_toast(&mut self) {
        self.toasts.pop_front();
    }

    /// Runs one find step on the active tab's page. Blank text
    /// clears the highlight (`find_active` with "" is the engine's
    /// stop path); no engine means no-op.
    fn run_find(&mut self, text: &str, forward: bool, find_next: bool) {
        if let Some(engine) = &mut self.engine {
            engine.find_active(text, forward, find_next);
        }
    }

    /// Opens the find bar and focuses its input (Ctrl+F / engine
    /// Find shortcut). Reopening while visible just refocuses.
    pub fn open_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.find_visible = true;
        self.focus.omnibox_focused();
        if let Some(engine) = &self.engine {
            engine.focus_shell();
        }
        self.sync_engine_focus(true);
        if let Some(input) = &self.find_input {
            input
                .clone()
                .update(cx, |state, cx| state.focus(window, cx));
        }
        cx.notify();
    }

    /// Closes the find bar, stops finding, and lands focus on the
    /// root handle so shell keybindings keep dispatching.
    pub fn close_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.find_visible {
            return;
        }
        self.find_visible = false;
        if let Some(engine) = &mut self.engine {
            engine.stop_finding_active();
        }
        self.focus_root(window, cx);
        self.sync_engine_host_focus();
        cx.notify();
    }

    /// Ctrl+F toggle.
    pub fn toggle_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.find_visible {
            self.close_find(window, cx);
        } else {
            self.open_find(window, cx);
        }
    }

    /// Diffs the engine's active-download snapshot against the
    /// last frame's: vanished keys ended (completed, canceled, or
    /// interrupted) and earn one toast each. Runs per render — the
    /// snapshot is a cheap locked clone, same as the egui
    /// downloads page's per-frame read.
    fn note_download_changes(&mut self) {
        let Some(engine) = &self.engine else {
            return;
        };
        let active = engine.active_downloads();
        let current: HashMap<(u64, u32), String> = active
            .iter()
            .map(|d| {
                (
                    (d.tab_id, d.id),
                    download_label(&d.record.path, &d.record.url),
                )
            })
            .collect();
        let mut ended: Vec<String> = Vec::new();
        for (key, label) in &self.seen_downloads {
            if !current.contains_key(key) {
                ended.push(format!("Download ended: {label}"));
            }
        }
        self.seen_downloads = current;
        for toast in ended {
            self.show_toast(toast);
        }
    }

    fn focus_omnibox(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.refresh_suggestions();
        self.omnibox_editing = true;
        self.focus.omnibox_focused();
        if let Some(engine) = &self.engine {
            engine.focus_shell();
        }
        self.sync_engine_focus(true);
        let url = self.session.active_url().to_owned();
        if let Some(input) = &self.omnibox {
            input.clone().update(cx, |state, cx| {
                if state.value() != url {
                    state.set_value(url.clone(), window, cx);
                }
                state.focus(window, cx);
            });
        }
        cx.notify();
    }

    /// Pushes the active tab's URL into the input entity after a
    /// tab/space/history change. Engine-originated URL sync arrives
    /// with the Task 4 bridge.
    fn sync_omnibox_to_active_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let url = self.session.active_url().to_owned();
        if let Some(input) = &self.omnibox {
            input.clone().update(cx, |state, cx| {
                if state.value() != url {
                    state.set_value(url, window, cx);
                }
            });
        }
    }

    /// Computes the exact reconcile inputs from session state and the
    /// latest measured bounds: every tab id, the active `(id, url)`
    /// pair, and one focused pane for a web active tab (internal
    /// `tessera://` pages render a GPUI placeholder instead).
    pub fn reconcile_inputs(&self) -> (Vec<u64>, Option<(u64, String)>, Vec<PaneSpec>) {
        let valid_tabs: Vec<u64> = self
            .session
            .spaces
            .iter()
            .flat_map(|space| space.tabs.iter().map(|tab| tab.id))
            .collect();
        let active = self
            .session
            .active_tab()
            .map(|tab| (tab.id, tab.url.clone()));
        // Split panes when splitting; single active pane otherwise.
        let panes: Vec<PaneSpec> = if self.session.split.is_some() {
            let specs = self.split_pane_specs();
            if specs.is_empty() {
                self.single_pane()
            } else {
                specs
            }
        } else {
            self.single_pane()
        };
        (valid_tabs, active, panes)
    }

    /// The single-pane spec for the active web tab (no split).
    fn single_pane(&self) -> Vec<PaneSpec> {
        let mut panes: Vec<PaneSpec> = Vec::new();
        if let (Some(bounds), Some(tab)) = (self.content_bounds, self.session.active_tab()) {
            if !Engine::is_internal(&tab.url) {
                let scale = f64::from(self.window_scale_factor.max(0.01));
                let physical = (
                    (bounds.origin.x.to_f64() * scale).round() as i32,
                    (bounds.origin.y.to_f64() * scale).round() as i32,
                    (bounds.size.width.to_f64() * scale).round() as i32,
                    (bounds.size.height.to_f64() * scale).round() as i32,
                );
                panes.push((tab.id, physical, true));
            }
        }
        panes
    }

    /// Posts session state to the engine. A no-op while the engine is
    /// unwired (Task 3); the call shape is final for Task 4.
    pub fn reconcile_engine(&mut self) {
        let (valid_tabs, active, panes) = self.reconcile_inputs();
        let active_ref = active.as_ref().map(|(id, url)| (*id, url.as_str()));
        if let Some(engine) = self.engine.as_mut() {
            engine.reconcile(&valid_tabs, active_ref, &panes);
        }
    }

    /// Tarn `icon_frame`/`icon_button` (28x28, row radius, hover
    /// fill, 16px glyph) on gpui-kit divs. Disabled buttons render
    /// at 40% opacity with no click handler.
    fn toolbar_button(
        id: &'static str,
        icon: crate::tarn_icon::Icon,
        _label: &'static str,
        disabled: bool,
        cx: &Context<Self>,
        on_click: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> impl gpui_kit::IntoElement {
        let theme = cx.theme();
        let glyph_color = if disabled {
            theme.muted_foreground
        } else {
            theme.foreground
        };
        let mut button = div()
            .id(id)
            .w(px(28.0))
            .h(px(28.0))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .relative()
            .rounded(px(crate::theme::RADIUS_ROW))
            .when(disabled, |this| this.opacity(0.4))
            .when(!disabled, |this| {
                this.cursor_pointer()
                    .hover(|style| style.bg(theme.sidebar_accent))
            })
            .child(crate::tarn_icon::icon(
                icon,
                crate::tarn_icon::ICON_MEDIUM,
                glyph_color.into(),
            ));
        if !disabled {
            button = button.on_click(cx.listener(move |this, _event, window, cx| {
                on_click(this, window, cx);
            }));
        }
        button
    }

    /// Zen glass sidebar (measured geometry): borderless flush
    /// column from y=0 — 42px header (menu + sidebar toggle left,
    /// back/forward/reload right), borderless 36px search/URL pill,
    /// editing omnibox docked below the pill while editing
    /// (Option A: never hidden behind the native CEF child),
    /// equal-width 37px Essentials tiles, Space label, borderless
    /// 36px tab rows, divider + New Tab, live download rows, and a
    /// 38px footer (gear left, Space dots centre, downloads right).
    fn render_sidebar(&self, cx: &mut Context<Self>) -> impl gpui_kit::IntoElement {
        let theme = cx.theme();
        let metrics = density_metrics(self.settings.appearance.density);
        let active_space = self.session.spaces.get(self.session.active_space);
        let sidebar_bg = active_space.map_or(theme.sidebar, |space| {
            crate::theme::space_backdrop(space.color, self.dark_mode)
        });
        let mut column = v_flex()
            .w(px(SIDEBAR_WIDTH))
            .h_full()
            .flex_shrink_0()
            .items_stretch()
            .pl(px(crate::theme::SIDEBAR_PAD_LEFT))
            .pr(px(crate::theme::SIDEBAR_PAD_RIGHT))
            .pt(px(crate::theme::SIDEBAR_PAD_TOP))
            .pb(px(crate::theme::SIDEBAR_PAD_BOTTOM))
            .text_size(px(13.0))
            .bg(sidebar_bg)
            .text_color(theme.sidebar_foreground);

        // Header (42px): menu + sidebar toggle left, nav right.
        // Space switching lives in the footer centre dots.
        let can_back = self.session.can_go_back();
        let can_forward = self.session.can_go_forward();
        let header = h_flex()
            .h(px(crate::theme::HEADER_HEIGHT))
            .flex_none()
            .items_center()
            .child(Self::toolbar_button(
                "sidebar-menu",
                crate::tarn_icon::Icon::Ellipsis,
                "Menu",
                false,
                cx,
                |this, window, cx| {
                    this.open_internal_page("tessera://settings", window, cx);
                },
            ))
            .child(div().w(px(crate::theme::HEADER_LEFT_GAP)).flex_none())
            .child(Self::toolbar_button(
                "toggle-sidebar",
                crate::tarn_icon::Icon::Sidebar,
                "Toggle sidebar",
                false,
                cx,
                |this, _window, cx| {
                    this.toggle_sidebar();
                    cx.notify();
                },
            ))
            .child(div().flex_1())
            .child(Self::toolbar_button(
                "go-back",
                crate::tarn_icon::Icon::Back,
                "Back",
                !can_back,
                cx,
                |this, window, cx| {
                    if this.go_back() {
                        this.sync_omnibox_to_active_tab(window, cx);
                    }
                    cx.notify();
                },
            ))
            .child(div().w(px(crate::theme::HEADER_ARROW_GAP)).flex_none())
            .child(Self::toolbar_button(
                "go-forward",
                crate::tarn_icon::Icon::Forward,
                "Forward",
                !can_forward,
                cx,
                |this, window, cx| {
                    if this.go_forward() {
                        this.sync_omnibox_to_active_tab(window, cx);
                    }
                    cx.notify();
                },
            ))
            .child(div().w(px(crate::theme::HEADER_RELOAD_GAP)).flex_none())
            .child(Self::toolbar_button(
                "reload-tab",
                crate::tarn_icon::Icon::Reload,
                "Reload",
                false,
                cx,
                |this, _window, cx| {
                    this.reload_active();
                    cx.notify();
                },
            ));
        column = column.child(header);

        // Search / URL pill (36px, borderless). Idle shows the
        // active host; editing swaps in the shared Input plus
        // ranked suggestions directly below (Option A).
        if self.omnibox_editing {
            if let Some(input) = &self.omnibox {
                let query = input.read(cx).value().to_owned();
                column = column.child(
                    div()
                        .id("sidebar-omnibox-input")
                        .h(px(crate::theme::URLBAR_HEIGHT))
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap(px(crate::theme::URLBAR_ICON_GAP))
                        .pl(px(crate::theme::URLBAR_PAD_LEFT))
                        .pr(px(crate::theme::URLBAR_PAD_RIGHT))
                        .rounded(px(crate::theme::URLBAR_RADIUS))
                        .bg(gpui_kit::rgba(crate::theme::SURFACE_URLBAR))
                        .child(crate::tarn_icon::icon(
                            crate::tarn_icon::Icon::Search,
                            crate::tarn_icon::ICON,
                            theme.muted_foreground.into(),
                        ))
                        .child(div().flex_1().min_w_0().child(Input::new(input))),
                );
                let suggestions = self.current_suggestions(&query);
                if !suggestions.is_empty() {
                    let mut panel = v_flex()
                        .mt(px(4.0))
                        .gap_1()
                        .p_1()
                        .rounded(px(crate::theme::RADIUS_PANEL))
                        .bg(theme.popover);
                    for suggestion in suggestions {
                        let insert = suggestion.insert.clone();
                        panel = panel.child(
                            div()
                                .id(format!("suggestion-{}", suggestion.insert))
                                .h(px(30.0))
                                .flex()
                                .items_center()
                                .gap_2()
                                .px_2()
                                .rounded(px(crate::theme::RADIUS_ROW))
                                .cursor_pointer()
                                .hover(|style| style.bg(theme.sidebar_accent))
                                .on_click(cx.listener(move |this, _event, window, cx| {
                                    this.enter_omnibox(&insert);
                                    this.leave_omnibox(window, cx);
                                    this.sync_engine_focus(false);
                                    cx.notify();
                                }))
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(theme.muted_foreground)
                                        .child(suggestion.kind.to_owned()),
                                )
                                .child(div().flex_1().min_w_0().truncate().child(suggestion.title))
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(theme.muted_foreground)
                                        .child(suggestion.insert),
                                ),
                        );
                    }
                    column = column.child(panel);
                }
            }
        } else {
            let host_label = match self.session.active_tab() {
                Some(tab) if Engine::is_internal(&tab.url) => "Search or enter address".to_owned(),
                Some(tab) => {
                    let host = tessera_browser::core::host_of(&tab.url);
                    if host.is_empty() {
                        "Search or enter address".to_owned()
                    } else {
                        host
                    }
                }
                None => "Search or enter address".to_owned(),
            };
            let host_color = if host_label == "Search or enter address" {
                theme.muted_foreground
            } else {
                gpui_kit::rgba(crate::theme::TEXT_PRIMARY).into()
            };
            column = column.child(
                div()
                    .id("sidebar-search-pill")
                    .h(px(crate::theme::URLBAR_HEIGHT))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(crate::theme::URLBAR_ICON_GAP))
                    .pl(px(crate::theme::URLBAR_PAD_LEFT))
                    .pr(px(crate::theme::URLBAR_PAD_RIGHT))
                    .rounded(px(crate::theme::URLBAR_RADIUS))
                    .bg(gpui_kit::rgba(crate::theme::SURFACE_URLBAR))
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _event, window, cx| {
                        this.focus_omnibox(window, cx);
                    }))
                    .child(crate::tarn_icon::icon(
                        crate::tarn_icon::Icon::Search,
                        crate::tarn_icon::ICON,
                        theme.muted_foreground.into(),
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(host_color)
                            .child(host_label),
                    )
                    .child(
                        div()
                            .id("origin-shield")
                            .flex_none()
                            .w(px(28.0))
                            .h(px(28.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(crate::theme::RADIUS_ROW))
                            .hover(|style| style.bg(theme.sidebar_accent))
                            .on_click(cx.listener(|this, _event, _window, cx| {
                                cx.stop_propagation();
                                this.show_toast(
                                    "Shield: Standard \u{2014} Site Settings".to_owned(),
                                );
                                cx.notify();
                            }))
                            .child(crate::tarn_icon::icon(
                                crate::tarn_icon::Icon::Shield,
                                crate::tarn_icon::ICON,
                                theme.muted_foreground.into(),
                            )),
                    )
                    .child(
                        div()
                            .id("origin-star")
                            .flex_none()
                            .w(px(28.0))
                            .h(px(28.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(crate::theme::RADIUS_ROW))
                            .hover(|style| style.bg(theme.sidebar_accent))
                            .on_click(cx.listener(|this, _event, window, cx| {
                                cx.stop_propagation();
                                this.open_internal_page("tessera://bookmarks", window, cx);
                            }))
                            .child(crate::tarn_icon::icon(
                                crate::tarn_icon::Icon::Star,
                                crate::tarn_icon::ICON,
                                theme.muted_foreground.into(),
                            )),
                    ),
            );
        }

        if let Some(space) = active_space {
            let (pinned_ids, today_ids) = sidebar_sections(space);
            let has_pinned = !pinned_ids.is_empty();
            let space_color = space.color;

            // Essentials tiles: pinned tabs as equal-width flex_1
            // rectangles (37px, 7px gap, 6.5px radius, borderless).
            if has_pinned {
                let mut tiles = h_flex()
                    .mt(px(crate::theme::URLBAR_TO_TILES_GAP))
                    .h(px(crate::theme::ESSENTIAL_TILE_HEIGHT))
                    .w_full()
                    .flex_none()
                    .gap(px(crate::theme::ESSENTIAL_TILE_GAP));
                for tab_id in &pinned_ids {
                    if let Some(tab) = space.tabs.iter().find(|t| t.id == *tab_id) {
                        let tid = tab.id;
                        let is_active = Some(tid) == space.active_tab().map(|a| a.id);
                        let initial = tab
                            .title
                            .trim()
                            .chars()
                            .next()
                            .map(|c| c.to_uppercase().collect::<String>())
                            .unwrap_or_default();
                        tiles = tiles.child(
                            div()
                                .id(format!("ess-{tid}"))
                                .flex_1()
                                .h_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(crate::theme::ESSENTIAL_TILE_RADIUS))
                                .bg(gpui_kit::rgba(if is_active {
                                    crate::theme::SURFACE_TAB_ACTIVE
                                } else {
                                    crate::theme::SURFACE_TILE
                                }))
                                .cursor_pointer()
                                .hover(|style| style.bg(theme.sidebar_accent))
                                .on_click(cx.listener(move |this, _event, window, cx| {
                                    let was_editing = this.omnibox_editing;
                                    if this.activate_tab_by_id(tid) {
                                        this.sync_omnibox_to_active_tab(window, cx);
                                        if was_editing {
                                            this.leave_omnibox(window, cx);
                                        }
                                        this.sync_engine_host_focus();
                                    }
                                    cx.notify();
                                }))
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                        .text_color(crate::theme::space_dot(space_color))
                                        .child(initial),
                                ),
                        );
                    }
                }
                column = column.child(tiles);
            }

            // Space label (Zen workspace name above its tabs).
            column = column.child(
                div()
                    .mt(px(if has_pinned {
                        crate::theme::TILES_TO_SPACE_GAP
                    } else if self.omnibox_editing {
                        crate::theme::URLBAR_TO_SPACE_GAP
                    } else {
                        crate::theme::URLBAR_TO_SPACE_GAP
                    }))
                    .pl(px(9.0))
                    .text_size(px(12.0))
                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                    .text_color(gpui_kit::rgba(crate::theme::TEXT_MUTED))
                    .child(space.name.clone()),
            );

            // Pinned rows + hairline separator + Today rows, then
            // divider + New Tab.
            let mut seen_separator = !has_pinned;
            let ordered_tabs: Vec<&tessera_browser::core::Tab> = pinned_ids
                .iter()
                .chain(today_ids.iter())
                .filter_map(|id| space.tabs.iter().find(|tab| tab.id == *id))
                .collect();
            for tab in ordered_tabs {
                if !tab.pinned && !seen_separator {
                    seen_separator = true;
                    column = column.child(
                        div()
                            .h(px(1.0))
                            .w_full()
                            .my(px(crate::theme::TAB_TO_DIVIDER_GAP))
                            .flex_none()
                            .bg(gpui_kit::rgba(crate::theme::SURFACE_DIVIDER)),
                    );
                }
                let is_active = Some(tab.id) == space.active_tab().map(|active| active.id);
                let tab_id = tab.id;
                let mut avatar_bg = crate::theme::space_dot(space_color);
                avatar_bg.a = 0.25;
                let initial = tab
                    .title
                    .trim()
                    .chars()
                    .next()
                    .map(|c| c.to_uppercase().collect::<String>())
                    .unwrap_or_default();
                column = column.child(
                    div()
                        .id(format!("tab-{tab_id}"))
                        .mt(px(if seen_separator || has_pinned {
                            crate::theme::TAB_ROW_GAP
                        } else {
                            crate::theme::SPACE_TO_FIRST_ROW_GAP
                        }))
                        .h(px(metrics.tab_row))
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(px(crate::theme::TAB_ICON_GAP))
                        .pl(px(crate::theme::TAB_PAD_LEFT))
                        .pr(px(4.0))
                        .rounded(px(crate::theme::RADIUS_ROW))
                        .cursor_pointer()
                        .when(is_active, |this| {
                            this.bg(gpui_kit::rgba(crate::theme::SURFACE_TAB_ACTIVE))
                                .text_color(theme.sidebar_primary_foreground)
                        })
                        .hover(|style| style.bg(theme.sidebar_accent))
                        .on_click(cx.listener(move |this, _event, window, cx| {
                            let was_editing = this.omnibox_editing;
                            if this.activate_tab_by_id(tab_id) {
                                this.sync_omnibox_to_active_tab(window, cx);
                                if was_editing {
                                    this.leave_omnibox(window, cx);
                                }
                                this.sync_engine_host_focus();
                            }
                            cx.notify();
                        }))
                        .child(
                            div()
                                .flex_shrink_0()
                                .size(px(crate::theme::TAB_FAVICON_SIZE))
                                .rounded(px(5.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .bg(avatar_bg)
                                .text_size(px(10.0))
                                .text_color(crate::theme::space_dot(space_color))
                                .child(initial),
                        )
                        .child(div().flex_1().min_w_0().truncate().child(tab.title.clone()))
                        .when(tab.pinned, |this| {
                            this.child(crate::tarn_icon::icon(
                                crate::tarn_icon::Icon::Pin,
                                crate::tarn_icon::ICON_SMALL,
                                theme.muted_foreground.into(),
                            ))
                        })
                        .child(
                            div()
                                .id(format!("tab-close-{tab_id}"))
                                .flex_shrink_0()
                                .size(px(18.0))
                                .rounded(px(5.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|style| style.bg(theme.sidebar_accent))
                                .on_click(cx.listener(move |this, _event, window, cx| {
                                    cx.stop_propagation();
                                    let was_editing = this.omnibox_editing;
                                    this.close_tab_by_id(tab_id);
                                    this.sync_omnibox_to_active_tab(window, cx);
                                    if was_editing {
                                        this.leave_omnibox(window, cx);
                                    }
                                    this.sync_engine_host_focus();
                                    cx.notify();
                                }))
                                .child(crate::tarn_icon::icon(
                                    crate::tarn_icon::Icon::Close,
                                    11.0,
                                    theme.muted_foreground.into(),
                                )),
                        ),
                );
            }

            // Divider + New Tab row.
            column = column
                .child(
                    div()
                        .h(px(1.0))
                        .w_full()
                        .mt(px(crate::theme::TAB_TO_DIVIDER_GAP))
                        .mb(px(crate::theme::DIVIDER_TO_NEWTAB_GAP))
                        .flex_none()
                        .bg(gpui_kit::rgba(crate::theme::SURFACE_DIVIDER)),
                )
                .child(
                    div()
                        .id("new-tab")
                        .h(px(metrics.tab_row))
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(px(12.0))
                        .pl(px(12.0))
                        .rounded(px(crate::theme::RADIUS_ROW))
                        .cursor_pointer()
                        .hover(|style| style.bg(theme.sidebar_accent))
                        .on_click(cx.listener(|this, _event, window, cx| {
                            let was_editing = this.omnibox_editing;
                            this.new_tab();
                            this.sync_omnibox_to_active_tab(window, cx);
                            if was_editing {
                                this.leave_omnibox(window, cx);
                            }
                            this.sync_engine_host_focus();
                            cx.notify();
                        }))
                        .child(crate::tarn_icon::icon(
                            crate::tarn_icon::Icon::Plus,
                            crate::tarn_icon::ICON_SMALL,
                            gpui_kit::rgba(crate::theme::TEXT_MUTED),
                        ))
                        .child(
                            div()
                                .text_color(gpui_kit::rgba(crate::theme::TEXT_MUTED))
                                .child("New Tab"),
                        ),
                );
        }

        if self.downloads_visible {
            if let Some(engine) = &self.engine {
                let active = engine.active_downloads();
                if !active.is_empty() {
                    column = column.child(
                        div()
                            .px_2()
                            .pt_2()
                            .text_size(px(11.0))
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .text_color(theme.muted_foreground)
                            .child("Downloads"),
                    );
                    for download in active {
                        let tab_id = download.tab_id;
                        let download_id = download.id;
                        let paused = download.record.state == "interrupted";
                        let label = download_label(&download.record.path, &download.record.url);
                        let status = match download_percent(
                            download.record.received_bytes,
                            download.record.total_bytes,
                        ) {
                            Some(percent) => format!("{percent}%"),
                            None => format!("{} bytes", download.record.received_bytes.max(0)),
                        };
                        let toggle_label = if paused { "Resume" } else { "Pause" };
                        column = column.child(
                            div()
                                .id(format!("download-{tab_id}-{download_id}"))
                                .flex()
                                .items_center()
                                .gap_1()
                                .px_2()
                                .py_1()
                                .rounded(px(crate::theme::RADIUS_ROW))
                                .hover(|style| style.bg(theme.sidebar_accent))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .child(div().truncate().child(label))
                                        .child(
                                            div()
                                                .text_size(px(11.0))
                                                .text_color(theme.muted_foreground)
                                                .child(status),
                                        ),
                                )
                                .child(
                                    div()
                                        .id(format!("download-toggle-{tab_id}-{download_id}"))
                                        .flex_shrink_0()
                                        .px_1()
                                        .rounded(px(6.0))
                                        .cursor_pointer()
                                        .hover(|style| style.bg(theme.sidebar_primary))
                                        .text_size(px(11.0))
                                        .on_click(cx.listener(move |this, _event, _window, cx| {
                                            if let Some(engine) = &this.engine {
                                                if paused {
                                                    engine.download_resume(tab_id, download_id);
                                                } else {
                                                    engine.download_pause(tab_id, download_id);
                                                }
                                            }
                                            cx.notify();
                                        }))
                                        .child(toggle_label),
                                )
                                .child(
                                    div()
                                        .id(format!("download-cancel-{tab_id}-{download_id}"))
                                        .flex_shrink_0()
                                        .px_1()
                                        .rounded(px(6.0))
                                        .cursor_pointer()
                                        .hover(|style| style.bg(theme.sidebar_primary))
                                        .text_size(px(11.0))
                                        .on_click(cx.listener(move |this, _event, _window, cx| {
                                            if let Some(engine) = &this.engine {
                                                engine.download_cancel(tab_id, download_id);
                                            }
                                            cx.notify();
                                        }))
                                        .child("Cancel"),
                                ),
                        );
                    }
                }
            }
        }

        column = column.child(div().flex_1());

        // Zen footer (38px): settings gear left, Space dots centre,
        // downloads toggle right.
        let mut footer = h_flex()
            .h(px(crate::theme::FOOTER_HEIGHT))
            .w_full()
            .flex_none()
            .pb(px(crate::theme::FOOTER_PAD_BOTTOM))
            .pl(px(4.0))
            .pr(px(6.0))
            .items_center()
            .justify_between()
            .child(Self::toolbar_button(
                "footer-settings",
                crate::tarn_icon::Icon::Gear,
                "Settings",
                false,
                cx,
                |this, window, cx| {
                    this.open_internal_page("tessera://settings", window, cx);
                },
            ));
        let mut dots = h_flex().items_center().gap_1().flex_none();
        for (space_index, space) in self.session.spaces.iter().enumerate() {
            let is_current = space_index == self.session.active_space;
            let mut dot = crate::theme::space_dot(space.color);
            if !is_current {
                dot.a *= 0.45;
            }
            dots = dots.child(
                div()
                    .id(format!("space-dot-{}", space.id))
                    .size(px(crate::theme::WORKSPACE_BUTTON))
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .rounded(px(crate::theme::RADIUS_ROW))
                    .cursor_pointer()
                    .hover(|style| style.bg(theme.sidebar_accent))
                    .on_click(cx.listener(move |this, _event, window, cx| {
                        let was_editing = this.omnibox_editing;
                        this.switch_space(space_index);
                        this.sync_omnibox_to_active_tab(window, cx);
                        if was_editing {
                            this.leave_omnibox(window, cx);
                        }
                        this.sync_engine_host_focus();
                        cx.notify();
                    }))
                    .child(div().size(px(8.0)).rounded_full().bg(dot)),
            );
        }
        footer = footer.child(dots).child(Self::toolbar_button(
            "footer-downloads",
            crate::tarn_icon::Icon::FileDown,
            "Downloads",
            false,
            cx,
            |this, _window, cx| {
                this.downloads_visible = !this.downloads_visible;
                cx.notify();
            },
        ));
        column.child(footer)
    }

    /// Page-click detection (spike-grade): the CEF child HWND covers
    /// the page-area div, so that div never receives the click. When
    /// no chrome widget holds GPUI focus (focus is empty or fell back
    /// to the root handle) while our top-level window is still the OS
    /// foreground window, the click went to the native child — the
    /// same foreground test `cef.rs` uses for winit. Runs per render
    /// (renders follow blur notifications), guarded by the transfer
    /// state so it can only fire after chrome focus.
    fn detect_page_click(&mut self, window: &Window, cx: &Context<Self>) {
        if !self.focus.may_be_page_click()
            || self.omnibox_editing
            || self.find_visible
            || !self.pending_prompts.is_empty()
            || self.engine.is_none()
        {
            return;
        }
        let Some(hwnd) = self.parent_hwnd else {
            return;
        };
        let web_active = self
            .session
            .active_tab()
            .is_some_and(|tab| !Engine::is_internal(&tab.url));
        // "No chrome widget focused": GPUI focus is empty, or it fell
        // back to the root handle after the omnibox blurred/unmounted.
        let chrome_unfocused = window.focused(cx).is_none_or(|focused| {
            self.root_focus
                .as_ref()
                .is_some_and(|root| focused == *root)
        });
        if web_active && chrome_unfocused && foreground_is_parent(hwnd) {
            self.focus.page_clicked();
            // Mirror into the engine the way egui's focus-epoch path
            // does (`on_page_click`), so `apply_page_focus` hosts the
            // click's OS focus instead of revoking it.
            if let Some(engine) = &mut self.engine {
                engine.on_page_click();
            }
        }
    }

    fn prompt_button(
        id: &'static str,
        label: &'static str,
        cx: &Context<Self>,
        approve: bool,
    ) -> Button {
        Button::new(id).small().label(label).on_click(cx.listener(
            move |this, _event, window, cx| {
                this.answer_visible_prompt(approve);
                if this.pending_prompts.is_empty() {
                    this.focus_root(window, cx);
                }
                cx.notify();
            },
        ))
    }

    /// Spike-minimal prompt surface: a strip under the toolbar (a true
    /// overlay over the page is impossible — the native CEF child sits
    /// above GPUI's surface; the strip instead pushes the measured
    /// content bounds down and the child follows). Renders only the
    /// front queued prompt with its answer buttons wired to the
    /// engine `answer_*` continuations.
    fn render_prompt_strip(&self, cx: &mut Context<Self>) -> impl gpui_kit::IntoElement {
        let theme = cx.theme();
        let Some(prompt) = self.visible_prompt() else {
            return div().into_any_element();
        };
        let text = match prompt {
            PendingPrompt::Js(event) => {
                let verb = match event.kind {
                    JsDialogKind::Alert => "Page says",
                    JsDialogKind::Confirm => "Page asks",
                    JsDialogKind::Prompt => "Page prompts",
                    JsDialogKind::BeforeUnload { .. } => "Page asks to leave",
                };
                format!("{verb}: {} ({})", event.message, event.origin)
            }
            PendingPrompt::Permission(event) => {
                let names = if event.media {
                    tessera_browser::engine::media_permission_names(event.permissions)
                } else {
                    tessera_browser::engine::permission_names(event.permissions)
                };
                format!("Allow {} on {}?", names.join(", "), event.origin)
            }
            PendingPrompt::ContextMenu(event) => {
                let target = if event.link_url.is_empty() {
                    event.page_url.clone()
                } else {
                    event.link_url.clone()
                };
                format!("Page menu: {target}")
            }
            PendingPrompt::Protocol(event) => {
                format!("Open {} with {}?", event.url, event.app_label)
            }
        };
        let buttons = prompt_buttons(prompt);
        let mut strip = h_flex()
            .items_center()
            .gap_2()
            .px_3()
            .py_2()
            .bg(theme.muted)
            .border_b_1()
            .border_color(theme.border)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(12.0))
                    .child(text),
            );
        // prompt() text entry (M4): typed text wins over the default.
        if matches!(prompt, PendingPrompt::Js(e) if matches!(e.kind, JsDialogKind::Prompt)) {
            if let Some(input) = &self.prompt_input {
                strip = strip.child(div().w(px(220.0)).child(Input::new(input)));
            }
        }
        // Context-menu rows (M4): full egui choice map.
        if let PendingPrompt::ContextMenu(event) = prompt {
            let choices = context_menu_rows(
                !event.link_url.is_empty(),
                !event.source_url.is_empty(),
                !event.selection_text.is_empty(),
                event.is_editable,
                !event.page_url.is_empty(),
            );
            for choice in choices {
                let is_active_pin = matches!(choice, ContextMenuChoice::TogglePin)
                    && self
                        .session
                        .tab_by_id(event.tab_id)
                        .is_some_and(|t| t.pinned);
                let label = if matches!(choice, ContextMenuChoice::TogglePin) && is_active_pin {
                    "Unpin tab"
                } else {
                    choice.label()
                };
                strip = strip.child(
                    div()
                        .id(format!("ctx-{label}"))
                        .px_2()
                        .py_1()
                        .rounded(px(6.0))
                        .cursor_pointer()
                        .hover(|style| style.bg(theme.sidebar_accent))
                        .text_size(px(12.0))
                        .on_click(cx.listener(move |this, _event, window, cx| {
                            this.run_context_menu_choice(window, cx, choice);
                            if this.pending_prompts.is_empty() {
                                this.focus_root(window, cx);
                            }
                            cx.notify();
                        }))
                        .child(label),
                );
            }
        }
        strip = strip
            .child(Self::prompt_button(
                "prompt-approve",
                buttons.primary_label,
                cx,
                buttons.primary_approve,
            ))
            .when_some(buttons.dismiss_label, |this, dismiss_label| {
                this.child(Self::prompt_button(
                    "prompt-dismiss",
                    dismiss_label,
                    cx,
                    false,
                ))
            });
        strip.into_any_element()
    }

    /// Find strip (Orbit `render_find_bar` pattern): a bar under
    /// the toolbar — it pushes the measured content bounds down
    /// like the prompt strip, since a true overlay over the
    /// native CEF child is impossible. Typing searches live
    /// (subscription `Change`), Enter finds next, Close stops.
    fn render_find_bar(&self, cx: &mut Context<Self>) -> impl gpui_kit::IntoElement {
        let theme = cx.theme();
        if !self.find_visible {
            return div().into_any_element();
        }
        let Some(input) = &self.find_input else {
            return div().into_any_element();
        };
        h_flex()
            .items_center()
            .gap_2()
            .px_3()
            .py_2()
            .bg(theme.muted)
            .border_b_1()
            .border_color(theme.border)
            .child(div().text_size(px(12.0)).child("Find"))
            .child(div().w(px(220.0)).child(Input::new(input)))
            .child(Self::toolbar_button(
                "find-next",
                crate::tarn_icon::Icon::ArrowDown,
                "Find next",
                false,
                cx,
                |this, _window, cx| {
                    let text = this
                        .find_input
                        .as_ref()
                        .map_or_else(String::new, |input| input.read(cx).value().to_string());
                    this.run_find(&text, true, true);
                    cx.notify();
                },
            ))
            .child(Self::toolbar_button(
                "find-prev",
                crate::tarn_icon::Icon::ArrowUp,
                "Find previous",
                false,
                cx,
                |this, _window, cx| {
                    let text = this
                        .find_input
                        .as_ref()
                        .map_or_else(String::new, |input| input.read(cx).value().to_string());
                    this.run_find(&text, false, true);
                    cx.notify();
                },
            ))
            .child(
                div()
                    .id("find-close")
                    .flex_shrink_0()
                    .size(px(24.0))
                    .rounded(px(6.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|style| style.bg(theme.sidebar_accent))
                    .on_click(cx.listener(|this, _event, window, cx| {
                        this.close_find(window, cx);
                    }))
                    .child(crate::tarn_icon::icon(
                        crate::tarn_icon::Icon::Close,
                        crate::tarn_icon::ICON,
                        theme.muted_foreground.into(),
                    )),
            )
            .into_any_element()
    }

    /// Toast strips (Orbit `render_toast` pattern), stacked under
    /// the toolbar; each dismisses manually (the spike has no
    /// timer task — labelled shortcut, not hidden behaviour).
    fn render_toasts(&self, cx: &mut Context<Self>) -> impl gpui_kit::IntoElement {
        let theme = cx.theme();
        let mut column = v_flex();
        for (index, text) in self.toasts.iter().enumerate() {
            column = column.child(
                h_flex()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .py_2()
                    .bg(theme.muted)
                    .border_b_1()
                    .border_color(theme.border)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(12.0))
                            .child(text.clone()),
                    )
                    .child(
                        div()
                            .id(format!("toast-dismiss-{index}"))
                            .flex_shrink_0()
                            .size(px(20.0))
                            .rounded(px(6.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|style| style.bg(theme.sidebar_accent))
                            .on_click(cx.listener(|this, _event, _window, cx| {
                                this.dismiss_oldest_toast();
                                cx.notify();
                            }))
                            .child(crate::tarn_icon::icon(
                                crate::tarn_icon::Icon::Close,
                                crate::tarn_icon::ICON,
                                theme.muted_foreground.into(),
                            )),
                    ),
            );
        }
        column.into_any_element()
    }

    /// GPUI settings page: section nav (left), preset row, and the
    /// active section body. Mutations go through the sealed
    /// `SettingsStore` (F3/F4 parity with the egui page).
    fn render_settings_page(&self, cx: &mut Context<Self>) -> impl gpui_kit::IntoElement {
        let theme = cx.theme();
        let foreground = theme.foreground;
        let muted = theme.muted_foreground;
        let current_preset = tessera_browser::core::settings::preset_matching(&self.settings);
        let mut presets = h_flex().items_center().gap_2();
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
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        this.open_settings_section(section);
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
                h_flex().flex_1().min_h_0().gap_4().child(nav).child(
                    div()
                        .flex_1()
                        .min_w_0()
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
                        h_flex()
                            .items_center()
                            .gap_2()
                            .child("Density:")
                            .child(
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
                                    this.settings.performance.memory_saver = match this
                                        .settings
                                        .performance
                                        .memory_saver
                                    {
                                        MemorySaverMode::Relaxed => MemorySaverMode::Balanced,
                                        MemorySaverMode::Balanced => MemorySaverMode::Aggressive,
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
                let mut body = v_flex()
                    .gap_2()
                    .child(
                        div()
                            .text_size(px(16.0))
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .child("Privacy"),
                    );
                for (id, label, on) in [
                    (
                        "privacy-ads",
                        "Block ads and trackers",
                        self.settings.privacy.block_ads_trackers,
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
                                                this.settings.privacy.block_ads_trackers =
                                                    !this.settings.privacy.block_ads_trackers
                                            }
                                            "privacy-cookies" => {
                                                this.settings
                                                    .privacy
                                                    .block_third_party_cookies = !this
                                                    .settings
                                                    .privacy
                                                    .block_third_party_cookies
                                            }
                                            "privacy-https" => {
                                                this.settings.privacy.https_first =
                                                    !this.settings.privacy.https_first
                                            }
                                            _ => {
                                                this.settings.privacy.block_fingerprinting =
                                                    !this.settings.privacy.block_fingerprinting
                                            }
                                        }
                                        this.settings.sanitize();
                                        this.persist_settings();
                                        if let Some(engine) = &this.engine {
                                            engine.set_adblock_enabled(
                                                this.settings.privacy.block_ads_trackers,
                                            );
                                        }
                                        cx.notify();
                                    }))
                                    .child(if on { "On" } else { "Off" }),
                            ),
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
                    .child(self.privacy_dashboard(cx))
                    .child(self.signins_panel(cx))
                    .child(self.settings_reset_button(cx));
                body.into_any_element()
            }
            SettingsSection::Extensions => v_flex()
                .gap_2()
                .child(
                    div()
                        .text_size(px(16.0))
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .child("Extensions"),
                )
                .child(div().child(
                    "Not implemented — Tessera has no extension runtime. The pinned CEF exposes no loading API (G4 §4).",
                ))
                .into_any_element(),
            SettingsSection::Engine => v_flex()
                .gap_2()
                .child(
                    div()
                        .text_size(px(16.0))
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .child("Engine"),
                )
                .child(div().child(format!(
                    "CEF 158.1.1 · DevTools {} · GPU {}",
                    if self
                        .engine
                        .as_ref()
                        .is_some_and(|e| e.devtools_enabled())
                    {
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
                .into_any_element(),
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

    /// New-tab page (M3b): date line, honest search hint, Space
    /// links, engine footer — the egui `newtab_page` twin.
    fn render_newtab_page(&self, cx: &mut Context<Self>) -> impl gpui_kit::IntoElement {
        let theme = cx.theme();
        let fg = theme.foreground;
        let muted = theme.muted_foreground;
        let mut links = h_flex().items_center().gap_2().flex_wrap();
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
                        this.switch_space(index);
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

    /// Engine page (M3b): backend/version/switch state, read-only.
    fn render_engine_page(&self, cx: &mut Context<Self>) -> impl gpui_kit::IntoElement {
        let theme = cx.theme();
        let fg = theme.foreground;
        let muted = theme.muted_foreground;
        let devtools = self.engine.as_ref().is_some_and(|e| e.devtools_enabled());
        v_flex()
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
            .child(div().child("CEF engine 158.1.1 (Chromium 158.0.7)"))
            .child(div().text_size(px(12.0)).text_color(muted).child(format!(
                "DevTools {} · GPU {} · Sandbox bundled layout",
                if devtools {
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
            .into_any_element()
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

    fn render_page_area(&self, cx: &mut Context<Self>) -> impl gpui_kit::IntoElement {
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
            .rounded(px(crate::theme::RADIUS_PANEL))
            .border_1()
            .border_color(theme.border)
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
                                .child(div().text_size(px(12.0)).text_color(muted_fg).child(detail))
                                .into_any_element(),
                        }
                    }),
            )
    }
}

impl BrowserShell {
    /// Runs the CEF shutdown sequence (finding B). Idempotent via
    /// `Option::take`: first caller (should-close hook, quit hook, or
    /// Drop) does the work; later callers find no engine. Marks
    /// shutdown first so engine wake failures during teardown are not
    /// logged as errors (mirrors the egui Runtime drop). Engine
    /// shutdown posts close tasks, destroys the top-level parent
    /// HWND (which drives CEF's `on_before_close`), waits for
    /// browsers to close, then calls `cef::shutdown()` — it must run
    /// while the parent HWND is still alive, hence the hooks in
    /// `create_engine`; Drop is only the fallback.
    fn shutdown_engine(&mut self) {
        self.engine_shutting_down.store(true, Ordering::Release);
        self.save_session_on_exit();
        if let Some(mut engine) = self.engine.take() {
            engine.shutdown();
        }
    }
}

impl Drop for BrowserShell {
    fn drop(&mut self) {
        self.shutdown_engine();
    }
}

impl Render for BrowserShell {
    fn render(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl gpui_kit::IntoElement {
        self.window_scale_factor = window.scale_factor();
        if let Some(notice) = self.storage_notice.take() {
            self.show_toast(notice);
        }
        self.flush_session_if_due();
        // Per-frame engine→session sync (Orbit `render_open` syncs
        // page state during render; egui calls
        // `sync_engine_to_session` every frame). The spike
        // previously synced only on EngineWake, which left
        // Back/Forward disabled after submits in driver sessions
        // (§9.3 item 1) — wake delivery is best-effort, the frame
        // sync is not.
        self.sync_from_engine(window, cx);
        self.note_download_changes();
        self.poll_credential_harvest();
        if let Some(engine) = &mut self.engine {
            for record in engine.take_download_records() {
                if let Some(store) = self.profile.as_mut() {
                    let _ = store.record_download(&record);
                }
            }
        }
        // Lifecycle pass (egui `run_lifecycle_policy` cadence twin):
        // discard idle background tabs past the saver threshold.
        {
            let now = now_ms();
            let threshold = match self.settings.performance.memory_saver {
                tessera_browser::core::settings::MemorySaverMode::Relaxed => 0,
                tessera_browser::core::settings::MemorySaverMode::Balanced => 30 * 60_000,
                tessera_browser::core::settings::MemorySaverMode::Aggressive => 5 * 60_000,
            };
            if threshold > 0 {
                for tab_id in self.lifecycle_candidates(now, threshold) {
                    if let Some(engine) = &mut self.engine {
                        engine.discard_tab(tab_id);
                    }
                    for space in self.session.spaces.iter_mut() {
                        for tab in space.tabs.iter_mut() {
                            if tab.id == tab_id {
                                tab.discarded = true;
                            }
                        }
                    }
                }
            }
        }
        if let Some(bounds) = self.measured_bounds.get() {
            if self.content_bounds != Some(bounds) {
                self.content_bounds = Some(bounds);
                self.reconcile_engine();
            }
        }
        self.detect_page_click(window, cx);

        self.dark_mode = window.appearance() == gpui_kit::WindowAppearance::Dark;
        // gpui-kit Window has no zoom factor; the shell scales via
        // the ui_zoom_factor() helper at render call sites (M7).
        let _ui_zoom = ui_zoom_factor(self.settings.appearance.ui_zoom);
        let (background, foreground) = {
            let theme = cx.theme();
            // Tarn Solid: window ground is the backdrop token; the
            // Space tint lives on the sidebar card only.
            (theme.background, theme.foreground)
        };
        let right_column = v_flex()
            .flex_1()
            .min_w_0()
            // gpui-kit flex presets center items; without an
            // explicit full height + start alignment the page
            // column collapses to its content height (measured
            // 83px in the Task 4 live check) instead of filling
            // the body row, shrinking the CEF pane with it.
            .h_full()
            .justify_start()
            .items_stretch()
            .pt(px(crate::theme::PAGE_INSET))
            .pr(px(crate::theme::PAGE_INSET))
            .pb(px(crate::theme::PAGE_INSET))
            .pl(px(if self.sidebar_visible {
                0.0
            } else {
                crate::theme::PAGE_INSET
            }))
            .when(!self.sidebar_visible, |this| {
                this.child(
                    h_flex()
                        .h(px(32.0))
                        .flex_none()
                        .items_center()
                        .pb(px(4.0))
                        .child(Self::toolbar_button(
                            "toggle-sidebar",
                            crate::tarn_icon::Icon::Sidebar,
                            "Toggle sidebar",
                            false,
                            cx,
                            |this, _window, cx| {
                                this.toggle_sidebar();
                                cx.notify();
                            },
                        )),
                )
            })
            .child(self.render_prompt_strip(cx).into_any_element())
            .child(self.render_find_bar(cx).into_any_element())
            .child(self.render_toasts(cx).into_any_element())
            .child(self.render_page_area(cx).into_any_element());
        let mut body = h_flex().flex_1().min_h_0().w_full().items_stretch();
        if self.sidebar_visible {
            body = body.child(self.render_sidebar(cx).into_any_element());
        }
        body = body.child(right_column);

        div()
            .key_context("BrowserShell")
            .when_some(self.root_focus.clone(), |this, handle| {
                this.track_focus(&handle)
            })
            .on_action(cx.listener(|this, _: &FocusOmnibox, window, cx| {
                this.focus_omnibox(window, cx);
            }))
            .on_action(cx.listener(|this, _: &NewBrowserTab, window, cx| {
                let was_editing = this.omnibox_editing;
                this.new_tab();
                this.sync_omnibox_to_active_tab(window, cx);
                if was_editing {
                    this.leave_omnibox(window, cx);
                }
                this.sync_engine_host_focus();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &CloseBrowserTab, window, cx| {
                if let Some(id) = this.session.active_tab().map(|tab| tab.id) {
                    let was_editing = this.omnibox_editing;
                    this.close_tab_by_id(id);
                    this.sync_omnibox_to_active_tab(window, cx);
                    if was_editing {
                        this.leave_omnibox(window, cx);
                    }
                    this.sync_engine_host_focus();
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ToggleSidebar, _window, cx| {
                this.toggle_sidebar();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &GoBack, window, cx| {
                if this.go_back() {
                    this.sync_omnibox_to_active_tab(window, cx);
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &GoForward, window, cx| {
                if this.go_forward() {
                    this.sync_omnibox_to_active_tab(window, cx);
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ReloadTab, _window, cx| {
                this.reload_active();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ToggleFind, window, cx| {
                this.toggle_find(window, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenSettingsAction, window, cx| {
                this.open_internal_page("tessera://settings", window, cx);
            }))
            .on_action(cx.listener(|this, _: &PrevTab, window, cx| {
                this.session.cycle_tab(false);
                let now = now_ms();
                this.mark_session_dirty(now);
                this.reconcile_engine();
                this.sync_omnibox_to_active_tab(window, cx);
                this.sync_engine_host_focus();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &NextTab, window, cx| {
                this.session.cycle_tab(true);
                let now = now_ms();
                this.mark_session_dirty(now);
                this.reconcile_engine();
                this.sync_omnibox_to_active_tab(window, cx);
                this.sync_engine_host_focus();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ToggleBookmark, _window, cx| {
                this.toggle_bookmark_active();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ZoomIn, _window, cx| {
                this.adjust_zoom(true);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ZoomOut, _window, cx| {
                this.adjust_zoom(false);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ZoomReset, _window, cx| {
                this.reset_zoom();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &PrintPage, _window, cx| {
                this.print_active();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &NewPrivateWindow, window, cx| {
                let was_editing = this.omnibox_editing;
                this.new_private_tab();
                this.sync_omnibox_to_active_tab(window, cx);
                if was_editing {
                    this.leave_omnibox(window, cx);
                }
                this.sync_engine_host_focus();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &CyclePane, window, cx| {
                if this.focus.owner == FocusOwner::Chrome {
                    this.focus.page_clicked();
                    if let Some(engine) = &mut this.engine {
                        engine.restore_page_focus();
                    }
                    this.focus_root(window, cx);
                    this.sync_engine_focus(false);
                } else {
                    this.focus_omnibox(window, cx);
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &CloseFindAction, window, cx| {
                if this.find_visible {
                    this.close_find(window, cx);
                }
            }))
            .flex()
            .flex_col()
            .size_full()
            .bg(crate::theme::window_ground(background))
            .text_color(foreground)
            .child(body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn active_id(shell: &BrowserShell) -> u64 {
        shell
            .session
            .active_tab()
            .expect("starter session has an active tab")
            .id
    }

    #[test]
    fn toggling_sidebar_preserves_active_tab() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        let before = active_id(&shell);
        shell.toggle_sidebar();
        assert_eq!(active_id(&shell), before, "hiding sidebar keeps tab");
        shell.toggle_sidebar();
        assert_eq!(active_id(&shell), before, "showing sidebar keeps tab");
        assert!(shell.sidebar_visible);
    }

    #[test]
    fn activating_tab_by_id_selects_it() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        let space = shell.session.active_space().clone();
        let target = space.tabs[1].id;
        assert_ne!(target, active_id(&shell));
        assert!(shell.activate_tab_by_id(target));
        assert_eq!(active_id(&shell), target);
    }

    #[test]
    fn closing_active_tab_follows_session_semantics() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        let closing = active_id(&shell);
        let count_before = shell.session.active_space().tabs.len();
        shell.close_tab_by_id(closing);
        assert_eq!(
            shell.session.active_space().tabs.len(),
            count_before - 1,
            "tab removed"
        );
        assert_ne!(active_id(&shell), closing, "a sibling tab becomes active");

        // Closing a Space's only tab replaces it with a fresh New Tab.
        let mut solo = BrowserShell::new_for_test(Session::starter());
        solo.switch_space(2);
        let only = active_id(&solo);
        solo.close_tab_by_id(only);
        assert_eq!(solo.session.active_space().tabs.len(), 1);
        assert_eq!(
            solo.session.active_url(),
            tessera_browser::core::NEWTAB_URL,
            "only-tab close yields a fresh New Tab"
        );
        assert_ne!(active_id(&solo), only, "replacement gets a fresh id");
    }

    #[test]
    fn new_and_close_tabs_exit_omnibox_edit_mode() {
        // State-level half of the sync postcondition: new/close must
        // leave edit mode so the pill re-derives from the session
        // instead of showing the previous tab's URL. The value sync
        // itself needs a Window and is covered by handler code paths.
        let mut shell = BrowserShell::new_for_test(Session::starter());
        shell.omnibox_editing = true;
        shell.new_tab();
        assert!(!shell.omnibox_editing, "new tab exits omnibox edit mode");
        assert_eq!(
            shell.session.active_url(),
            tessera_browser::core::NEWTAB_URL,
            "pill source is the new tab"
        );

        shell.omnibox_editing = true;
        let active = active_id(&shell);
        shell.close_tab_by_id(active);
        assert!(!shell.omnibox_editing, "close tab exits omnibox edit mode");
    }

    #[test]
    fn omnibox_submit_parses_and_navigates_active_tab() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        assert!(shell.submit_omnibox_text("example.com"));
        assert_eq!(shell.session.active_url(), "https://example.com");

        let url_before = shell.session.active_url().to_owned();
        assert!(!shell.submit_omnibox_text("  "), "blank submit is a no-op");
        assert_eq!(shell.session.active_url(), url_before);
    }

    #[test]
    fn switching_space_selects_that_space() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        shell.switch_space(1);
        assert_eq!(shell.session.active_space().name, "Research");
        assert_eq!(
            shell.session.active_space().active_tab,
            0,
            "space keeps its own remembered active tab"
        );
    }

    #[test]
    fn pane_inputs_use_physical_pixels_for_web_tabs_only() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        shell.submit_omnibox_text("example.com");
        let id = active_id(&shell);
        shell.content_bounds = Some(Bounds {
            origin: gpui_kit::Point {
                x: px(10.0),
                y: px(20.0),
            },
            size: gpui_kit::Size {
                width: px(100.0),
                height: px(200.0),
            },
        });
        shell.window_scale_factor = 1.5;
        let (valid, active, panes) = shell.reconcile_inputs();
        assert_eq!(valid.len(), shell.session.total_tabs());
        assert_eq!(active, Some((id, "https://example.com".to_owned())));
        assert_eq!(panes, vec![(id, (15, 30, 150, 300), true)]);

        // Internal pages render a GPUI placeholder, never a CEF pane.
        shell.submit_omnibox_text("tessera://settings");
        let (_, _, panes) = shell.reconcile_inputs();
        assert!(panes.is_empty(), "internal page has no pane: {panes:?}");
    }

    #[test]
    fn focusing_omnibox_marks_chrome_ownership() {
        let mut focus = FocusTransfer::new();
        focus.submitted();
        assert_eq!(focus.owner(), FocusOwner::Page);
        focus.omnibox_focused();
        assert_eq!(focus.owner(), FocusOwner::Chrome);
    }

    #[test]
    fn submitting_marks_page_ownership() {
        let mut focus = FocusTransfer::new();
        focus.omnibox_focused();
        focus.submitted();
        assert_eq!(focus.owner(), FocusOwner::Page);
    }

    #[test]
    fn dialog_from_page_restores_page_on_dismiss() {
        let mut focus = FocusTransfer::new();
        focus.submitted();
        focus.dialog_opened();
        assert_eq!(focus.owner(), FocusOwner::Chrome);
        assert!(focus.dialog_dismissed(), "prior Page owner is restored");
        assert_eq!(focus.owner(), FocusOwner::Page);
    }

    #[test]
    fn dialog_from_chrome_stays_chrome_on_dismiss() {
        let mut focus = FocusTransfer::new();
        focus.omnibox_focused();
        focus.dialog_opened();
        assert_eq!(focus.owner(), FocusOwner::Chrome);
        assert!(!focus.dialog_dismissed(), "no page restore from Chrome");
        assert_eq!(focus.owner(), FocusOwner::Chrome);
    }

    #[test]
    fn blur_without_dialog_does_not_change_owner() {
        let mut focus = FocusTransfer::new();
        focus.submitted();
        focus.on_blur();
        assert_eq!(focus.owner(), FocusOwner::Page);

        focus.omnibox_focused();
        focus.on_blur();
        assert_eq!(focus.owner(), FocusOwner::Chrome);
    }

    #[test]
    fn context_menu_dismiss_button_cancels_instead_of_command_zero() {
        // Regression (fix round 1, finding C): the context-menu strip's
        // only button was labelled "Dismiss" but passed approve=true,
        // which answer_front_prompt maps to Some(0) — an affirmative
        // menu command. Dismiss must cancel (false → None).
        let buttons = prompt_buttons(&PendingPrompt::ContextMenu(ContextMenuEvent {
            request_id: 1,
            tab_id: 2,
            x: 0,
            y: 0,
            link_url: "https://example.com/".to_owned(),
            unfiltered_link_url: String::new(),
            source_url: String::new(),
            page_url: "https://example.com/".to_owned(),
            selection_text: String::new(),
            is_editable: false,
            can_undo: false,
            can_redo: false,
            can_cut: false,
            can_copy: false,
            can_paste: false,
            can_delete: false,
            can_select_all: false,
        }));
        assert_eq!(buttons.primary_label, "Dismiss");
        assert!(
            !buttons.primary_approve,
            "menu Dismiss must answer false (cancel), never command 0"
        );
        assert_eq!(buttons.dismiss_label, None, "menu has a single button");

        // Affirmative prompts keep approve=true on their primary button.
        let js = prompt_buttons(&PendingPrompt::Js(JsDialogEvent {
            request_id: 3,
            tab_id: 2,
            kind: JsDialogKind::Confirm,
            message: "sure?".to_owned(),
            default_text: String::new(),
            origin: "https://example.com".to_owned(),
        }));
        assert!(js.primary_approve, "confirm OK stays affirmative");
        assert_eq!(js.dismiss_label, Some("Cancel"));
    }

    #[test]
    fn new_private_tab_creates_private_active_tab() {
        // Regression (fix round 1, finding D): NewPrivateTab must
        // never silently downgrade to a normal tab.
        let mut shell = BrowserShell::new_for_test(Session::starter());
        shell.omnibox_editing = true;
        let id = shell.new_private_tab();
        let active = shell
            .session
            .active_tab()
            .expect("private tab becomes active");
        assert_eq!(active.id, id);
        assert!(active.private, "new private tab is marked private");
        assert!(!shell.omnibox_editing, "new private tab exits edit mode");
    }

    #[test]
    fn blank_enter_leaves_edit_mode_without_navigating() {
        // Regression (GPUI spike final review, Important 2): a blank
        // Enter used to unmount the focused Input (editing=false)
        // without restoring root focus, stranding GPUI keybindings.
        // The enter path must leave edit mode on BOTH outcomes so the
        // handler can land focus on the root handle.
        let mut shell = BrowserShell::new_for_test(Session::starter());
        shell.omnibox_editing = true;
        let url_before = shell.session.active_url().to_owned();
        assert!(!shell.enter_omnibox("   "), "blank submit is a no-op");
        assert_eq!(shell.session.active_url(), url_before);
        assert!(
            !shell.omnibox_editing,
            "failed enter still leaves edit mode (handler restores root focus)"
        );

        shell.omnibox_editing = true;
        assert!(shell.enter_omnibox("example.com"));
        assert_eq!(shell.session.active_url(), "https://example.com");
        assert!(!shell.omnibox_editing, "successful enter leaves edit mode");
    }

    #[test]
    fn prompt_buttons_cover_js_and_consent_kinds() {
        let js = |kind| {
            prompt_buttons(&PendingPrompt::Js(JsDialogEvent {
                request_id: 1,
                tab_id: 2,
                kind,
                message: "m".to_owned(),
                default_text: "d".to_owned(),
                origin: "https://example.com".to_owned(),
            }))
        };
        let alert = js(JsDialogKind::Alert);
        assert_eq!(alert.primary_label, "OK");
        assert!(alert.primary_approve);
        assert_eq!(alert.dismiss_label, Some("Dismiss"));

        let prompt = js(JsDialogKind::Prompt);
        assert_eq!(prompt.primary_label, "OK");
        assert!(prompt.primary_approve);
        assert_eq!(prompt.dismiss_label, Some("Cancel"));

        let unload = js(JsDialogKind::BeforeUnload { is_reload: false });
        assert_eq!(unload.primary_label, "Leave");
        assert!(unload.primary_approve);
        assert_eq!(unload.dismiss_label, Some("Cancel"));

        let permission = prompt_buttons(&PendingPrompt::Permission(PermissionPromptEvent {
            request_id: 1,
            tab_id: 2,
            origin: "https://example.com".to_owned(),
            permissions: 4096,
            media: true,
        }));
        assert_eq!(permission.primary_label, "Allow");
        assert!(permission.primary_approve);
        assert_eq!(permission.dismiss_label, Some("Block"));

        let protocol = prompt_buttons(&PendingPrompt::Protocol(ProtocolConsentEvent {
            tab_id: 2,
            url: "app://open".to_owned(),
            scheme: "app".to_owned(),
            app_label: "App".to_owned(),
        }));
        assert_eq!(protocol.primary_label, "Open");
        assert!(protocol.primary_approve);
        assert_eq!(protocol.dismiss_label, Some("Block"));
    }

    #[test]
    fn activating_unknown_tab_returns_false() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        let before = active_id(&shell);
        assert!(!shell.activate_tab_by_id(u64::MAX));
        assert_eq!(
            active_id(&shell),
            before,
            "unknown id leaves the active tab"
        );
    }

    #[test]
    fn nested_dialog_open_keeps_first_prior_owner() {
        let mut focus = FocusTransfer::new();
        focus.submitted();
        focus.dialog_opened();
        focus.dialog_opened();
        assert!(focus.dialog_dismissed(), "first prior owner wins");
        assert_eq!(focus.owner(), FocusOwner::Page);
    }

    #[test]
    fn sidebar_sections_split_pinned_from_today_without_reordering() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        let space = shell.session.active_space_mut().clone();
        let (pinned_before, _today_before) = sidebar_sections(&space);
        assert_eq!(
            pinned_before.len(),
            space.tabs.iter().filter(|t| t.pinned).count()
        );

        // Pinning moves exactly that tab into Pinned; every other
        // tab stays in Today in stored order.
        let target = space.tabs[1].id;
        shell.session.toggle_pinned(target);
        let space = shell.session.active_space().clone();
        let (pinned, today) = sidebar_sections(&space);
        assert_eq!(pinned, vec![target], "pinned section holds the pin");
        assert!(!today.contains(&target), "pinned tab leaves the Today list");
        let expected_today: Vec<u64> = space
            .tabs
            .iter()
            .filter(|tab| !tab.pinned)
            .map(|tab| tab.id)
            .collect();
        assert_eq!(today, expected_today, "Today keeps stored order");
    }

    #[test]
    fn space_backdrops_differ_per_space_and_mode() {
        use tessera_browser::core::SpaceColor;
        // Glass mode is where per-Space tints exist; opaque mode is
        // intentionally neutral (#131313 for every Space).
        crate::theme::set_glass_active(true);
        let amber_dark = crate::theme::space_backdrop(SpaceColor::Amber, true);
        let teal_dark = crate::theme::space_backdrop(SpaceColor::Teal, true);
        let violet_dark = crate::theme::space_backdrop(SpaceColor::Violet, true);
        assert_ne!(amber_dark, teal_dark, "Amber and Teal tints differ");
        assert_ne!(teal_dark, violet_dark, "Teal and Violet tints differ");
        assert_ne!(
            amber_dark,
            crate::theme::space_backdrop(SpaceColor::Amber, false),
            "light wash differs from dark wash"
        );
        crate::theme::set_glass_active(false);
        assert_eq!(
            crate::theme::space_backdrop(SpaceColor::Amber, true),
            crate::theme::space_backdrop(SpaceColor::Teal, true),
            "opaque mode stays neutral per the measured Zen palette"
        );
        assert_ne!(
            crate::theme::space_dot(SpaceColor::Amber),
            crate::theme::space_dot(SpaceColor::Teal),
            "space dots differ"
        );
    }

    #[test]
    fn download_percent_and_label_edge_cases() {
        assert_eq!(download_percent(50, 200), Some(25));
        assert_eq!(download_percent(0, 200), Some(0));
        assert_eq!(
            download_percent(5, 0),
            None,
            "unknown total is indeterminate"
        );
        assert_eq!(download_percent(5, -1), None);
        assert_eq!(download_percent(-1, 100), None);
        assert_eq!(
            download_label(r"C:\Users\Me\Downloads\report.pdf", ""),
            "report.pdf"
        );
        assert_eq!(
            download_label("", "https://example.com/files/a.zip?x=1"),
            "a.zip?x=1",
            "URL fallback keeps the final segment"
        );
        assert_eq!(download_label("", ""), "Download");
    }

    #[test]
    fn toasts_cap_and_dismiss_oldest_first() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        for i in 0..(MAX_TOASTS as u32 + 2) {
            shell.show_toast(format!("toast {i}"));
        }
        assert_eq!(shell.toasts.len(), MAX_TOASTS, "queue is capped");
        assert_eq!(
            shell.toasts.front().map(String::as_str),
            Some("toast 2"),
            "oldest drop off the front"
        );
        shell.dismiss_oldest_toast();
        assert_eq!(shell.toasts.front().map(String::as_str), Some("toast 3"));
    }

    #[test]
    fn omnibox_suggestions_match_open_tabs_but_not_on_private() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        shell.suggestion_visits = vec![Visit {
            url: "https://visit.example/rust-book".to_owned(),
            title: "Rust Book".to_owned(),
            visited_at_ms: 1,
        }];
        let out = shell.current_suggestions("rust-book");
        assert_eq!(out.len(), 1, "visit match surfaces: {out:?}");
        assert_eq!(out[0].kind, "history");

        // Private active tab: no suggestions at all (F21 rule).
        shell.new_private_tab();
        assert!(
            shell.current_suggestions("rust-book").is_empty(),
            "private queries never touch stored history"
        );
        assert!(shell.current_suggestions("  ").is_empty());
    }

    #[test]
    fn find_bar_starts_hidden() {
        let shell = BrowserShell::new_for_test(Session::starter());
        assert!(!shell.find_visible, "find bar is closed at startup");
    }

    #[test]
    fn save_debounce_fires_after_500ms_of_quiet() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        assert!(!shell.save_due(1_000));
        shell.mark_session_dirty(1_000);
        assert!(!shell.save_due(1_400), "inside the debounce window");
        assert!(shell.save_due(1_500), "500ms of quiet = due");
    }

    #[test]
    fn repeated_edits_extend_the_debounce_window() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        shell.mark_session_dirty(1_000);
        shell.mark_session_dirty(1_400);
        assert!(!shell.save_due(1_800), "second edit pushed the deadline");
        assert!(shell.save_due(1_900));
    }

    #[test]
    fn private_tab_events_do_not_dirty_the_saved_session() {
        // serialize_session excludes private tabs, so creating or
        // closing one must not trigger a pointless (and noisy) save.
        let mut shell = BrowserShell::new_for_test(Session::starter());
        shell.new_private_tab();
        assert!(!shell.save_due(10_000), "private tabs are never persisted");
    }

    #[test]
    fn command_rows_rank_tabs_before_bookmarks_and_history() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        shell.suggestion_bookmarks = vec![Bookmark {
            url: "https://rust-book.example/guide".to_owned(),
            title: "Rust Guide".to_owned(),
            created_at_ms: 1,
            folder_id: None,
        }];
        shell.suggestion_visits = vec![Visit {
            url: "https://visit.example/rust-book".to_owned(),
            title: "Rust Book".to_owned(),
            visited_at_ms: 2,
        }];
        // An open tab matching the query must outrank store hits.
        let tab_id = shell.new_tab();
        let _ = tab_id;
        assert!(shell.submit_omnibox_text("https://rust-book.example/open"));
        let rows = shell.command_rows("rust-book");
        assert!(!rows.is_empty(), "rows produced: {rows:?}");
        assert_eq!(
            rows[0].kind,
            CommandKind::SwitchTab,
            "open tabs rank first (Zen Switch to Tab)"
        );
        assert!(
            rows.iter().any(|r| r.kind == CommandKind::Bookmark),
            "bookmark rows present"
        );
        assert!(
            rows.iter().any(|r| r.kind == CommandKind::History),
            "history rows present"
        );
    }

    #[test]
    fn command_rows_suppress_history_on_private_tabs() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        shell.suggestion_visits = vec![Visit {
            url: "https://visit.example/rust-book".to_owned(),
            title: "Rust Book".to_owned(),
            visited_at_ms: 1,
        }];
        shell.new_private_tab();
        let rows = shell.command_rows("rust-book");
        assert!(
            rows.iter()
                .all(|r| r.kind != CommandKind::History && r.kind != CommandKind::Bookmark),
            "private queries never touch stored data: {rows:?}"
        );
    }

    #[test]
    fn zoom_steps_and_resets_on_web_tabs_only() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        // Starter active tab is internal (tessera://newtab): no-op.
        assert!(!shell.adjust_zoom(true));
        assert!(shell.submit_omnibox_text("https://example.com"));
        assert!(shell.adjust_zoom(true));
        let level = shell.session.active_tab().expect("tab").zoom_level;
        assert_eq!(
            tessera_browser::core::zoom_percent_for_level(level),
            110.0,
            "first step up from 100% is 110%"
        );
        assert!(shell.reset_zoom());
        assert_eq!(shell.session.active_tab().expect("tab").zoom_level, 0.0);
    }

    #[test]
    fn toggle_bookmark_refuses_internal_and_private() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        // Internal tab: silent no-op.
        assert_eq!(shell.toggle_bookmark_active(), BookmarkToggle::Skipped);
        shell.new_private_tab();
        assert!(shell.submit_omnibox_text("https://example.com"));
        assert_eq!(
            shell.toggle_bookmark_active(),
            BookmarkToggle::PrivateRefused
        );
    }

    #[test]
    fn settings_section_defaults_to_appearance_and_switches() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        assert_eq!(shell.settings_section, SettingsSection::Appearance);
        assert!(shell.open_settings_section(SettingsSection::Privacy));
        assert_eq!(shell.settings_section, SettingsSection::Privacy);
    }

    #[test]
    fn toggle_reduce_motion_flips_and_marks_dirty() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        assert!(!shell.settings.appearance.reduce_motion);
        shell.toggle_reduce_motion();
        assert!(shell.settings.appearance.reduce_motion);
        assert!(shell.save_due(now_ms() + 500));
    }

    #[test]
    fn ui_zoom_snaps_to_steps() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        shell.set_ui_zoom(1.13);
        assert_eq!(shell.settings.appearance.ui_zoom, 1.1);
        shell.set_ui_zoom(0.05);
        assert_eq!(shell.settings.appearance.ui_zoom, 0.8);
    }

    #[test]
    fn preset_applies_and_sanitizes() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        shell.apply_preset(tessera_browser::core::settings::Preset::Simple);
        assert_eq!(
            shell.settings.appearance.density,
            tessera_browser::core::settings::Density::Compact
        );
        // Mandatory safeguard always forced on by sanitize.
        assert!(shell.settings.performance.protect_activity);
    }

    #[test]
    fn reset_section_restores_only_that_section() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        shell.toggle_reduce_motion();
        shell.settings.privacy.https_first = false;
        shell.reset_settings_section(SettingsSection::Appearance);
        assert!(!shell.settings.appearance.reduce_motion);
        assert!(!shell.settings.privacy.https_first, "privacy untouched");
    }

    #[test]
    fn settings_search_finds_features() {
        let shell = BrowserShell::new_for_test(Session::starter());
        let hits = shell.search_settings("cookies");
        assert!(
            hits.contains(&"block_third_party_cookies"),
            "search finds the cookie feature: {hits:?}"
        );
        assert!(shell.search_settings("").is_empty());
    }

    #[test]
    fn history_query_filters_and_empty_query_lists_recent() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        shell.history_cache = vec![
            Visit {
                url: "https://rust-lang.org".to_owned(),
                title: "Rust".to_owned(),
                visited_at_ms: 2,
            },
            Visit {
                url: "https://example.com".to_owned(),
                title: "Example".to_owned(),
                visited_at_ms: 1,
            },
        ];
        assert_eq!(shell.filtered_history("").len(), 2);
        let hits = shell.filtered_history("rust");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].url, "https://rust-lang.org");
    }

    #[test]
    fn bookmark_rows_group_by_folder() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        shell.bookmark_cache = vec![
            Bookmark {
                url: "https://a.example".to_owned(),
                title: "A".to_owned(),
                created_at_ms: 1,
                folder_id: Some(7),
            },
            Bookmark {
                url: "https://b.example".to_owned(),
                title: "B".to_owned(),
                created_at_ms: 2,
                folder_id: None,
            },
        ];
        shell.folder_cache = vec![tessera_browser::core::storage::BookmarkFolder {
            id: 7,
            name: "Work".to_owned(),
        }];
        let groups = shell.bookmark_groups("");
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].0, "Work");
        assert_eq!(groups[0].1.len(), 1);
        assert_eq!(shell.bookmark_groups("zzz").len(), 0);
    }

    fn js_event(request_id: u64, tab_id: u64) -> JsDialogEvent {
        JsDialogEvent {
            request_id,
            tab_id,
            kind: JsDialogKind::Alert,
            message: "hi".to_owned(),
            origin: "https://example.com".to_owned(),
            default_text: String::new(),
        }
    }

    #[test]
    fn background_prompt_stays_queued_behind_active_tab() {
        // Egui parity: only the active tab's prompt is presented;
        // a background tab's prompt must not steal focus or hide
        // the active tab's dialog behind it in the FIFO.
        let mut shell = BrowserShell::new_for_test(Session::starter());
        let active = active_id(&shell);
        let other = shell
            .session
            .active_space()
            .tabs
            .iter()
            .find(|t| t.id != active)
            .expect("second tab")
            .id;
        shell.queue_prompt(PendingPrompt::Js(js_event(9, other)));
        assert!(
            shell.visible_prompt().is_none(),
            "background prompt is not presented"
        );
        shell.queue_prompt(PendingPrompt::Js(js_event(10, active)));
        let shown = shell
            .visible_prompt()
            .expect("active tab prompt is presented");
        assert!(matches!(shown, PendingPrompt::Js(e) if e.request_id == 10));
    }

    #[test]
    fn prompt_text_entry_overrides_default_on_approve() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        let active = active_id(&shell);
        let mut ev = js_event(11, active);
        ev.kind = JsDialogKind::Prompt;
        ev.default_text = "typed-default".to_owned();
        shell.queue_prompt(PendingPrompt::Js(ev));
        shell.prompt_text = Some("user-typed".to_owned());
        let input = shell.prompt_answer_input(true);
        assert_eq!(input.as_deref(), Some("user-typed"));
        // Blank/cancelled answers never send user text.
        assert_eq!(shell.prompt_answer_input(false), None);
    }

    #[test]
    fn context_menu_command_map_matches_egui() {
        // Editable edit commands + selection copy (egui ids).
        let rows = context_menu_rows(true, true, false, true, false);
        assert!(rows.contains(&ContextMenuChoice::Command(110)), "Undo");
        assert!(
            rows.contains(&ContextMenuChoice::Command(117)),
            "Select all"
        );
        assert!(rows.contains(&ContextMenuChoice::FillSaved));
        assert!(rows.contains(&ContextMenuChoice::GenerateFill));
        assert!(rows.contains(&ContextMenuChoice::SaveSignIn));
        // Non-editable selection: only Copy (113).
        let sel = context_menu_rows(false, false, true, false, false);
        assert!(sel.contains(&ContextMenuChoice::Command(113)));
        assert!(!sel.contains(&ContextMenuChoice::Command(110)));
        // Page rows always present; link/image rows conditional.
        let plain = context_menu_rows(false, false, false, false, false);
        assert!(plain.contains(&ContextMenuChoice::Back));
        assert!(!plain.contains(&ContextMenuChoice::OpenLink));
    }

    #[test]
    fn split_pane_specs_cover_all_leaves_in_order() {
        use tessera_browser::core::SplitTree;
        let mut shell = BrowserShell::new_for_test(Session::starter());
        // Web URLs so both leaves produce CEF panes (internal tabs
        // are filtered out of split specs by design).
        for space in shell.session.spaces.iter_mut() {
            for tab in space.tabs.iter_mut() {
                tab.url = "https://example.com".to_owned();
            }
        }
        let a = active_id(&shell);
        let b = shell
            .session
            .active_space()
            .tabs
            .iter()
            .find(|t| t.id != a)
            .expect("second tab")
            .id;
        shell.content_bounds = Some(gpui_kit::Bounds {
            origin: gpui_kit::point(gpui_kit::px(0.0), gpui_kit::px(0.0)),
            size: gpui_kit::size(gpui_kit::px(1000.0), gpui_kit::px(600.0)),
        });
        shell.session.split = Some(SplitTree::Node {
            vertical: false,
            ratio: 0.5,
            children: vec![SplitTree::Leaf(a), SplitTree::Leaf(b)],
        });
        let panes = shell.split_pane_specs();
        assert_eq!(panes.len(), 2, "both leaves get panes: {panes:?}");
        assert_eq!(panes[0].0, a);
        assert_eq!(panes[1].0, b);
        // Right pane starts where the left ends (half of 1000px).
        assert_eq!(panes[1].1 .0, 500);
        // Exactly one focused pane.
        assert_eq!(panes.iter().filter(|p| p.2).count(), 1);
    }

    #[test]
    fn toggle_split_adds_and_removes_leaf() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        let a = active_id(&shell);
        let b = shell
            .session
            .active_space()
            .tabs
            .iter()
            .find(|t| t.id != a)
            .expect("second tab")
            .id;
        assert!(shell.toggle_split_for_tab(b));
        assert!(
            shell.session.split.as_ref().is_some_and(|t| t.contains(b)),
            "split created with b"
        );
        assert!(shell.toggle_split_for_tab(b));
        assert!(
            shell.session.split.as_ref().is_none_or(|t| !t.contains(b)),
            "second toggle removes b from the split"
        );
    }

    #[test]
    fn lifecycle_discards_idle_background_tabs_only() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        let active = active_id(&shell);
        for tab in shell.session.active_space_mut().tabs.iter_mut() {
            tab.last_active_ms = 0;
        }
        // Background idle tab older than the threshold discards.
        let now = 100_000_000_i64;
        let bg = shell
            .session
            .active_space()
            .tabs
            .iter()
            .find(|t| t.id != active)
            .expect("bg tab")
            .id;
        // last_active 0 = unknown -> left alone (egui rule).
        assert_eq!(shell.lifecycle_candidates(now, 60_000), Vec::<u64>::new());
        for space in shell.session.spaces.iter_mut() {
            for tab in space.tabs.iter_mut() {
                if tab.id == bg {
                    tab.last_active_ms = now - 120_000;
                }
            }
        }
        assert_eq!(
            shell.lifecycle_candidates(now, 60_000),
            vec![bg],
            "only the idle background tab is a candidate"
        );
    }

    #[test]
    fn fill_script_escapes_and_targets_password_field() {
        let s = fill_script(Some("user\"x"), "p@ss\nword");
        assert!(
            s.contains("input[type=password]"),
            "targets the password field"
        );
        assert!(s.contains("\\\""), "quotes are JSON-escaped, never raw");
        assert!(!s.contains("p@ss\nword"), "raw newline never interpolated");
    }

    #[test]
    fn harvest_parse_rejects_blank_passwords() {
        assert!(parse_harvest(r#"{"u":"a","p":""}"#).is_none());
        assert!(parse_harvest("not json").is_none());
        assert_eq!(
            parse_harvest(r#"{"u":"a@b.c","p":"secret"}"#),
            Some(("a@b.c".to_owned(), "secret".to_owned()))
        );
    }

    #[test]
    fn credential_fill_refuses_private_and_internal() {
        // Pure gate shared by fill/generate/save (egui parity).
        assert_eq!(
            credential_gate(true, "https://example.com"),
            CredentialGate::PrivateRefused
        );
        assert_eq!(
            credential_gate(false, "tessera://settings"),
            CredentialGate::NotWebPage
        );
        assert_eq!(
            credential_gate(false, "https://example.com"),
            CredentialGate::Allowed
        );
        // Internal pages are never origins.
        assert!(tessera_browser::core::vault::origin_of("tessera://settings").is_none());
    }

    #[test]
    fn permissions_revoke_rows_filter_by_host() {
        let rows = vec![
            tessera_browser::core::storage::PermissionRow {
                host: "example.com".to_owned(),
                kind: 1,
                granted_mask: 1,
                denied_mask: 0,
                updated_at_ms: 1,
                expires_at_ms: 0,
            },
            tessera_browser::core::storage::PermissionRow {
                host: "other.example".to_owned(),
                kind: 2,
                granted_mask: 0,
                denied_mask: 1,
                updated_at_ms: 2,
                expires_at_ms: 0,
            },
        ];
        assert_eq!(permission_rows_for(&rows, "example.com").len(), 1);
        assert_eq!(permission_rows_for(&rows, "").len(), 2);
    }

    #[test]
    fn density_scale_tightens_rows_and_toolbar() {
        let cozy = density_metrics(Density::Comfortable);
        let compact = density_metrics(Density::Compact);
        assert!(compact.tab_row < cozy.tab_row, "compact rows are tighter");
        assert_eq!(cozy.toolbar, 0.0, "Zen single-chrome: no top strip");
        assert_eq!(compact.toolbar, 0.0, "Zen single-chrome: no top strip");
        assert!(compact.sidebar_title < cozy.sidebar_title);
    }

    #[test]
    fn ui_zoom_factor_clamps_to_supported_range() {
        assert_eq!(ui_zoom_factor(0.1), 0.8);
        assert_eq!(ui_zoom_factor(1.25), 1.25);
        assert_eq!(ui_zoom_factor(9.0), 2.0);
        assert_eq!(ui_zoom_factor(f32::NAN), 1.0);
    }

    #[test]
    fn shell_strings_resolve_language_with_fallback() {
        let en = shell_strings_for("en");
        let de = shell_strings_for("de");
        assert_eq!(en.t("history.title"), "History");
        assert_eq!(de.t("history.title"), "Verlauf");
        // Unknown keys fall back to the key itself (documented).
        assert_eq!(de.t("no.such.key"), "no.such.key");
    }

    #[test]
    fn navigate_marks_save_dirty() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        assert!(shell.submit_omnibox_text("https://example.com"));
        // now_ms() is real time; the nav marked at real-now, so the
        // 500ms-past-mark check is relative to wall clock, not 1500.
        let t = now_ms();
        assert!(!shell.save_due(t), "not due immediately after nav");
        assert!(shell.save_due(t + 500), "due 500ms after the nav mark");
    }
}
