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

mod dialogs;
mod ext_popup;
mod find;
mod pages;
mod sidebar;
mod toasts;
mod toolbar;
mod welcome;

use std::cell::Cell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use gpui_kit::actions;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::theme::ActiveTheme;
use gpui_kit::component::{h_flex, v_flex, Sizable};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, AnyWindowHandle, AppContext, Bounds, Context, Entity, FocusHandle, InteractiveElement,
    IntoElement, KeyBinding, MouseButton, ParentElement, Pixels, Render,
    StatefulInteractiveElement, Styled, Subscription, Window, WindowControlArea,
};
use tessera_browser::core::settings::{snap_ui_zoom, Density, Preset, Settings, SettingsStore};
use tessera_browser::core::storage::{Bookmark, ProfileStore, Visit};
use tessera_browser::core::{
    omnibox_suggestions, parse_omnibox, protocol, restore_session_policy, serialize_session,
    shell_url_for_target, Session, Tab,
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
        /// Reopen the most recently closed tab (Ctrl+Shift+T).
        ReopenClosedTab,
        /// Copy the active tab's cleaned URL (Ctrl+Shift+C).
        CopyCleanUrl,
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
    /// Step 5 slice 7: discoverability row enabling a disabled
    /// registry feature. Payload is the feature id, which doubles
    /// as the suggestion `insert` (and thus the GPUI element id).
    EnableFeature(&'static str),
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

/// Where an Escape press goes, in priority order: dismiss the
/// extension popup, the topmost centered search overlay, abandon
/// welcome, then close the find bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EscapeRoute {
    DismissExtPopup,
    DismissOmnibox,
    AbandonWelcome,
    CloseFind,
    Noop,
}

fn escape_route(
    ext_popup_open: bool,
    welcome_open: bool,
    omnibox_editing: bool,
    find_visible: bool,
) -> EscapeRoute {
    if ext_popup_open {
        EscapeRoute::DismissExtPopup
    } else if omnibox_editing {
        EscapeRoute::DismissOmnibox
    } else if welcome_open {
        EscapeRoute::AbandonWelcome
    } else if find_visible {
        EscapeRoute::CloseFind
    } else {
        EscapeRoute::Noop
    }
}

/// Editable omnibox seed for a tab URL. Internal `tessera://` pages
/// never put their raw URL into the search field, so clicking the
/// search pill starts clean; real web URLs seed ready to replace.
fn omnibox_seed_text(url: &str) -> String {
    if Engine::is_internal(url) {
        String::new()
    } else {
        url.to_owned()
    }
}

/// Glyph for one ranked omnibox suggestion row.
fn suggestion_glyph(kind: &str) -> crate::tarn_icon::Icon {
    match kind {
        "tab" => crate::tarn_icon::Icon::ArrowUpRight,
        "bookmark" => crate::tarn_icon::Icon::Bookmark,
        "history" => crate::tarn_icon::Icon::History,
        "enable" => crate::tarn_icon::Icon::Gear,
        _ => crate::tarn_icon::Icon::Search,
    }
}

/// Trailing metadata for one suggestion row: open tabs advertise
/// "Switch to Tab" (Zen), stored URLs show their host, and feature
/// discovery rows show the enable action.
fn suggestion_trailing(kind: &str, insert: &str) -> String {
    match kind {
        "tab" => "Switch to Tab".to_owned(),
        "bookmark" | "history" => {
            let host = tessera_browser::core::host_of(insert);
            if host.is_empty() {
                insert.to_owned()
            } else {
                host
            }
        }
        "enable" => "Enable feature".to_owned(),
        _ => insert.to_owned(),
    }
}

fn suggestion_title<'a>(title: &'a str, insert: &'a str) -> &'a str {
    if title.trim().is_empty() {
        insert
    } else {
        title
    }
}

/// Settings page sections (GPUI twin of the egui settings page).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SettingsSection {
    Appearance,
    Performance,
    Privacy,
    Features,
    Spaces,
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
            Self::Features | Self::Spaces | Self::Extensions | Self::Engine | Self::About => "",
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Appearance => "Appearance",
            Self::Performance => "Performance",
            Self::Privacy => "Privacy",
            Self::Features => "Features",
            Self::Spaces => "Spaces",
            Self::Extensions => "Extensions",
            Self::Engine => "Engine",
            Self::About => "About",
        }
    }
}

/// Step 5 slice 6: which Space editor (if any) is open in
/// Settings → Spaces. Pure state; the Input entity is a thin view.
/// Keyed by stable Space id (F1), never by row index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SpaceEditor {
    None,
    Create,
    Rename(u64),
    DeleteConfirm(u64),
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
    MoveTabToArea(usize),
    OpenLinkInArea(usize),
    DuplicateTab,
    CloseOtherTabs,
    ForgetSite,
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
            Self::MoveTabToArea(_) => "Move tab to workspace",
            Self::OpenLinkInArea(_) => "Open link in workspace",
            Self::DuplicateTab => "Duplicate Tab",
            Self::CloseOtherTabs => "Close Other Tabs",
            Self::ForgetSite => "Forget this site",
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
        ContextMenuChoice::DuplicateTab,
        ContextMenuChoice::CloseOtherTabs,
        ContextMenuChoice::ForgetSite,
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

/// Display name of an area for filing rows ("Default tabs" or the
/// named Space's current name).
fn area_display_name(session: &Session, area: usize) -> String {
    if area == 0 {
        "Default tabs".to_owned()
    } else {
        session
            .spaces
            .get(area - 1)
            .map_or_else(|| "Workspace".to_owned(), |space| space.name.clone())
    }
}

/// Filing rows appended to the page context menu (Slice B4): move
/// this tab into each other area, open the link in each area. Move
/// rows vanish for private tabs and for a sole tab (core would
/// refuse either way) — no dead controls. Areas are flat rows
/// (no submenu primitive); `0` is the default area when enabled.
fn filing_menu_rows(session: &Session, tab_id: u64, has_link: bool) -> Vec<ContextMenuChoice> {
    let mut rows = Vec::new();
    let areas: Vec<usize> = (0..=session.spaces.len())
        .filter(|&area| area >= 1 || session.default_area_enabled())
        .collect();
    if let (Some(source), Some(tab)) =
        (session.area_index_of_tab(tab_id), session.tab_by_id(tab_id))
    {
        let source_len = if source == 0 {
            session.default_tabs.len()
        } else {
            session.spaces.get(source - 1).map_or(0, |s| s.tabs.len())
        };
        if !tab.private && source_len > 1 {
            rows.extend(
                areas
                    .iter()
                    .filter(|&&area| area != source)
                    .map(|&area| ContextMenuChoice::MoveTabToArea(area)),
            );
        }
    }
    if has_link {
        rows.extend(areas.into_iter().map(ContextMenuChoice::OpenLinkInArea));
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

/// Sidebar sections for one area's tabs (Echo/Orbit Pinned + Today
/// model): pinned tab ids first-class at the top, every other tab
/// in the "Today" list. Stored order is preserved in both lists;
/// identity is by tab id, never by position.
/// Scheme + authority of an http(s) URL ("https://host[:port]"),
/// for permission/cookie keys. `None` for internal/non-web URLs.
fn origin_of_url(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    if scheme != "http" && scheme != "https" {
        return None;
    }
    let authority = rest.split(['/', '?', '#']).next()?;
    if authority.is_empty() {
        return None;
    }
    Some(format!("{scheme}://{authority}"))
}

fn sidebar_sections(tabs: &[Tab]) -> (Vec<u64>, Vec<u64>) {
    let mut pinned = Vec::new();
    let mut today = Vec::new();
    for tab in tabs {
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

    /// A press handled by GPUI chrome (sidebar/toolbar/click-away):
    /// keyboard ownership stays with Chrome and no page click is pending.
    pub fn chrome_pressed(&mut self) {
        self.owner = FocusOwner::Chrome;
        self.chrome_had_focus = false;
    }
}

impl Default for FocusTransfer {
    fn default() -> Self {
        Self::new()
    }
}

/// Sets the window/taskbar icon (big + small) from the host EXE's
/// icon groups (1 and 32512, both embedded by `assets/app.rc` /
/// the bundle rcedit patch). GPUI's own class-icon load reads
/// resource 1 from the host EXE; in the sandbox bundle that host
/// is CEF bootstrap, so without this the taskbar falls back to
/// the generic icon. Best-effort: any failure leaves the default
/// icon and never blocks startup.
#[allow(unsafe_code)] // Approved Win32 icon set; SAFETY comment below.
fn set_window_icon(window: &Window) {
    let Ok(hwnd) = extract_win32_hwnd(window) else {
        return;
    };
    if hwnd == 0 {
        return;
    }
    // SAFETY: `hwnd` is this process's live top-level GPUI window.
    // LoadImage with LR_SHARED borrows the shared icon (must not be
    // destroyed by the caller); WM_SETICON only stores the handle.
    // Null/failed results are checked before use. Icons are loaded
    // at the system icon metrics so Windows picks true-size images.
    unsafe {
        use windows_sys::core::PCWSTR;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetSystemMetrics, LoadImageW, SendMessageW, IMAGE_ICON, LR_SHARED, SM_CXICON,
            SM_CXSMICON, SM_CYICON, SM_CYSMICON, WM_SETICON,
        };
        let module = windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null());
        if module.is_null() {
            return;
        }
        // The host EXE carries the icon at both standard IDs: GPUI's
        // class-icon loader reads resource 1, while the bundle patch
        // preserves CEF's group 32512. Try 1 first, then 32512.
        // (Integer-as-pointer is the Win32 resource-id convention.)
        #[allow(clippy::manual_dangling_ptr)]
        let resources: [PCWSTR; 2] = [1usize as *const u16, 32512usize as *const u16];
        let big_w = GetSystemMetrics(SM_CXICON);
        let big_h = GetSystemMetrics(SM_CYICON);
        let small_w = GetSystemMetrics(SM_CXSMICON);
        let small_h = GetSystemMetrics(SM_CYSMICON);
        for (w, h, kind) in [(big_w, big_h, 1isize), (small_w, small_h, 0isize)] {
            for resource_name in resources {
                let icon = LoadImageW(module, resource_name, IMAGE_ICON, w, h, LR_SHARED);
                if !icon.is_null() {
                    let _ = SendMessageW(
                        hwnd as *mut core::ffi::c_void,
                        WM_SETICON,
                        kind as usize,
                        icon as isize,
                    );
                    break;
                }
            }
        }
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
#[allow(unsafe_code)] // Approved read-only Win32 query; SAFETY comment on the block below.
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
    /// Extension popup (uBO Lite) open state: the CEF popup child is
    /// shown while true; Esc (top priority), a click outside the popup,
    /// or a shield re-click closes (`shell/ext_popup.rs`).
    ext_popup_open: bool,
    /// Live context-menu popup window handle (`shell/dialogs.rs`): the
    /// menu renders in a separate top-level GPUI window so it paints
    /// above the native CEF child while the right-clicked page stays
    /// visible. `None` until the async open completes.
    context_menu_popup: Option<AnyWindowHandle>,
    /// Request id the open/pending context-menu popup belongs to;
    /// cleared on close so a late async open completion drops itself.
    context_menu_popup_request: Option<u64>,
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
    /// Keeps the main-window activation observer registered (bug 2):
    /// losing activation (Alt-Tab) dismisses the context-menu popup
    /// window instead of stranding it on screen.
    _activation_subscription: Option<Subscription>,
    /// Keeps the main-window bounds observer registered: moving or
    /// resizing the main window dismisses the context-menu popup,
    /// which is pinned at screen coordinates and would otherwise be
    /// stranded (owner screenshot 2026-12-26).
    _bounds_subscription: Option<Subscription>,
    /// Last main-window inner origin observed, for move detection.
    last_inner_origin: Option<(f32, f32)>,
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
    /// Step 5: first-run welcome overlay state (`None` = hidden).
    welcome: Option<welcome::WelcomeState>,
    /// Task 3: live-preview snapshot taken when welcome opens
    /// (`None` = welcome closed). Preview candidates apply over the
    /// snapshot in memory only; restored on skip/reset, dropped on
    /// complete.
    welcome_preview: Option<welcome::WelcomePreview>,
    /// Task 4: dedicated welcome browser requested at this physical
    /// page rect. `Some` = the exactly-once create request has been
    /// issued for that rect; cleared on destroy/failure so a later
    /// frame can retry. The dedicated pane is shown while welcome is
    /// open and this request is outstanding (see
    /// `use_welcome_browser_pane`).
    welcome_browser_requested: Option<(i32, i32, i32, i32)>,
    /// Task 4: welcome browser load/creation failed; the GPUI
    /// overlay is the fallback surface. Set once per failure wake.
    welcome_failed: bool,
    /// Task 8: worker-built import preview results awaiting the
    /// main-thread poll (`poll_welcome_import_results`). Replaced
    /// per request; stale generations are discarded there.
    welcome_import_rx: Option<std::sync::mpsc::Receiver<welcome::ImportPreviewOutcome>>,
    /// Step 5: Feature Catalog search query + input entity.
    catalog_query: String,
    catalog_input: Option<Entity<InputState>>,
    _catalog_subscription: Option<Subscription>,
    /// Step 5 slice 6: Spaces editor state + name input entity.
    space_editor_state: SpaceEditor,
    space_input: Option<Entity<InputState>>,
    _space_subscription: Option<Subscription>,
    /// Phase 6E: per-site Shields overrides keyed by host key
    /// (host key -> override). Loaded at startup, updated by
    /// `toggle_shields_layer`, and pushed to the engine so
    /// `clean_url_for` and `on_before_browse` read the same
    /// snapshot.
    shields_cache: HashMap<String, tessera_browser::core::shields::SiteShieldsOverride>,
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
    /// D1: decoded favicon images by tab id (Arc-shared render
    /// images; memory-only — private-tab icons are dropped on
    /// close like every other private datum, F21).
    tab_icons: HashMap<u64, std::sync::Arc<gpui_kit::RenderImage>>,
    /// W1 (audit): last raw favicon PNG per tab, so a changed icon
    /// replaces the stale one instead of sticking for the tab.
    tab_icon_pngs: HashMap<u64, Vec<u8>>,
}

impl BrowserShell {
    /// App constructor: creates the omnibox input entity, binds shell
    /// keybindings, and subscribes to input events.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        set_window_icon(window);
        let (profile, session, storage_notice) = open_profile();
        // Step 5 first-run detection: capture existence BEFORE load
        // (LoadOutcome cannot distinguish missing-file defaults from
        // a valid default file). Existing valid installs migrate
        // welcome_completed silently; corrupt files keep their
        // notice (toasted below) and never show welcome.
        let (settings, settings_store, settings_notice, show_welcome) =
            match tessera_browser::platform::settings_path() {
                Ok(path) => {
                    let existed = path.is_file();
                    let store = SettingsStore::new(path);
                    let outcome = store.load();
                    let notice_present = outcome.notice.is_some();
                    let was_completed = outcome.settings.welcome_completed;
                    let mut migrated = outcome.settings;
                    if existed && !notice_present && !migrated.welcome_completed {
                        // Closure is the only mutator so the writer's
                        // post-sanitize diff logs the flag once and a
                        // failed save leaves memory matching disk.
                        let _ = store.apply_and_persist(&mut migrated, "system", |next| {
                            next.welcome_completed = true;
                            String::new()
                        });
                    }
                    let store_present = true;
                    let show = welcome::welcome_needed(
                        existed,
                        notice_present,
                        was_completed,
                        store_present,
                    );
                    (migrated, Some(store), outcome.notice, show)
                }
                Err(_) => (Settings::default(), None, None, false),
            };
        let omnibox = cx.new(|cx| InputState::new(window, cx).placeholder("Search..."));
        let find_input = cx.new(|cx| InputState::new(window, cx));
        let catalog_input = cx.new(|cx| InputState::new(window, cx).placeholder("Search features"));
        let space_input = cx.new(|cx| InputState::new(window, cx).placeholder("Space name"));
        // Phase 6E: load per-site Shields overrides once at startup
        // (profile store is main-thread owned; the cache serves
        // every clean_url decision without per-navigation SQL).
        let shields_cache: HashMap<String, tessera_browser::core::shields::SiteShieldsOverride> =
            match profile.as_ref() {
                Some(store) => match store.list_shields_overrides() {
                    Ok(rows) => rows.into_iter().collect(),
                    Err(err) => {
                        // Fail closed toward stripping (privacy-safe),
                        // but say so once instead of failing silently.
                        eprintln!("tessera-gpui: Shields overrides unavailable: {err}");
                        HashMap::new()
                    }
                },
                None => HashMap::new(),
            };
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
            KeyBinding::new("ctrl-shift-t", ReopenClosedTab, Some("BrowserShell")),
            KeyBinding::new("ctrl-shift-c", CopyCleanUrl, Some("BrowserShell")),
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

        // Catalog search: typing only updates the query string;
        // filtering is a pure core search over FEATURES_V2.
        let catalog_subscription = cx.subscribe_in(
            &catalog_input,
            window,
            |this, _input, event, _window, cx| {
                if matches!(event, InputEvent::Change) {
                    let text = this
                        .catalog_input
                        .as_ref()
                        .map_or_else(String::new, |input| input.read(cx).value().to_string());
                    this.set_catalog_query(&text);
                }
                cx.notify();
            },
        );

        // Space name input: Enter submits the open editor (the
        // decision stays in the pure create/rename wrappers).
        let space_subscription =
            cx.subscribe_in(&space_input, window, |this, _input, event, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    let text = this
                        .space_input
                        .as_ref()
                        .map_or_else(String::new, |input| input.read(cx).value().to_string());
                    let submitted = this.submit_space_editor(&text);
                    if submitted || this.space_editor() == SpaceEditor::None {
                        // Editor unmounted the focused Input; hand
                        // focus back to root (omnibox Enter pattern)
                        // or shell keybindings die until a click.
                        this.focus_root(window, cx);
                        this.sync_engine_focus(false);
                    }
                    if submitted {
                        this.sync_space_after_editor(window, cx);
                    }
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
                    let was_editing = this.omnibox_editing;
                    this.omnibox_editing = false;
                    this.focus.on_blur();
                    // Focus fell off the (about to unmount) Input;
                    // land it on the root handle so shell keybindings
                    // keep dispatching, and mirror chrome-unfocused
                    // into the engine seam. A click into the CEF
                    // child blurs the same way — `detect_page_click`
                    // then hands the page its keyboard explicitly.
                    this.focus_root(window, cx);
                    if was_editing {
                        this.reconcile_engine();
                    }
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
                InputEvent::Change => {
                    // Keep the centered overlay's ranked suggestion
                    // rows in sync with the live query.
                    cx.notify();
                }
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
            ext_popup_open: false,
            context_menu_popup: None,
            context_menu_popup_request: None,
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
            welcome: None,
            welcome_preview: None,
            welcome_browser_requested: None,
            welcome_failed: false,
            welcome_import_rx: None,
            catalog_query: String::new(),
            catalog_input: Some(catalog_input.clone()),
            _catalog_subscription: Some(catalog_subscription),
            space_editor_state: SpaceEditor::None,
            space_input: Some(space_input.clone()),
            _space_subscription: Some(space_subscription),
            shields_cache,
            prompt_text: None,
            prompt_input: Some(cx.new(|cx| InputState::new(window, cx))),
            _prompt_subscription: None,
            pending_credential_harvest: None,
            history_cache: Vec::new(),
            bookmark_cache: Vec::new(),
            folder_cache: Vec::new(),
            archive_cache: Vec::new(),
            download_cache: Vec::new(),
            tab_icons: HashMap::new(),
            tab_icon_pngs: HashMap::new(),
            content_bounds: None,
            measured_bounds: Rc::new(Cell::new(None)),
            window_scale_factor: 1.0,
            _omnibox_subscription: Some(subscription),
            _on_app_quit_subscription: None,
            _activation_subscription: None,
            _bounds_subscription: None,
            last_inner_origin: None,
            focus: FocusTransfer::new(),
            root_focus: Some(cx.focus_handle()),
            parent_hwnd: None,
            engine_shutting_down: Arc::new(AtomicBool::new(false)),
            pending_prompts: VecDeque::new(),
        };
        // SPIKE (extension transport, Task 4): deterministic startup
        // navigation for live checks without fragile keystroke routing.
        // Env-gated and removed with the spike; production builds ignore
        // it because the var is unset.
        if let Ok(url) = std::env::var("TESSERA_STARTUP_URL") {
            if !url.trim().is_empty() {
                shell.settings.welcome_completed = true;
                shell.submit_omnibox_text(url.trim());
            }
        }
        if show_welcome && !shell.settings.welcome_completed {
            // Set BEFORE create_engine so its initial reconcile
            // hides panes instead of loading a restored web tab
            // behind the overlay (no surprising network on welcome).
            shell.welcome = Some(welcome::WelcomeState::new());
            shell.welcome_preview = Some(welcome::WelcomePreview::new(shell.settings.clone()));
        }
        if let Err(err) = shell.create_engine(window, cx) {
            eprintln!("tessera-gpui-spike: {err}");
        }
        if let Some(notice) = settings_notice.clone() {
            shell.show_toast(notice);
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
            ext_popup_open: false,
            context_menu_popup: None,
            context_menu_popup_request: None,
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
            welcome: None,
            welcome_preview: None,
            welcome_browser_requested: None,
            welcome_failed: false,
            welcome_import_rx: None,
            catalog_query: String::new(),
            catalog_input: None,
            _catalog_subscription: None,
            space_editor_state: SpaceEditor::None,
            space_input: None,
            _space_subscription: None,
            shields_cache: HashMap::new(),
            prompt_text: None,
            prompt_input: None,
            _prompt_subscription: None,
            pending_credential_harvest: None,
            history_cache: Vec::new(),
            bookmark_cache: Vec::new(),
            folder_cache: Vec::new(),
            archive_cache: Vec::new(),
            download_cache: Vec::new(),
            tab_icons: HashMap::new(),
            tab_icon_pngs: HashMap::new(),
            content_bounds: None,
            measured_bounds: Rc::new(Cell::new(None)),
            window_scale_factor: 1.0,
            _omnibox_subscription: None,
            _on_app_quit_subscription: None,
            _activation_subscription: None,
            _bounds_subscription: None,
            last_inner_origin: None,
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

    /// Step 5: updates the Feature Catalog search query (pure).
    pub(crate) fn set_catalog_query(&mut self, query: &str) {
        self.catalog_query = query.to_owned();
    }

    /// Step 5: catalog rows for a query (core search, registry order).
    pub(crate) fn catalog_rows(
        &self,
        query: &str,
    ) -> Vec<&'static tessera_browser::core::settings::FeatureDef> {
        tessera_browser::core::settings::search_catalog(query)
    }

    /// Step 5: honest badge text for one catalog row (pure).
    pub(crate) fn catalog_badge_text(
        &self,
        def: &tessera_browser::core::settings::FeatureDef,
    ) -> String {
        use tessera_browser::core::settings::{feature_enabled, CostBadge, FeatureClass};
        let cost = match def.cost {
            CostBadge::UiOnly => "UI only",
            CostBadge::LocalOnly => "Local only",
            CostBadge::UserEndpoint => "User endpoint — never auto-enabled",
        };
        let state = match def.class {
            FeatureClass::CoreInvariant => "Core invariant — always on".to_owned(),
            FeatureClass::SecuritySensitiveOptIn => "Security-sensitive opt-in — off".to_owned(),
            FeatureClass::Optional => match feature_enabled(&self.settings, def.id) {
                Some(true) => "On".to_owned(),
                Some(false) => "Off".to_owned(),
                None => {
                    let section = match def.id {
                        "density" | "ui_zoom" | "reduce_motion" => "Appearance",
                        "memory_saver" | "never_sleep_pinned" => "Performance",
                        "history_retention" => "Privacy",
                        _ => "its section",
                    };
                    format!("Not a toggle — managed in {section}")
                }
            },
        };
        let mut text = format!("{state} · {cost}");
        if !def.implemented {
            text.push_str(" · Not implemented");
        }
        text
    }

    /// Step 5: toggles one boolean catalog feature through the
    /// sealed single writer (or locally without a store, for tests).
    /// Non-boolean/invariant/security rows error without mutation.
    pub(crate) fn set_catalog_feature(
        &mut self,
        id: &str,
        enabled: bool,
    ) -> Result<String, String> {
        use tessera_browser::core::settings::set_feature_enabled;
        // Validate first so forbidden ids never reach the writer.
        if tessera_browser::core::settings::feature_def(id).is_none() {
            return Err(format!("unknown feature: {id}"));
        }
        let mut probe = self.settings.clone();
        set_feature_enabled(&mut probe, id, enabled)?;
        match &self.settings_store {
            Some(store) => {
                let summary = store.apply_and_persist(&mut self.settings, "user", |next| {
                    let _ = set_feature_enabled(next, id, enabled);
                    String::new()
                })?;
                self.sync_engine_privacy_switches();
                let now = now_ms();
                self.mark_session_dirty(now);
                Ok(summary)
            }
            None => {
                set_feature_enabled(&mut self.settings, id, enabled)?;
                self.settings.sanitize();
                self.sync_engine_privacy_switches();
                let now = now_ms();
                self.mark_session_dirty(now);
                Ok(format!("{id} set to {enabled}"))
            }
        }
    }

    /// Step 5: applies a v2 preset from the catalog (starting point;
    /// untagged bools forced off) preserving user-owned fields.
    pub(crate) fn apply_catalog_preset(
        &mut self,
        preset: tessera_browser::core::settings::FeaturePreset,
    ) -> Result<String, String> {
        let candidate =
            tessera_browser::core::settings::welcome_preset_settings(&self.settings, preset);
        match &self.settings_store {
            Some(store) => {
                let summary = store.apply_and_persist(&mut self.settings, "preset", |next| {
                    *next = candidate.clone();
                    String::new()
                })?;
                self.sync_engine_privacy_switches();
                let now = now_ms();
                self.mark_session_dirty(now);
                Ok(summary)
            }
            None => {
                self.settings = candidate;
                self.settings.sanitize();
                self.sync_engine_privacy_switches();
                let now = now_ms();
                self.mark_session_dirty(now);
                Ok(format!("Preset applied: {}", preset.name()))
            }
        }
    }

    // ---- Step 5 slice 6: Space management (pure wrappers) ----

    pub(crate) fn space_editor(&self) -> SpaceEditor {
        self.space_editor_state
    }

    pub(crate) fn open_space_create(&mut self) {
        self.space_editor_state = SpaceEditor::Create;
    }

    pub(crate) fn open_space_rename(&mut self, index: usize) {
        if let Some(space) = self.session.spaces.get(index) {
            self.space_editor_state = SpaceEditor::Rename(space.id);
        }
    }

    pub(crate) fn open_space_delete_confirm(&mut self, index: usize) {
        if !self.session.spaces.is_empty() {
            if let Some(space) = self.session.spaces.get(index) {
                self.space_editor_state = SpaceEditor::DeleteConfirm(space.id);
            }
        }
    }

    pub(crate) fn cancel_space_editor(&mut self) {
        self.space_editor_state = SpaceEditor::None;
    }

    /// Resolves the editor's Space id to a live index (`None` when
    /// the Space no longer exists — editor renders nothing then).
    fn editor_space_index(&self) -> Option<usize> {
        let id = match self.space_editor_state {
            SpaceEditor::Rename(id) | SpaceEditor::DeleteConfirm(id) => id,
            SpaceEditor::None | SpaceEditor::Create => return None,
        };
        self.session.spaces.iter().position(|space| space.id == id)
    }

    /// Single submit path for Enter + button (toast lives here).
    /// Returns true when the editor completed (and unmounted).
    pub(crate) fn submit_space_editor(&mut self, text: &str) -> bool {
        let (ok, toast) = match self.space_editor_state {
            SpaceEditor::Create => (self.create_space_named(text), "Space created"),
            SpaceEditor::Rename(_) => match self.editor_space_index() {
                Some(index) => (self.rename_space_at(index, text), "Space renamed"),
                None => (false, ""),
            },
            SpaceEditor::None | SpaceEditor::DeleteConfirm(_) => (false, ""),
        };
        if ok {
            self.show_toast(toast.to_owned());
        }
        ok
    }

    /// Post-editor seam sync for create/delete paths that changed
    /// the active tab: omnibox follows + host focus reasserts.
    fn sync_space_after_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sync_omnibox_to_active_tab(window, cx);
        self.sync_engine_host_focus();
    }

    /// Seeds + focuses the shared Space name input for the open
    /// editor (rename prefill = current name; create = empty).
    /// Without this the field would keep the previous editor's
    /// text and an untouched submit would silently mis-rename.
    pub(crate) fn seed_space_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let value = match self.space_editor_state {
            SpaceEditor::Create => String::new(),
            SpaceEditor::Rename(_) => match self.editor_space_index() {
                Some(index) => self.session.spaces[index].name.clone(),
                None => String::new(),
            },
            SpaceEditor::None | SpaceEditor::DeleteConfirm(_) => return,
        };
        if let Some(input) = &self.space_input {
            input.clone().update(cx, |state, cx| {
                state.set_value(value, window, cx);
                state.focus(window, cx);
            });
        }
    }

    /// Marks the session dirty even when the active tab is private
    /// (Space metadata edits only; `serialize_session` still filters
    /// private tabs out of the blob, F21). Used by Space mgmt so a
    /// rename/delete from a private settings tab is not dropped.
    fn mark_session_dirty_forced(&mut self, now: i64) {
        self.saver.mark_dirty(now);
    }

    /// Creates a Space from the editor name, selects it, clears the
    /// editor, and marks the session dirty. Blank/cap returns false
    /// with no mutation (editor stays open for correction).
    pub(crate) fn create_space_named(&mut self, name: &str) -> bool {
        let Some(index) = self.session.create_space(name) else {
            return false;
        };
        self.session.switch_space(index);
        self.space_editor_state = SpaceEditor::None;
        let now = now_ms();
        self.mark_session_dirty(now);
        self.reconcile_engine();
        true
    }

    /// Renames a Space by index (id stable; core trims/rejects blank).
    pub(crate) fn rename_space_at(&mut self, index: usize, name: &str) -> bool {
        if !self.session.rename_space(index, name) {
            return false;
        }
        self.space_editor_state = SpaceEditor::None;
        let now = now_ms();
        self.mark_session_dirty_forced(now);
        true
    }

    /// Deletes a named Space by named index (area = index + 1;
    /// core guards the default area/split/active). The editor
    /// clears only on success; engine reconcile drops the removed
    /// tabs' browsers through the valid-tabs diff.
    pub(crate) fn delete_space_at(&mut self, index: usize) -> bool {
        if !self.session.delete_space(index + 1) {
            return false;
        }
        self.space_editor_state = SpaceEditor::None;
        let now = now_ms();
        self.mark_session_dirty_forced(now);
        self.reconcile_engine();
        true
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
    /// F2: snap a physical pane rect into step-aligned buckets
    /// when letterboxing is on (200px steps, Tor-style). Off =
    /// identity. Pure over the settings flag + rect.
    fn letterboxed(&self, rect: (i32, i32, i32, i32)) -> (i32, i32, i32, i32) {
        if !self.settings.privacy.letterbox_viewport {
            return rect;
        }
        let (x, y, w, h) = rect;
        let (w, h) = (w.max(0) as u32, h.max(0) as u32);
        let (ox, oy, iw, ih) = tessera_browser::engine::geometry::letterbox_rect(w, h, 200, 200);
        (
            x.saturating_add(ox as i32),
            y.saturating_add(oy as i32),
            iw as i32,
            ih as i32,
        )
    }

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
                    Some((id, self.letterboxed(rect), is_focused))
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
    /// Applied by the lifecycle pass in `render`. Honors
    /// `never_sleep_pinned`: with the setting on (default), pinned
    /// tabs are filtered out here even though `should_discard`
    /// already exempts them — belt and braces, and the setting
    /// becomes a real on/off control.
    fn lifecycle_candidates(&self, now: i64, threshold_ms: i64) -> Vec<u64> {
        let pinned_ids: std::collections::HashSet<u64> =
            if self.settings.performance.never_sleep_pinned {
                self.session
                    .default_tabs
                    .iter()
                    .chain(
                        self.session
                            .spaces
                            .iter()
                            .flat_map(|space| space.tabs.iter()),
                    )
                    .filter(|tab| tab.pinned)
                    .map(|tab| tab.id)
                    .collect()
            } else {
                std::collections::HashSet::new()
            };
        self.session
            .lifecycle_snapshot()
            .into_iter()
            .filter(|(id, lc)| {
                !pinned_ids.contains(id)
                    && tessera_browser::core::should_discard(*lc, now, threshold_ms)
            })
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
        let url = self.clean_url_for_navigation(url);
        self.session.navigate_active(url);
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
        // Phase 6E: hand the startup Shields snapshot to the CEF
        // UI thread before the first reconcile/navigation.
        if let Some(engine) = &mut self.engine {
            engine.set_shields_overrides(&self.shields_cache);
            engine.set_prism_downloads(self.settings.privacy.prism_downloads);
        }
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
        // Bug 2: Alt-Tab (or any main-window deactivation) must not
        // strand the context-menu popup window on screen. Dismiss
        // the menu (answering its CEF callback) whenever the main
        // window loses OS activation while a menu is visible.
        self._activation_subscription =
            Some(cx.observe_window_activation(window, |this, window, cx| {
                if !window.is_window_active() {
                    this.dismiss_context_menu(window, cx);
                }
            }));
        // Moving the main window must not strand the context-menu
        // popup (pinned at screen coordinates). Dismiss it when the
        // inner origin moves; resizes that keep the origin (edge
        // drags on other sides) leave an open menu alone.
        self._bounds_subscription = Some(cx.observe_window_bounds(window, |this, window, cx| {
            let inner = window.inner_window_bounds().get_bounds();
            let origin = (
                inner.origin.x.to_f64() as f32,
                inner.origin.y.to_f64() as f32,
            );
            let moved = this.last_inner_origin.is_some_and(|last| {
                (last.0 - origin.0).abs() > 0.5 || (last.1 - origin.1).abs() > 0.5
            });
            this.last_inner_origin = Some(origin);
            if moved {
                this.dismiss_context_menu(window, cx);
            }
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
                // Task 4: a welcome load/creation failure wakes here;
                // latch the GPUI fallback (toast once) before the
                // action drain so terminal actions in the same wake
                // still route with correct state. Single poll seam
                // (shared with the render-frame fail-safe).
                let _ = self.poll_welcome_load_failure();
                // Bridge actions drain before sync_from_engine, which
                // early-returns while an internal page is active (the
                // welcome wizard's usual state).
                self.drain_welcome_actions();
                self.sync_from_engine(window, cx);
                // A completed modal answer (context menu / dialog) resets
                // the tab's modal slot on CEF's UI thread and wakes us.
                // Reconcile here so the hidden native child is shown again;
                // `sync_from_engine` early-returns while it is hidden.
                self.reconcile_engine();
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
                // Popup URLs are cleaned engine-side in
                // `on_before_browse` (CEF creates the browser with
                // the raw URL); cleaning the session copy here
                // would desync and force a second load.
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
            UserEvent::OpenExtensionTab {
                tab_id,
                opener_tab_id,
                url,
                activate,
                pinned,
                private,
            } => {
                let was_editing = self.omnibox_editing;
                self.session.open_extension_tab(
                    tab_id,
                    opener_tab_id,
                    url,
                    activate,
                    private,
                    pinned,
                );
                if private {
                    if let Some(engine) = &mut self.engine {
                        engine.set_tab_private(tab_id);
                    }
                }
                if activate {
                    if was_editing {
                        self.leave_omnibox(window, cx);
                    }
                    // The extension popup (uBO Lite gear -> dashboard)
                    // hands off to the new tab: hide the native popup
                    // child and let the new page take keyboard focus on
                    // reconcile instead of restoring shell focus.
                    if self.ext_popup_open {
                        self.ext_popup_open = false;
                        if let Some(engine) = &mut self.engine {
                            engine.close_extension_popup();
                        }
                    }
                }
                self.reconcile_engine();
                if activate {
                    self.sync_omnibox_to_active_tab(window, cx);
                    self.sync_engine_host_focus();
                }
            }
            UserEvent::PageClosedTab(tab_id) => {
                let was_editing = self.omnibox_editing;
                self.session.close_tab_by_id(tab_id);
                // W13 (audit): shed the icon on every close path.
                self.tab_icons.remove(&tab_id);
                self.tab_icon_pngs.remove(&tab_id);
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
                // F3: a stored Space-scoped decision auto-answers
                // without prompting (private tabs never consult).
                if let Some(decision) = self.stored_permission_decision(
                    event.tab_id,
                    &event.origin,
                    event.permissions,
                    event.media,
                ) {
                    if let Some(engine) = &mut self.engine {
                        engine.answer_permission_prompt(
                            event.request_id,
                            event.tab_id,
                            decision,
                            event.permissions,
                        );
                    }
                } else {
                    self.queue_prompt(PendingPrompt::Permission(event));
                }
            }
            UserEvent::PermissionCancelled(request_id) => {
                self.retain_prompts(|prompt| {
                    !matches!(prompt, PendingPrompt::Permission(e) if e.request_id == request_id)
                });
            }
            UserEvent::ContextMenu(event) => {
                self.queue_prompt(PendingPrompt::ContextMenu(event));
                if matches!(self.visible_prompt(), Some(PendingPrompt::ContextMenu(_))) {
                    // The menu renders in a separate top-level popup
                    // window (`shell/dialogs.rs`), so the CEF child
                    // stays visible behind it — no reconcile-hide.
                    // Root focus keeps Esc routed to the shell.
                    self.focus_root(window, cx);
                    self.open_context_menu_popup(window, cx);
                    // queue_prompt moved focus to the shell; restore
                    // the drained state so keyboard returns to the page
                    // once the menu is answered, exactly as before.
                    self.after_prompts_drained();
                    cx.notify();
                }
            }
            UserEvent::ContextMenuCancelled(request_id) => {
                let existed = self.pending_prompts.iter().any(
                    |prompt| matches!(prompt, PendingPrompt::ContextMenu(e) if e.request_id == request_id),
                );
                self.retain_prompts(|prompt| {
                    !matches!(prompt, PendingPrompt::ContextMenu(e) if e.request_id == request_id)
                });
                if existed {
                    // CEF dismissed the menu itself: drop the popup
                    // window; the page child never hid for a menu.
                    self.close_context_menu_popup(cx);
                    cx.notify();
                }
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

    /// D1: decode a favicon PNG into a render image (16px slot).
    /// Returns None on any decode failure (letter fallback stands).
    fn decode_favicon(png: &[u8]) -> Option<std::sync::Arc<gpui_kit::RenderImage>> {
        let image = image::load_from_memory_with_format(png, image::ImageFormat::Png).ok()?;
        let (w, h) = (image.width(), image.height());
        if w == 0 || h == 0 || w > 256 || h > 256 {
            return None;
        }
        let mut rgba = image.into_rgba8();
        // GPUI frames are BGRA; swap R/B per pixel.
        let raw: &mut [u8] = rgba.as_mut();
        for i in (0..raw.len()).step_by(4) {
            raw.swap(i, i + 2);
        }
        let frame = image::Frame::new(rgba);
        Some(std::sync::Arc::new(gpui_kit::RenderImage::new(
            smallvec::smallvec![frame],
        )))
    }

    /// D1-D3: drain engine feedback into the session tabs + icon
    /// cache. Called per frame alongside `sync_from_engine`;
    /// changes report whether anything moved (shell notifies).
    fn sync_tab_feedback(&mut self) -> bool {
        let Some(feedback) = self
            .engine
            .as_mut()
            .map(|engine| engine.take_tab_feedback())
        else {
            return false;
        };
        let mut changed = false;
        for item in feedback {
            let tab = self.session.tab_by_id(item.tab_id);
            let Some(tab) = tab else {
                // Tab closed: shed its icon (private icons too).
                if self.tab_icons.remove(&item.tab_id).is_some() {
                    changed = true;
                }
                continue;
            };
            if tab.loading != item.loading || tab.audible != item.audible || tab.muted != item.muted
            {
                changed = true;
            }
            if let Some(png) = &item.icon_png {
                // W1 (audit): refresh when the bytes changed (the
                // previous Vacant-only insert froze the first icon
                // for the tab's whole life).
                let stale = self
                    .tab_icon_pngs
                    .get(&item.tab_id)
                    .is_none_or(|prev| prev.as_slice() != png.as_slice());
                if stale {
                    if let Some(decoded) = Self::decode_favicon(png) {
                        self.tab_icons.insert(item.tab_id, decoded);
                        self.tab_icon_pngs.insert(item.tab_id, png.clone());
                        changed = true;
                    }
                }
            }
            if let Some(tab_mut) = self.session.tab_mut_by_id_for_feedback(item.tab_id) {
                tab_mut.loading = item.loading;
                tab_mut.audible = item.audible;
                tab_mut.muted = item.muted;
            }
        }
        changed
    }

    /// D3: toggle mute for one tab (speaker button). Session
    /// flag + engine task; forced dirty is NOT used (mute is
    /// session-only state, never serialized).
    pub(crate) fn toggle_tab_muted(&mut self, tab_id: u64) {
        let Some(tab) = self.session.tab_mut_by_id_for_feedback(tab_id) else {
            return;
        };
        let next = !tab.muted;
        tab.muted = next;
        if let Some(engine) = &mut self.engine {
            engine.set_tab_audio_muted(tab_id, next);
        }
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
        // NOTE: committed URLs are NOT cleaned here — post-commit
        // cleaning desyncs session vs CEF current_url and forces a
        // second load (Phase 6E audit HIGH). Main-frame stripping
        // happens pre-request in the engine (`on_before_browse`);
        // shell-originated navigations clean at submit time.
        let url = url.to_owned();
        let title = state.title.clone();
        if let Some(tab) = self.session.active_tab_mut() {
            tab.loading = state.loading;
            tab.muted = state.muted;
        }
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
        // Any shell chord supersedes a menu popup left over a tab
        // switch (popup clicks dismiss via the popup window itself).
        self.close_context_menu_popup(cx);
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
            ShellShortcut::CloseExtPopup => self.close_ext_popup(window, cx),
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
            ShellShortcut::ReopenClosedTab => {
                self.reopen_closed_tab(window, cx);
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
        let Some(prompt) = self.pending_prompts.remove(pos) else {
            return;
        };
        self.dispatch_prompt_answer(prompt, approve, input);
        self.prompt_text = None;
        if self.visible_prompt().is_none() {
            self.after_prompts_drained();
        }
    }

    /// Cancels the active tab's visible context menu (Esc, click-away,
    /// or any explicit dismiss path). Returns false when the visible
    /// prompt is another kind (or a background tab's menu), so other
    /// prompts keep their own answer flow.
    fn dismiss_visible_context_menu(&mut self) -> bool {
        if !matches!(self.visible_prompt(), Some(PendingPrompt::ContextMenu(_))) {
            return false;
        }
        self.answer_visible_prompt(false);
        true
    }

    /// Dismisses the visible context menu from a GPUI event: cancels
    /// the engine callback, closes the popup window, and restores
    /// root focus. The page child stayed visible throughout.
    fn dismiss_context_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.dismiss_visible_context_menu() {
            return false;
        }
        self.close_context_menu_popup(cx);
        self.focus_root(window, cx);
        cx.notify();
        true
    }

    /// Takes the active tab's visible context menu from the queue,
    /// leaving background tabs' requests untouched.
    fn take_visible_context_menu(&mut self) -> Option<ContextMenuEvent> {
        let active_id = self.session.active_tab()?.id;
        let pos = self.pending_prompts.iter().position(
            |prompt| matches!(prompt, PendingPrompt::ContextMenu(event) if event.tab_id == active_id),
        )?;
        match self.pending_prompts.remove(pos)? {
            PendingPrompt::ContextMenu(event) => Some(event),
            _ => None,
        }
    }

    /// Sends one prompt's answer to the engine (or protocol policy).
    fn dispatch_prompt_answer(
        &mut self,
        prompt: PendingPrompt,
        approve: bool,
        input: Option<String>,
    ) {
        // F3: persist permission decisions before the engine borrow.
        if let PendingPrompt::Permission(event) = &prompt {
            self.record_permission_decision(
                event.tab_id,
                &event.origin.clone(),
                event.permissions,
                event.media,
                approve,
            );
        }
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
    /// F4: flip one Shields layer for a host key, persist, and
    /// push the snapshot to the engine. Private tabs of the host
    /// never persist (caller passes the active tab; private ->
    /// refused with toast, nothing stored).
    pub(crate) fn toggle_shields_layer(
        &mut self,
        host_key: &str,
        apply: fn(&mut tessera_browser::core::shields::SiteShieldsOverride),
        label: &str,
    ) {
        if self.session.active_tab().is_some_and(|tab| tab.private) {
            self.show_toast("Shields settings are not saved from private tabs".to_owned());
            return;
        }
        let mut current = self
            .shields_cache
            .get(host_key)
            .copied()
            .unwrap_or_default();
        apply(&mut current);
        if current.is_default() {
            self.shields_cache.remove(host_key);
        } else {
            self.shields_cache.insert(host_key.to_owned(), current);
        }
        if let Some(store) = self.profile.as_mut() {
            let _ = store.set_shields_override(host_key, &current, now_ms());
        }
        if let Some(engine) = &mut self.engine {
            engine.set_shields_overrides(&self.shields_cache);
        }
        self.show_toast(format!("Shields: {label} updated for {host_key}"));
        self.reconcile_engine();
    }

    /// F4: permission host key for a tab (Space-scoped via
    /// `permission_db_host`; verbatim origin for the global slot).
    fn permission_host_for_tab(&self, tab_id: u64, origin: &str) -> String {
        let key = self.session.space_key_of_tab(tab_id);
        tessera_browser::core::permission_db_host(&key, origin)
    }

    /// F3: look up a stored decision; `Some` auto-answers without
    /// prompting. Private tabs never consult storage (session-only).
    fn stored_permission_decision(
        &self,
        tab_id: u64,
        origin: &str,
        permissions: u32,
        media: bool,
    ) -> Option<bool> {
        // B2 (audit): unknown tab counts as private (fail closed);
        // general (kind 0) and media (kind 1) bit spaces never share
        // a row — the masks mean different things.
        if !self
            .session
            .tab_by_id(tab_id)
            .is_some_and(|tab| !tab.private)
        {
            return None;
        }
        let host = self.permission_host_for_tab(tab_id, origin);
        let kind = i64::from(media);
        self.profile.as_ref().and_then(|store| {
            store
                .permission_decision_at(&host, kind, permissions, now_ms())
                .ok()
                .flatten()
        })
    }

    /// F3: persist an answered decision (Space-scoped host).
    /// Private tabs are never persisted (F21).
    fn record_permission_decision(
        &mut self,
        tab_id: u64,
        origin: &str,
        permissions: u32,
        media: bool,
        granted: bool,
    ) {
        if !self
            .session
            .tab_by_id(tab_id)
            .is_some_and(|tab| !tab.private)
        {
            return;
        }
        let host = self.permission_host_for_tab(tab_id, origin);
        let kind = i64::from(media);
        if let Some(store) = self.profile.as_mut() {
            let _ = store.record_permission(&host, kind, permissions, granted, now_ms());
        }
    }

    /// F3 "Forget this site": clear cookies + HTTP cache (scoped
    /// context), stored permission decisions, and history visits
    /// for the tab's current origin + Space only.
    pub(crate) fn forget_site_for_tab(
        &mut self,
        tab_id: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self.session.tab_by_id(tab_id) else {
            return;
        };
        // M2 (audit): private tabs have no persistent site data to
        // forget; targeting the persistent context from a private
        // tab would break isolation expectations.
        if tab.private {
            self.show_toast("Private tabs keep nothing to forget".to_owned());
            return;
        }
        // B1 (audit): permission rows are keyed by the full CEF
        // origin ("https://host"), so forget must derive keys from
        // the same representation — bare host_of() matched nothing.
        let origin_url = origin_of_url(&tab.url);
        let Some(origin_url) = origin_url else {
            self.show_toast("Nothing to forget on this page".to_owned());
            return;
        };
        let space_key = self.session.space_key_of_tab(tab_id);
        let perm_host = self.permission_host_for_tab(tab_id, &origin_url);
        if let Some(engine) = &mut self.engine {
            engine.clear_site_data(&origin_url, &space_key);
        }
        if let Some(store) = self.profile.as_mut() {
            let _ = store.delete_permissions_for_host(&perm_host);
            // Visits are stored by full URL: delete both schemes.
            let bare_host = tessera_browser::core::host_of(&tab.url);
            let _ = store.delete_visits_with_prefix(&format!("https://{bare_host}"));
            let _ = store.delete_visits_with_prefix(&format!("http://{bare_host}"));
        }
        self.show_toast(format!(
            "Forgot {} in this workspace",
            tessera_browser::core::host_of(&tab.url)
        ));
        self.sync_omnibox_to_active_tab(window, cx);
        self.sync_engine_host_focus();
    }

    /// Files `tab_id` into `target_area` (core move + toast +
    /// forced dirty + reconcile). Context-changing moves toast the
    /// reload honesty note (the live browser keeps its creation
    /// context until recreated). Returns the core result for tests.
    pub(crate) fn file_tab(
        &mut self,
        tab_id: u64,
        target_area: usize,
    ) -> Result<bool, &'static str> {
        match self.session.move_tab_to_area(tab_id, target_area) {
            Ok(context_changed) => {
                // B3 (audit): a live browser keeps its creation
                // context forever; discard it so recreation lands
                // in the new Space context (the toast is then true).
                if context_changed {
                    if let Some(engine) = &mut self.engine {
                        engine.discard_tab(tab_id);
                    }
                    if let Some(tab) = self.session.tab_mut_by_id_for_feedback(tab_id) {
                        tab.discarded = true;
                    }
                }
                self.show_toast(if context_changed {
                    "Tab moved — page reloads in the new workspace".to_owned()
                } else {
                    "Tab is already there".to_owned()
                });
                let now = now_ms();
                self.mark_session_dirty_forced(now);
                self.reconcile_engine();
                Ok(context_changed)
            }
            Err(reason) => {
                self.show_toast(reason.to_owned());
                Err(reason)
            }
        }
    }

    /// Filing completion for drag/menu paths: `file_tab` plus an
    /// omnibox resync (the active tab may have changed identity).
    pub(crate) fn file_tab_by_drag(
        &mut self,
        tab_id: u64,
        target_area: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.file_tab(tab_id, target_area).is_ok() {
            self.sync_omnibox_to_active_tab(window, cx);
        }
    }

    fn run_context_menu_choice(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        choice: ContextMenuChoice,
    ) {
        let Some(event) = self.take_visible_context_menu() else {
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
                    // Open in a new tab in the active area; privacy
                    // inherits from the source tab (F21-style rule).
                    let private = self
                        .session
                        .tab_by_id(tab_id)
                        .is_some_and(|tab| tab.private);
                    let id = self
                        .session
                        .new_tab_with_url(event.link_url.clone(), private);
                    if private {
                        if let Some(engine) = &mut self.engine {
                            engine.set_tab_private(id);
                        }
                    }
                    let now = now_ms();
                    self.mark_session_dirty(now);
                    self.reconcile_engine();
                    self.sync_omnibox_to_active_tab(window, cx);
                }
                None
            }
            ContextMenuChoice::MoveTabToArea(area) => {
                self.file_tab_by_drag(tab_id, area, window, cx);
                None
            }
            ContextMenuChoice::OpenLinkInArea(area) => {
                if !event.link_url.is_empty() {
                    let private = self
                        .session
                        .tab_by_id(tab_id)
                        .is_some_and(|tab| tab.private);
                    if let Some(id) =
                        self.session
                            .open_tab_in_area(event.link_url.clone(), area, private)
                    {
                        if private {
                            if let Some(engine) = &mut self.engine {
                                engine.set_tab_private(id);
                            }
                        }
                        let now = now_ms();
                        self.mark_session_dirty(now);
                        self.reconcile_engine();
                        if self.session.active_area() == area {
                            self.sync_omnibox_to_active_tab(window, cx);
                        }
                    }
                }
                None
            }
            ContextMenuChoice::DuplicateTab => {
                if self.duplicate_tab(tab_id).is_some() {
                    // Duplicate lands selected in its own area.
                    self.sync_omnibox_to_active_tab(window, cx);
                    self.sync_engine_host_focus();
                }
                None
            }
            ContextMenuChoice::CloseOtherTabs => {
                self.close_other_tabs_for(tab_id);
                self.sync_omnibox_to_active_tab(window, cx);
                self.sync_engine_host_focus();
                None
            }
            ContextMenuChoice::ForgetSite => {
                self.forget_site_for_tab(tab_id, window, cx);
                None
            }
            ContextMenuChoice::OpenImage => None,
            ContextMenuChoice::CopyLink => {
                // F1: clean-copy the link (tracking params stripped
                // unless private/exempt). Prefer the unfiltered URL
                // so cleaning sees the original query.
                let raw = if event.unfiltered_link_url.is_empty() {
                    &event.link_url
                } else {
                    &event.unfiltered_link_url
                };
                if !raw.is_empty() {
                    let cleaned = self.copy_link_url(tab_id, raw);
                    cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(cleaned));
                    self.show_toast("Link address copied".to_owned());
                }
                None
            }
            ContextMenuChoice::CopyImage => {
                // W14 (audit): image rows copy the IMAGE address
                // (source_url), not the wrapping link href. Image
                // bytes copy is not wired; the label says address.
                let raw = &event.source_url;
                if !raw.is_empty() {
                    let cleaned = self.copy_link_url(tab_id, raw);
                    cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(cleaned));
                    self.show_toast("Image address copied".to_owned());
                }
                None
            }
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
        self.close_context_menu_popup(cx);
        let _ = window;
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
        if let PendingPrompt::Permission(event) = &prompt {
            self.record_permission_decision(
                event.tab_id,
                &event.origin.clone(),
                event.permissions,
                event.media,
                approve,
            );
        }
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

    /// Selects the tab with `id` in whichever area owns it.
    /// Returns false when the id is unknown.
    pub fn activate_tab_by_id(&mut self, id: u64) -> bool {
        if let Some(tab_index) = self
            .session
            .default_tabs
            .iter()
            .position(|tab| tab.id == id)
        {
            self.session.active_space = 0;
            self.session.default_active_tab = tab_index;
            let now = now_ms();
            self.mark_session_dirty(now);
            self.reconcile_engine();
            return true;
        }
        for (space_index, space) in self.session.spaces.iter().enumerate() {
            if let Some(tab_index) = space.tabs.iter().position(|tab| tab.id == id) {
                self.session.active_space = space_index + 1;
                self.session.spaces[space_index].active_tab = tab_index;
                let now = now_ms();
                self.mark_session_dirty(now);
                self.reconcile_engine();
                return true;
            }
        }
        false
    }

    /// Activates the open tab whose URL matches `url` exactly; used by
    /// the centered overlay's "Switch to Tab" rows.
    fn activate_tab_by_url(&mut self, url: &str) -> bool {
        let found = self
            .session
            .default_tabs
            .iter()
            .map(|tab| tab.id)
            .chain(
                self.session
                    .spaces
                    .iter()
                    .flat_map(|space| space.tabs.iter().map(|tab| tab.id)),
            )
            .find(|id| {
                self.session
                    .tab_by_id(*id)
                    .is_some_and(|tab| tab.url == url)
            });
        match found {
            Some(id) => self.activate_tab_by_id(id),
            None => false,
        }
    }

    pub fn close_tab_by_id(&mut self, id: u64) {
        self.session.close_tab_by_id(id);
        // D1: shed the closed tab's favicon (private icons are
        // memory-only and die with the tab, F21).
        self.tab_icons.remove(&id);
        self.omnibox_editing = false;
        let now = now_ms();
        self.mark_session_dirty(now);
        self.reconcile_engine();
    }

    /// Reopen the most recently closed tab (Slice C1).
    ///
    /// Session pop + dirty/reconcile + omnibox resync; silent no-op
    /// when the stack is empty. Returns whether a tab reopened.
    pub(crate) fn reopen_closed_tab(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let was_editing = self.omnibox_editing;
        if self.session.reopen_closed_tab().is_none() {
            return false;
        }
        let now = now_ms();
        self.mark_session_dirty(now);
        self.reconcile_engine();
        self.sync_omnibox_to_active_tab(window, cx);
        if was_editing {
            self.leave_omnibox(window, cx);
        }
        self.sync_engine_host_focus();
        true
    }

    /// Duplicate a tab in its own area (Slice C2). Private copies
    /// are marked private engine-side before reconcile.
    pub(crate) fn duplicate_tab(&mut self, tab_id: u64) -> Option<u64> {
        let id = self.session.duplicate_tab(tab_id)?;
        let private = self.session.tab_by_id(id).is_some_and(|tab| tab.private);
        if private {
            if let Some(engine) = &mut self.engine {
                engine.set_tab_private(id);
            }
        }
        let now = now_ms();
        self.mark_session_dirty(now);
        self.reconcile_engine();
        Some(id)
    }

    /// Close every closable tab around `tab_id` in its area
    /// (Slice C2; protections live in core `close_other_tabs`).
    pub(crate) fn close_other_tabs_for(&mut self, tab_id: u64) -> usize {
        let Some(area) = self.session.area_index_of_tab(tab_id) else {
            return 0;
        };
        // W13 (audit): shed icons for tabs about to close.
        let known: Vec<u64> = self.tab_icons.keys().copied().collect();
        let closed = self.session.close_other_tabs(area, tab_id);
        for id in known {
            if self.session.tab_by_id(id).is_none() {
                self.tab_icons.remove(&id);
                self.tab_icon_pngs.remove(&id);
            }
        }
        if closed > 0 {
            let now = now_ms();
            self.mark_session_dirty_forced(now);
            self.reconcile_engine();
        }
        closed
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

    /// Phase 6E: single cleaning decision for shell-originated
    /// URLs. Private tabs and Shields-exempt hosts pass verbatim;
    /// non-http(s) URLs (internal, file, data, view-source) pass
    /// verbatim (scheme matched case-insensitively, since the
    /// omnibox parser preserves typed case). Main-frame page
    /// navigations are cleaned engine-side in `on_before_browse`.
    pub(crate) fn clean_url_for(&self, url: &str, private: bool) -> String {
        if private {
            return url.to_owned();
        }
        let lower = url.to_ascii_lowercase();
        if !(lower.starts_with("http://") || lower.starts_with("https://")) {
            return url.to_owned();
        }
        let exempt = tessera_browser::core::shields::shields_host_key(&lower)
            .and_then(|key| self.shields_cache.get(&key))
            .is_some_and(|ov| ov.disable_param_stripping);
        tessera_browser::core::links::strip_tracking_params(url, exempt)
    }

    /// Active-tab convenience wrapper for `clean_url_for`.
    pub(crate) fn clean_url_for_navigation(&self, url: &str) -> String {
        let private = self.session.active_tab().is_some_and(|tab| tab.private);
        self.clean_url_for(url, private)
    }

    /// F1: copy-link cleaning (context-menu CopyLink + Ctrl+Shift+C).
    /// Same rules as navigation cleaning, evaluated for the tab
    /// the link belongs to (`tab_id`), falling back to active-tab
    /// privacy when the tab is unknown.
    pub(crate) fn copy_link_url(&self, tab_id: u64, url: &str) -> String {
        let private = self.session.tab_by_id(tab_id).map_or_else(
            || self.session.active_tab().is_some_and(|tab| tab.private),
            |tab| tab.private,
        );
        self.clean_url_for(url, private)
    }

    /// F1: copy the active tab's cleaned URL (Ctrl+Shift+C).
    /// Private tabs and non-http(s) pages pass through verbatim
    /// (cleaning is a no-op there); the toast says what happened.
    pub(crate) fn copy_clean_active_url(&mut self, cx: &mut Context<Self>) {
        let Some(tab) = self.session.active_tab().cloned() else {
            return;
        };
        let cleaned = self.copy_link_url(tab.id, &tab.url);
        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(cleaned));
        self.show_toast("Page address copied".to_owned());
    }

    /// Parses `text` with the shared omnibox parser and navigates the
    /// active tab. Returns false for blank input (no navigation).
    pub fn submit_omnibox_text(&mut self, text: &str) -> bool {
        let Some(target) = parse_omnibox(text, SEARCH_TEMPLATE) else {
            return false;
        };
        let url = shell_url_for_target(&target);
        let url = self.clean_url_for_navigation(&url);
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
        let was_editing = self.omnibox_editing;
        self.omnibox_editing = false;
        self.focus_root(window, cx);
        if was_editing {
            // The centered search overlay hid CEF panes; restore them.
            self.reconcile_engine();
        }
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
    /// One slot of the 6 is reserved for an Enable row when one
    /// exists, so discovery survives busy queries (slice 7 D1).
    fn current_suggestions(&self, query: &str) -> Vec<tessera_browser::core::OmniboxSuggestion> {
        let rows = self.command_rows(query);
        let has_enable = rows
            .iter()
            .any(|row| matches!(row.kind, CommandKind::EnableFeature(_)));
        let store_limit = if has_enable { 5 } else { 6 };
        let mut out: Vec<tessera_browser::core::OmniboxSuggestion> = Vec::new();
        let mut enable_row: Option<tessera_browser::core::OmniboxSuggestion> = None;
        for row in rows {
            let suggestion = match row.kind {
                CommandKind::Search => continue,
                CommandKind::EnableFeature(_) => {
                    let s = tessera_browser::core::OmniboxSuggestion {
                        insert: row.url.clone(),
                        title: row.title.clone(),
                        kind: "enable",
                    };
                    if enable_row.is_none() {
                        enable_row = Some(s);
                    }
                    continue;
                }
                _ => tessera_browser::core::OmniboxSuggestion {
                    insert: row.url.clone(),
                    title: row.title.clone(),
                    kind: match row.kind {
                        CommandKind::SwitchTab => "tab",
                        CommandKind::Bookmark => "bookmark",
                        CommandKind::History => "history",
                        CommandKind::Search => "search",
                        CommandKind::EnableFeature(_) => "enable",
                    },
                },
            };
            if out.len() < store_limit {
                out.push(suggestion);
            }
        }
        if let Some(enable) = enable_row {
            out.push(enable);
        }
        out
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
        // 1. Open tabs (default area + all spaces) — switching
        // beats duplicating.
        for tab in self
            .session
            .default_tabs
            .iter()
            .chain(self.session.spaces.iter().flat_map(|space| &space.tabs))
        {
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
        // 4. Step 5 discovery: disabled toggleable features matching
        // the query ("Enable <title>"). Suppressed on private tabs
        // (settings state must not surface in private omnibox, F21).
        if !private {
            for def in tessera_browser::core::settings::enableable_disabled_features(
                &self.settings,
                query.trim(),
            ) {
                // `seen` guard: a tab/bookmark URL literally equal
                // to a feature id must not collide on the sidebar
                // element id ("suggestion-<insert>").
                if !seen.insert(def.id.to_owned()) {
                    continue;
                }
                rows.push(CommandRow {
                    kind: CommandKind::EnableFeature(def.id),
                    title: format!("Enable {}", def.title),
                    detail: def.category.to_owned(),
                    url: def.id.to_owned(),
                    tab_id: None,
                });
            }
        }
        // 5. Search fallback (filtered out of suggestions downstream).
        rows.push(CommandRow {
            kind: CommandKind::Search,
            title: format!("Search for \"{}\"", query.trim()),
            detail: "Search".to_owned(),
            url: query.trim().to_owned(),
            tab_id: None,
        });
        rows
    }

    /// Step 5 slice 7: command-bar discovery click. Enables one
    /// disabled registry feature through the catalog single-writer
    /// path. Never navigates. Forbidden ids error without mutation.
    pub(crate) fn enable_feature_by_id(&mut self, id: &str) -> Result<String, String> {
        self.set_catalog_feature(id, true)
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

    /// Drains validated welcome-bridge actions queued engine-side
    /// and routes each to its live-preview effect (see
    /// `handle_welcome_actions` in `shell/welcome.rs`). No engine
    /// (tests) is a no-op.
    fn drain_welcome_actions(&mut self) {
        // Task 8: worker preview builds wake via EngineWake, which
        // lands here first — poll before draining bridge actions so
        // a confirm in the same wake sees its preview.
        self.poll_welcome_import_results();
        let actions = match &mut self.engine {
            Some(engine) => engine.take_welcome_actions(),
            None => Vec::new(),
        };
        self.handle_welcome_actions(actions);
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
        let already_editing = self.omnibox_editing;
        self.refresh_suggestions();
        self.omnibox_editing = true;
        self.focus.omnibox_focused();
        if let Some(engine) = &self.engine {
            engine.focus_shell();
        }
        self.sync_engine_focus(true);
        let seed = omnibox_seed_text(self.session.active_url());
        if let Some(input) = &self.omnibox {
            input.clone().update(cx, |state, cx| {
                if !already_editing {
                    if state.value() != seed {
                        state.set_value(seed.clone(), window, cx);
                    }
                    if !seed.is_empty() {
                        state.select_all(window, cx);
                    }
                }
                state.focus(window, cx);
            });
        }
        // Hide the CEF child while the centered search overlay is open
        // so the GPUI card is not painted under the native HWND.
        self.reconcile_engine();
        cx.notify();
    }

    /// Pushes the active tab's URL into the input entity after a
    /// tab/space/history change. Engine-originated URL sync arrives
    /// with the Task 4 bridge.
    fn sync_omnibox_to_active_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let seed = omnibox_seed_text(self.session.active_url());
        if let Some(input) = &self.omnibox {
            input.clone().update(cx, |state, cx| {
                if state.value() != seed {
                    state.set_value(seed.clone(), window, cx);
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
            .default_tabs
            .iter()
            .map(|tab| tab.id)
            .chain(
                self.session
                    .spaces
                    .iter()
                    .flat_map(|space| space.tabs.iter().map(|tab| tab.id)),
            )
            .collect();
        // Step 5: welcome overlay or the centered search overlay
        // covers the page area — hide CEF children (no active tab, no
        // panes) while keeping browsers alive in valid_tabs so
        // dismissing restores instantly.
        if self.welcome.is_some() || self.omnibox_editing {
            return (valid_tabs, None, Vec::new());
        }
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
                panes.push((tab.id, self.letterboxed(physical), true));
            }
        }
        panes
    }

    /// Tab-id → Space isolation-key pairs for engine sync
    /// (isolation wiring): every non-private tab keyed by its
    /// owning Space's stable `id:<n>`; private tabs excluded so
    /// they never select a persistent context. Empty keys never
    /// emitted (unknown tabs have none).
    pub(crate) fn space_key_sync_pairs(&self) -> Vec<(u64, String)> {
        self.session
            .default_tabs
            .iter()
            .chain(
                self.session
                    .spaces
                    .iter()
                    .flat_map(|space| space.tabs.iter()),
            )
            .filter(|tab| !tab.private)
            .filter_map(|tab| {
                let key = self.session.space_key_of_tab(tab.id);
                (!key.is_empty()).then_some((tab.id, key))
            })
            .collect()
    }

    /// The dedicated welcome browser is the page surface while
    /// welcome is open (Task 4), unless it load-failed (GPUI
    /// fallback) or no welcome request is outstanding. The
    /// requested check subsumes the engine-present check live (a
    /// request is only recorded through `reconcile_engine`, which
    /// no-ops without an engine), and engineless test shells fall
    /// back to the overlay as they should.
    pub(super) fn use_welcome_browser_pane(&self) -> bool {
        self.welcome.is_some() && !self.welcome_failed && self.welcome_browser_requested.is_some()
    }

    /// Physical page rect for the welcome browser from the measured
    /// content bounds (same plumbing as `single_pane`, letterboxed).
    fn welcome_physical_rect(&self) -> Option<(i32, i32, i32, i32)> {
        let bounds = self.content_bounds?;
        let scale = f64::from(self.window_scale_factor.max(0.01));
        let physical = (
            (bounds.origin.x.to_f64() * scale).round() as i32,
            (bounds.origin.y.to_f64() * scale).round() as i32,
            (bounds.size.width.to_f64() * scale).round() as i32,
            (bounds.size.height.to_f64() * scale).round() as i32,
        );
        Some(self.letterboxed(physical))
    }

    /// Out standing exactly-once welcome-browser request (diagnostic
    /// seam for tests; the reconcile path consumes it).
    #[cfg(test)]
    pub(super) fn outstanding_welcome_request(&self) -> Option<(i32, i32, i32, i32)> {
        self.welcome_browser_requested
    }

    /// Request the welcome browser at the current measured rect.
    /// Returns the rect when this call newly requested it (first-run
    /// state exists before the initial reconcile, so the browser is
    /// created before any restored web tab loads); `None` when the
    /// request is already outstanding at this rect or welcome is
    /// closed/failed. Exactly once per rect.
    pub(super) fn welcome_browser_request(&mut self) -> Option<(i32, i32, i32, i32)> {
        if self.welcome.is_none() || self.welcome_failed {
            return None;
        }
        let rect = self.welcome_physical_rect()?;
        if self.welcome_browser_requested == Some(rect) {
            return None;
        }
        self.welcome_browser_requested = Some(rect);
        Some(rect)
    }

    /// The engine refused welcome creation at issue time: clear the
    /// outstanding request so the next frame retries. The failed
    /// flag is NOT latched here — a refusal (queue-full/shutting
    /// down probe) is transient, unlike a load failure, which is
    /// permanent for this welcome open (`note_welcome_load_failed`).
    /// While clearing, the pane predicate reads "not requested" and
    /// the GPUI overlay covers until the retry lands.
    pub(super) fn note_welcome_browser_failed_create(&mut self) {
        self.welcome_browser_requested = None;
    }

    /// Record a welcome load failure (engine wake): set the fallback
    /// flag and toast once. The welcome state itself stays open so
    /// the GPUI overlay's Skip/Complete work unchanged.
    pub(super) fn note_welcome_load_failed(&mut self, _detail: &str) {
        if self.welcome_failed {
            return;
        }
        self.welcome_failed = true;
        self.welcome_browser_requested = None;
        self.show_toast(
            "Welcome page could not load — showing the setup guide instead.".to_owned(),
        );
    }

    /// Destroy the dedicated welcome browser via the engine close
    /// task and clear the request bookkeeping. Called on every
    /// welcome exit path (complete/skip/open-new-tab/fallback).
    pub(super) fn destroy_welcome_browser_if_any(&mut self) {
        self.welcome_browser_requested = None;
        if let Some(engine) = &mut self.engine {
            engine.destroy_welcome_browser();
        }
    }

    /// Poll the engine welcome load-failure flag (render-frame
    /// fail-safe twin of the wake-path latch): first matching frame
    /// latches the GPUI fallback and toasts once. Returns whether
    /// the fallback was just latched.
    pub(super) fn poll_welcome_load_failure(&mut self) -> bool {
        if self.welcome.is_none() || self.welcome_failed {
            return false;
        }
        let failed = self
            .engine
            .as_mut()
            .is_some_and(|e| e.take_welcome_load_failure());
        if failed {
            self.note_welcome_load_failed("welcome load failed");
            true
        } else {
            false
        }
    }

    /// Test seam (fix round 1): report an engine-side welcome load
    /// failure exactly as the wake/poll paths consume it — latch the
    /// fallback via the same `note_welcome_load_failed` call both
    /// paths use. Production code reaches this only through
    /// `poll_welcome_load_failure` (which first consumes the engine
    /// flag via `take_welcome_load_failure`).
    #[cfg(test)]
    pub(super) fn note_welcome_load_failed_from_engine(&mut self) {
        if self.welcome.is_none() || self.welcome_failed {
            return;
        }
        self.note_welcome_load_failed("welcome load failed");
    }

    pub fn reconcile_engine(&mut self) {
        let (valid_tabs, active, panes) = self.reconcile_inputs();
        let active_ref = active.as_ref().map(|(id, url)| (*id, url.as_str()));
        // No engine attached: skip derivation entirely (reconcile
        // is per-frame; allocating pairs would be pure waste).
        if self.engine.is_none() {
            return;
        }
        let keys = self.space_key_sync_pairs();
        // Task 4: while welcome is open (and not load-failed), the
        // dedicated welcome browser owns the page rect. Request it
        // exactly once per rect; a refusal clears the request so a
        // later frame retries, and the GPUI overlay covers in the
        // meantime. ORDER (fix round 1): the welcome create task is
        // posted BEFORE engine.reconcile, so the welcome browser
        // exists (created/visible state on the CEF UI thread queue)
        // before any restored web tab reconcile could load a tab
        // (first-run: no surprising network on welcome). While
        // welcome is open, reconcile_inputs yields no active tab and
        // no panes, so the tab reconcile itself hides all tab
        // browsers — order matters only for the create-before-load
        // guarantee, which this preserves.
        let welcome_rect = if self.welcome.is_some() && !self.welcome_failed {
            self.welcome_browser_request()
        } else {
            None
        };
        let mut create_refused = false;
        if let Some(engine) = self.engine.as_mut() {
            if let Some(rect) = welcome_rect {
                create_refused = !engine.create_welcome_browser(rect, self.dark_mode);
            }
            engine.sync_space_keys(&keys);
            engine.reconcile(&valid_tabs, active_ref, &panes);
        }
        if create_refused {
            // Creation refused (shutting down / queue failed): clear
            // the outstanding request and fall back to the overlay.
            // (Runs after the borrow drops; the tab reconcile above
            // already hid tab panes, so no web tab paints meanwhile.)
            self.note_welcome_browser_failed_create();
        }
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
            || self.ext_popup_open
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
        // `close_context_menu_popup` needs a `Context`; the popup
        // window itself is destroyed by the app teardown.
        self.context_menu_popup_request = None;
        self.context_menu_popup = None;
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

impl BrowserShell {
    /// Zen-style centered search overlay rendered over the page area
    /// while the omnibox owns focus. `reconcile_inputs` hides the CEF
    /// panes during edit mode so this GPUI card is never covered by
    /// the native child HWND.
    fn render_omnibox_overlay(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let Some(input) = &self.omnibox else {
            return div().into_any_element();
        };
        let query = input.read(cx).value().to_owned();
        let suggestions = self.current_suggestions(&query);
        let mut card = v_flex()
            .w_full()
            .max_w(px(620.0))
            .p_2()
            .gap_1()
            .rounded(px(crate::theme::RADIUS_PANEL))
            .bg(theme.popover)
            .text_color(theme.popover_foreground)
            .border_1()
            .border_color(theme.border)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        card = card.child(Input::new(input).large().cleanable(true).w_full().prefix(
            crate::tarn_icon::icon(
                crate::tarn_icon::Icon::Search,
                crate::tarn_icon::ICON_MEDIUM,
                theme.muted_foreground.into(),
            ),
        ));
        if !suggestions.is_empty() {
            let mut list = v_flex().gap_1().pt_1();
            for suggestion in suggestions {
                let insert = suggestion.insert.clone();
                let kind = suggestion.kind;
                let title = suggestion_title(&suggestion.title, &suggestion.insert);
                let trailing = suggestion_trailing(kind, &suggestion.insert);
                let glyph = suggestion_glyph(kind);
                list = list.child(
                    div()
                        .id(format!("overlay-suggestion-{}", suggestion.insert))
                        .h(px(40.0))
                        .flex()
                        .items_center()
                        .gap_3()
                        .px_3()
                        .rounded(px(crate::theme::RADIUS_ROW))
                        .cursor_pointer()
                        .hover(|style| style.bg(theme.sidebar_accent))
                        .on_click(cx.listener(move |this, _event, window, cx| {
                            if kind == "enable" {
                                match this.enable_feature_by_id(&insert) {
                                    Ok(summary) => this.show_toast(summary),
                                    Err(err) => this.show_toast(format!("Not enabled: {err}")),
                                }
                                this.leave_omnibox(window, cx);
                                this.sync_engine_focus(false);
                            } else if kind == "tab" {
                                // "Switch to Tab" rows activate the
                                // existing tab instead of navigating a
                                // duplicate URL into the active one.
                                if this.activate_tab_by_url(&insert) {
                                    this.sync_omnibox_to_active_tab(window, cx);
                                }
                                this.leave_omnibox(window, cx);
                                this.sync_engine_host_focus();
                            } else {
                                this.enter_omnibox(&insert);
                                this.leave_omnibox(window, cx);
                                this.sync_engine_focus(false);
                            }
                            cx.notify();
                        }))
                        .child(crate::tarn_icon::icon(
                            glyph,
                            crate::tarn_icon::ICON,
                            theme.muted_foreground.into(),
                        ))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_size(px(13.0))
                                .child(title.to_owned()),
                        )
                        .child(
                            div()
                                .flex_none()
                                .text_size(px(11.0))
                                .text_color(theme.muted_foreground)
                                .child(trailing),
                        ),
                );
            }
            card = card.child(list);
        }
        div()
            .id("omnibox-overlay")
            .absolute()
            .inset_0()
            .flex()
            .flex_col()
            .items_center()
            .justify_start()
            .pt(px(96.0))
            .px(px(24.0))
            .bg(theme.overlay)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _event, window, cx| {
                    this.leave_omnibox(window, cx);
                    this.sync_engine_host_focus();
                    cx.notify();
                }),
            )
            .child(card)
            .into_any_element()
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
        // Task 4: welcome load-failure latch runs every frame so a
        // failed welcome load can never sit as a blank pane even if
        // its wake was missed (the wake path latches first when it
        // arrives; this is the fail-safe).
        if self.poll_welcome_load_failure() {
            cx.notify();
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
        // D1-D3: pump per-tab feedback (loading/audible/muted/icons)
        // into session + icon cache before rendering rows.
        self.sync_tab_feedback();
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
                    for tab in self.session.default_tabs.iter_mut().chain(
                        self.session
                            .spaces
                            .iter_mut()
                            .flat_map(|space| space.tabs.iter_mut()),
                    ) {
                        if tab.id == tab_id {
                            tab.discarded = true;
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
        // Belt-and-braces: a menu popup whose prompt vanished through
        // any path (tab switch, queue retention) must not linger.
        if self.context_menu_popup_request.is_some()
            && !matches!(self.visible_prompt(), Some(PendingPrompt::ContextMenu(_)))
        {
            self.close_context_menu_popup(cx);
        }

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
        let mut page_stack = div()
            .relative()
            .flex()
            .flex_1()
            .min_h_0()
            .child(self.render_page_area(cx).into_any_element());
        if self.omnibox_editing {
            page_stack = page_stack.child(self.render_omnibox_overlay(cx).into_any_element());
        }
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
                        ))
                        .child(div().flex_1().window_control_area(WindowControlArea::Drag))
                        .child(Self::window_controls(window.is_maximized(), false, cx)),
                )
            })
            .child(self.render_prompt_strip(cx).into_any_element())
            .child(self.render_find_bar(cx).into_any_element())
            .child(self.render_toasts(cx).into_any_element())
            .child(page_stack);
        let mut body = h_flex().flex_1().min_h_0().w_full().items_stretch();
        if self.sidebar_visible {
            body = body.child(
                self.render_sidebar(window.is_maximized(), cx)
                    .into_any_element(),
            );
        }
        body = body.child(right_column);

        // Maximized windows bleed past the monitor work area (upstream
        // `gpui_platform_windows` adds frame thickness without clamping), and
        // an auto-hidden taskbar overlaps the bottom edge. Inset the shell
        // content so the sidebar footer and page card stay clear of the
        // taskbar; windowed windows keep their exact layout.
        let clip_insets = if window.is_maximized() {
            match extract_win32_hwnd(window) {
                Ok(hwnd) => crate::window_clip::maximized_insets_for_hwnd(
                    hwnd,
                    f64::from(window.scale_factor()),
                ),
                Err(_) => crate::window_clip::WorkAreaInsets::default(),
            }
        } else {
            crate::window_clip::WorkAreaInsets::default()
        };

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
            .on_action(cx.listener(|this, _: &ReopenClosedTab, window, cx| {
                this.reopen_closed_tab(window, cx);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &CopyCleanUrl, _window, cx| {
                this.copy_clean_active_url(cx);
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
                if this.dismiss_context_menu(window, cx) {
                    // Context menu owns Esc while it is open.
                } else {
                    match escape_route(
                        this.ext_popup_open,
                        this.welcome.is_some(),
                        this.omnibox_editing,
                        this.find_visible,
                    ) {
                        EscapeRoute::DismissExtPopup => {
                            this.close_ext_popup(window, cx);
                        }
                        EscapeRoute::AbandonWelcome => {
                            // Esc priority: welcome abandon beats find close.
                            // abandon_welcome restores the CEF seam.
                            this.abandon_welcome();
                            cx.notify();
                        }
                        EscapeRoute::DismissOmnibox => {
                            this.leave_omnibox(window, cx);
                            this.sync_engine_host_focus();
                            cx.notify();
                        }
                        EscapeRoute::CloseFind => this.close_find(window, cx),
                        EscapeRoute::Noop => {}
                    }
                }
            }))
            .flex()
            .flex_col()
            .relative()
            .size_full()
            .pl(px(clip_insets.left))
            .pt(px(clip_insets.top))
            .pr(px(clip_insets.right))
            .pb(px(clip_insets.bottom))
            .bg(crate::theme::window_ground(background))
            .text_color(foreground)
            .child(body)
            .when_some(self.render_ext_popup_layer(cx), |this, overlay| {
                this.child(overlay)
            })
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
    fn settings_body_wrapper_bounds_and_clips_scroll_content() {
        // Regression (owner screenshot 2026-12-25): the tall Features
        // catalog painted over the global preset pills because the
        // settings-column wrapper did not bound/clip its child height.
        // Pin the wrapper chain in `render_settings_page` so removing
        // either constraint fails here instead of shipping overlap.
        let pages = include_str!("pages.rs");
        let anchor = pages
            .find(".child(self.settings_section_body(cx))")
            .expect("settings body wrapper present in pages.rs");
        let window = &pages[anchor.saturating_sub(400)..anchor];
        assert!(
            window.contains(".min_h_0()"),
            "settings body wrapper must carry min_h_0()"
        );
        assert!(
            window.contains(".overflow_hidden()"),
            "settings body wrapper must carry overflow_hidden()"
        );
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

    // ---- Phase 6E: tracking-param stripping wiring ----

    #[test]
    fn clean_url_strips_on_non_private_and_skips_private() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        assert_eq!(
            shell.clean_url_for_navigation("https://e.example/?a=1&utm_source=x"),
            "https://e.example/?a=1"
        );
        shell.new_private_tab();
        assert_eq!(
            shell.clean_url_for_navigation("https://e.example/?a=1&utm_source=x"),
            "https://e.example/?a=1&utm_source=x",
            "private tabs are never rewritten"
        );
    }

    #[test]
    fn clean_url_respects_shields_cache_exemption() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        shell.shields_cache.insert(
            "example.com".to_owned(),
            tessera_browser::core::shields::SiteShieldsOverride {
                disable_param_stripping: true,
                ..Default::default()
            },
        );
        assert_eq!(
            shell.clean_url_for_navigation("https://EXAMPLE.com/?gclid=9&a=1"),
            "https://EXAMPLE.com/?gclid=9&a=1",
            "per-site exemption keeps params (host key normalized)"
        );
        assert_eq!(
            shell.clean_url_for_navigation("HTTPS://example.com/?gclid=9&a=1"),
            "HTTPS://example.com/?gclid=9&a=1",
            "uppercase scheme still finds the exemption (parser preserves typed case)"
        );
        assert_eq!(
            shell.clean_url_for_navigation("https://other.example/?gclid=9&a=1"),
            "https://other.example/?a=1"
        );
        // Non-http(s) URLs always pass through verbatim.
        assert_eq!(
            shell.clean_url_for_navigation("file:///C:/x?utm_source=1"),
            "file:///C:/x?utm_source=1"
        );
        assert_eq!(
            shell.clean_url_for_navigation("view-source:https://e.example/?utm_source=1"),
            "view-source:https://e.example/?utm_source=1"
        );
    }

    #[test]
    fn submit_omnibox_strips_tracking_params() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        assert!(shell.submit_omnibox_text("https://e.example/?a=1&fbclid=x&utm_medium=y"));
        assert_eq!(shell.session.active_url(), "https://e.example/?a=1");
    }

    #[test]
    fn copy_link_url_strips_unless_exempt_and_never_on_private() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        let tab_id = active_id(&shell);
        assert_eq!(
            shell.copy_link_url(tab_id, "https://e.example/?si=abc&keep=1"),
            "https://e.example/?keep=1"
        );
        shell.shields_cache.insert(
            "e.example".to_owned(),
            tessera_browser::core::shields::SiteShieldsOverride {
                disable_param_stripping: true,
                ..Default::default()
            },
        );
        assert_eq!(
            shell.copy_link_url(tab_id, "https://e.example/?si=abc&keep=1"),
            "https://e.example/?si=abc&keep=1",
            "exempt host copies verbatim"
        );
        let private_id = shell.new_private_tab();
        assert_eq!(
            shell.copy_link_url(private_id, "https://e.example/?si=abc&keep=1"),
            "https://e.example/?si=abc&keep=1",
            "private tab copies verbatim"
        );
    }

    // ---- Step 5 slice 5: feature catalog decisions ----

    #[test]
    fn catalog_section_switches_and_search_filters() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        assert!(shell.open_settings_section(SettingsSection::Features));
        assert_eq!(shell.settings_section, SettingsSection::Features);
        assert_eq!(shell.catalog_rows("").len(), 18, "empty query lists all");
        assert_eq!(shell.catalog_rows("cookies").len(), 1);
        assert_eq!(
            shell.catalog_rows("cookies")[0].id,
            "block_third_party_cookies"
        );
        assert!(shell.catalog_rows("zzz-no-match").is_empty());
        shell.set_catalog_query("privacy");
        assert!(!shell.catalog_rows(&shell.catalog_query).is_empty());
    }

    // ---- Step 5 slice 6: Space management decisions ----

    #[test]
    fn spaces_section_switches() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        assert!(shell.open_settings_section(SettingsSection::Spaces));
        assert_eq!(shell.settings_section, SettingsSection::Spaces);
        assert_eq!(shell.space_editor(), SpaceEditor::None);
    }

    #[test]
    fn create_space_named_adds_selects_and_marks_dirty() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        shell.open_space_create();
        assert_eq!(shell.space_editor(), SpaceEditor::Create);
        assert_eq!(shell.session.spaces.len(), 0, "fresh starter: zero named");
        assert!(shell.create_space_named("  Deep Work  "));
        assert_eq!(shell.session.spaces.len(), 1);
        let created = shell.session.spaces.last().expect("created");
        assert_eq!(created.name, "Deep Work");
        assert_eq!(created.tabs.len(), 1, "seed tab present");
        assert_eq!(
            shell.session.active_space, 1,
            "new Space selected (area 1; 0 is default)"
        );
        assert_eq!(
            shell.session.active_named_space().map(|s| s.name.as_str()),
            Some("Deep Work")
        );
        assert_eq!(shell.space_editor(), SpaceEditor::None, "editor cleared");
        assert!(shell.save_due(now_ms() + 500), "create marks dirty");
        // Blank name fails closed without mutation.
        let count = shell.session.spaces.len();
        assert!(!shell.create_space_named("   "));
        assert_eq!(shell.session.spaces.len(), count);
    }

    #[test]
    fn rename_space_at_keeps_id_and_rejects_blank() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        assert!(shell.create_space_named("Research"));
        assert!(shell.create_space_named("Personal"));
        let id_before = shell.session.spaces[1].id;
        shell.open_space_rename(1);
        assert_eq!(shell.space_editor(), SpaceEditor::Rename(id_before));
        assert!(shell.rename_space_at(1, "Archive"));
        assert_eq!(shell.session.spaces[1].name, "Archive");
        assert_eq!(
            shell.session.spaces[1].id, id_before,
            "id stable across rename"
        );
        assert_eq!(shell.space_editor(), SpaceEditor::None);
        assert!(!shell.rename_space_at(1, "  "), "blank rejected");
        assert!(!shell.rename_space_at(99, "Nope"), "missing rejected");
    }

    #[test]
    fn delete_space_at_guards_last_and_clears_editor() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        assert!(shell.create_space_named("One"));
        assert!(shell.create_space_named("Two"));
        assert!(shell.create_space_named("Three"));
        let third_id = shell.session.spaces[2].id;
        shell.open_space_delete_confirm(2);
        assert_eq!(shell.space_editor(), SpaceEditor::DeleteConfirm(third_id));
        assert!(shell.delete_space_at(2));
        assert_eq!(shell.session.spaces.len(), 2);
        assert_eq!(shell.space_editor(), SpaceEditor::None);
        assert!(shell.delete_space_at(0));
        assert_eq!(shell.session.spaces.len(), 1);
        // Last NAMED Space is deletable now (default area remains).
        assert!(shell.delete_space_at(0));
        assert!(shell.session.spaces.is_empty());
        assert_eq!(shell.session.active_area(), 0, "lands on default area");
        assert!(!shell.delete_space_at(0), "no named Space left to delete");
        assert!(shell.save_due(now_ms() + 500));
    }

    #[test]
    fn cancel_space_editor_clears_without_changes() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        shell.open_space_create();
        let before = shell.session.clone();
        shell.cancel_space_editor();
        assert_eq!(shell.space_editor(), SpaceEditor::None);
        assert_eq!(shell.session, before);
    }

    #[test]
    fn failed_delete_keeps_confirm_editor_open() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        assert!(shell.create_space_named("Only"));
        let only_id = shell.session.spaces[0].id;
        shell.space_editor_state = SpaceEditor::DeleteConfirm(only_id);
        // Out-of-range delete fails; the confirm stays open.
        assert!(!shell.delete_space_at(99), "missing Space refused");
        assert_eq!(
            shell.space_editor(),
            SpaceEditor::DeleteConfirm(only_id),
            "failed delete keeps the confirm open"
        );
    }

    #[test]
    fn open_editors_guard_invalid_indices() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        shell.open_space_rename(99);
        assert_eq!(shell.space_editor(), SpaceEditor::None);
        shell.open_space_delete_confirm(99);
        assert_eq!(shell.space_editor(), SpaceEditor::None);
        // One named Space: delete confirm DOES open (named Spaces
        // are deletable down to zero; the default area remains).
        assert!(shell.create_space_named("Only"));
        shell.open_space_delete_confirm(0);
        assert_eq!(
            shell.space_editor(),
            SpaceEditor::DeleteConfirm(shell.session.spaces[0].id)
        );
    }

    #[test]
    fn submit_space_editor_routes_create_and_rename() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        shell.open_space_create();
        assert!(shell.submit_space_editor("Via Submit"));
        assert_eq!(shell.session.spaces.len(), 1);
        assert_eq!(shell.space_editor(), SpaceEditor::None);
        assert_eq!(
            shell.toasts.back().map(String::as_str),
            Some("Space created")
        );
        // Blank submit on a fresh editor: fails, stays open, no toast.
        shell.open_space_create();
        let toasts_before = shell.toasts.len();
        assert!(!shell.submit_space_editor("   "));
        assert_eq!(shell.space_editor(), SpaceEditor::Create);
        assert_eq!(shell.toasts.len(), toasts_before);
        shell.cancel_space_editor();
        let index = shell.session.spaces.len() - 1;
        let id = shell.session.spaces[index].id;
        shell.open_space_rename(index);
        assert_eq!(shell.space_editor(), SpaceEditor::Rename(id));
        assert!(shell.submit_space_editor("Renamed Via Submit"));
        assert_eq!(shell.session.spaces[index].name, "Renamed Via Submit");
        assert_eq!(
            shell.toasts.back().map(String::as_str),
            Some("Space renamed")
        );
    }

    #[test]
    fn space_metadata_edits_mark_dirty_from_private_active_tab() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        shell.new_private_tab();
        assert!(
            shell.session.active_tab().is_some_and(|tab| tab.private),
            "precondition: private tab active"
        );
        // Plain dirty-marking is suppressed on private tabs...
        shell.mark_session_dirty(now_ms());
        assert!(
            !shell.save_due(now_ms() + 500),
            "private tab path suppresses"
        );
        // ...but Space metadata edits must still persist.
        shell.session.create_space("Research");
        shell.session.create_space("Personal");
        assert!(shell.rename_space_at(1, "Still Saved"));
        assert!(shell.save_due(now_ms() + 500), "rename marks dirty forced");
        shell.saver.clear();
        assert!(shell.delete_space_at(1));
        assert!(shell.save_due(now_ms() + 500), "delete marks dirty forced");
    }

    #[test]
    fn set_catalog_feature_toggles_only_target_bool() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        assert!(shell.settings.privacy.block_ads_trackers);
        let summary = shell
            .set_catalog_feature("block_ads_trackers", false)
            .expect("bool toggle");
        assert!(
            summary.contains("block_ads_trackers") && summary.contains("false"),
            "{summary}"
        );
        assert!(!shell.settings.privacy.block_ads_trackers);
        assert!(shell.settings.privacy.https_first, "siblings untouched");
        assert!(shell.save_due(now_ms() + 500), "toggle marks dirty");
        // Non-toggle / invariant / unknown rows error without mutation.
        for id in ["sandbox", "protect_activity", "density", "devtools", "nope"] {
            let before = shell.settings.clone();
            assert!(
                shell.set_catalog_feature(id, true).is_err(),
                "{id} must error"
            );
            assert_eq!(shell.settings, before, "{id} must not mutate");
        }
    }

    #[test]
    fn catalog_badge_text_is_honest_per_row_kind() {
        let shell = BrowserShell::new_for_test(Session::starter());
        assert_eq!(
            shell.catalog_badge_text(feature_def("sandbox").expect("row")),
            "Core invariant — always on · Local only"
        );
        assert_eq!(
            shell.catalog_badge_text(feature_def("devtools").expect("row")),
            "Security-sensitive opt-in — off · Local only · Not implemented"
        );
        assert_eq!(
            shell.catalog_badge_text(feature_def("density").expect("row")),
            "Not a toggle — managed in Appearance · UI only"
        );
        let on = shell.catalog_badge_text(feature_def("https_first").expect("row"));
        assert!(on.contains("On"), "bool row shows state: {on}");
        let off_shell = {
            let mut s = BrowserShell::new_for_test(Session::starter());
            s.settings.privacy.https_first = false;
            s
        };
        let off = off_shell.catalog_badge_text(feature_def("https_first").expect("row"));
        assert!(off.contains("Off"), "bool row shows state: {off}");
    }

    #[test]
    fn apply_catalog_preset_preserves_user_fields_and_marks_matching() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        shell.settings.appearance.language = "de".to_owned();
        shell.settings.privacy.history_retention =
            tessera_browser::core::settings::HistoryRetention::Days7;
        shell
            .apply_catalog_preset(FeaturePreset::Calm)
            .expect("preset applies");
        assert_eq!(shell.settings.appearance.language, "de");
        assert_eq!(
            shell.settings.privacy.history_retention,
            tessera_browser::core::settings::HistoryRetention::Days7
        );
        assert_eq!(
            shell.settings.appearance.density,
            Density::Compact,
            "Calm seed density applies"
        );
        assert!(
            shell.settings.welcome_completed,
            "preset completes welcome flag"
        );
        assert_eq!(
            feature_preset_matching(&shell.settings),
            Some(FeaturePreset::Calm)
        );
        assert!(shell.save_due(now_ms() + 500));
    }

    // ---- Step 5 slice 4: welcome overlay state ----

    use tessera_browser::core::settings::{
        feature_def, feature_preset_matching, welcome_origin_settings, welcome_preset_settings,
        BrowserOrigin, FeaturePreset,
    };

    use super::welcome::{welcome_needed, WelcomeChoice};

    #[test]
    fn welcome_defaults_hidden_and_rerun_opens_without_changes() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        assert!(
            shell.welcome.is_none(),
            "no welcome in test shell by default"
        );
        let settings_before = shell.settings.clone();
        let active_before = shell.session.active_space;
        shell.open_welcome_rerun();
        assert!(shell.welcome.is_some(), "re-run opens welcome");
        assert_eq!(
            shell.settings, settings_before,
            "opening writes no settings"
        );
        assert_eq!(shell.session.active_space, active_before);
        assert!(
            !shell.save_due(now_ms()),
            "opening does not dirty session save"
        );
    }

    #[test]
    fn abandon_welcome_writes_nothing_and_clears_state() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        shell.open_welcome_rerun();
        let settings_before = shell.settings.clone();
        shell.abandon_welcome();
        assert!(shell.welcome.is_none());
        assert_eq!(shell.settings, settings_before, "abandon must not persist");
        assert!(!shell.settings.welcome_completed, "skip leaves flag false");
        assert!(!shell.save_due(now_ms()), "abandon does not dirty session");
        assert!(shell.toasts.is_empty(), "abandon shows no toast");
    }

    #[test]
    fn apply_welcome_preset_without_store_applies_candidate_and_clears() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        shell.settings.appearance.language = "de".to_owned();
        shell.open_welcome_rerun();
        let result = shell.apply_welcome_choice(WelcomeChoice::Preset(FeaturePreset::Calm));
        assert!(
            result.is_ok(),
            "no-store apply succeeds locally: {result:?}"
        );
        assert!(shell.welcome.is_none(), "success clears welcome");
        assert!(shell.settings.welcome_completed);
        assert_eq!(
            shell.settings.appearance.language, "de",
            "user language preserved around seed"
        );
        assert_eq!(shell.settings.appearance.density, Density::Compact);
        assert!(shell.save_due(now_ms() + 500), "apply marks session dirty");
    }

    #[test]
    fn apply_welcome_origin_without_store_applies_pack() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        shell.settings.privacy.block_ads_trackers = false;
        shell.settings.appearance.reduce_motion = true;
        shell.open_welcome_rerun();
        let result = shell.apply_welcome_choice(WelcomeChoice::Origin(BrowserOrigin::ArcZen));
        assert!(result.is_ok(), "{result:?}");
        assert!(shell.welcome.is_none());
        assert!(shell.settings.welcome_completed);
        assert!(
            shell.settings.privacy.block_ads_trackers,
            "origin tags blockers on"
        );
        assert!(
            !shell.settings.appearance.reduce_motion,
            "untagged origin row off"
        );
    }

    #[test]
    fn welcome_candidate_matches_core_helpers() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        shell.settings.appearance.ui_zoom = 1.5;
        for choice in [
            WelcomeChoice::Preset(FeaturePreset::Everything),
            WelcomeChoice::Origin(BrowserOrigin::ChromeEdge),
        ] {
            let expected = match choice {
                WelcomeChoice::Preset(p) => welcome_preset_settings(&shell.settings, p),
                WelcomeChoice::Origin(o) => welcome_origin_settings(&shell.settings, o),
            };
            assert_eq!(shell.welcome_candidate(choice), expected, "{choice:?}");
        }
    }

    #[test]
    fn welcome_detail_toggles_only_matching_choice() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        shell.open_welcome_rerun();
        let calm = WelcomeChoice::Preset(FeaturePreset::Calm);
        shell.toggle_welcome_detail(calm);
        assert_eq!(shell.welcome.as_ref().expect("open").details, Some(calm));
        shell.toggle_welcome_detail(WelcomeChoice::Origin(BrowserOrigin::ArcZen));
        assert_eq!(
            shell.welcome.as_ref().expect("open").details,
            Some(WelcomeChoice::Origin(BrowserOrigin::ArcZen))
        );
        shell.toggle_welcome_detail(WelcomeChoice::Origin(BrowserOrigin::ArcZen));
        assert_eq!(shell.welcome.as_ref().expect("open").details, None);
    }

    // ---- Task 3: live preview (snapshot / candidate / restore / persist) ----

    use tessera_browser::core::settings::MemorySaverMode;
    use tessera_browser::core::welcome_action::WelcomeAction;

    fn welcome_temp_store(
        name: &str,
    ) -> Result<(SettingsStore, std::path::PathBuf), Box<dyn std::error::Error>> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "tessera-welcome-{name}-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir)?;
        let path = dir.join("settings.json");
        Ok((SettingsStore::new(path.clone()), path))
    }

    fn welcome_preview_shell(
        name: &str,
        mut initial: Settings,
    ) -> Result<(BrowserShell, std::path::PathBuf), Box<dyn std::error::Error>> {
        let (store, path) = welcome_temp_store(name)?;
        store.apply_and_persist(&mut initial, "preset", |_| String::new())?;
        let mut shell = BrowserShell::new_for_test(Session::starter());
        shell.settings = initial;
        shell.settings_store = Some(store);
        shell.open_welcome_rerun();
        Ok((shell, path))
    }

    fn pinned_essentials_for(shell: &BrowserShell, host: &str) -> Vec<u64> {
        shell
            .session
            .default_tabs
            .iter()
            .chain(shell.session.spaces.iter().flat_map(|space| &space.tabs))
            .filter(|tab| tab.pinned && tessera_browser::core::host_of(&tab.url) == host)
            .map(|tab| tab.id)
            .collect()
    }

    #[expect(
        clippy::permissions_set_readonly_false,
        reason = "test cleanup restores write access to the temp settings file so it can be deleted"
    )]
    fn cleanup_welcome_dir(path: &std::path::Path) {
        if let Ok(mut perms) = std::fs::metadata(path).map(|m| m.permissions()) {
            perms.set_readonly(false);
            let _ = std::fs::set_permissions(path, perms);
        }
        if let Some(parent) = path.parent() {
            let _ = std::fs::remove_dir_all(parent);
        }
    }

    #[test]
    fn welcome_preview_preset_changes_memory_not_disk_and_skip_restores(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let mut initial = Settings::default();
        initial.appearance.language = "de".to_owned();
        let (mut shell, path) = welcome_preview_shell("preview", initial.clone())?;
        let disk_before = std::fs::read(&path)?;
        assert!(
            shell.welcome_preview.is_some(),
            "opening welcome snapshots settings"
        );

        shell.handle_welcome_actions(vec![WelcomeAction::PreviewPreset("calm".to_owned())]);
        assert_eq!(
            shell.settings.appearance.density,
            Density::Compact,
            "Calm preview compacts the real sidebar density"
        );
        assert!(
            !shell.settings.welcome_completed,
            "preview does not complete welcome"
        );
        assert_eq!(shell.settings.appearance.language, "de");
        assert_eq!(
            std::fs::read(&path)?,
            disk_before,
            "preview is memory-only: settings file byte-identical"
        );

        shell.handle_welcome_actions(vec![WelcomeAction::Skip]);
        assert_eq!(
            shell.settings, initial,
            "skip restores the snapshot exactly"
        );
        assert!(
            shell.welcome.is_some() && shell.welcome_preview.is_some(),
            "page skip rolls back but retains the welcome for Essentials"
        );
        assert_eq!(std::fs::read(&path)?, disk_before, "skip writes nothing");
        cleanup_welcome_dir(&path);
        Ok(())
    }

    #[test]
    fn welcome_preview_complete_persists_candidate_and_retains_page(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let (mut shell, path) = welcome_preview_shell("complete", Settings::default())?;
        shell.handle_welcome_actions(vec![WelcomeAction::PreviewPreset("calm".to_owned())]);
        shell.handle_welcome_actions(vec![WelcomeAction::Complete]);
        assert!(shell.settings.welcome_completed, "complete sets the flag");
        assert_eq!(shell.settings.appearance.density, Density::Compact);
        assert!(
            shell.welcome.is_some() && shell.welcome_preview.is_none(),
            "complete persists, drops the snapshot, retains welcome for the done screen"
        );
        let disk = shell
            .settings_store
            .as_ref()
            .expect("store attached")
            .load()
            .settings;
        assert_eq!(disk, shell.settings, "persisted candidate matches memory");
        assert!(disk.welcome_completed);
        assert!(
            shell.toasts.is_empty(),
            "successful bridge complete is silent: {:?}",
            shell.toasts
        );
        cleanup_welcome_dir(&path);
        Ok(())
    }

    /// Task 8 fixture: welcome open, a fake Chrome profile dir with
    /// two bookmarks (no History DB — bookmarks-only preview), and
    /// an in-memory profile store attached.
    fn import_fixture_shell(
        name: &str,
    ) -> Result<(BrowserShell, std::path::PathBuf), Box<dyn std::error::Error>> {
        let (mut shell, settings_path) = welcome_preview_shell(name, Settings::default())?;
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "tessera-import-{name}-{}-{nanos}",
            std::process::id()
        ));
        let profile = root.join(r"User Data\Default");
        std::fs::create_dir_all(&profile)?;
        std::fs::write(
            profile.join("Bookmarks"),
            r#"{"roots":{"bookmark_bar":{"type":"folder","name":"Bookmarks bar","children":[
                {"type":"url","name":"Work Site","url":"https://work.example/"},
                {"type":"folder","name":"Deep","children":[
                    {"type":"url","name":"Deep Page","url":"https://deep.example/page"}]}
            ]},"other":{"type":"folder","name":"Other","children":[]},"synced":{"type":"folder","name":"Mobile","children":[]}},"version":1}"#,
        )?;
        if let Some(state) = &mut shell.welcome {
            state.browsers = vec![tessera_browser::platform::browser_detect::DetectedBrowser {
                origin: BrowserOrigin::ChromeEdge,
                display_name: "Google Chrome",
                exe_found: false,
                profile_dir: Some(root.join("User Data")),
                kind: tessera_browser::platform::browser_detect::BrowserKind::Chromium,
            }];
        }
        shell.profile = Some(ProfileStore::open(&root.join("profile.db")).expect("store opens"));
        cleanup_welcome_dir(&settings_path);
        Ok((shell, root))
    }

    fn poll_until_import_preview(shell: &mut BrowserShell) {
        for _ in 0..500 {
            shell.poll_welcome_import_results();
            if shell
                .welcome_preview
                .as_ref()
                .is_some_and(|p| p.import_preview.is_some())
            {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("import preview never landed");
    }

    #[test]
    fn welcome_import_confirm_without_preview_is_noop_error(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let (mut shell, root) = import_fixture_shell("nopreview")?;
        shell.handle_welcome_actions(vec![WelcomeAction::ImportConfirm(vec![
            "bookmarks".to_owned()
        ])]);
        assert!(
            shell.toasts.iter().any(|t| t.contains("not built")),
            "confirm without a preview explains itself: {:?}",
            shell.toasts
        );
        let store = shell.profile.as_ref().expect("store attached");
        assert!(
            store.list_bookmarks()?.is_empty(),
            "no-op confirm writes nothing"
        );
        assert!(shell
            .welcome_preview
            .as_ref()
            .expect("welcome open")
            .import_preview
            .is_none());
        shell.profile = None;
        std::fs::remove_dir_all(&root)?;
        Ok(())
    }

    #[test]
    fn welcome_import_preview_then_confirm_applies_only_ticked(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let (mut shell, root) = import_fixture_shell("ticked")?;
        let source_before = std::fs::read(root.join(r"User Data\Default\Bookmarks"))?;
        shell.handle_welcome_actions(vec![WelcomeAction::ImportPreviewRequest(
            "chromeedge".to_owned(),
        )]);
        poll_until_import_preview(&mut shell);
        let preview = shell
            .welcome_preview
            .as_ref()
            .expect("welcome open")
            .import_preview
            .clone()
            .expect("preview built off-thread");
        assert_eq!(
            preview.bookmarks_availability,
            tessera_browser::platform::browser_import::ImportAvailability::Available(2)
        );
        let blocked_reason = match &preview.cookies {
            tessera_browser::platform::browser_import::ImportAvailability::Blocked(reason) => {
                *reason
            }
            other => panic!("cookies must be Blocked in preview, got {other:?}"),
        };

        shell.handle_welcome_actions(vec![WelcomeAction::ImportConfirm(vec![
            "bookmarks".to_owned(),
            "cookies".to_owned(),
        ])]);
        let store = shell.profile.as_ref().expect("store attached");
        assert_eq!(
            store.list_bookmarks()?.len(),
            2,
            "ticked bookmarks landed in Library"
        );
        assert!(
            store.recent_visits(10)?.is_empty(),
            "unticked history wrote nothing"
        );
        assert!(
            shell.toasts.iter().any(|t| t.contains("2 bookmarks")),
            "toast reports the applied count: {:?}",
            shell.toasts
        );

        // Blocked category in a direct confirm report carries the
        // model's reason verbatim (page payload shows the same).
        let report = shell.confirm_welcome_import(&["cookies".to_owned()])?;
        assert_eq!(report.cookies.applied, 0);
        assert_eq!(report.cookies.reason, Some(blocked_reason));
        // Source fixture bytes untouched by preview + confirm
        // (full-bytes comparison, captured before the preview).
        let after = std::fs::read(root.join(r"User Data\Default\Bookmarks"))?;
        assert_eq!(after, source_before, "source Bookmarks byte-identical");
        shell.profile = None;
        std::fs::remove_dir_all(&root)?;
        Ok(())
    }

    #[test]
    fn welcome_import_failed_rebuild_clears_stale_preview() -> Result<(), Box<dyn std::error::Error>>
    {
        let (mut shell, root) = import_fixture_shell("stale")?;
        shell.handle_welcome_actions(vec![WelcomeAction::ImportPreviewRequest(
            "chromeedge".to_owned(),
        )]);
        poll_until_import_preview(&mut shell);
        assert!(
            shell
                .welcome_preview
                .as_ref()
                .expect("welcome open")
                .import_preview
                .is_some(),
            "preview A built"
        );

        // Rebuild B for an undetected browser fails — the stale
        // preview A must be cleared, not left confirmable.
        shell.handle_welcome_actions(vec![WelcomeAction::ImportPreviewRequest(
            "vivaldi".to_owned(),
        )]);
        assert!(
            shell
                .welcome_preview
                .as_ref()
                .expect("welcome open")
                .import_preview
                .is_none(),
            "failed rebuild clears the stale preview"
        );

        shell.handle_welcome_actions(vec![WelcomeAction::ImportConfirm(vec![
            "bookmarks".to_owned()
        ])]);
        assert!(
            shell.toasts.iter().any(|t| t.contains("not built")),
            "confirm after failed rebuild errors: {:?}",
            shell.toasts
        );
        let store = shell.profile.as_ref().expect("store attached");
        assert!(
            store.list_bookmarks()?.is_empty(),
            "stale preview A was never applied"
        );
        shell.profile = None;
        std::fs::remove_dir_all(&root)?;
        Ok(())
    }

    #[test]
    fn welcome_import_confirm_without_profile_store_errors_without_counts(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let (mut shell, root) = import_fixture_shell("noprofile")?;
        shell.handle_welcome_actions(vec![WelcomeAction::ImportPreviewRequest(
            "chromeedge".to_owned(),
        )]);
        poll_until_import_preview(&mut shell);
        shell.profile = None;
        shell.handle_welcome_actions(vec![WelcomeAction::ImportConfirm(vec![
            "bookmarks".to_owned()
        ])]);
        assert!(
            shell
                .toasts
                .iter()
                .any(|t| t.contains("Profile store unavailable")),
            "failure is surfaced by toast: {:?}",
            shell.toasts
        );
        assert!(
            !shell
                .toasts
                .iter()
                .any(|t| t.contains("bookmarks imported")),
            "an error claims no applied counts: {:?}",
            shell.toasts
        );
        shell.profile = None;
        std::fs::remove_dir_all(&root)?;
        Ok(())
    }

    #[test]
    fn welcome_import_preview_without_detected_profile_errors(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let (mut shell, root) = import_fixture_shell("nodetect")?;
        shell.handle_welcome_actions(vec![WelcomeAction::ImportPreviewRequest(
            "vivaldi".to_owned(),
        )]);
        assert!(
            shell.toasts.iter().any(|t| t.contains("no profile found")),
            "undetected browser explains itself: {:?}",
            shell.toasts
        );
        assert!(shell
            .welcome_preview
            .as_ref()
            .expect("welcome open")
            .import_preview
            .is_none());
        shell.profile = None;
        std::fs::remove_dir_all(&root)?;
        Ok(())
    }

    #[test]
    fn welcome_import_preview_exact_id_resolves_exact_source(
    ) -> Result<(), Box<dyn std::error::Error>> {
        // Two browsers sharing the ChromeEdge origin: the exact id
        // (`edge`) must resolve the Edge profile, not the first
        // ChromeEdge entry (Chrome). The legacy group id still
        // resolves by origin (first match).
        let (mut shell, root) = import_fixture_shell("exactedge")?;
        let edge_root = root.join("Edge User Data");
        std::fs::create_dir_all(&edge_root)?;
        if let Some(state) = &mut shell.welcome {
            state
                .browsers
                .push(tessera_browser::platform::browser_detect::DetectedBrowser {
                    origin: BrowserOrigin::ChromeEdge,
                    display_name: "Microsoft Edge",
                    exe_found: false,
                    profile_dir: Some(edge_root.clone()),
                    kind: tessera_browser::platform::browser_detect::BrowserKind::Chromium,
                });
        }
        shell.request_welcome_import_preview("edge");
        poll_until_import_preview(&mut shell);
        let preview = shell
            .welcome_preview
            .as_ref()
            .expect("welcome open")
            .import_preview
            .as_ref()
            .expect("preview built");
        assert_eq!(
            preview.source.display_name, "Microsoft Edge",
            "exact id resolves its own source"
        );
        assert_eq!(preview.source.profile_dir, edge_root);
        shell.profile = None;
        std::fs::remove_dir_all(&root)?;
        Ok(())
    }

    #[test]
    fn welcome_preview_custom_reset_and_origin() -> Result<(), Box<dyn std::error::Error>> {
        let initial = Settings {
            welcome_completed: true, // re-run welcome
            ..Settings::default()
        };
        let (mut shell, path) = welcome_preview_shell("custom", initial.clone())?;
        shell.handle_welcome_actions(vec![WelcomeAction::PreviewCustom {
            density: "compact".to_owned(),
            saver: "aggressive".to_owned(),
        }]);
        assert_eq!(shell.settings.appearance.density, Density::Compact);
        assert_eq!(
            shell.settings.performance.memory_saver,
            MemorySaverMode::Aggressive
        );
        assert!(shell.settings.welcome_completed, "snapshot flag preserved");

        shell.handle_welcome_actions(vec![WelcomeAction::ResetPreview]);
        assert_eq!(shell.settings, initial, "reset restores the snapshot live");
        assert!(
            shell.welcome.is_some() && shell.welcome_preview.is_some(),
            "reset keeps welcome open"
        );

        shell.handle_welcome_actions(vec![WelcomeAction::PreviewOrigin(
            "braveprivacy".to_owned(),
        )]);
        assert!(
            shell.settings.privacy.block_ads_trackers,
            "origin preview applies its pack in memory"
        );
        assert!(shell.settings.welcome_completed);
        cleanup_welcome_dir(&path);
        Ok(())
    }

    #[test]
    fn welcome_complete_against_read_only_file_stays_open_unchanged(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let (mut shell, path) = welcome_preview_shell("readonly", Settings::default())?;
        let disk_before = std::fs::read(&path)?;
        let mut perms = std::fs::metadata(&path)?.permissions();
        perms.set_readonly(true);
        std::fs::set_permissions(&path, perms)?;

        shell.handle_welcome_actions(vec![WelcomeAction::PreviewPreset("calm".to_owned())]);
        let previewed = shell.settings.clone();
        shell.handle_welcome_actions(vec![WelcomeAction::Complete]);

        assert!(
            shell.welcome.is_some() && shell.welcome_preview.is_some(),
            "persist failure leaves the welcome open"
        );
        assert_eq!(
            shell.settings, previewed,
            "persist failure leaves in-memory settings unchanged"
        );
        assert!(!shell.settings.welcome_completed);
        assert_eq!(
            std::fs::read(&path)?,
            disk_before,
            "settings file on disk unchanged"
        );
        assert!(
            shell
                .toasts
                .iter()
                .any(|t| t.contains("Welcome choice not saved")),
            "failure is explained by toast: {:?}",
            shell.toasts
        );
        cleanup_welcome_dir(&path);
        Ok(())
    }

    #[test]
    fn welcome_complete_retains_browser_for_done_screen_then_open_clears(
    ) -> Result<(), Box<dyn std::error::Error>> {
        // Confirmed completion: a successful page Complete persists
        // but RETAINS the welcome state/browser so the page can show
        // its done screen from the host's success push. Indulge
        // (open_new_tab) is what then tears the welcome down.
        let (mut shell, path) = welcome_preview_shell("retained", Settings::default())?;
        shell.handle_welcome_actions(vec![WelcomeAction::Complete]);
        assert!(shell.settings.welcome_completed, "choice persisted");
        assert!(
            shell.welcome.is_some(),
            "welcome retained for the done screen (browser stays alive)"
        );
        assert!(
            shell.welcome_preview.is_none(),
            "preview snapshot consumed by the confirmed save"
        );
        shell.handle_welcome_actions(vec![WelcomeAction::OpenNewTab]);
        assert!(
            shell.welcome.is_none(),
            "Indulge after confirmed save closes the welcome"
        );
        cleanup_welcome_dir(&path);
        Ok(())
    }

    #[test]
    fn welcome_skip_restores_snapshot_but_retains_page() -> Result<(), Box<dyn std::error::Error>> {
        // Page Skip (→ Essentials step): preview candidates are
        // rolled back host-side, but the welcome page + preview stay
        // open so the Essentials step runs inside the page and its
        // Finish persists through the confirmed-complete path.
        let initial = Settings::default();
        let (mut shell, path) = welcome_preview_shell("skipretain", initial.clone())?;
        shell.handle_welcome_actions(vec![WelcomeAction::PreviewCustom {
            density: "compact".to_owned(),
            saver: "aggressive".to_owned(),
        }]);
        assert_eq!(shell.settings.appearance.density, Density::Compact);
        shell.handle_welcome_actions(vec![WelcomeAction::Skip]);
        assert_eq!(
            shell.settings, initial,
            "skip rolls back preview candidates"
        );
        assert!(
            shell.welcome.is_some() && shell.welcome_preview.is_some(),
            "skip keeps the welcome page alive for Essentials"
        );
        assert!(!shell.settings.welcome_completed, "skip persists nothing");
        cleanup_welcome_dir(&path);
        Ok(())
    }

    #[test]
    fn welcome_first_run_requests_browser_once_before_reconcile() {
        // Task 4: with the first-run predicate true, the shell must
        // record the welcome-browser request (exactly once per rect)
        // before any reconcile could load a restored web tab —
        // reconcile_engine posts the welcome create task BEFORE
        // engine.reconcile (fix round 1 ordering) — and the
        // dedicated-pane predicate must hold while it is active.
        let mut shell = BrowserShell::new_for_test(Session::starter());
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
        shell.welcome = Some(super::welcome::WelcomeState::new());
        shell.welcome_preview = Some(super::welcome::WelcomePreview::new(shell.settings.clone()));
        assert!(
            shell.welcome_browser_request().is_some(),
            "first-run state requests the welcome browser"
        );
        assert_eq!(
            shell.outstanding_welcome_request(),
            Some((15, 30, 150, 300)),
            "physical rect from the measured page bounds"
        );
        assert!(
            shell.use_welcome_browser_pane(),
            "engine welcome active -> dedicated pane, not the GPUI overlay"
        );
        shell.note_welcome_browser_failed_create();
        assert!(
            !shell.use_welcome_browser_pane(),
            "creation failure falls back to the GPUI overlay"
        );
        assert!(
            shell.outstanding_welcome_request().is_none(),
            "failed create clears the outstanding request so a later frame retries"
        );
        // Exactly-once: repeated requests at the same rect do not
        // re-request.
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
        let _ = shell.welcome_browser_request();
        let again = shell.welcome_browser_request();
        assert!(again.is_none(), "same rect requested exactly once");
    }

    #[test]
    fn welcome_load_failure_wake_shows_gpui_overlay() {
        // Load-failure wake -> fallback flag set, GPUI overlay shown,
        // toast shown exactly once, welcome snapshot state preserved
        // so Skip/Complete still work from the overlay. Drives the
        // same latch the wake/poll paths use (note_welcome_load_failed
        // via the engine-consume seam).
        let mut shell = BrowserShell::new_for_test(Session::starter());
        shell.open_welcome_rerun();
        shell.note_welcome_load_failed_from_engine();
        assert!(shell.welcome_failed, "load failure sets the fallback flag");
        assert!(
            !shell.use_welcome_browser_pane(),
            "fallback shows the GPUI overlay instead of a blank pane"
        );
        assert!(shell.welcome.is_some(), "GPUI overlay state stays open");
        let failed_toasts = shell
            .toasts
            .iter()
            .filter(|t| t.contains("Welcome page could not load"))
            .count();
        assert_eq!(failed_toasts, 1, "toast shown once: {:?}", shell.toasts);
        shell.note_welcome_load_failed_from_engine();
        let failed_toasts = shell
            .toasts
            .iter()
            .filter(|t| t.contains("Welcome page could not load"))
            .count();
        assert_eq!(failed_toasts, 1, "repeated failure wakes stay silent");
    }

    #[test]
    fn welcome_poll_without_engine_reports_no_failure() {
        // The poll seam with no engine attached (test shell) must be
        // a silent no-op: no fallback latch, no toast. The engine
        // consume leg (take_welcome_load_failure) is covered by the
        // engine-side unit tests; this pins the shell-side contract.
        let mut shell = BrowserShell::new_for_test(Session::starter());
        shell.open_welcome_rerun();
        assert!(!shell.poll_welcome_load_failure());
        assert!(!shell.welcome_failed);
        assert!(shell.toasts.is_empty());
    }

    #[test]
    fn welcome_drain_stops_after_terminal_action() {
        // Ruling 3: after a terminal Skip/Complete/OpenNewTab in the
        // same batch, later actions must not run (a queued
        // PreviewPreset would resurrect preview state over the
        // restored snapshot / confirmed save).
        let mut shell = BrowserShell::new_for_test(Session::starter());
        let snapshot = shell.settings.clone();
        shell.open_welcome_rerun();
        shell.handle_welcome_actions(vec![
            WelcomeAction::Skip,
            WelcomeAction::PreviewPreset("calm".to_owned()),
        ]);
        assert_eq!(
            shell.settings, snapshot,
            "actions after Skip in the same batch must not preview"
        );
        assert!(
            shell.welcome.is_some(),
            "page skip retains the welcome for the Essentials step"
        );
    }

    #[test]
    fn welcome_drain_stops_after_complete_and_open_new_tab() {
        // Ruling 3 (fix round 1): Complete and OpenNewTab are terminal
        // too — a PreviewPreset queued after either must not run.
        // No-store shell: Complete applies locally and retains the
        // welcome page for the done screen (Indulge closes it).
        let mut shell = BrowserShell::new_for_test(Session::starter());
        shell.open_welcome_rerun();
        shell.handle_welcome_actions(vec![
            WelcomeAction::Complete,
            WelcomeAction::PreviewPreset("calm".to_owned()),
        ]);
        assert!(
            shell.settings.welcome_completed,
            "Complete persisted locally"
        );
        assert!(
            shell.welcome.is_some(),
            "Complete retains welcome for the done screen"
        );
        assert_ne!(
            shell.settings.appearance.density,
            Density::Compact,
            "post-Complete preview must not run (Calm seed is Compact; default is Comfortable)"
        );

        let mut shell = BrowserShell::new_for_test(Session::starter());
        let tabs_before = shell.session.total_tabs();
        shell.open_welcome_rerun();
        shell.handle_welcome_actions(vec![
            WelcomeAction::OpenNewTab,
            WelcomeAction::PreviewPreset("calm".to_owned()),
        ]);
        assert_eq!(
            shell.session.total_tabs(),
            tabs_before + 1,
            "OpenNewTab opened exactly one tab"
        );
        assert_ne!(
            shell.settings.appearance.density,
            Density::Compact,
            "post-OpenNewTab preview must not run (Calm is Compact)"
        );
    }

    #[test]
    fn welcome_toggle_essential_creates_one_pinned_tab_and_tracks_it() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        let active_before = active_id(&shell);
        shell.open_welcome_rerun();
        shell.handle_welcome_actions(vec![WelcomeAction::ToggleEssential(vec![
            "github.com".to_owned()
        ])]);
        let pinned = pinned_essentials_for(&shell, "github.com");
        assert_eq!(pinned.len(), 1, "toggle on creates exactly one pinned tab");
        assert_eq!(
            shell
                .welcome_preview
                .as_ref()
                .expect("preview open")
                .created_tab_ids,
            pinned,
            "created id is tracked for skip/reset removal"
        );
        let tab = shell.session.tab_by_id(pinned[0]).expect("pinned tab");
        assert!(
            tab.pinned && tab.discarded,
            "essential stays unloaded until opened"
        );
        assert_eq!(
            active_id(&shell),
            active_before,
            "pinning must not select it"
        );
        // Toggle off (empty checked list) removes exactly the created tab.
        shell.handle_welcome_actions(vec![WelcomeAction::ToggleEssential(Vec::new())]);
        assert!(pinned_essentials_for(&shell, "github.com").is_empty());
        assert!(shell
            .welcome_preview
            .as_ref()
            .expect("preview still open")
            .created_tab_ids
            .is_empty());
    }

    #[test]
    fn welcome_add_essential_idempotent_and_skip_removes_created_only() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        // Pre-existing pin (before welcome opens): never tracked.
        let pre = shell
            .session
            .open_pinned_essential_tab("example.com")
            .expect("pre-existing pin");
        shell.open_welcome_rerun();
        shell.handle_welcome_actions(vec![
            WelcomeAction::AddEssential("news.ycombinator.com".to_owned()),
            WelcomeAction::AddEssential("news.ycombinator.com".to_owned()),
            WelcomeAction::ToggleEssential(vec![
                "example.com".to_owned(),
                "news.ycombinator.com".to_owned(),
            ]),
        ]);
        assert_eq!(
            pinned_essentials_for(&shell, "news.ycombinator.com").len(),
            1,
            "repeated add/toggle creates no duplicate"
        );
        assert_eq!(
            pinned_essentials_for(&shell, "example.com"),
            vec![pre],
            "pre-existing pin is not duplicated by toggle-on"
        );
        assert_eq!(
            shell
                .welcome_preview
                .as_ref()
                .expect("preview open")
                .created_tab_ids
                .len(),
            1,
            "only the welcome-created tab is tracked"
        );
        // Restart-preview removes created tabs live, keeps pre-existing.
        shell.handle_welcome_actions(vec![WelcomeAction::ResetPreview]);
        assert!(pinned_essentials_for(&shell, "news.ycombinator.com").is_empty());
        assert_eq!(pinned_essentials_for(&shell, "example.com"), vec![pre]);
        assert!(shell.welcome_preview.is_some(), "reset keeps welcome open");
        // Re-add, then page Skip (rollback, page retained): created gone.
        shell.handle_welcome_actions(vec![WelcomeAction::AddEssential(
            "news.ycombinator.com".to_owned(),
        )]);
        assert_eq!(
            pinned_essentials_for(&shell, "news.ycombinator.com").len(),
            1
        );
        shell.handle_welcome_actions(vec![WelcomeAction::Skip]);
        assert!(
            pinned_essentials_for(&shell, "news.ycombinator.com").is_empty(),
            "abandon removes all created essentials"
        );
        assert_eq!(
            pinned_essentials_for(&shell, "example.com"),
            vec![pre],
            "skip rollback leaves pre-existing pins untouched"
        );
        assert!(
            shell.welcome_preview.is_some(),
            "page skip retains the preview for the Essentials step"
        );
    }

    #[test]
    fn welcome_complete_keeps_created_essentials_pinned() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        shell.open_welcome_rerun();
        shell.handle_welcome_actions(vec![
            WelcomeAction::ToggleEssential(vec!["github.com".to_owned()]),
            WelcomeAction::Complete,
        ]);
        assert!(shell.welcome_preview.is_none(), "complete closes preview");
        assert_eq!(
            pinned_essentials_for(&shell, "github.com").len(),
            1,
            "completed essentials persist as pinned tabs"
        );
    }

    #[test]
    fn welcome_open_new_tab_after_complete_short_circuits_persist(
    ) -> Result<(), Box<dyn std::error::Error>> {
        // Ruling 2: OpenNewTab after a successful Complete (no preview
        // open, welcome_completed already true) must not re-persist —
        // a transient disk failure must not suppress the new tab.
        let (mut shell, path) = welcome_preview_shell("indulge", Settings::default())?;
        shell.handle_welcome_actions(vec![WelcomeAction::PreviewPreset("calm".to_owned())]);
        shell.handle_welcome_actions(vec![WelcomeAction::Complete]);
        assert!(shell.settings.welcome_completed);
        assert!(shell.welcome_preview.is_none());
        let disk_after_complete = std::fs::read(&path)?;
        // Make the settings file unwritable: a re-persist would fail.
        let mut perms = std::fs::metadata(&path)?.permissions();
        perms.set_readonly(true);
        std::fs::set_permissions(&path, perms)?;
        let tabs_before = shell.session.total_tabs();
        shell.handle_welcome_actions(vec![WelcomeAction::OpenNewTab]);
        assert_eq!(
            shell.session.total_tabs(),
            tabs_before + 1,
            "Indulge opens a tab without re-persisting"
        );
        assert_eq!(
            std::fs::read(&path)?,
            disk_after_complete,
            "no re-persist happened on the short-circuit path"
        );
        cleanup_welcome_dir(&path);
        Ok(())
    }

    #[test]
    fn welcome_needed_predicate_table() {
        // (existed, notice, completed, store) -> visible at startup
        assert!(
            welcome_needed(false, false, false, true),
            "brand-new install"
        );
        assert!(
            !welcome_needed(true, false, false, true),
            "existing valid migrates"
        );
        assert!(
            !welcome_needed(true, true, false, true),
            "corrupt file: notice, no welcome"
        );
        assert!(
            !welcome_needed(false, false, true, true),
            "already completed"
        );
        assert!(
            !welcome_needed(false, false, false, false),
            "no store: never"
        );
    }

    #[test]
    fn reconcile_inputs_hide_panes_while_welcome_open() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        let (valid, active, panes) = shell.reconcile_inputs();
        assert!(
            !valid.is_empty() && active.is_some(),
            "baseline visible: {valid:?}"
        );
        let _ = panes;
        shell.open_welcome_rerun();
        let (valid, active, panes) = shell.reconcile_inputs();
        assert!(!valid.is_empty(), "tabs stay valid (browsers kept alive)");
        assert!(active.is_none(), "no active CEF tab under overlay");
        assert!(panes.is_empty(), "no panes while welcome covers page area");
        // Skip/Esc path must restore the seam (reviewer finding 1):
        // inputs flip back to a visible active tab after abandon.
        shell.abandon_welcome();
        let (_valid, active, _panes) = shell.reconcile_inputs();
        assert!(active.is_some(), "abandon restores active tab inputs");
    }

    // ---- Isolation wiring: space_key_sync_pairs derivation ----

    #[test]
    fn space_key_sync_pairs_map_tabs_to_stable_ids() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        assert!(shell.create_space_named("Research"));
        assert!(shell.create_space_named("Personal"));
        let pairs = shell.space_key_sync_pairs();
        // Default-area tabs produce NO pair: they stay on the global
        // CEF context (empty-key path). Every named-Space tab is
        // keyed by its Space's stable id.
        let default_tabs: Vec<u64> = shell
            .session
            .default_tabs
            .iter()
            .map(|tab| tab.id)
            .collect();
        assert!(!default_tabs.is_empty());
        let isolated_tabs = shell.session.total_tabs() - default_tabs.len();
        assert_eq!(pairs.len(), isolated_tabs, "{pairs:?}");
        for tab_id in &default_tabs {
            assert!(
                pairs.iter().all(|(id, _)| id != tab_id),
                "default tab {tab_id} must not sync a persistent key"
            );
            assert_eq!(
                shell.session.space_key_of_tab(*tab_id),
                "",
                "default area key is empty (global)"
            );
        }
        for (tab_id, key) in &pairs {
            let expected = shell.session.space_key_of_tab(*tab_id);
            assert!(
                !expected.is_empty(),
                "isolated tab {tab_id} must have a key"
            );
            assert_eq!(key, &expected, "tab {tab_id} keyed by owning Space id");
            assert!(key.starts_with("id:"), "stable id key: {key}");
            assert_ne!(*key, "id:0", "no sentinel keys emitted");
        }
        // Keys follow Space identity, not row position: every tab in
        // an isolated Space shares that Space's key, and Spaces differ.
        let isolated_space = &shell.session.spaces[0];
        let isolated_key = tessera_browser::core::space_isolation_key(isolated_space.id);
        for tab in &isolated_space.tabs {
            assert!(
                pairs
                    .iter()
                    .any(|(id, key)| *id == tab.id && *key == isolated_key),
                "tab {} in isolated Space",
                tab.id
            );
        }
        let third_key = tessera_browser::core::space_isolation_key(shell.session.spaces[1].id);
        assert_ne!(isolated_key, third_key);
    }

    #[test]
    fn space_key_sync_pairs_stable_under_space_reorder() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        assert!(shell.create_space_named("Research"));
        assert!(shell.create_space_named("Personal"));
        let before = shell.space_key_sync_pairs();
        // Reverse Space order (simulates restored/reordered session):
        // per-tab keys must be identical — identity follows Space id.
        shell.session.spaces.reverse();
        let after = shell.space_key_sync_pairs();
        let mut before_sorted = before.clone();
        let mut after_sorted = after.clone();
        before_sorted.sort();
        after_sorted.sort();
        assert_eq!(before_sorted, after_sorted, "keys survive reorder");
    }

    #[test]
    fn space_key_sync_pairs_skip_private_tabs() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        // Private tab in an ISOLATED Space: only the `tab.private`
        // filter can exclude it (its Space key is non-empty).
        let area = shell.session.create_space("Research").expect("creates");
        shell.session.switch_space(area);
        let syncable_before = shell.space_key_sync_pairs().len();
        let private_id = shell.new_private_tab();
        let pairs = shell.space_key_sync_pairs();
        assert_eq!(
            pairs.len(),
            syncable_before,
            "private tab excluded: {pairs:?}"
        );
        assert!(
            pairs.iter().all(|(id, _)| *id != private_id),
            "private id {private_id} must not sync a persistent key"
        );
        assert!(pairs.iter().all(|(_, key)| !key.is_empty()));
    }

    #[test]
    fn space_key_sync_pairs_cover_created_space_seed_tab() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        assert!(shell.create_space_named("Isolated"));
        let created = shell.session.spaces.last().expect("created space");
        let seed_id = created.tabs[0].id;
        let expected = tessera_browser::core::space_isolation_key(created.id);
        let pairs = shell.space_key_sync_pairs();
        assert!(
            pairs
                .iter()
                .any(|(id, key)| *id == seed_id && *key == expected),
            "seed tab {seed_id} must sync {expected}: {pairs:?}"
        );
    }

    #[test]
    fn space_key_sync_pairs_drop_deleted_space_tabs() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        assert!(shell.create_space_named("One"));
        assert!(shell.create_space_named("Two"));
        assert!(shell.create_space_named("Three"));
        let deleted_tab_ids: Vec<u64> = shell.session.spaces[2]
            .tabs
            .iter()
            .map(|tab| tab.id)
            .collect();
        assert!(shell.delete_space_at(2));
        let pairs = shell.space_key_sync_pairs();
        for tab_id in &deleted_tab_ids {
            assert!(
                pairs.iter().all(|(id, _)| id != tab_id),
                "deleted tab {tab_id} must not remain in sync payload"
            );
        }
        assert_eq!(
            pairs.len(),
            shell.session.total_tabs() - shell.session.default_tabs.len(),
            "only isolated Spaces' tabs remain"
        );
    }

    #[test]
    fn activating_tab_by_id_selects_it() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        shell.new_tab();
        let target = shell.session.active_area_tabs()[0].id;
        assert_ne!(target, active_id(&shell));
        assert!(shell.activate_tab_by_id(target));
        assert_eq!(active_id(&shell), target);
    }

    #[test]
    fn closing_active_tab_follows_session_semantics() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        shell.new_tab();
        let closing = active_id(&shell);
        let count_before = shell.session.active_area_tabs().len();
        shell.close_tab_by_id(closing);
        assert_eq!(
            shell.session.active_area_tabs().len(),
            count_before - 1,
            "tab removed"
        );
        assert_ne!(active_id(&shell), closing, "a sibling tab becomes active");

        // Closing a Space's only tab replaces it with a fresh New Tab.
        let mut solo = BrowserShell::new_for_test(Session::starter());
        let area = solo.session.create_space("Solo").expect("creates");
        solo.switch_space(area);
        let only = active_id(&solo);
        solo.close_tab_by_id(only);
        assert_eq!(solo.session.active_area_tabs().len(), 1);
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
        let area = shell.session.create_space("Research").expect("creates");
        shell.switch_space(area);
        assert_eq!(
            shell.session.active_named_space().map(|s| s.name.as_str()),
            Some("Research")
        );
        assert_eq!(
            shell.session.active_named_space().map(|s| s.active_tab),
            Some(0),
            "space keeps its own remembered active tab"
        );
    }

    #[test]
    fn switch_to_default_area_selects_default_tab() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        let default_id = shell.session.default_tabs[0].id;
        let area = shell.session.create_space("Research").expect("creates");
        shell.switch_space(area);
        assert_ne!(active_id(&shell), default_id);
        shell.switch_space(0);
        assert_eq!(shell.session.active_area(), 0);
        assert_eq!(active_id(&shell), default_id, "default tab reselected");
        assert!(shell.session.default_area_enabled());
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

    fn context_menu_event(request_id: u64, tab_id: u64, x: i32, y: i32) -> ContextMenuEvent {
        ContextMenuEvent {
            request_id,
            tab_id,
            x,
            y,
            link_url: String::new(),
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
        }
    }

    #[test]
    fn context_menu_geometry_anchors_at_click_and_clamps_to_window() {
        // Mid-page click: the compact panel's top-left sits at the click
        // point, translated into window coordinates through the page origin.
        let mid = dialogs::place_context_menu(
            Some((279.0, 8.0)),
            (200, 150),
            (240.0, 320.0),
            (1280.0, 800.0),
            8.0,
        );
        assert_eq!(mid.left, 479.0, "left edge follows the click point");
        assert_eq!(mid.top, 158.0, "top edge follows the click point");
        assert_eq!(mid.width, 240.0, "panel stays compact, not full-width");
        assert_eq!(mid.max_height, 784.0, "scrollable height fits the window");

        // Right edge: the menu shifts left instead of running off-screen.
        let right = dialogs::place_context_menu(
            Some((279.0, 8.0)),
            (990, 100),
            (240.0, 320.0),
            (1280.0, 800.0),
            8.0,
        );
        assert_eq!(right.left, 1032.0);
        assert_eq!(right.top, 108.0);

        // Bottom edge: the menu shifts up so all rows stay inside the window.
        let bottom = dialogs::place_context_menu(
            Some((279.0, 8.0)),
            (200, 750),
            (240.0, 320.0),
            (1280.0, 800.0),
            8.0,
        );
        assert_eq!(bottom.left, 479.0);
        assert_eq!(bottom.top, 472.0);

        // Top-left negative drift is clamped to the margin.
        let corner = dialogs::place_context_menu(
            Some((0.0, 0.0)),
            (-20, -10),
            (240.0, 320.0),
            (1280.0, 800.0),
            8.0,
        );
        assert_eq!(corner.left, 8.0);
        assert_eq!(corner.top, 8.0);

        // Tiny window: the panel narrows and gets a bounded scroll height.
        let tiny = dialogs::place_context_menu(
            Some((0.0, 0.0)),
            (10, 10),
            (240.0, 320.0),
            (200.0, 150.0),
            8.0,
        );
        assert_eq!(tiny.width, 184.0);
        assert_eq!(tiny.left, 8.0);
        assert_eq!(tiny.top, 8.0);
        assert_eq!(tiny.max_height, 134.0);

        // Missing page bounds fall back to window-relative coordinates.
        let fallback =
            dialogs::place_context_menu(None, (100, 90), (240.0, 320.0), (1280.0, 800.0), 8.0);
        assert_eq!(fallback.left, 100.0);
        assert_eq!(fallback.top, 90.0);
        let fallback_clamped =
            dialogs::place_context_menu(None, (5000, 5000), (240.0, 320.0), (1280.0, 800.0), 8.0);
        assert_eq!(fallback_clamped.left, 1032.0);
        assert_eq!(fallback_clamped.top, 472.0);
    }

    #[test]
    fn context_menu_page_origin_accounts_for_letterbox_inset() {
        let bounds = Some(Bounds {
            origin: gpui_kit::point(px(10.0), px(20.0)),
            size: gpui_kit::size(px(1000.0), px(500.0)),
        });
        assert_eq!(
            dialogs::context_menu_page_origin(bounds, 1.0, false),
            Some((10.0, 20.0))
        );
        assert_eq!(
            dialogs::context_menu_page_origin(bounds, 1.0, true),
            Some((10.0, 70.0)),
            "letterbox inset moves the CEF view origin inside the page card"
        );
        assert_eq!(dialogs::context_menu_page_origin(None, 1.0, false), None);
    }

    #[test]
    fn dismiss_visible_context_menu_cancels_active_menu_and_restores_focus() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        let active = active_id(&shell);
        shell.focus.submitted();
        shell.queue_prompt(PendingPrompt::ContextMenu(context_menu_event(
            1, active, 40, 50,
        )));
        assert_eq!(shell.focus.owner(), FocusOwner::Chrome);
        assert!(shell.dismiss_visible_context_menu());
        assert!(
            shell.pending_prompts.is_empty(),
            "Esc/click-away removes the active menu prompt"
        );
        assert!(shell.visible_prompt().is_none());
        assert_eq!(
            shell.focus.owner(),
            FocusOwner::Page,
            "dismissing restores prior page focus"
        );
        assert!(
            !shell.dismiss_visible_context_menu(),
            "no menu open is a no-op"
        );
    }

    #[test]
    fn dismiss_visible_context_menu_never_answers_other_prompts() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        let active = active_id(&shell);
        let other = active.wrapping_add(10_000);
        // A background tab's context menu is not the visible prompt.
        shell.queue_prompt(PendingPrompt::ContextMenu(context_menu_event(
            1, other, 10, 10,
        )));
        assert!(!shell.dismiss_visible_context_menu());
        assert_eq!(shell.pending_prompts.len(), 1);
        // An active JS dialog also owns the prompt slot: Esc is not for
        // the background context menu.
        shell.queue_prompt(PendingPrompt::Js(JsDialogEvent {
            request_id: 7,
            tab_id: active,
            kind: JsDialogKind::Alert,
            message: "hello".to_owned(),
            default_text: String::new(),
            origin: "https://example.com".to_owned(),
        }));
        assert!(!shell.dismiss_visible_context_menu());
        assert_eq!(shell.pending_prompts.len(), 2);
    }

    #[test]
    fn take_visible_context_menu_skips_background_requests() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        let active = active_id(&shell);
        let other = active.wrapping_add(10_000);
        shell.queue_prompt(PendingPrompt::ContextMenu(context_menu_event(
            1, other, 10, 10,
        )));
        shell.queue_prompt(PendingPrompt::ContextMenu(context_menu_event(
            2, active, 80, 90,
        )));
        let taken = shell
            .take_visible_context_menu()
            .expect("active tab context menu is present");
        assert_eq!(taken.request_id, 2);
        assert_eq!(taken.tab_id, active);
        assert_eq!(
            shell.pending_prompts.len(),
            1,
            "background tab's menu stays queued"
        );
        assert!(matches!(
            shell.pending_prompts.front(),
            Some(PendingPrompt::ContextMenu(event)) if event.request_id == 1
        ));
        assert!(shell.take_visible_context_menu().is_none());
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
        shell.new_tab();
        shell.new_tab();
        let tabs_before: Vec<_> = shell.session.active_area_tabs().to_vec();
        let (pinned_before, _today_before) = sidebar_sections(&tabs_before);
        assert_eq!(
            pinned_before.len(),
            tabs_before.iter().filter(|t| t.pinned).count()
        );

        // Pinning moves exactly that tab into Pinned; every other
        // tab stays in Today in stored order.
        let target = tabs_before[1].id;
        shell.session.toggle_pinned(target);
        let tabs: Vec<_> = shell.session.active_area_tabs().to_vec();
        let (pinned, today) = sidebar_sections(&tabs);
        assert_eq!(pinned, vec![target], "pinned section holds the pin");
        assert!(!today.contains(&target), "pinned tab leaves the Today list");
        let expected_today: Vec<u64> = tabs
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
    fn welcome_actions_drive_live_preview() {
        use tessera_browser::core::welcome_action::WelcomeAction;
        let mut shell = BrowserShell::new_for_test(Session::starter());
        // Engineless shell: draining is a no-op with no toasts.
        shell.drain_welcome_actions();
        assert!(shell.toasts.is_empty(), "no engine, no actions, no toasts");
        let snapshot = shell.settings.clone();
        let tabs_before = shell.session.total_tabs();
        shell.open_welcome_rerun();
        shell.handle_welcome_actions(vec![
            WelcomeAction::PreviewPreset("calm".to_owned()),
            WelcomeAction::ToggleEssential(vec!["example.com".to_owned()]),
            WelcomeAction::AddEssential("example.com".to_owned()),
        ]);
        assert_eq!(
            shell.settings.appearance.density,
            Density::Compact,
            "preview_preset applies live"
        );
        assert_eq!(
            shell.session.total_tabs(),
            tabs_before + 1,
            "toggle+add of the same host pin exactly one essential (Task 5)"
        );
        assert_eq!(pinned_essentials_for(&shell, "example.com").len(), 1);
        assert_eq!(
            shell
                .welcome_preview
                .as_ref()
                .expect("preview open")
                .created_tab_ids
                .len(),
            1
        );
        shell.handle_welcome_actions(vec![WelcomeAction::Skip]);
        assert_eq!(
            shell.session.total_tabs(),
            tabs_before,
            "skip removes the preview-created essential"
        );
        assert!(pinned_essentials_for(&shell, "example.com").is_empty());
        assert_eq!(shell.settings, snapshot, "skip restores the snapshot");
        assert!(
            shell.welcome.is_some() && shell.welcome_preview.is_some(),
            "page skip retains the welcome for Essentials"
        );
        assert!(
            shell.toasts.is_empty(),
            "preview/skip actions are silent (no debug toasts): {:?}",
            shell.toasts
        );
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
    fn internal_newtab_never_seeds_editable_omnibox_text() {
        let shell = BrowserShell::new_for_test(Session::starter());
        assert_eq!(
            shell.session.active_url(),
            tessera_browser::core::NEWTAB_URL,
            "starter tab is the internal new-tab page"
        );
        assert_eq!(
            omnibox_seed_text(shell.session.active_url()),
            "",
            "internal new-tab URL must leave the editable search clean"
        );
        assert_eq!(
            omnibox_seed_text("tessera://settings"),
            "",
            "any internal tessera:// page leaves the editor empty"
        );
        assert_eq!(
            omnibox_seed_text("https://example.com/a?b=1"),
            "https://example.com/a?b=1",
            "real web URLs still seed the address ready to replace"
        );
        assert_eq!(omnibox_seed_text(""), "", "empty URL stays empty");
    }

    #[test]
    fn omnibox_overlay_hides_cef_panes_while_open() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        assert!(shell.submit_omnibox_text("https://example.com"));
        let (_, active, _) = shell.reconcile_inputs();
        assert!(active.is_some(), "web tab is exposed when overlay closed");
        shell.omnibox_editing = true;
        let (valid, active, panes) = shell.reconcile_inputs();
        assert!(!valid.is_empty(), "tabs stay valid while editing");
        assert!(
            active.is_none() && panes.is_empty(),
            "centered overlay hides CEF panes so the GPUI card is visible"
        );
        shell.omnibox_editing = false;
        let (_, active, _) = shell.reconcile_inputs();
        assert!(active.is_some(), "closing overlay restores the web pane");
    }

    #[test]
    fn escape_routes_popup_before_omnibox() {
        assert_eq!(
            escape_route(true, true, true, true),
            EscapeRoute::DismissExtPopup,
            "extension popup owns Esc over every other overlay"
        );
        assert_eq!(
            escape_route(false, true, true, false),
            EscapeRoute::DismissOmnibox,
            "without popup, search overlay still wins"
        );
    }

    #[test]
    fn escape_routes_omnibox_then_welcome_then_find() {
        assert_eq!(escape_route(false, false, false, false), EscapeRoute::Noop);
        assert_eq!(
            escape_route(false, false, true, true),
            EscapeRoute::DismissOmnibox,
            "topmost search overlay dismisses before find"
        );
        assert_eq!(
            escape_route(false, true, false, true),
            EscapeRoute::AbandonWelcome,
            "welcome abandon beats find close when the search overlay is closed"
        );
        assert_eq!(
            escape_route(false, true, true, true),
            EscapeRoute::DismissOmnibox,
            "search overlay is topmost over welcome too"
        );
        assert_eq!(
            escape_route(false, false, false, true),
            EscapeRoute::CloseFind
        );
    }

    #[test]
    fn chrome_press_owns_keyboard_and_cancels_page_click_guess() {
        let mut focus = FocusTransfer::new();
        focus.omnibox_focused();
        assert!(
            focus.may_be_page_click(),
            "omnibox focus arms page-click guess"
        );
        focus.chrome_pressed();
        assert_eq!(focus.owner(), FocusOwner::Chrome);
        assert!(
            !focus.may_be_page_click(),
            "a GPUI chrome press must not be mistaken for a page click"
        );
    }

    #[test]
    fn switch_to_tab_row_activates_existing_tab() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        shell.new_tab();
        let target = shell.session.active_area_tabs()[0].id;
        assert_ne!(target, active_id(&shell));
        assert!(shell.activate_tab_by_url(tessera_browser::core::NEWTAB_URL));
        assert_eq!(active_id(&shell), target);
        assert!(!shell.activate_tab_by_url("https://missing.example/"));
    }

    #[test]
    fn suggestion_rows_map_kind_to_icon_and_trailing_label() {
        assert_eq!(
            suggestion_glyph("tab"),
            crate::tarn_icon::Icon::ArrowUpRight
        );
        assert_eq!(
            suggestion_glyph("bookmark"),
            crate::tarn_icon::Icon::Bookmark
        );
        assert_eq!(suggestion_glyph("history"), crate::tarn_icon::Icon::History);
        assert_eq!(
            suggestion_trailing("tab", "https://youtube.com"),
            "Switch to Tab"
        );
        assert_eq!(
            suggestion_trailing("history", "https://en.wikipedia.org/wiki/Rust"),
            "en.wikipedia.org"
        );
        assert_eq!(
            suggestion_trailing("bookmark", "https://www.reddit.com/r/rust"),
            "reddit.com"
        );
        assert_eq!(suggestion_trailing("enable", "reader"), "Enable feature");
        assert_eq!(
            suggestion_title("", "https://example.com"),
            "https://example.com"
        );
        assert_eq!(
            suggestion_title("Example", "https://example.com"),
            "Example"
        );
    }

    #[test]
    fn omnibox_enter_closes_overlay_and_navigates() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        shell.omnibox_editing = true;
        assert!(shell.enter_omnibox("example.com"));
        assert!(
            !shell.omnibox_editing,
            "Enter dismisses the centered search overlay"
        );
        assert_eq!(shell.session.active_url(), "https://example.com");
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

    // ---- Step 5 slice 7: omnibox Enable-feature rows ----

    #[test]
    fn enable_rows_surface_only_for_disabled_toggleable_features() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        // Default: https_first is ON -> no Enable row for it.
        let rows = shell.command_rows("https");
        assert!(
            !rows
                .iter()
                .any(|r| matches!(r.kind, CommandKind::EnableFeature(_))),
            "already-on feature gets no Enable row: {rows:?}"
        );
        // Turn it off -> Enable row appears keyed by feature id.
        shell.settings.privacy.https_first = false;
        let rows = shell.command_rows("https");
        let enable: Vec<&CommandRow> = rows
            .iter()
            .filter(|r| matches!(r.kind, CommandKind::EnableFeature(_)))
            .collect();
        assert_eq!(enable.len(), 1, "{rows:?}");
        assert_eq!(
            enable[0].url, "https_first",
            "insert carries the feature id"
        );
        assert!(
            enable[0].title.contains("HTTPS-first"),
            "{}",
            enable[0].title
        );
        // Suggestions surface it with kind "enable" (sidebar branch).
        let suggestions = shell.current_suggestions("https");
        assert!(
            suggestions
                .iter()
                .any(|s| s.kind == "enable" && s.insert == "https_first"),
            "{suggestions:?}"
        );
        // Empty query never produces Enable rows.
        assert!(shell
            .command_rows("")
            .iter()
            .all(|r| !matches!(r.kind, CommandKind::EnableFeature(_))));
        // Unimplemented/security rows never surface.
        assert!(shell
            .command_rows("devtools")
            .iter()
            .all(|r| !matches!(r.kind, CommandKind::EnableFeature(_))));
        assert!(shell
            .command_rows("boosts")
            .iter()
            .all(|r| !matches!(r.kind, CommandKind::EnableFeature(_))));
    }

    #[test]
    fn enable_rows_survive_busy_queries_via_reserved_slot() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        shell.settings.privacy.https_first = false;
        // Six matching bookmarks would starve a naive take(6).
        shell.suggestion_bookmarks = (0..6)
            .map(|i| Bookmark {
                url: format!("https://example{i}.com/https-guide"),
                title: format!("HTTPS Guide {i}"),
                created_at_ms: i,
                folder_id: None,
            })
            .collect();
        let suggestions = shell.current_suggestions("https");
        assert_eq!(suggestions.len(), 6, "{suggestions:?}");
        assert!(
            suggestions
                .iter()
                .any(|s| s.kind == "enable" && s.insert == "https_first"),
            "Enable row reserved a slot: {suggestions:?}"
        );
        assert_eq!(suggestions.iter().filter(|s| s.kind == "enable").count(), 1);
    }

    #[test]
    fn enable_rows_suppressed_on_private_tabs() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        shell.settings.privacy.https_first = false;
        shell.new_private_tab();
        let rows = shell.command_rows("https");
        assert!(
            rows.iter()
                .all(|r| !matches!(r.kind, CommandKind::EnableFeature(_))),
            "private omnibox must not surface stored-settings rows: {rows:?}"
        );
    }

    #[test]
    fn enable_feature_by_id_enables_without_navigation() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        shell.settings.privacy.block_fingerprinting = false;
        let url_before = shell.session.active_url().to_owned();
        let result = shell.enable_feature_by_id("block_fingerprinting");
        assert!(result.is_ok(), "{result:?}");
        assert!(shell.settings.privacy.block_fingerprinting);
        assert_eq!(shell.session.active_url(), url_before, "no navigation");
        // Already-on re-enable is a successful no-op; forbidden ids error.
        assert!(shell.enable_feature_by_id("block_fingerprinting").is_ok());
        let before = shell.settings.clone();
        assert!(shell.enable_feature_by_id("sandbox").is_err());
        assert!(shell.enable_feature_by_id("density").is_err());
        assert!(shell.enable_feature_by_id("nope").is_err());
        assert_eq!(shell.settings, before);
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
        shell.new_tab();
        let active = active_id(&shell);
        let other = shell
            .session
            .active_area_tabs()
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
    fn filing_rows_list_targets_including_default() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        let area = shell.session.create_space("Research").expect("creates");
        shell.new_tab();
        let tab_id = shell.session.default_tabs[0].id;
        let rows = filing_menu_rows(&shell.session, tab_id, true);
        assert!(
            rows.contains(&ContextMenuChoice::MoveTabToArea(area)),
            "move rows include the named area: {rows:?}"
        );
        assert!(
            !rows.contains(&ContextMenuChoice::MoveTabToArea(0)),
            "source area excluded from move rows"
        );
        assert!(rows.contains(&ContextMenuChoice::OpenLinkInArea(0)));
        assert!(rows.contains(&ContextMenuChoice::OpenLinkInArea(area)));
        // Private tabs get no move rows (core refuses anyway).
        let private_id = shell.new_private_tab();
        let rows = filing_menu_rows(&shell.session, private_id, false);
        assert!(
            rows.iter()
                .all(|row| !matches!(row, ContextMenuChoice::MoveTabToArea(_))),
            "private tab has no move rows: {rows:?}"
        );
        // A sole tab cannot leave its area: no move rows.
        let seed_id = shell.session.spaces[0].tabs[0].id;
        let rows = filing_menu_rows(&shell.session, seed_id, false);
        assert!(
            rows.iter()
                .all(|row| !matches!(row, ContextMenuChoice::MoveTabToArea(_))),
            "sole tab has no move rows: {rows:?}"
        );
    }

    #[test]
    fn file_tab_moves_and_toasts_refusal() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        let area = shell.session.create_space("Research").expect("creates");
        shell.new_tab();
        let tab_id = shell.session.default_tabs[0].id;
        assert_eq!(shell.file_tab(tab_id, area), Ok(true));
        assert_eq!(shell.session.area_index_of_tab(tab_id), Some(area));
        assert!(
            shell
                .toasts
                .back()
                .is_some_and(|toast| toast.contains("reloads")),
            "context-changing move toasts the reload honesty note"
        );
        let private_id = shell.new_private_tab();
        assert_eq!(
            shell.file_tab(private_id, area),
            Err("private tabs cannot be moved")
        );
        assert!(
            shell
                .toasts
                .back()
                .is_some_and(|toast| toast.contains("private")),
            "refusal reason reaches the user as a toast"
        );
    }

    #[test]
    fn shell_duplicate_keeps_pin_and_privacy() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        let id = shell
            .session
            .new_tab_with_url("https://example.com/d".to_owned(), false);
        assert_eq!(shell.session.toggle_pinned(id), Some(true));
        let copy = shell.duplicate_tab(id).expect("duplicates");
        let tab = shell.session.tab_by_id(copy).expect("copy");
        assert!(tab.pinned && !tab.private);
        assert_eq!(tab.url, "https://example.com/d");
        let private_id = shell.new_private_tab();
        let base = shell.session.total_tabs();
        let private_copy = shell.duplicate_tab(private_id).expect("duplicates");
        assert!(shell
            .session
            .tab_by_id(private_copy)
            .is_some_and(|tab| tab.private));
        assert_eq!(shell.session.total_tabs(), base + 1);
    }

    #[test]
    fn shell_close_other_tabs_respects_protections() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        let keep = shell
            .session
            .new_tab_with_url("https://example.com/keep".to_owned(), false);
        let pinned = shell
            .session
            .new_tab_with_url("https://example.com/pin".to_owned(), false);
        assert_eq!(shell.session.toggle_pinned(pinned), Some(true));
        let plain = shell
            .session
            .new_tab_with_url("https://example.com/plain".to_owned(), false);
        // Starter New Tab + plain close; pinned survives.
        assert_eq!(shell.close_other_tabs_for(keep), 2);
        assert!(shell.session.tab_by_id(pinned).is_some());
        assert!(shell.session.tab_by_id(plain).is_none());
        assert_eq!(shell.session.closed_tabs.len(), 1, "plain tab reopenable");
    }

    #[test]
    fn shell_close_records_reopen_stack() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        let id = shell
            .session
            .new_tab_with_url("https://example.com/back".to_owned(), false);
        shell.close_tab_by_id(id);
        assert_eq!(shell.session.closed_tabs.len(), 1);
        let reopened = shell.session.reopen_closed_tab().expect("reopens");
        assert_eq!(
            shell.session.tab_by_id(reopened).expect("tab").url,
            "https://example.com/back"
        );
    }

    #[test]
    fn favicon_decode_accepts_png_and_rejects_garbage() {
        // 1x1 transparent PNG.
        const PNG_1X1: &[u8] = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR\x00\x00\x00\x01\x00\x00\x00\x01\x08\x06\x00\x00\x00\x1f\x15\xc4\x89\x00\x00\x00\nIDATx\x9cc\x00\x01\x00\x00\x05\x00\x01\r\n-\xb4\x00\x00\x00\x00IEND\xaeB`\x82";
        assert!(BrowserShell::decode_favicon(PNG_1X1).is_some());
        assert!(BrowserShell::decode_favicon(b"not a png").is_none());
        assert!(BrowserShell::decode_favicon(&[]).is_none());
    }

    #[test]
    fn feedback_toggle_mute_flips_session_flag() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        let id = shell.session.default_tabs[0].id;
        shell.toggle_tab_muted(id);
        assert!(shell.session.tab_by_id(id).expect("tab").muted);
        shell.toggle_tab_muted(id);
        assert!(!shell.session.tab_by_id(id).expect("tab").muted);
        shell.toggle_tab_muted(u64::MAX);
    }

    #[test]
    fn copy_link_cleans_for_public_and_passes_private() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        let id = shell.session.default_tabs[0].id;
        let raw = "https://example.com/p?utm_source=x&a=1&gclid=9#frag";
        assert_eq!(
            shell.copy_link_url(id, raw),
            "https://example.com/p?a=1#frag",
            "public tab: tracking params stripped, fragment kept"
        );
        let private_id = shell.new_private_tab();
        assert_eq!(
            shell.copy_link_url(private_id, raw),
            raw,
            "private tab: verbatim (no cleaning)"
        );
        assert_eq!(
            shell.copy_link_url(u64::MAX, "tessera://settings"),
            "tessera://settings",
            "non-http(s) passes through"
        );
    }

    #[test]
    fn letterboxed_pane_snaps_when_enabled_and_identity_when_off() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        let rect = (100, 50, 1920, 1080);
        assert_eq!(shell.letterboxed(rect), rect, "off by default: identity");
        shell.settings.privacy.letterbox_viewport = true;
        assert_eq!(
            shell.letterboxed(rect),
            (160, 90, 1800, 1000),
            "on: 200px-step snap, centered"
        );
        assert_eq!(
            shell.letterboxed((0, 0, 801, 601)),
            (0, 0, 800, 600),
            "small remainders snap down"
        );
    }

    #[test]
    fn permission_host_scopes_by_space_key() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        let id = shell.session.default_tabs[0].id;
        assert_eq!(
            shell.permission_host_for_tab(id, "https://example.com"),
            "https://example.com",
            "global slot keeps plain origin"
        );
        let area = shell.session.create_space("Research").expect("creates");
        shell.session.switch_space(area);
        shell.new_tab();
        let named_id = shell.session.active_tab().expect("tab").id;
        let host = shell.permission_host_for_tab(named_id, "https://example.com");
        assert!(
            host.starts_with("id:") && host.ends_with("\u{1f}https://example.com"),
            "named Space prefixes its stable key: {host:?}"
        );
    }

    #[test]
    fn shields_toggle_flips_layer_and_refuses_private() {
        let mut shell = BrowserShell::new_for_test(Session::starter());
        shell.toggle_shields_layer(
            "example.com",
            |ov| ov.allow_third_party_cookies = !ov.allow_third_party_cookies,
            "third-party cookies",
        );
        assert!(shell
            .shields_cache
            .get("example.com")
            .is_some_and(|ov| ov.allow_third_party_cookies));
        // Toggling back to default removes the row.
        shell.toggle_shields_layer(
            "example.com",
            |ov| ov.allow_third_party_cookies = !ov.allow_third_party_cookies,
            "third-party cookies",
        );
        assert!(!shell.shields_cache.contains_key("example.com"));
        // Private active tab: refused, nothing stored.
        shell.new_private_tab();
        shell.toggle_shields_layer(
            "example.com",
            |ov| ov.allow_third_party_cookies = true,
            "third-party cookies",
        );
        assert!(!shell.shields_cache.contains_key("example.com"));
    }

    #[test]
    fn origin_of_url_extracts_scheme_and_authority() {
        assert_eq!(
            origin_of_url("https://Example.com:8443/p?q=1"),
            Some("https://Example.com:8443".to_owned())
        );
        assert_eq!(origin_of_url("tessera://settings"), None);
        assert_eq!(origin_of_url("about:blank"), None);
        assert_eq!(origin_of_url("https://"), None);
    }

    #[test]
    fn permission_kinds_do_not_cross_answer() {
        // B2 regression (state level): with no profile store both
        // lookups are None; the kind separation itself is pinned by
        // storage tests. Here: private/unknown tabs never consult.
        let shell = BrowserShell::new_for_test(Session::starter());
        let id = shell.session.default_tabs[0].id;
        assert_eq!(
            shell.stored_permission_decision(id, "https://example.com", 4, true),
            None
        );
        assert_eq!(
            shell.stored_permission_decision(u64::MAX, "https://example.com", 4, false),
            None,
            "unknown tab fails closed"
        );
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
        shell.new_tab();
        // Web URLs so both leaves produce CEF panes (internal tabs
        // are filtered out of split specs by design).
        for tab in shell.session.default_tabs.iter_mut() {
            tab.url = "https://example.com".to_owned();
        }
        let a = active_id(&shell);
        let b = shell
            .session
            .active_area_tabs()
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
        shell.new_tab();
        let a = active_id(&shell);
        let b = shell
            .session
            .active_area_tabs()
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
        shell.new_tab();
        let active = active_id(&shell);
        for tab in shell.session.active_area_tabs_mut().iter_mut() {
            tab.last_active_ms = 0;
        }
        // Background idle tab older than the threshold discards.
        let now = 100_000_000_i64;
        let bg = shell
            .session
            .active_area_tabs()
            .iter()
            .find(|t| t.id != active)
            .expect("bg tab")
            .id;
        // last_active 0 = unknown -> left alone (egui rule).
        assert_eq!(shell.lifecycle_candidates(now, 60_000), Vec::<u64>::new());
        for tab in shell.session.default_tabs.iter_mut().chain(
            shell
                .session
                .spaces
                .iter_mut()
                .flat_map(|space| space.tabs.iter_mut()),
        ) {
            if tab.id == bg {
                tab.last_active_ms = now - 120_000;
            }
        }
        assert_eq!(
            shell.lifecycle_candidates(now, 60_000),
            vec![bg],
            "only the idle background tab is a candidate"
        );
        // never_sleep_pinned=on (default) must also protect a pinned
        // idle tab that would otherwise discard (belt-and-braces on
        // top of should_discard's own pinned exemption).
        shell.session.toggle_pinned(bg);
        assert!(
            shell.lifecycle_candidates(now, 60_000).is_empty(),
            "pinned idle tab protected with the setting on"
        );
        shell.settings.performance.never_sleep_pinned = false;
        assert!(
            !shell.lifecycle_candidates(now, 60_000).contains(&bg),
            "pinned tabs stay exempt in should_discard either way; \
             the setting only adds shell-side protection when on"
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
