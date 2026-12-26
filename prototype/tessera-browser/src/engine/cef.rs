//! CEF (Chromium Embedded Framework) backend for Tessera.
//!
//! Each web tab owns one windowed CEF browser created as a child HWND of the
//! GPUI host window. CEF runs a separate UI thread (`multi_threaded_message_loop`)
//! and its own renderer/GPU helper processes, so all browser wrapper objects
//! stay on that UI thread. Shell state shared with CEF callbacks is plain
//! `Send` data behind a mutex.
//!
//! # Safety
//!
//! This module contains the FFI glue the crate's `#![deny(unsafe_code)]`
//! otherwise forbids:
//!
//! * Direct `user32` calls (`SetWindowPos`, `ShowWindow`, `SetFocus`) from
//!   `windows-sys` to position, show/hide and focus the child HWND. They are
//!   wrapped in small safe helpers with `// SAFETY:` comments.
//! * CEF's raw helper-process entry point (`cef::execute_process`) and
//!   initialization are called through the safe `cef` crate API.
//!
//! The Windows sandbox is enabled in the bundled layout
//! (`bootstrap.exe` + client DLL, `sandbox` feature, `no_sandbox = 0`);
//! plain-binary builds (`--no-default-features`) keep `no_sandbox = 1`
//! because a directly launched exe receives no sandbox token.

#![allow(unsafe_code)]

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use cef::*;
use url::Url;
use windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow;

#[cfg(test)]
use super::cef_state::ModalKind;
use super::cef_state::{tab_child_visible, ModalOwner};
use super::focus::FocusState;
use super::ActiveViewState;
use super::{same_url, UiWaker};

pub(crate) mod context_menu;
pub(crate) mod contexts;
mod creation;
pub(crate) mod dialogs;
pub(crate) mod downloads;
pub(crate) mod extensions;
mod handlers;
mod init;
mod lifespan;
pub(crate) mod network;
pub(crate) mod permission;
pub(crate) mod popup;
pub(crate) mod renderer;
pub(crate) mod request;
pub(crate) mod scheme;
mod tasks;

use self::network::CefResourceRequestHandler;
#[cfg(test)]
use self::network::FINGERPRINT_REDUCTION_SCRIPT;
pub use self::network::{
    block_fingerprinting_enabled, block_third_party_cookies_enabled, https_first_enabled,
    set_block_fingerprinting, set_block_third_party_cookies, set_https_first,
};

pub(super) use self::context_menu::userfree_to_string;
use self::creation::{
    apply_needed, apply_tab_window, create_browser, focus_parent_window, post_apply_task,
};
#[cfg(test)]
use self::downloads::{
    download_extension_risky, download_policy, download_scheme_allowed, finalize_download_file,
    remove_zero_byte_reserved, reserve_download_temp, temp_download_name, unique_download_path,
    DownloadPolicy,
};
pub use self::downloads::{ActiveDownload, DownloadAction};
use self::handlers::CefClient;
#[cfg(test)]
use self::init::devtools_gate;
use self::init::ensure_initialized;
pub use self::init::{devtools_enabled, preflight, set_sandbox_info};
use self::request::url_scheme;
#[cfg(test)]
use self::request::{
    basetime_ymd, before_browse_probe_line, browse_scheme_allowed, cert_error_message,
    extension_browse_allowed, extension_page_browse_allowed, extension_page_host_for_url,
    host_of_url, open_urlfrom_tab_action, BrowseProbeFields, OpenUrlAction,
};
use self::tasks::{
    ClearSiteDataTask, CloseDevToolsTask, CloseTabTask, ContextMenuAnswerTask, CreateTabTask,
    DownloadActionTask, EvalJsCdpTask, FetchWelcomeFaviconTask, FindTask, JsDialogAnswerTask,
    NavigateTask, PermissionAnswerTask, PrintTask, QueryDevToolsTask, ReloadTask,
    SetAudioMutedTask, ShowDevToolsTask, StopFindTask, WelcomeScriptTask, ZoomTask,
};

const CEF_DISPLAY_VERSION: &str = "158.1.1";

/// Sentinel tab id for the dedicated welcome browser. Session tab ids
/// start at 1 (`core::allocate_tab_id`), so 0 can never collide with a
/// session/popup tab; the welcome entry lives outside `tabs` entirely.
pub(super) const WELCOME_TAB_ID: u64 = 0;

fn lock_state(shared: &Arc<Mutex<SharedState>>) -> MutexGuard<'_, SharedState> {
    match shared.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

fn cef_cache_dir() -> std::path::PathBuf {
    // Isolated-profile override keeps CEF cache beside the DB.
    if let Ok(profile) = crate::platform::profile_dir() {
        if std::env::var_os(crate::platform::PROFILE_DIR_ENV).is_some() {
            return profile.join("cef-cache");
        }
    }
    let root = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    root.join("Tessera").join("cef-cache")
}

static INIT: OnceLock<Result<(), String>> = OnceLock::new();
static SHUTDOWN_DONE: AtomicBool = AtomicBool::new(false);

thread_local! {
    // CEF wrapper objects are not safe to move between threads; the map is
    // only touched from CEF's UI thread (tasks and callbacks).
    static BROWSERS: RefCell<HashMap<u64, Browser>> = RefCell::new(HashMap::new());
}

/// Re-exported from `cef_state` (F16): external paths such as
/// `cef::LoadFailure` are unchanged.
pub use super::cef_state::{classify_load_error, LoadFailure};

/// State shared between the shell/UI thread, CEF callbacks and CEF UI tasks.
pub(crate) struct SharedState {
    expected_url: Option<String>,
    current_url: Option<String>,
    last_seen_url: Option<String>,
    title: Option<String>,
    error: Option<String>,
    /// Typed mirror of `error` (F7): set by load-error and crash
    /// handlers, cleared on load start/complete. `error` text stays
    /// for the paint path; `failure` drives the shell error page.
    failure: Option<LoadFailure>,
    /// Browser-creation failure, kept separate from load `error` so a
    /// transient create failure cannot wedge the tab (the reconcile
    /// create gate keys off this field, never the load error).
    create_error: Option<String>,
    hwnd: Option<isize>,
    created: bool,
    create_posted: bool,
    closed: bool,
    visible: bool,
    want_focus: bool,
    page_focus: bool,
    bounds: Option<(i32, i32, i32, i32)>,
    applied_bounds: Option<(i32, i32, i32, i32)>,
    applied_visible: Option<bool>,
    applied_focus: Option<bool>,
    programmatic_focus: bool,
    /// G2 probe sink (dev-only): result text captured by
    /// `eval_active_js` tasks, keyed by request id. Bounded to the
    /// most recent entries by the task itself.
    js_eval_results: std::collections::HashMap<u64, String>,
    focus_epoch: u64,
    reset_scroll_on_load: bool,
    /// F10 single modal owner: while active the CEF child HWND is
    /// hidden (shell dialog/menu/prompt on top) and page focus is blocked.
    modal: ModalOwner,
    /// F7: typed load failure pending → child hidden so the shell's
    /// error page is visible (same mechanism as the modal owner,
    /// set/cleared with `failure`).
    error_suspended: bool,
    /// Session URL seen at the previous reconcile. Lets reconcile tell a
    /// shell-initiated navigation (session URL changed: omnibox, back/forward)
    /// apart from a page-initiated one (CEF `current_url` changed on a link
    /// click) — the latter must be pulled into the session by sync, never
    /// navigated back to the session URL.
    last_session_url: Option<String>,
    /// Latest find-in-page result (R2): active match ordinal (1-based,
    /// 0 = none) and total selection count.
    find_active_ordinal: i32,
    find_count: i32,
    /// Find bar visibility for this tab (drives Esc forwarding).
    find_bar_open: bool,
    /// Zoom level the shell wants (desired) vs last level actually
    /// applied to the live browser. `None` until a browser exists and
    /// has been zoomed; reset on close so recreation re-applies.
    desired_zoom_level: f64,
    applied_zoom_level: Option<f64>,
    /// Private tab (R1 #10): browser is created in the shared ephemeral
    /// request context (no persistent cookies/cache/storage).
    private: bool,
    /// Owning Space name (R4d): non-legacy Spaces create their browser
    /// in a per-Space request context. None/legacy = global context.
    /// Survives discard (same SharedState), so recreation reuses it.
    space_key: Option<String>,
    /// Discarded by the R4a policy: browser closed by the shell, tab
    /// kept; recreated on next activation. Cleared when a fresh
    /// browser is created for this tab.
    discarded: bool,
    /// Last engine-reported audibility (for the discard exemption).
    audible: bool,
    /// F15: media capture in use (DisplayHandler::on_media_access_change).
    media_audio: bool,
    media_video: bool,
    /// D2: load in progress (LoadHandler::on_loading_state_change).
    loading: bool,
    /// D3: user-muted (applied via set_audio_muted task; replayed on
    /// browser (re)creation so recreated browsers stay muted).
    muted: bool,
    /// D1: favicon PNG bytes (memory-only, never persisted; dropped
    /// with the tab). Capped at store time.
    icon_png: Option<Vec<u8>>,
    /// D1: last favicon URL seen (unchanged URLs skip re-download).
    icon_url: Option<String>,
    /// Last-known DevTools state for this tab's browser (R5), refreshed
    /// on CEF's UI thread from `has_dev_tools` by the show/close/query
    /// DevTools tasks; the winit thread only reads this cached value.
    dev_tools_open: bool,
    /// Dedicated welcome browser (not a session tab): set at creation;
    /// gates the `tessera://welcome` browse/scheme exceptions.
    welcome: bool,
    /// Extension popup browser (Task 7): set at creation; Esc inside
    /// this browser closes the popup via the shell.
    ext_popup: bool,
    /// Extension host pinned to a regular tab that was opened on an
    /// extension page (`runtime.openOptionsPage` / `tabs.create` with a
    /// `tessera-extension://` URL). Only this host may load under
    /// `tessera-extension://` in the tab; cleared on leaving it.
    ext_page_host: Option<String>,
    /// Shell appearance deadline for the welcome browser's first-frame
    /// background (dark = card #1f1f1f, light = #ffffff), published by
    /// `create_welcome_browser` before the create task is posted and
    /// read by `creation.rs` on the CEF UI thread.
    welcome_dark: bool,
}

impl Default for SharedState {
    fn default() -> Self {
        Self {
            expected_url: None,
            current_url: None,
            last_seen_url: None,
            title: None,
            error: None,
            failure: None,
            create_error: None,
            hwnd: None,
            created: false,
            create_posted: false,
            closed: false,
            visible: false,
            want_focus: false,
            page_focus: false,
            bounds: None,
            applied_bounds: None,
            applied_visible: Some(false),
            applied_focus: Some(false),
            programmatic_focus: false,
            focus_epoch: 0,
            reset_scroll_on_load: false,
            modal: ModalOwner::default(),
            error_suspended: false,
            last_session_url: None,
            find_active_ordinal: 0,
            find_count: 0,
            find_bar_open: false,
            desired_zoom_level: 0.0,
            applied_zoom_level: None,
            private: false,
            space_key: None,
            discarded: false,
            audible: false,
            media_audio: false,
            media_video: false,
            loading: false,
            muted: false,
            icon_png: None,
            icon_url: None,
            dev_tools_open: false,
            welcome: false,
            ext_popup: false,
            ext_page_host: None,
            welcome_dark: true,
            js_eval_results: std::collections::HashMap::new(),
        }
    }
}

/// Favicon URL admissibility (D1): only http/https/data URLs are
/// handed to CEF's image downloader (never a third-party favicon
/// API; the tab's own browser context performs the fetch).
pub(crate) fn favicon_url_admissible(url: &str) -> bool {
    (url.starts_with("http://") || url.starts_with("https://") || url.starts_with("data:"))
        && url.len() <= 4096
}

/// Bound favicon memory: PNG payloads over the cap are dropped
/// (the tab keeps its letter fallback instead of unbounded bytes).
pub(crate) const MAX_ICON_PNG_BYTES: usize = 256 * 1024;

pub(crate) fn icon_png_within_cap(bytes: &[u8]) -> bool {
    !bytes.is_empty() && bytes.len() <= MAX_ICON_PNG_BYTES
}

/// Should reconcile post a browser-creation task for this tab?
///
/// Pure predicate over the creation state machine: creation may be
/// queued only when no attempt is in flight (`create_posted`), no
/// browser exists yet (`created`), and the last attempt did not fail
/// (`has_create_error`). A failed attempt clears `create_posted` and
/// sets `create_error`; only explicit user actions (reload, session
/// URL change) — or browser teardown via `on_before_close` — clear
/// `create_error`, yielding at most one retry per user action with no
/// per-frame retry loop possible. (A create task CEF accepts but never
/// calls back for leaves `create_posted` set; that pre-existing wedge
/// is indistinguishable from an in-flight attempt and is not retried.)
fn should_create_browser(create_posted: bool, created: bool, has_create_error: bool) -> bool {
    !create_posted && !created && !has_create_error
}

/// Upserts pending Space keys from a shell sync payload and prunes
/// entries the payload no longer contains. Pure (no engine state)
/// so the update/prune contract is unit-testable without CEF.
/// Re-syncing a tab with a corrected key updates in place —
/// first-write-wins would strand it in the wrong Space context
/// until registration.
fn sync_pending_space_keys(pending: &mut Vec<(u64, String)>, keys: &[(u64, String)]) {
    for (tab_id, key) in keys {
        match pending.iter_mut().find(|(id, _)| id == tab_id) {
            Some((_, existing)) => *existing = key.clone(),
            None => pending.push((*tab_id, key.clone())),
        }
    }
    pending.retain(|(id, _)| keys.iter().any(|(known, _)| known == id));
}

/// Should reconcile post a navigation to the session URL?
///
/// Only a *shell-initiated* change qualifies: the session URL differs from
/// the one seen at the previous reconcile. A mismatch caused by CEF moving
/// on its own (link click, redirect) must not navigate — sync pulls the new
/// URL into the session instead. Already-there and already-pending cases
/// never navigate either.
fn should_navigate_to_session(
    session_url: &str,
    expected_url: Option<&str>,
    current_url: Option<&str>,
    last_session_url: Option<&str>,
) -> bool {
    if current_url.is_some_and(|current| same_url(current, session_url)) {
        return false;
    }
    if expected_url.is_some_and(|expected| same_url(expected, session_url)) {
        return false;
    }
    match last_session_url {
        // No baseline yet (tab just created): creation/`expected_url` owns
        // the first load, so reconcile must not queue a duplicate navigation.
        None => false,
        Some(last) => !same_url(last, session_url),
    }
}

struct CefTab {
    shared: Arc<Mutex<SharedState>>,
}

/// Snapshot of the welcome entry fields the create decision needs.
/// Pure; unit-tested without CEF (Task 4 ruling 6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct WelcomeEntry {
    created: bool,
    create_posted: bool,
}

/// What one `create_welcome_browser` call must do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WelcomeCreateAction {
    /// Post (or re-post after a failed attempt) the creation task.
    PostCreate,
    /// Entry exists and creation is in flight or done: reposition only.
    Reposition,
}

/// Decide the create call for the current entry state. A failed
/// attempt (`created=false`, `create_posted=false`) re-posts so a
/// later create call never falsely reports success (ruling 6).
fn welcome_create_action(entry: Option<&WelcomeEntry>) -> WelcomeCreateAction {
    match entry {
        None => WelcomeCreateAction::PostCreate,
        Some(entry) if !entry.created && !entry.create_posted => WelcomeCreateAction::PostCreate,
        Some(_) => WelcomeCreateAction::Reposition,
    }
}

/// Shutdown `do_close` quota contribution: only a welcome browser CEF
/// actually created counts (ruling 6; MISTAKES 45 quota discipline).
fn welcome_shutdown_quota(tab_count: usize, welcome: Option<&WelcomeEntry>) -> usize {
    tab_count + usize::from(welcome.is_some_and(|entry| entry.created))
}

/// Temporary download-probe logging switch (`TESSERA_DOWNLOAD_PROBE=1`).
static DOWNLOAD_PROBE: OnceLock<bool> = OnceLock::new();

fn download_probe_enabled() -> bool {
    *DOWNLOAD_PROBE.get_or_init(|| {
        std::env::var("TESSERA_DOWNLOAD_PROBE")
            .map(|value| value == "1")
            .unwrap_or(false)
    })
}

/// Reduce a server/page-suggested download name to a safe file name:
/// strip any directory components, replace Windows-invalid characters,
/// trim edge dots/spaces, and fall back to `download` when nothing usable
/// remains. The suggested name is attacker-controlled input — it must
/// never be able to escape the download directory.
fn sanitize_download_name(suggested: &str) -> String {
    let base = suggested.rsplit(['/', '\\']).next().unwrap_or(suggested);
    let cleaned: String = base
        .chars()
        .map(|ch| {
            // Windows-invalid chars, C0 controls, and bidi/format
            // characters (U+202A..202E, U+2066..2069, U+200E/F) that could
            // visually disguise the real extension.
            if matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
                || (ch as u32) < 32
                || ('\u{202a}'..='\u{202e}').contains(&ch)
                || ('\u{2066}'..='\u{2069}').contains(&ch)
                || ch == '\u{200e}'
                || ch == '\u{200f}'
            {
                '_'
            } else {
                ch
            }
        })
        .collect();
    let trimmed: String = cleaned
        .trim()
        .trim_matches('.')
        .chars()
        .take(120)
        .collect::<String>()
        .trim()
        .trim_matches('.')
        .to_owned();
    if trimmed.is_empty() {
        return "download".to_owned();
    }
    // Windows reserved device names (CON, NUL.txt, COM1, …) are not
    // regular files; prefix them so the download lands as a real file.
    let stem_end = trimmed.find('.').unwrap_or(trimmed.len());
    let stem = &trimmed[..stem_end];
    const RESERVED: [&str; 22] = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    if RESERVED.iter().any(|name| stem.eq_ignore_ascii_case(name)) {
        format!("_{trimmed}")
    } else {
        trimmed
    }
}

/// Hello-consented, exact-origin vault lookup for HTTP auth (R6
/// step 6). Runs on the CEF UI thread from `auth_credentials`; the
/// profile store is opened read-only per challenge (cheap, rare) so
/// no shell handle crosses threads. Returns (username, password)
/// only on consent + unseal success; every failure is None (deny).
fn vault_http_auth(origin_url: &str, host: &str, port: i32) -> Option<(String, String)> {
    let _ = (host, port);
    // Exact-origin key only: an origin-less or non-http(s) challenge
    // is denied rather than guessed (F9 hardening — the old https
    // fallback could mislabel an http challenge's origin).
    let origin = crate::core::vault::origin_of(origin_url)?;
    let db_path = crate::platform::profile_db_path().ok()?;
    // F12: read-only — this CEF UI-thread lookup must never write,
    // migrate, or checkpoint the profile database.
    let store = crate::core::storage::ProfileStore::open_read_only(&db_path).ok()?;
    let saved = store.list_credentials().ok()?;
    let (saved_origin, username) = saved
        .iter()
        .find(|(saved_origin, _)| saved_origin == &origin)?;
    if !crate::core::vault::platform::hello_consent() {
        return None;
    }
    let blob = store.load_credential(saved_origin, username).ok()??;
    let sealed = crate::core::vault::SealedSecret::from_blob(&blob).ok()?;
    let plaintext = crate::core::vault::unseal_secret(&sealed).ok()?;
    // Strict UTF-8 (lossy decoding could silently corrupt a stored
    // password and supply wrong credentials).
    let text = String::from_utf8(plaintext).ok()?;
    let (user, pass) = text.split_once('\n')?;
    Some((user.to_owned(), pass.to_owned()))
}

/// One split pane handed to reconcile: (tab id, physical rect, focused).
pub type PaneSpec = (u64, (i32, i32, i32, i32), bool);

/// The CEF windowed backend.
pub struct CefEngine {
    parent_hwnd: isize,
    waker: UiWaker,
    tabs: HashMap<u64, CefTab>,
    /// Ordered tab ids from the last reconcile, used to publish the
    /// extension `BrowserOps::tabs()` snapshot with sidebar order
    /// preserved between reconciles.
    ext_tab_order: Vec<u64>,
    /// Whether the extension action popup (Task 7) is open. While true
    /// the active tab child stays visible (the popup child is raised
    /// above it) but page focus is withheld so keystrokes stay in the
    /// shell/popup; a press that focuses a tab browser dismisses the
    /// popup through `CefFocusHandler`.
    ext_popup_open: bool,
    /// Dedicated welcome browser beside the live sidebar (not a session
    /// tab; never reconciled, never persisted to the session).
    welcome: Option<CefTab>,
    /// Tab ids marked private by the shell before their engine entry
    /// exists (applied at registration, which may lag a frame).
    pending_private: Vec<u64>,
    /// Space keys (R4d) for tabs whose engine entry does not exist yet;
    /// applied at registration like `pending_private`.
    pending_space_keys: Vec<(u64, String)>,
    /// Expected URLs seeded for secondary panes before their engine
    /// entry exists (consumed at pane registration).
    pending_expected_urls: Vec<(u64, String)>,
    active_tab: Option<u64>,
    /// Latest pane rects from the shell (R4b), physical pixels.
    /// Absent entries mean "use the full content rect" (no split).
    pane_bounds: HashMap<u64, (i32, i32, i32, i32)>,
    focus: FocusState,
    shutting_down: bool,
    /// Engine-owned state (F16): created once in `new` and cloned
    /// into every handler and task; see `cef_state` docs.
    state: Arc<super::cef_state::CefState>,
}

/// Rejects a null parent handle before any CEF global is touched, so an
/// invalid host window cannot consume the single-engine slot or initialize
/// CEF against the wrong parent.
pub(crate) fn validate_parent_hwnd(parent_hwnd: isize) -> Result<(), String> {
    if parent_hwnd == 0 {
        return Err("CEF requires a non-null parent window handle".to_owned());
    }
    Ok(())
}

impl CefEngine {
    /// Construct against the GPUI host's raw parent HWND.
    pub fn with_parent_hwnd(parent_hwnd: isize, waker: UiWaker) -> Result<Self, String> {
        Self::new_inner(parent_hwnd, waker)
    }

    fn new_inner(parent_hwnd: isize, waker: UiWaker) -> Result<Self, String> {
        validate_parent_hwnd(parent_hwnd)?;
        let state = Arc::new(super::cef_state::CefState::default());
        // Published before init so the scheme factory (registered from
        // `on_context_initialized`) can wake the shell for actions.
        *super::cef_state::lock(&state.waker) = Some(waker.clone());
        // Published before init so extension backgrounds started from
        // `on_context_initialized` (bundled install) parent to the real
        // shell window.
        state.parent_hwnd.store(parent_hwnd, Ordering::Release);
        ensure_initialized(&state)?;
        #[cfg(debug_assertions)]
        {
            static ENGINE_CREATED: AtomicBool = AtomicBool::new(false);
            debug_assert!(
                !ENGINE_CREATED.swap(true, Ordering::Relaxed),
                "only one CefEngine may be constructed per process"
            );
        }
        Ok(Self {
            parent_hwnd,
            waker,
            tabs: HashMap::new(),
            ext_tab_order: Vec::new(),
            ext_popup_open: false,
            welcome: None,
            pending_private: Vec::new(),
            pending_space_keys: Vec::new(),
            pending_expected_urls: Vec::new(),
            active_tab: None,
            pane_bounds: HashMap::new(),
            focus: FocusState::new(),
            shutting_down: false,
            state,
        })
    }

    /// Create (or reposition) the dedicated welcome browser at
    /// `tessera://welcome` in the given physical page rect. Idempotent:
    /// calling again with the same rect is a no-op once created; a new
    /// rect repositions via the existing apply path. Returns false only
    /// when shutting down or the creation task could not be queued.
    pub fn create_welcome_browser(&mut self, bounds: (i32, i32, i32, i32), dark: bool) -> bool {
        if self.shutting_down {
            return false;
        }
        if let Some(welcome) = &self.welcome {
            let entry = {
                let state = lock_state(&welcome.shared);
                WelcomeEntry {
                    created: state.created,
                    create_posted: state.create_posted,
                }
            };
            match welcome_create_action(Some(&entry)) {
                WelcomeCreateAction::Reposition => {
                    let (changed, created) = {
                        let mut state = lock_state(&welcome.shared);
                        if state.closed {
                            return false;
                        }
                        let changed = state.bounds != Some(bounds) || !state.visible;
                        let created = state.created;
                        state.bounds = Some(bounds);
                        state.visible = true;
                        state.welcome_dark = dark;
                        // NOTE (fix round 1): error_suspended is NOT
                        // cleared here. A load failure recorded before
                        // this reposition must survive until the shell
                        // consumes it via take_welcome_load_failure so
                        // the GPUI fallback latches; clearing on a
                        // no-op reposition left a blank pane.
                        (changed, created)
                    };
                    if changed && created {
                        post_apply_task(WELCOME_TAB_ID, &welcome.shared);
                    }
                    return true;
                }
                WelcomeCreateAction::PostCreate => {
                    // A previous attempt failed to queue (or CEF never
                    // created it): re-post creation now so this call
                    // never falsely reports success (ruling 6). The
                    // stale create_error is cleared first, mirroring
                    // the tab retry path's bounded-retry gate.
                    let mut state = lock_state(&welcome.shared);
                    if state.closed {
                        return false;
                    }
                    state.create_error = None;
                    state.create_posted = true;
                    state.bounds = Some(bounds);
                    state.visible = true;
                    state.welcome_dark = dark;
                    // Genuine recreate (not a reposition): a stale
                    // load failure from the dead attempt is superseded
                    // by the new attempt, so clearing here is safe.
                    state.error_suspended = false;
                    drop(state);
                    let mut task = CreateTabTask::new(
                        WELCOME_TAB_ID,
                        Arc::clone(&welcome.shared),
                        self.parent_hwnd,
                        self::scheme::WELCOME_URL_SLASH.to_owned(),
                        self.waker.clone(),
                        Arc::clone(&self.state),
                    );
                    if post_task(ThreadId::UI, Some(&mut task)) == 0 {
                        let mut state = lock_state(&welcome.shared);
                        state.create_posted = false;
                        state.create_error =
                            Some("CEF could not queue welcome creation".to_owned());
                        return false;
                    }
                    return true;
                }
            }
        }
        let shared = Arc::new(Mutex::new(SharedState {
            welcome: true,
            welcome_dark: dark,
            bounds: Some(bounds),
            visible: true,
            create_posted: true,
            expected_url: Some(self::scheme::WELCOME_URL_SLASH.to_owned()),
            last_session_url: Some(self::scheme::WELCOME_URL_SLASH.to_owned()),
            ..SharedState::default()
        }));
        self.welcome = Some(CefTab {
            shared: Arc::clone(&shared),
        });
        let mut task = CreateTabTask::new(
            WELCOME_TAB_ID,
            shared,
            self.parent_hwnd,
            self::scheme::WELCOME_URL_SLASH.to_owned(),
            self.waker.clone(),
            Arc::clone(&self.state),
        );
        if post_task(ThreadId::UI, Some(&mut task)) == 0 {
            if let Some(welcome) = &self.welcome {
                let mut state = lock_state(&welcome.shared);
                state.create_posted = false;
                state.create_error = Some("CEF could not queue welcome creation".to_owned());
            }
            return false;
        }
        true
    }

    /// Destroy the dedicated welcome browser (existing close-task path;
    /// mid-run `do_close` destroys its child HWND). No-op when absent.
    pub fn destroy_welcome_browser(&mut self) {
        let Some(welcome) = self.welcome.take() else {
            return;
        };
        {
            let mut state = lock_state(&welcome.shared);
            state.closed = true;
            state.visible = false;
        }
        let mut task = CloseTabTask::new(WELCOME_TAB_ID, Arc::clone(&self.state));
        let _ = post_task(ThreadId::UI, Some(&mut task));
    }

    /// Whether a welcome browser entry currently exists.
    pub fn welcome_browser_exists(&self) -> bool {
        self.welcome.is_some()
    }

    /// Whether the welcome browser has a recorded load/creation
    /// failure the shell has not consumed (spec §Dedicated welcome
    /// browser: load failure surfaces a wake; the shell falls back
    /// to the GPUI overlay). Pure query over the welcome entry;
    /// `take_welcome_load_failure` is the consuming form.
    pub fn welcome_load_failed(&self) -> bool {
        self.welcome.as_ref().is_some_and(|welcome| {
            let state = lock_state(&welcome.shared);
            state.error_suspended || (state.create_error.is_some() && !state.created)
        })
    }

    /// Consume the welcome load-failure flag: returns `true` once per
    /// failure (the error text is cleared), so the shell toasts once.
    pub fn take_welcome_load_failure(&mut self) -> bool {
        let Some(welcome) = &self.welcome else {
            return false;
        };
        let mut state = lock_state(&welcome.shared);
        let failed = state.error_suspended || (state.create_error.is_some() && !state.created);
        if failed {
            state.error_suspended = false;
            state.error = None;
            state.failure = None;
            state.create_error = None;
        }
        failed
    }

    /// Mark a shell tab private (R1 #10). Applied immediately when the
    /// engine entry exists, otherwise at registration in reconcile.
    /// Must be called before the tab's browser is created to take
    /// effect for that browser.
    pub fn set_tab_private(&mut self, tab_id: u64) {
        if let Some(tab) = self.tabs.get(&tab_id) {
            lock_state(&tab.shared).private = true;
        } else if !self.pending_private.contains(&tab_id) {
            self.pending_private.push(tab_id);
        }
    }

    /// Phase 6E: replace the engine-side Shields snapshot
    /// (host key → override) read by `on_before_browse` strip
    /// decisions on the CEF UI thread. Called by the shell at
    /// engine creation with the startup-loaded overrides.
    pub fn set_shields_overrides(
        &mut self,
        overrides: &std::collections::HashMap<String, crate::core::shields::SiteShieldsOverride>,
    ) {
        let mut guard = crate::engine::cef_state::lock(&self.state.shields);
        *guard = overrides.clone();
    }

    /// Opt-in Prism sidecar handoff flag for eligible public GET
    /// downloads. Read on the CEF UI thread by the download handler.
    pub fn set_prism_downloads(&mut self, enabled: bool) {
        self.state
            .prism_downloads
            .store(enabled, std::sync::atomic::Ordering::Release);
    }

    fn take_pending_private(&mut self, tab_id: u64) -> bool {
        if let Some(index) = self.pending_private.iter().position(|id| *id == tab_id) {
            self.pending_private.remove(index);
            true
        } else {
            false
        }
    }

    /// Sync every tab's owning Space (R4d) from the shell. Existing
    /// engine entries update in place; not-yet-registered tabs pend
    /// until registration (same pattern as `set_tab_private`). Only
    /// affects future browser creation; a live browser keeps the
    /// context it was created in.
    pub fn sync_space_keys(&mut self, keys: &[(u64, String)]) {
        // Pending upsert covers ONLY unregistered tabs: registered
        // tabs update in place below and must never re-enter the
        // pending table (it would grow to every live tab).
        let pending_keys: Vec<(u64, String)> = keys
            .iter()
            .filter(|(tab_id, _)| !self.tabs.contains_key(tab_id))
            .cloned()
            .collect();
        sync_pending_space_keys(&mut self.pending_space_keys, &pending_keys);
        for (tab_id, space_name) in keys {
            if let Some(tab) = self.tabs.get(tab_id) {
                let mut state = lock_state(&tab.shared);
                if state.space_key.as_deref() != Some(space_name.as_str()) {
                    state.space_key = Some(space_name.clone());
                }
            }
        }
        // Rust-review (blocker 3): tabs whose key became empty (moved
        // into the default area) never appear in `keys` (empty keys
        // are filtered shell-side), so clear stale keys explicitly:
        // any registered tab whose id is absent gets space_key=None
        // UNLESS it is private/ephemeral (already None). This makes
        // discard->recreate land in the global context as intended.
        let present: std::collections::HashSet<u64> = keys.iter().map(|(id, _)| *id).collect();
        for (tab_id, tab) in &self.tabs {
            if !present.contains(tab_id) {
                let mut state = lock_state(&tab.shared);
                if state.space_key.is_some() && state.created {
                    // Only clear for LIVE tabs we can prove moved:
                    // shell sends empty-key tabs every frame, so a
                    // live tab absent from keys is in default/legacy.
                    state.space_key = None;
                }
            }
        }
    }

    fn take_pending_space_key(&mut self, tab_id: u64) -> Option<String> {
        if let Some(index) = self
            .pending_space_keys
            .iter()
            .position(|(id, _)| *id == tab_id)
        {
            Some(self.pending_space_keys.remove(index).1)
        } else {
            None
        }
    }

    pub fn display_version(&self) -> String {
        CEF_DISPLAY_VERSION.to_owned()
    }

    pub fn web_rendering_available(&self) -> bool {
        true
    }

    pub fn spin(&mut self) {}

    /// No-op seam kept for the many engine call sites: the GPUI host
    /// repaints on its own frame schedule and needs no wake-up here.
    fn request_redraw(&self) {}

    pub fn on_engine_wake(&mut self) {
        self.request_redraw();
    }

    pub fn shutdown(&mut self) {
        if self.shutting_down {
            return;
        }
        self.shutting_down = true;
        self.state
            .lifecycle
            .shutting_down
            .store(true, Ordering::Release);
        // Extension host lifecycle (Task 9): flush dirty storage
        // (state.json/local.json: enabled flags, permissions, DNR dynamic
        // rules, per-site filtering) before browsers close or CEF tears
        // down. Runs after `shutting_down` is set so no maintenance tick
        // reschedules, and before any exit fallback below.
        extensions::shutdown_host(&self.state);
        self.active_tab = None;
        let tabs = std::mem::take(&mut self.tabs);
        // The welcome browser joins the shutdown close list like any tab
        // browser (never destroyed synchronously inside do_close). Its
        // quota counts only when CEF actually created it (ruling 6):
        // an uncreated entry never fires do_close, so counting it
        // would strand the wait below until the deadline.
        let welcome = self.welcome.take();
        let welcome_entry = welcome.as_ref().map(|tab| {
            let state = lock_state(&tab.shared);
            WelcomeEntry {
                created: state.created,
                create_posted: state.create_posted,
            }
        });
        // Extension popup (Task 7): close its browser with the rest so
        // shutdown never waits on an orphaned popup child. Its quota
        // counts only when CEF actually created the browser.
        let popup = {
            let mut slot = crate::engine::cef_state::lock(&self.state.ext_popup_shared);
            slot.take()
        };
        self.ext_popup_open = false;
        self.state.ext_popup_open.store(false, Ordering::Release);
        let mut popup_tab_id = 0;
        let mut popup_created = false;
        if let Some(shared) = popup {
            let mut state = lock_state(&shared);
            popup_created = state.created;
            state.closed = true;
            state.visible = false;
            drop(state);
            popup_tab_id = self.state.ext_popup_tab_id.swap(0, Ordering::AcqRel);
        }
        let do_close_base = self.state.lifecycle.do_close_count.load(Ordering::Acquire);
        let expected_do_close = do_close_base
            + welcome_shutdown_quota(tabs.len(), welcome_entry.as_ref())
            + usize::from(popup_created);
        if let Some(welcome) = welcome {
            {
                let mut state = lock_state(&welcome.shared);
                state.closed = true;
            }
            let mut task = CloseTabTask::new(WELCOME_TAB_ID, Arc::clone(&self.state));
            let _ = post_task(ThreadId::UI, Some(&mut task));
        }
        if popup_tab_id != 0 {
            let mut task = CloseTabTask::new(popup_tab_id, Arc::clone(&self.state));
            let _ = post_task(ThreadId::UI, Some(&mut task));
        }
        for (id, tab) in tabs {
            {
                let mut state = lock_state(&tab.shared);
                state.closed = true;
            }
            let mut task = CloseTabTask::new(id, Arc::clone(&self.state));
            let _ = post_task(ThreadId::UI, Some(&mut task));
        }
        // Destroying the top-level parent window (owned by this winit/main
        // thread) destroys the CEF child windows, which is what drives
        // on_before_close on CEF's UI thread. Without this, do_close's
        // contract can never complete while this thread blocks below.
        // Wait until CEF has entered do_close for every closing tab first:
        // destroying the parent earlier races CEF's own close processing
        // and can strand a browser without on_before_close.
        let do_close_deadline = Instant::now() + Duration::from_millis(2_000);
        while self.state.lifecycle.do_close_count.load(Ordering::Acquire) < expected_do_close
            && self.state.lifecycle.open_browsers.load(Ordering::Acquire) > 0
            && Instant::now() < do_close_deadline
        {
            std::thread::sleep(Duration::from_millis(10));
        }
        if self.parent_hwnd != 0 {
            // SAFETY: `parent_hwnd` is this app's winit top-level window,
            // created on the calling thread; shutdown runs on that same
            // thread during Runtime drop, before the window object drops.
            // Under the GPUI host the HWND is the GPUI top-level window
            // and shutdown likewise runs on the main thread (close/quit
            // hooks) while that window is still alive.
            unsafe {
                let _ = DestroyWindow(self.parent_hwnd as *mut core::ffi::c_void);
            }
        }
        let deadline = Instant::now() + Duration::from_millis(5_000);
        while self.state.lifecycle.open_browsers.load(Ordering::Acquire) > 0
            && Instant::now() < deadline
        {
            std::thread::sleep(Duration::from_millis(10));
        }
        let open = self.state.lifecycle.open_browsers.load(Ordering::Acquire);
        if open > 0 {
            // cef::shutdown with live browsers blocks forever waiting for
            // teardown that needs this thread; exit instead of wedging.
            eprintln!(
                "tessera: {open} CEF browser(s) did not close in time; exiting without CEF shutdown"
            );
            std::process::exit(0);
        }
        if !SHUTDOWN_DONE.swap(true, Ordering::AcqRel) {
            ::cef::shutdown();
        }
    }

    pub fn reconcile(
        &mut self,
        valid_tabs: &[u64],
        active: Option<(u64, &str)>,
        panes: &[PaneSpec],
    ) -> bool {
        let is_web = active.is_some_and(|(_, url)| !url.starts_with("tessera://"));
        let active_id = active.map(|(id, _)| id);
        let mut changed = false;

        // Drop pending-private marks for tabs that no longer exist
        // (e.g. closed while still an internal page, never registered).
        self.pending_private.retain(|id| valid_tabs.contains(id));
        let removed: Vec<u64> = self
            .tabs
            .keys()
            .copied()
            .filter(|id| !valid_tabs.contains(id))
            .collect();
        for id in removed {
            self.drop_tab(id);
            changed = true;
        }

        // Adopt CEF-created popup browsers for every valid tab, not just the
        // active one: reconcile's create path below only runs for the active
        // tab, so a background popup never adopted here would be orphaned
        // (browser + HWND alive) if its tab were closed before activation —
        // the removed-loop above only sees engine tabs. With an engine entry
        // from the start, closing the session tab drops it normally.
        for id in valid_tabs {
            if !self.tabs.contains_key(id) {
                if let Some(shared) = self.state.popups.take_shared(*id) {
                    if self.take_pending_private(*id) {
                        lock_state(&shared).private = true;
                    }
                    if let Some(space_key) = self.take_pending_space_key(*id) {
                        lock_state(&shared).space_key = Some(space_key);
                    }
                    self.tabs.insert(*id, CefTab { shared });
                    changed = true;
                }
            }
        }
        // Sweep tombstoned self-closed popup registrations whose tab is
        // already gone from the session.
        // shortcut: a frame racing the adoption event could sweep a
        // tombstone a moment early; the page load that triggers self-close
        // takes longer than the immediate waker wakeup in practice.
        let candidates: Vec<(u64, Arc<Mutex<SharedState>>)> = {
            let states = self.state.popups.lock_shared_states();
            states
                .iter()
                .filter(|(id, _)| !valid_tabs.contains(id))
                .map(|(id, shared)| (*id, Arc::clone(shared)))
                .collect()
        };
        // Also sweep shell-created (on_open_urlfrom_tab) registrations
        // whose tab is gone: they are indistinguishable from a fresh
        // adoption state, so sweeping one a frame early is harmless —
        // reconcile's fresh-state fallback recreates equivalent state.
        // CEF-created popup registrations (create_posted=true) awaiting
        // adoption are preserved.
        let tombstoned: Vec<u64> = candidates
            .into_iter()
            .filter(|(_, shared)| {
                let state = lock_state(shared);
                state.closed || !state.create_posted
            })
            .map(|(id, _)| id)
            .collect();
        if !tombstoned.is_empty() {
            let mut states = self.state.popups.lock_shared_states();
            for id in tombstoned {
                states.remove(&id);
            }
            changed = true;
        }

        if self.active_tab != active_id {
            let mut focus = self.focus;
            focus.on_tab_switch();
            self.focus = focus;
            self.active_tab = active_id;
            changed = true;
        }

        if is_web {
            if let Some((tab_id, url)) = active {
                let needs_create = !self.tabs.contains_key(&tab_id);
                if needs_create {
                    if let Ok(parsed) = Url::parse(url) {
                        // Adopt a CEF-created popup browser's state when this
                        // tab came from `on_before_popup` (its browser already
                        // exists; `create_posted` is preset so the create path
                        // below stays out of the way). Fresh tabs get a new
                        // state seeded with the session URL as expected.
                        let shared = self.state.popups.take_shared(tab_id).unwrap_or_else(|| {
                            Arc::new(Mutex::new(SharedState {
                                expected_url: Some(parsed.to_string()),
                                last_session_url: Some(parsed.to_string()),
                                ext_page_host: self::request::extension_page_host_for_url(url),
                                ..SharedState::default()
                            }))
                        });
                        if self.take_pending_private(tab_id) {
                            lock_state(&shared).private = true;
                        }
                        if let Some(space_key) = self.take_pending_space_key(tab_id) {
                            lock_state(&shared).space_key = Some(space_key);
                        }
                        let tab = CefTab { shared };
                        self.tabs.insert(tab_id, tab);
                        changed = true;
                    }
                } else if let Some(tab) = self.tabs.get(&tab_id) {
                    let parsed = Url::parse(url).ok();
                    if let Some(parsed) = parsed {
                        let should_navigate = {
                            let mut state = lock_state(&tab.shared);
                            let navigate = should_navigate_to_session(
                                url,
                                state.expected_url.as_deref(),
                                state.current_url.as_deref(),
                                state.last_session_url.as_deref(),
                            );
                            state.last_session_url = Some(url.to_owned());
                            if navigate {
                                state.expected_url = Some(url.to_owned());
                                state.ext_page_host =
                                    self::request::extension_page_host_for_url(url);
                                state.error = None;
                                state.failure = None;
                                state.error_suspended = false;
                                state.create_error = None;
                                state.last_seen_url = state.current_url.clone();
                                true
                            } else {
                                false
                            }
                        };
                        if should_navigate {
                            let target = parsed.to_string();
                            let mut task = NavigateTask::new(tab_id, target);
                            let _ = post_task(ThreadId::UI, Some(&mut task));
                            changed = true;
                        }
                    }
                }
                // A freshly created tab still needs its CEF browser. Creation is
                // deferred until paint has supplied bounds when possible; the
                // placeholder window size is only a fallback.
                if let Some(tab) = self.tabs.get(&tab_id) {
                    let needs_create = {
                        let state = lock_state(&tab.shared);
                        should_create_browser(
                            state.create_posted,
                            state.created,
                            state.create_error.is_some(),
                        )
                    };
                    if needs_create {
                        let initial_bounds = state_bounds_or_default(tab);
                        {
                            let mut state = lock_state(&tab.shared);
                            if state.bounds.is_none() {
                                state.bounds = Some(initial_bounds);
                            }
                            state.create_posted = true;
                        }
                        let url_owned = url.to_owned();
                        let mut task = CreateTabTask::new(
                            tab_id,
                            Arc::clone(&tab.shared),
                            self.parent_hwnd,
                            url_owned,
                            self.waker.clone(),
                            Arc::clone(&self.state),
                        );
                        if post_task(ThreadId::UI, Some(&mut task)) == 0 {
                            let mut state = lock_state(&tab.shared);
                            state.create_posted = false;
                            state.create_error =
                                Some("CEF could not queue browser creation".to_owned());
                            changed = true;
                        }
                    }
                }
            }
        }

        // R4b secondary panes: ensure engine entries + creation for
        // each visible pane that is not the active tab, and hand the
        // shell's pane bounds to their SharedState (paint applies them
        // via the existing apply path). The focused pane is `active`.
        // Record every pane's rect (including the focused one) so
        // paint_active_content can size the focused pane correctly.
        self.pane_bounds = panes.iter().map(|(id, bounds, _)| (*id, *bounds)).collect();
        if let Some(focused) = active_id {
            if let Some((_, bounds, _)) = panes.iter().find(|(id, _, _)| *id == focused) {
                // GPUI shells have no shell paint pass to supply the
                // focused pane's bounds (`paint_active_content` writes
                // them every shell frame from this same map), so record
                // the active pane's rect into its SharedState here as
                // well. For the shell this writes the identical
                // value paint would write; the apply task at the end
                // of reconcile moves the child exactly as the
                // paint-driven path does.
                if let Some(tab) = self.tabs.get(&focused) {
                    let mut state = lock_state(&tab.shared);
                    if state.bounds != Some(*bounds) {
                        state.bounds = Some(*bounds);
                        changed = true;
                    }
                }
            }
        }
        for (pane_id, pane_bounds, _focused) in panes {
            if Some(*pane_id) == active_id {
                continue;
            }
            if !self.tabs.contains_key(pane_id) {
                let shared = self
                    .state
                    .popups
                    .take_shared(*pane_id)
                    .unwrap_or_else(|| Arc::new(Mutex::new(SharedState::default())));
                if let Some(index) = self
                    .pending_expected_urls
                    .iter()
                    .position(|(id, _)| id == pane_id)
                {
                    let (_, expected) = self.pending_expected_urls.remove(index);
                    let mut state = lock_state(&shared);
                    state.ext_page_host = self::request::extension_page_host_for_url(&expected);
                    state.expected_url = Some(expected);
                }
                if self.take_pending_private(*pane_id) {
                    lock_state(&shared).private = true;
                }
                if let Some(space_key) = self.take_pending_space_key(*pane_id) {
                    lock_state(&shared).space_key = Some(space_key);
                }
                self.tabs.insert(*pane_id, CefTab { shared });
                changed = true;
            }
            if let Some(tab) = self.tabs.get(pane_id) {
                {
                    let mut state = lock_state(&tab.shared);
                    if state.bounds != Some(*pane_bounds) {
                        state.bounds = Some(*pane_bounds);
                        changed = true;
                    }
                }
                let needs_create = {
                    let state = lock_state(&tab.shared);
                    should_create_browser(
                        state.create_posted,
                        state.created,
                        state.create_error.is_some(),
                    )
                };
                if needs_create {
                    let expected = lock_state(&tab.shared).expected_url.clone();
                    let initial_url = expected.clone().unwrap_or_else(|| "about:blank".to_owned());
                    {
                        let mut state = lock_state(&tab.shared);
                        state.create_posted = true;
                    }
                    let mut task = CreateTabTask::new(
                        *pane_id,
                        Arc::clone(&tab.shared),
                        self.parent_hwnd,
                        initial_url,
                        self.waker.clone(),
                        Arc::clone(&self.state),
                    );
                    if post_task(ThreadId::UI, Some(&mut task)) == 0 {
                        let mut state = lock_state(&tab.shared);
                        state.create_posted = false;
                        state.create_error =
                            Some("CEF could not queue browser creation".to_owned());
                        changed = true;
                    }
                }
            }
        }

        // Desired visibility applies to the active web tab plus any
        // split panes. JS dialogs/permission prompts and error pages
        // still hide the child; a context menu is a separate top-level
        // popup window, so the right-clicked page stays visible behind
        // it. Context menu popup open state is tracked shell-side.
        for (id, tab) in &self.tabs {
            let mut state = lock_state(&tab.shared);
            let in_panes = panes.iter().any(|(pane_id, _, _)| pane_id == id);
            let desired_visible = tab_child_visible(
                is_web,
                Some(*id) == active_id || in_panes,
                state.modal.kind(),
                state.error_suspended,
            );
            if state.visible != desired_visible {
                state.visible = desired_visible;
                changed = true;
            }
        }

        if self.apply_page_focus() {
            changed = true;
        }
        if self.request_ready_applies() {
            changed = true;
        }
        if changed {
            self.request_redraw();
        }
        self.ext_tab_order.clear();
        self.ext_tab_order.extend_from_slice(valid_tabs);
        self.publish_ext_tab_snapshot();
        changed
    }

    /// Publish the ordered session-tab snapshot for
    /// `BrowserOps::tabs()` (Task 7): extension pages (uBOLite popup)
    /// read hostname/title/active from here. Order = the last
    /// reconcile's `valid_tabs` (sidebar order); ids are our tab ids
    /// as `i64`. Fields the engine doesn't track
    /// (pinned/discarded/width) stay honest defaults rather than
    /// invented values.
    fn publish_ext_tab_snapshot(&self) {
        let active = self.active_tab;
        let infos: Vec<tessera_extensions::host::TabInfo> = self
            .ext_tab_order
            .iter()
            .enumerate()
            .filter_map(|(index, tab_id)| {
                let tab = self.tabs.get(tab_id)?;
                let state = lock_state(&tab.shared);
                let url = state
                    .current_url
                    .clone()
                    .or_else(|| state.expected_url.clone())
                    .unwrap_or_default();
                Some(tessera_extensions::host::TabInfo {
                    id: i64::try_from(*tab_id).ok()?,
                    index: i64::try_from(index).unwrap_or(0),
                    window_id: 1,
                    active: Some(*tab_id) == active,
                    pinned: false,
                    highlighted: Some(*tab_id) == active,
                    incognito: state.private,
                    url,
                    title: state.title.clone().unwrap_or_default(),
                    fav_icon_url: state.icon_url.clone().unwrap_or_default(),
                    status: if state.loading {
                        "loading".to_owned()
                    } else {
                        "complete".to_owned()
                    },
                    discarded: state.discarded,
                    audible: state.audible,
                    muted_info: tessera_extensions::host::MutedInfo { muted: state.muted },
                    width: 0,
                    height: 0,
                    last_accessed: 0.0,
                })
            })
            .collect();
        *super::cef_state::lock(&self.state.ext_tab_snapshot) = infos;
    }

    pub fn take_download_records(&mut self) -> Vec<crate::core::storage::DownloadRecord> {
        self.state.downloads.take_records()
    }

    /// Drain validated welcome-page bridge actions queued by the scheme
    /// factory, in arrival order. Called on the shell's engine-wake
    /// path; empty when nothing arrived.
    pub fn take_welcome_actions(&self) -> Vec<crate::core::welcome_action::WelcomeAction> {
        let mut queue = super::cef_state::lock(&self.state.welcome_actions);
        queue.drain(..).collect()
    }

    /// Clone of the shell waker handed to off-thread shell work
    /// (Task 8 preview builds) so a worker can wake the GPUI main
    /// thread without holding the engine. Construction always
    /// receives a waker, so this never fails.
    pub fn shell_waker(&self) -> UiWaker {
        self.waker.clone()
    }

    /// Push one import preview/report/error payload to the welcome
    /// page (Task 8). The JSON payload is validated + re-serialized
    /// by `scheme::welcome_import_preview_script` before any
    /// interpolation, and the UI-thread task re-checks the frame is
    /// still the welcome document. Invalid payloads, shutdown, and
    /// an unqueueable task all drop silently (the GPUI toast is the
    /// shell-side record).
    pub fn push_welcome_import_payload(&self, payload_json: &str) {
        if self.shutting_down {
            return;
        }
        let Some(script) = self::scheme::welcome_import_preview_script(payload_json) else {
            return;
        };
        let mut task = WelcomeScriptTask::new(script);
        let _ = post_task(ThreadId::UI, Some(&mut task));
    }

    /// Push one confirmed save outcome (`complete`/`skip`, success or
    /// failure with a short message) to the welcome page. The page
    /// shows its done screen (or Essentials after skip) only from
    /// this push. Validated + re-serialized engine-side; the task
    /// re-checks the frame is still the welcome document.
    pub fn push_welcome_save_result(&self, action: &str, ok: bool, message: &str) {
        if self.shutting_down {
            return;
        }
        let payload = serde_json::json!({
            "action": action,
            "ok": ok,
            "message": message,
        })
        .to_string();
        let Some(script) = self::scheme::welcome_save_result_script(&payload) else {
            return;
        };
        let mut task = WelcomeScriptTask::new(script);
        let _ = post_task(ThreadId::UI, Some(&mut task));
    }

    /// Request a host-fetched favicon for a welcome Essential: the
    /// host is validated + normalized against the scheme favicon
    /// rules first (invalid or overlong input never reaches a fetch
    /// URL or a script string), then a UI-thread task downloads
    /// `https://<host>/favicon.ico` via CEF `download_image` on the
    /// welcome browser. No-op when shutting down or the task cannot
    /// be queued (the tile keeps its letter fallback).
    pub fn fetch_welcome_favicon(&self, host: &str) {
        if self.shutting_down {
            return;
        }
        let Some(host) = self::scheme::normalized_favicon_host(host) else {
            return;
        };
        let mut task = FetchWelcomeFaviconTask::new(host, Arc::clone(&self.state));
        let _ = post_task(ThreadId::UI, Some(&mut task));
    }

    pub fn active_downloads(&self) -> Vec<ActiveDownload> {
        self.state.downloads.snapshot()
    }

    /// Cancel/pause/resume an in-progress download (called on the main
    /// thread; the CEF callback itself runs on the UI thread via task).
    pub fn download_action(&self, tab_id: u64, id: u32, action: DownloadAction) {
        let mut task = DownloadActionTask::new(tab_id, id, action as i32, Arc::clone(&self.state));
        let _ = post_task(ThreadId::UI, Some(&mut task));
    }

    pub fn sync_active_view(&mut self) -> Option<ActiveViewState> {
        let id = self.active_tab?;
        let tab = self.tabs.get(&id)?;
        let mut state = lock_state(&tab.shared);
        if !state.visible {
            return None;
        }
        let wv_url = state.current_url.clone();
        let mut pending = false;
        if let Some(expected) = state.expected_url.clone() {
            match &wv_url {
                Some(url) if same_url(url, &expected) => {
                    state.expected_url = None;
                }
                Some(url)
                    if state
                        .last_seen_url
                        .as_deref()
                        .is_some_and(|seen| same_url(url, seen)) =>
                {
                    pending = true;
                }
                Some(_) => {
                    state.expected_url = None;
                }
                None => {
                    pending = true;
                }
            }
        }
        state.last_seen_url = wv_url.clone();
        let title = if pending {
            None
        } else {
            state.title.clone().filter(|title| !title.trim().is_empty())
        };
        let _ = &state; // failure cloned below after title moves
        Some(ActiveViewState {
            url: wv_url,
            title,
            pending,
            find_active_ordinal: state.find_active_ordinal,
            find_count: state.find_count,
            zoom_applied: state.applied_zoom_level,
            audible: state.audible,
            media_audio: state.media_audio,
            media_video: state.media_video,
            failure: state.failure.clone(),
            loading: state.loading,
            muted: state.muted,
        })
    }

    /// Answer a pending custom JS dialog from the shell. The CEF callback
    /// continuation runs on CEF's UI thread via a posted task.
    pub fn answer_js_dialog(
        &mut self,
        request_id: u64,
        tab_id: u64,
        success: bool,
        user_input: Option<String>,
    ) {
        let shared = self.tabs.get(&tab_id).map(|tab| Arc::clone(&tab.shared));
        let mut task = JsDialogAnswerTask::new(
            request_id,
            tab_id,
            shared,
            i32::from(success),
            user_input,
            self.waker.clone(),
            Arc::clone(&self.state),
        );
        if post_task(ThreadId::UI, Some(&mut task)) == 0 {
            // Could not queue the continuation (engine closing): leave the
            // registration in place. Removing it here would drop a CEF
            // callback wrapper on the winit thread, and at shutdown the
            // renderer goes away with the process anyway.
        }
        self.request_redraw();
    }

    /// Answer a pending permission prompt from the shell. The CEF
    /// continuation runs on CEF's UI thread via a posted task.
    pub fn answer_permission_prompt(
        &mut self,
        request_id: u64,
        tab_id: u64,
        allowed: bool,
        requested_permissions: u32,
    ) {
        let shared = self.tabs.get(&tab_id).map(|tab| Arc::clone(&tab.shared));
        let mut task = PermissionAnswerTask::new(
            request_id,
            tab_id,
            shared,
            allowed,
            requested_permissions,
            self.waker.clone(),
            Arc::clone(&self.state),
        );
        if post_task(ThreadId::UI, Some(&mut task)) == 0 {
            // Engine closing: leave the registration (see answer_js_dialog).
        }
        self.request_redraw();
    }

    /// Answer a custom context menu from the shell (see Engine facade).
    /// The continuation runs on CEF's UI thread via a posted task.
    pub fn answer_context_menu(&mut self, request_id: u64, tab_id: u64, command: Option<i32>) {
        let shared = self.tabs.get(&tab_id).map(|tab| Arc::clone(&tab.shared));
        let mut task = ContextMenuAnswerTask::new(
            request_id,
            tab_id,
            shared,
            command,
            self.waker.clone(),
            Arc::clone(&self.state),
        );
        if post_task(ThreadId::UI, Some(&mut task)) == 0 {
            // Engine closing: leave the registration (see answer_js_dialog).
        }
        self.request_redraw();
    }

    pub fn reload_tab(&mut self, tab_id: u64) {
        if let Some(tab) = self.tabs.get(&tab_id) {
            {
                let mut state = lock_state(&tab.shared);
                state.error = None;
                state.failure = None;
                state.error_suspended = false;
                state.create_error = None;
                state.reset_scroll_on_load = true;
            }
            let mut task = ReloadTask::new(tab_id);
            let _ = post_task(ThreadId::UI, Some(&mut task));
            self.request_redraw();
        }
    }

    /// Find in the active tab (R2). `find_next=false` starts a new search.
    pub fn find_active(&mut self, text: &str, forward: bool, find_next: bool) {
        let Some(tab_id) = self.active_tab else {
            return;
        };
        let mut task = FindTask::new(tab_id, text.to_owned(), forward, find_next);
        let _ = post_task(ThreadId::UI, Some(&mut task));
    }

    /// Stop finding in the active tab and clear the selection.
    pub fn stop_finding_active(&mut self) {
        let Some(tab_id) = self.active_tab else {
            return;
        };
        if let Some(tab) = self.tabs.get(&tab_id) {
            let mut state = lock_state(&tab.shared);
            state.find_count = 0;
            state.find_active_ordinal = 0;
        }
        let mut task = StopFindTask::new(tab_id);
        let _ = post_task(ThreadId::UI, Some(&mut task));
    }

    /// Set the desired zoom level (CEF level: 0 = 100%) for the active
    /// tab and post an apply task. The level is recorded first, so a
    /// browser created later still gets it (see `ZoomTask`).
    pub fn set_zoom_active(&mut self, level: f64) {
        let Some(tab_id) = self.active_tab else {
            return;
        };
        let Some(tab) = self.tabs.get(&tab_id) else {
            return;
        };
        lock_state(&tab.shared).desired_zoom_level = level;
        let mut task = ZoomTask::new(tab_id, Arc::clone(&tab.shared));
        let _ = post_task(ThreadId::UI, Some(&mut task));
    }

    /// Seed `expected_url` for a tab whose engine entry may not exist
    /// yet (secondary split panes). When the entry exists the seed is
    /// applied immediately; otherwise it is applied at registration.
    pub fn seed_expected_url(&mut self, tab_id: u64, url: &str) {
        if let Some(tab) = self.tabs.get(&tab_id) {
            lock_state(&tab.shared).expected_url = Some(url.to_owned());
        } else {
            // Recorded on the pending map keyed by tab id; consumed in
            // reconcile when the entry is created.
            if self
                .pending_expected_urls
                .iter()
                .all(|(id, _)| *id != tab_id)
            {
                self.pending_expected_urls.push((tab_id, url.to_owned()));
            }
        }
    }

    /// Discard a tab's browser (R4a): marks it discarded and posts the
    /// same close task as a tab close. The shell tab survives; the
    /// browser is recreated on next activation. No-op without a tab.
    pub fn discard_tab(&mut self, tab_id: u64) {
        let Some(tab) = self.tabs.get(&tab_id) else {
            return;
        };
        {
            let mut state = lock_state(&tab.shared);
            if state.closed || state.discarded || !state.created {
                return;
            }
            state.discarded = true;
        }
        let mut task = CloseTabTask::new(tab_id, Arc::clone(&self.state));
        let _ = post_task(ThreadId::UI, Some(&mut task));
    }

    /// Whether the engine currently has a live browser for this tab.
    /// D3: queue mute/unmute for a tab's live browser (CEF UI
    /// thread task) and remember it for recreation replay.
    pub fn set_tab_audio_muted(&mut self, tab_id: u64, muted: bool) {
        let Some(tab) = self.tabs.get(&tab_id) else {
            return;
        };
        {
            let mut state = lock_state(&tab.shared);
            state.muted = muted;
        }
        let mut task = SetAudioMutedTask::new(tab_id, muted);
        let _ = post_task(ThreadId::UI, Some(&mut task));
    }

    /// D1-D3: snapshot every tab's feedback (loading/audible/muted/
    /// icon). Icons are cloned out (<= cap each); the shell stores
    /// them keyed by tab and drops them on close.
    pub fn take_tab_feedback(&self) -> Vec<crate::engine::TabFeedback> {
        // Keep the extension tab snapshot fresh on the same cadence
        // the shell already polls feedback (url/title/loading drift
        // without a reconcile lands here), preserving the sidebar
        // order captured by the last reconcile.
        self.publish_ext_tab_snapshot();
        self.tabs
            .iter()
            .map(|(tab_id, tab)| {
                let state = lock_state(&tab.shared);
                crate::engine::TabFeedback {
                    tab_id: *tab_id,
                    loading: state.loading,
                    audible: state.audible,
                    muted: state.muted,
                    icon_png: state.icon_png.clone(),
                }
            })
            .collect()
    }

    pub fn tab_has_browser(&self, tab_id: u64) -> bool {
        self.tabs
            .get(&tab_id)
            .is_some_and(|tab| lock_state(&tab.shared).created)
    }

    /// Record find-bar visibility on the active tab so its keyboard
    /// handler can forward Esc as CloseFind while the page has focus.
    pub fn set_find_bar_open(&mut self, open: bool) {
        let Some(tab_id) = self.active_tab else {
            return;
        };
        if let Some(tab) = self.tabs.get(&tab_id) {
            lock_state(&tab.shared).find_bar_open = open;
        }
    }

    /// Queue JS evaluation in the active tab's main frame (G2 probe,
    /// dev-only, via CDP Runtime.evaluate so the result returns).
    /// Returns the request id to poll via `take_js_eval_result`, or
    /// None when there is no active live tab.
    pub fn eval_active_js(&mut self, script: String) -> Option<u64> {
        let tab_id = self.active_tab?;
        let tab = self.tabs.get(&tab_id)?;
        if !lock_state(&tab.shared).created {
            return None;
        }
        static NEXT_EVAL: AtomicU64 = AtomicU64::new(1);
        let request_id = NEXT_EVAL.fetch_add(1, Ordering::Relaxed);
        let mut task = EvalJsCdpTask::new(tab_id, Arc::clone(&tab.shared), request_id, script);
        if post_task(ThreadId::UI, Some(&mut task)) == 0 {
            return None;
        }
        Some(request_id)
    }

    /// Raw title peek for the active tab (G2 probe): bypasses the
    /// pending/visible gates in `sync_active_view`, which would
    /// otherwise hide the result while the probe page is settling.
    pub fn peek_active_title(&mut self) -> Option<String> {
        let tab_id = self.active_tab?;
        let tab = self.tabs.get(&tab_id)?;
        lock_state(&tab.shared).title.clone()
    }

    /// Take a finished probe result for `request_id` (G2 dev probe).
    pub fn take_js_eval_result(&mut self, request_id: u64) -> Option<String> {
        let tab_id = self.active_tab?;
        let tab = self.tabs.get(&tab_id)?;
        lock_state(&tab.shared).js_eval_results.remove(&request_id)
    }

    /// Print the active tab via CEF's built-in print flow. Returns
    /// false when no live browser exists yet (nothing to print).
    /// Delete CEF-side cookies for one origin (R6 step 10). Posted to
    /// the CEF UI thread; returns whether the task was queued.
    pub fn clear_site_data(&mut self, origin: &str, space_key: &str) -> bool {
        let mut task = ClearSiteDataTask::new(
            origin.to_owned(),
            space_key.to_owned(),
            Arc::clone(&self.state),
        );
        post_task(ThreadId::UI, Some(&mut task)) != 0
    }

    pub fn print_active(&mut self) -> bool {
        let Some(tab_id) = self.active_tab else {
            return false;
        };
        let created = self
            .tabs
            .get(&tab_id)
            .is_some_and(|tab| lock_state(&tab.shared).created);
        if !created {
            return false;
        }
        let mut task = PrintTask::new(tab_id);
        let _ = post_task(ThreadId::UI, Some(&mut task));
        true
    }

    /// Open DevTools for the active tab in a new OS window (R5). The
    /// `BrowserHost` call runs on CEF's UI thread via a posted task,
    /// never on the winit thread. Returns false when DevTools is not
    /// enabled by `TESSERA_DEVTOOLS`, when there is no active live
    /// browser, or when the task could not be queued.
    pub fn show_dev_tools_active(&mut self) -> bool {
        if !devtools_enabled() {
            return false;
        }
        let Some(tab_id) = self.active_tab else {
            return false;
        };
        let Some(tab) = self.tabs.get(&tab_id) else {
            return false;
        };
        if !lock_state(&tab.shared).created {
            return false;
        }
        let mut task = ShowDevToolsTask::new(tab_id, Arc::clone(&tab.shared));
        post_task(ThreadId::UI, Some(&mut task)) != 0
    }

    /// Close the active tab's DevTools window (R5), via a task on
    /// CEF's UI thread. Returns false under the same conditions as
    /// `show_dev_tools_active`; closing when none is open is a CEF
    /// no-op and still returns true once queued.
    pub fn close_dev_tools_active(&mut self) -> bool {
        if !devtools_enabled() {
            return false;
        }
        let Some(tab_id) = self.active_tab else {
            return false;
        };
        let Some(tab) = self.tabs.get(&tab_id) else {
            return false;
        };
        if !lock_state(&tab.shared).created {
            return false;
        }
        let mut task = CloseDevToolsTask::new(tab_id, Arc::clone(&tab.shared));
        post_task(ThreadId::UI, Some(&mut task)) != 0
    }

    /// Whether DevTools is currently open for the active tab (R5).
    /// Posts a query task that refreshes the cached flag from
    /// `has_dev_tools` on CEF's UI thread and returns the last-known
    /// value, so this never touches `BrowserHost` on the winit thread
    /// (a manual close of the DevTools window shows up on the next
    /// call). Always false when DevTools is not enabled.
    /// Requests blocked by extension DNR rules this session.
    pub fn dnr_blocked_count(&self) -> u64 {
        extensions::dnr_blocked_count()
    }

    /// Whether the bundled ads/tracker blocker extension (uBlock
    /// Origin Lite) is installed and enabled (Task 9).
    pub fn ads_blocker_enabled(&self) -> bool {
        matches!(
            super::ads_blocker_state(&self.extension_summaries()),
            super::AdsBlockerState::Enabled
        )
    }

    /// Honest blocker status line derived from the extension host.
    pub fn ads_blocker_status(&self) -> String {
        super::ads_blocker_status(&self.extension_summaries())
    }

    /// Enable or disable the bundled ads/tracker blocker extension.
    /// Returns false when no blocker extension is installed.
    pub fn set_ads_blocker_enabled(&mut self, enabled: bool) -> bool {
        let summaries = self.extension_summaries();
        let Some(blocker) = summaries.iter().find(|s| super::is_ads_blocker(s)) else {
            return false;
        };
        let key = blocker.key;
        let changed = blocker.enabled != enabled;
        if changed {
            self.set_extension_enabled(key, enabled);
        }
        true
    }

    /// Installed-extension summaries (Task 8 panel seam).
    pub fn extension_summaries(&self) -> Vec<tessera_extensions::host::ExtSummary> {
        extensions::extension_summaries(&self.state)
    }

    /// Whether the extension host has any installed extension.
    pub fn extensions_installed(&self) -> bool {
        extensions::extensions_installed(&self.state)
    }

    /// Install or update an extension from a file or unpacked folder
    /// (Task 8 panel seam). Runs on the calling thread under the host
    /// lock; ops posts any browser work to the CEF UI thread.
    pub fn install_extension(
        &mut self,
        path: &std::path::Path,
    ) -> Result<tessera_extensions::host::ExtKey, String> {
        let mut ops = extensions::CefOps::new(Arc::clone(&self.state), self.waker.clone());
        let result = extensions::install_extension(&self.state, &mut ops, path);
        // Start the host maintenance timer when installing into a host
        // that had no extensions left (its timer stops when empty).
        extensions::schedule_host_tick(&self.state, extensions::HOST_TICK_MAX_MS as i64);
        result
    }

    /// Enable or disable one installed extension (Task 8 panel seam).
    pub fn set_extension_enabled(&mut self, key: tessera_extensions::host::ExtKey, enabled: bool) {
        let mut ops = extensions::CefOps::new(Arc::clone(&self.state), self.waker.clone());
        extensions::set_extension_enabled(&self.state, &mut ops, key, enabled);
        extensions::schedule_host_tick(&self.state, extensions::HOST_TICK_MAX_MS as i64);
    }

    /// Uninstall one installed extension, stopping it and deleting its
    /// files and stored data (Task 8 panel seam).
    pub fn uninstall_extension(
        &mut self,
        key: tessera_extensions::host::ExtKey,
    ) -> Result<(), String> {
        let mut ops = extensions::CefOps::new(Arc::clone(&self.state), self.waker.clone());
        let result = extensions::uninstall_extension(&self.state, &mut ops, key);
        // The next tick stops the timer if the host is now empty.
        extensions::schedule_host_tick(&self.state, extensions::HOST_TICK_MAX_MS as i64);
        result
    }

    /// Open the first enabled extension's action popup (Task 7).
    /// Runs host dispatch on the calling thread under the host lock —
    /// the shell calls this from GPUI (not a CEF handler), so ops
    /// posts its own UI-thread tasks for browser creation.
    pub fn open_extension_popup(&mut self) -> bool {
        let mut ops = extensions::CefOps::new(Arc::clone(&self.state), self.waker.clone());
        let opened = extensions::open_extension_popup(&self.state, &mut ops);
        if opened {
            self.ext_popup_open = true;
            self.state.ext_popup_open.store(true, Ordering::Release);
        }
        opened
    }

    /// Hide the extension popup child and let the next reconcile
    /// restore page focus (Task 7).
    pub fn close_extension_popup(&mut self) {
        self.ext_popup_open = false;
        self.state.ext_popup_open.store(false, Ordering::Release);
        extensions::close_extension_popup(&self.state);
    }

    pub fn dev_tools_open_active(&self) -> bool {
        if !devtools_enabled() {
            return false;
        }
        let Some(tab_id) = self.active_tab else {
            return false;
        };
        let Some(tab) = self.tabs.get(&tab_id) else {
            return false;
        };
        let (created, open) = {
            let state = lock_state(&tab.shared);
            (state.created, state.dev_tools_open)
        };
        if !created {
            return false;
        }
        let mut task = QueryDevToolsTask::new(tab_id, Arc::clone(&tab.shared));
        let _ = post_task(ThreadId::UI, Some(&mut task));
        open
    }

    pub fn on_address_submitted(&mut self) {
        let mut focus = self.focus;
        focus.on_address_submitted();
        if self.focus != focus {
            self.focus = focus;
            self.apply_page_focus();
            self.request_redraw();
        }
    }

    /// Move OS keyboard focus to the parent window. Called on the shell
    /// thread when a custom JS dialog opens: the CEF child still holds
    /// focus while it is being hidden for the dialog, and keystrokes
    /// (prompt typing, Enter/Esc) must reach the shell, not the child.
    pub fn focus_shell(&self) {
        focus_parent_window(self.parent_hwnd);
    }

    /// Explicitly hand keyboard ownership back to the page after a shell
    /// dialog (prompt) that took chrome focus is dismissed.
    pub fn restore_page_focus(&mut self) {
        let mut focus = self.focus;
        focus.on_dialog_dismissed();
        if self.focus != focus {
            self.focus = focus;
            self.apply_page_focus();
        }
    }

    /// Host-focus seam for the GPUI host (no legacy focus events of
    /// its own): the caller supplies the effective window focus
    /// (parent-is-foreground, including a CEF child holding OS focus)
    /// and whether chrome holds keyboard focus. Updates the shared
    /// focus state and reapplies page focus. Without this seam the
    /// GPUI host never fed `window_focused`, so the page never
    /// received keyboard focus through `apply_page_focus`.
    pub fn host_focus_changed(&mut self, window_focused: bool, chrome_focused: bool) {
        let mut focus = self.focus;
        focus.apply_host_focus(window_focused, chrome_focused);
        if focus != self.focus {
            self.focus = focus;
            self.apply_page_focus();
            self.request_redraw();
        }
    }

    /// A press landed in the page content area: hand keyboard
    /// ownership to the page (hosts detect the click outside CEF,
    /// e.g. the GPUI host's foreground check).
    pub fn on_page_click(&mut self) {
        let mut focus = self.focus;
        focus.on_page_click();
        if focus != self.focus {
            self.focus = focus;
            self.apply_page_focus();
            self.request_redraw();
        }
    }

    fn apply_page_focus(&mut self) -> bool {
        let active_id = self.active_tab;
        let page_keyboard = self.focus.page_has_keyboard();
        let mut changed = false;
        for (id, tab) in &self.tabs {
            let mut state = lock_state(&tab.shared);
            // A tab with a custom JS dialog open must not (re)take OS
            // focus: its child is hidden and keystrokes belong to the
            // shell's dialog (prompt typing, Enter/Esc).
            let desired = Some(*id) == active_id
                && page_keyboard
                && !self.ext_popup_open
                && !state.modal.blocks_page_focus()
                && !state.error_suspended;
            if state.want_focus != desired {
                state.want_focus = desired;
                changed = true;
            }
        }
        if changed {
            self.request_ready_applies();
        }
        changed
    }

    /// Drop a tab, marking its CEF browser closed and closing it on the CEF UI
    /// thread.
    fn drop_tab(&mut self, id: u64) {
        self.pending_private.retain(|pending| *pending != id);
        if let Some(tab) = self.tabs.remove(&id) {
            {
                let mut state = lock_state(&tab.shared);
                state.closed = true;
                state.visible = false;
            }
            let mut task = CloseTabTask::new(id, Arc::clone(&self.state));
            let _ = post_task(ThreadId::UI, Some(&mut task));
        }
    }

    fn request_ready_applies(&mut self) -> bool {
        let mut posted = false;
        for (id, tab) in &self.tabs {
            let needed = {
                let state = lock_state(&tab.shared);
                state.created && apply_needed(&state)
            };
            if needed {
                post_apply_task(*id, &tab.shared);
                posted = true;
            }
        }
        posted
    }
}

fn state_bounds_or_default(tab: &CefTab) -> (i32, i32, i32, i32) {
    lock_state(&tab.shared).bounds.unwrap_or((0, 0, 800, 600))
}

#[cfg(test)]
mod tests {
    use super::{
        basetime_ymd, before_browse_probe_line, cert_error_message, classify_load_error,
        devtools_gate, download_extension_risky, download_policy, download_scheme_allowed,
        favicon_url_admissible, finalize_download_file, host_of_url, icon_png_within_cap,
        open_urlfrom_tab_action, remove_zero_byte_reserved, reserve_download_temp,
        sanitize_download_name, should_create_browser, should_navigate_to_session,
        sync_pending_space_keys, temp_download_name, unique_download_path, url_scheme,
        DownloadPolicy, LoadFailure, ModalKind, ModalOwner, OpenUrlAction,
        FINGERPRINT_REDUCTION_SCRIPT, MAX_ICON_PNG_BYTES,
    };

    #[test]
    fn favicon_url_admissibility_and_icon_cap() {
        assert!(favicon_url_admissible("https://example.com/favicon.ico"));
        assert!(favicon_url_admissible("http://example.com/i.png"));
        assert!(favicon_url_admissible("data:image/png;base64,AA=="));
        assert!(!favicon_url_admissible("file:///E:/x.ico"));
        assert!(!favicon_url_admissible("ftp://example.com/x.ico"));
        assert!(!favicon_url_admissible("javascript:alert(1)"));
        let long = format!("https://example.com/{}", "a".repeat(5000));
        assert!(!favicon_url_admissible(&long), "oversized URLs refused");
        assert!(icon_png_within_cap(&[0u8; 16]));
        assert!(!icon_png_within_cap(&[]));
        assert!(!icon_png_within_cap(&vec![0u8; MAX_ICON_PNG_BYTES + 1]));
    }

    const A: &str = "https://www.youtube.com/";
    const B: &str = "https://accounts.google.com/ServiceLogin?service=youtube";
    const C: &str = "https://github.com/new-Sinote/continue";

    #[test]
    fn fingerprint_reduction_script_is_deterministic() {
        // S7: reduction is stable (no randomisation). The script
        // must be byte-identical every run and carry each reduction
        // exactly once; see docs/FINGERPRINT_TEST_METHOD.md.
        let a = FINGERPRINT_REDUCTION_SCRIPT;
        let b = FINGERPRINT_REDUCTION_SCRIPT;
        assert_eq!(a, b);
        for needle in ["webdriver", "hardwareConcurrency", "deviceMemory"] {
            assert_eq!(
                a.matches(needle).count(),
                1,
                "{needle} must appear exactly once in the reduction script"
            );
        }
        // toDataURL appears twice by design: save the original, then
        // replace it with the normalising wrapper.
        assert_eq!(a.matches("toDataURL").count(), 2);
        // Fixed values, never Math.random or Date-based entropy.
        assert!(!a.contains("Math.random"), "no randomisation (S7)");
        assert!(!a.contains("Date.now"), "no time-based entropy (S7)");
        assert!(a.contains("()=>4"), "concurrency pinned to 4");
        assert!(a.contains("()=>8"), "deviceMemory pinned to 8");
    }

    #[test]
    fn load_error_classification_covers_each_failure_mode() {
        // F7: DNS / TLS / offline / generic each classify distinctly.
        let dns = classify_load_error(-105, "https://nope.invalid/".into(), "name".into());
        assert!(matches!(dns, LoadFailure::Dns { .. }));
        assert_eq!(dns.headline(), "Site not found");
        for code in [-200, -201, -202, -207, -214, -714, -716] {
            let tls = classify_load_error(code, "https://bad.example/".into(), "cert".into());
            assert!(matches!(tls, LoadFailure::Tls { .. }), "code {code}");
        }
        assert_eq!(
            classify_load_error(-202, "u".into(), "d".into()).headline(),
            "Secure connection failed"
        );
        for code in [-106, -109, -118] {
            let off = classify_load_error(code, "https://example.com/".into(), "net".into());
            assert!(matches!(off, LoadFailure::Offline { .. }), "code {code}");
        }
        let generic = classify_load_error(-2, "https://example.com/".into(), "boom".into());
        assert!(matches!(generic, LoadFailure::Failed { .. }));
        assert_eq!(generic.url(), "https://example.com/");
        assert_eq!(generic.detail(), "boom");
        let crashed = LoadFailure::Crashed {
            detail: "exit 137".into(),
        };
        assert_eq!(crashed.headline(), "This page crashed");
        assert_eq!(crashed.url(), "");
        assert!(!crashed.explanation().is_empty());
    }

    #[test]
    fn cert_denied_host_remembered_case_insensitively() {
        // F8: host extraction + session memory (clearing is a restart).
        assert_eq!(host_of_url("https://EXAMPLE.com:443/a?b=1"), "example.com");
        assert_eq!(host_of_url("not a url"), "");
        assert_eq!(host_of_url("https://sub.Example.COM/"), "sub.example.com");
        let state = super::super::cef_state::CefState::default();
        assert!(!state.certs.is_denied("f8-denied-test.invalid"));
        state.certs.remember("F8-Denied-Test.INVALID");
        assert!(state.certs.is_denied("f8-denied-test.invalid"));
        assert!(state.certs.is_denied("F8-DENIED-TEST.INVALID"));
        assert!(!state.certs.is_denied("other-test.invalid"));
        state.certs.remember("");
        assert!(!state.certs.is_denied(""));
    }

    #[test]
    fn modal_owner_single_counter_covers_mistakes_41() {
        // F10 / MISTAKES #41: while a modal owns the slot the hidden
        // child must stay unfocused; a second kind can never claim;
        // releasing one of two same-kind claims keeps suspension;
        // mismatched release is a no-op; reset frees the slot.
        let mut owner = ModalOwner::default();
        assert!(!owner.is_active());
        assert!(!owner.blocks_page_focus());
        assert_eq!(owner.kind(), None);
        owner.release(ModalKind::JsDialog); // no-op on empty
        assert_eq!(owner.count(), 0);

        assert!(owner.claim(ModalKind::JsDialog));
        assert!(owner.is_active() && owner.blocks_page_focus());
        assert_eq!(owner.kind(), Some(ModalKind::JsDialog));
        assert!(!owner.claim(ModalKind::Permission));
        assert!(!owner.claim(ModalKind::ContextMenu));
        assert_eq!(owner.count(), 1);

        assert!(owner.claim(ModalKind::JsDialog));
        assert_eq!(owner.count(), 2);
        owner.release(ModalKind::Permission); // mismatched: no-op
        assert_eq!(owner.count(), 2);
        owner.release(ModalKind::JsDialog);
        assert!(owner.is_active(), "still suspended after one release");
        assert!(owner.blocks_page_focus());
        owner.release(ModalKind::JsDialog);
        assert!(!owner.is_active());
        assert_eq!(owner.kind(), None);

        assert!(owner.claim(ModalKind::Permission));
        owner.reset();
        assert!(!owner.is_active() && owner.count() == 0);
        assert!(owner.claim(ModalKind::ContextMenu));
    }

    #[test]
    fn devtools_gate_only_accepts_1_or_true() {
        assert!(!devtools_gate(None));
        assert!(!devtools_gate(Some("")));
        assert!(!devtools_gate(Some("0")));
        assert!(!devtools_gate(Some("2")));
        assert!(!devtools_gate(Some("yes")));
        assert!(!devtools_gate(Some("false")));
        assert!(devtools_gate(Some("1")));
        assert!(devtools_gate(Some("true")));
        assert!(devtools_gate(Some("TRUE")));
        assert!(devtools_gate(Some("True")));
        // Surrounding whitespace is ignored.
        assert!(devtools_gate(Some(" 1 ")));
        assert!(devtools_gate(Some(" true ")));
        // Values merely containing an accepted token do not pass.
        assert!(!devtools_gate(Some("10")));
        assert!(!devtools_gate(Some("trueish")));
    }

    #[test]
    fn create_browser_gate_blocks_only_inflight_existing_or_failed() {
        // Fresh tab: creation eligible.
        assert!(should_create_browser(false, false, false));
        // Attempt already queued/in flight: no duplicate.
        assert!(!should_create_browser(true, false, false));
        // Browser exists: never recreate.
        assert!(!should_create_browser(false, true, false));
        assert!(!should_create_browser(true, true, false));
        // Last attempt failed: blocked until a user action clears the
        // error (reload/navigation also resets create_posted via the
        // failure setters) — that combination is eligible again, giving
        // exactly one bounded retry. Remaining matrix cells are false.
        assert!(!should_create_browser(false, false, true));
        assert!(!should_create_browser(true, false, true));
        assert!(!should_create_browser(false, true, true));
        assert!(!should_create_browser(true, true, true));
        assert!(should_create_browser(false, false, false));
    }

    #[test]
    fn welcome_create_decision_and_shutdown_quota() {
        use super::{
            welcome_create_action, welcome_shutdown_quota, WelcomeCreateAction, WelcomeEntry,
        };
        // No entry yet: the caller must post creation (once).
        assert_eq!(welcome_create_action(None), WelcomeCreateAction::PostCreate);
        let fresh = WelcomeEntry {
            created: false,
            create_posted: true,
        };
        // In-flight creation: reposition only, never a second create.
        assert_eq!(
            welcome_create_action(Some(&fresh)),
            WelcomeCreateAction::Reposition
        );
        // Failed creation (create_posted cleared + error left behind):
        // re-post — a later create call must never falsely report the
        // welcome browser as shown (Task 4 ruling 6).
        let failed = WelcomeEntry {
            created: false,
            create_posted: false,
        };
        assert_eq!(
            welcome_create_action(Some(&failed)),
            WelcomeCreateAction::PostCreate
        );
        let live = WelcomeEntry {
            created: true,
            ..fresh
        };
        assert_eq!(
            welcome_create_action(Some(&live)),
            WelcomeCreateAction::Reposition
        );
        // Shutdown quota counts only browsers CEF actually created:
        // an uncreated welcome entry must not inflate the wait.
        assert_eq!(welcome_shutdown_quota(2, Some(&live)), 3);
        assert_eq!(welcome_shutdown_quota(2, Some(&fresh)), 2);
        assert_eq!(welcome_shutdown_quota(2, Some(&failed)), 2);
        assert_eq!(welcome_shutdown_quota(2, None), 2);
    }

    #[test]
    fn download_policy_gates_schemes_and_risky_extensions() {
        use super::DownloadPolicy::{AutoSave, Block, SaveAs};
        // Ordinary types from ordinary schemes auto-save.
        assert_eq!(
            download_policy("https://example.com/report.pdf", "report.pdf"),
            AutoSave
        );
        assert_eq!(
            download_policy("blob:https://example.com/1234", "notes.txt"),
            AutoSave
        );
        assert_eq!(
            download_policy("https://example.com/feed", "download"),
            AutoSave
        );
        // Executables/scripts route to Save-As regardless of case or
        // a benign-looking earlier extension.
        assert_eq!(
            download_policy("https://example.com/setup.exe", "setup.exe"),
            SaveAs
        );
        assert_eq!(
            download_policy("https://example.com/SETUP.EXE", "SETUP.EXE"),
            SaveAs
        );
        assert_eq!(
            download_policy("https://example.com/a.txt.exe", "a.txt.exe"),
            SaveAs
        );
        assert_eq!(
            download_policy("https://example.com/run.ps1", "run.ps1"),
            SaveAs
        );
        // Non-download schemes are blocked even for ordinary names.
        assert_eq!(download_policy("javascript:alert(1)", "x.txt"), Block);
        assert_eq!(download_policy("mailto:a@example.com", "x.txt"), Block);
        assert_eq!(
            download_policy("custom-scheme://host/x.txt", "x.txt"),
            Block
        );
        assert_eq!(download_policy("", "x.txt"), Block);
        // Scheme check wins over extension routing.
        assert_eq!(download_policy("mailto:a@example.com", "x.exe"), Block);
        // Uppercase scheme, data:/file: allowances, benign final ext.
        assert_eq!(
            download_policy("HTTPS://example.com/x.txt", "x.txt"),
            AutoSave
        );
        assert_eq!(download_policy("data:text/plain,hi", "x.txt"), AutoSave);
        assert_eq!(download_policy("file:///C:/x.txt", "x.txt"), AutoSave);
        assert_eq!(
            download_policy("https://example.com/a.exe.txt", "a.exe.txt"),
            AutoSave
        );
        // Modern installer formats are risky too.
        assert_eq!(
            download_policy("https://example.com/a.msixbundle", "a.msixbundle"),
            SaveAs
        );
        assert_eq!(
            download_policy("https://example.com/a.appx", "a.appx"),
            SaveAs
        );
        // Multibyte names and sanitize integration (trailing dot/space
        // stripped before policy sees the name; leading dot = no ext).
        assert_eq!(
            download_policy(
                "https://example.com/x",
                &super::sanitize_download_name("résumé.PDF ")
            ),
            AutoSave
        );
        assert_eq!(
            download_policy(
                "https://example.com/x",
                &super::sanitize_download_name("setup.exe.")
            ),
            SaveAs
        );
        assert_eq!(download_policy("https://example.com/x", ".exe"), AutoSave);
    }

    #[test]
    fn open_urlfrom_tab_gate_matrix() {
        // New-tab dispositions with gesture intercept.
        for disposition in [3, 4, 5, 6] {
            assert_eq!(
                open_urlfrom_tab_action(disposition, true, false, false),
                OpenUrlAction::Intercept,
                "disposition {disposition}"
            );
            // Refused interceptions cancel instead of proceeding in-tab.
            assert_eq!(
                open_urlfrom_tab_action(disposition, false, false, false),
                OpenUrlAction::CancelOnly,
                "no gesture disposition {disposition}"
            );
            assert_eq!(
                open_urlfrom_tab_action(disposition, true, true, false),
                OpenUrlAction::CancelOnly,
                "empty url disposition {disposition}"
            );
            assert_eq!(
                open_urlfrom_tab_action(disposition, true, false, true),
                OpenUrlAction::CancelOnly,
                "shutdown disposition {disposition}"
            );
        }
        // Non-new-tab dispositions always proceed in the source browser.
        for disposition in [0, 1, 2, 7, 8, 9, 10, 11, 12] {
            assert_eq!(
                open_urlfrom_tab_action(disposition, true, false, false),
                OpenUrlAction::ProceedSource,
                "disposition {disposition}"
            );
        }
    }

    #[test]
    fn download_name_sanitization_strips_paths_and_invalid_chars() {
        assert_eq!(sanitize_download_name("probe-file.txt"), "probe-file.txt");
        assert_eq!(
            sanitize_download_name("../../evil-probe.txt"),
            "evil-probe.txt"
        );
        assert_eq!(sanitize_download_name("..\\..\\evil.txt"), "evil.txt");
        assert_eq!(sanitize_download_name("C:\\Users\\x\\file.txt"), "file.txt");
        assert_eq!(sanitize_download_name("rep:ort?.txt"), "rep_ort_.txt");
        assert_eq!(sanitize_download_name("a<b>c|d\"e.txt"), "a_b_c_d_e.txt");
        assert_eq!(sanitize_download_name(""), "download");
        assert_eq!(sanitize_download_name("..."), "download");
        assert_eq!(
            sanitize_download_name("  spaced name.txt  "),
            "spaced name.txt"
        );
        assert_eq!(sanitize_download_name("trailing/"), "download");
        // Windows reserved device names get a leading underscore.
        assert_eq!(sanitize_download_name("CON"), "_CON");
        assert_eq!(sanitize_download_name("con.txt"), "_con.txt");
        assert_eq!(sanitize_download_name("NUL.txt"), "_NUL.txt");
        assert_eq!(sanitize_download_name("COM1.dat"), "_COM1.dat");
        assert_eq!(sanitize_download_name("console.txt"), "console.txt");

        // F11 regression: reserve_download_temp creates the temp file
        // itself, so its creation time is real (never UNIX_EPOCH) and
        // finalize succeeds; a same-name second reserve numbers both
        // final and temp consistently.
        let rdir = std::env::temp_dir().join(format!("tessera-f11-reserve-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&rdir);
        std::fs::create_dir_all(&rdir).expect("reserve dir");
        let (fin, fin_name, temp, created) = reserve_download_temp(&rdir, "probe.txt");
        assert_eq!(fin_name, "probe.txt");
        assert_eq!(fin, rdir.join("probe.txt"));
        assert_eq!(temp, rdir.join("probe.txt.crdownload"));
        assert!(temp.exists(), "temp reservation creates the file");
        assert!(!fin.exists(), "final is not created up front");
        assert_ne!(created, std::time::SystemTime::UNIX_EPOCH);
        std::fs::write(&temp, b"payload").expect("write reserved temp");
        finalize_download_file(&temp, &fin, created);
        assert!(fin.exists() && !temp.exists(), "reserved temp finalizes");
        assert_eq!(std::fs::read(&fin).expect("read final"), b"payload");
        // After finalize the temp name is free again, so the next
        // reservation reuses the plain pair (no collision: the first
        // temp was renamed away, and `fin` is the completed file).
        let (_fin2, fin2_name, temp2, created2) = reserve_download_temp(&rdir, "probe.txt");
        assert_eq!(fin2_name, "probe.txt");
        assert!(temp2.exists() && temp2 == temp);
        assert_ne!(created2, std::time::SystemTime::UNIX_EPOCH);
        // While that temp is still in flight, a third reservation
        // must number final+temp consistently.
        let (fin3, fin3_name, temp3, _created3) = reserve_download_temp(&rdir, "probe.txt");
        assert_eq!(fin3_name, "probe (1).txt");
        assert_eq!(fin3, rdir.join("probe (1).txt"));
        assert!(temp3.exists() && temp3 != temp2);
        let _ = std::fs::remove_dir_all(&rdir);

        // Bidi override cannot disguise the extension.
        assert_eq!(
            sanitize_download_name("report\u{202e}txt.exe"),
            "report_txt.exe"
        );
    }

    #[test]
    fn download_temp_names_and_finalization() {
        // F11 pure helpers.
        assert_eq!(temp_download_name("report.pdf"), "report.pdf.crdownload");

        // Finalize moves the verified temp into place; a replaced
        // file (different creation time) is never moved.
        let dir = std::env::temp_dir().join(format!("tessera-f11-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        let temp = dir.join("data.bin.crdownload");
        std::fs::write(&temp, b"hello").expect("write");
        let created = std::fs::metadata(&temp)
            .and_then(|m| m.created())
            .expect("created");
        let fin = dir.join("data.bin");
        finalize_download_file(&temp, &fin, created);
        assert!(fin.exists() && !temp.exists(), "temp renamed to final");
        assert_eq!(std::fs::read(&fin).expect("read"), b"hello");

        let temp2 = dir.join("keep.bin.crdownload");
        std::fs::write(&temp2, b"mine").expect("write2");
        let fin2 = dir.join("keep.bin");
        finalize_download_file(&temp2, &fin2, std::time::SystemTime::UNIX_EPOCH);
        assert!(temp2.exists() && !fin2.exists(), "replaced file untouched");

        // Zero-byte partial deleted; non-zero partial kept.
        let zero = dir.join("empty.crdownload");
        std::fs::write(&zero, b"").expect("zero");
        let zcreated = std::fs::metadata(&zero)
            .and_then(|m| m.created())
            .expect("zc");
        remove_zero_byte_reserved(&zero, zcreated);
        assert!(!zero.exists(), "0-byte partial deleted");
        let partial = dir.join("part.crdownload");
        std::fs::write(&partial, b"data").expect("partial");
        let pcreated = std::fs::metadata(&partial)
            .and_then(|m| m.created())
            .expect("pc");
        remove_zero_byte_reserved(&partial, pcreated);
        assert!(partial.exists(), "non-zero partial kept");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unique_download_path_numbers_collisions() {
        let dir =
            std::env::temp_dir().join(format!("tessera-download-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        // Reservation is atomic: each call creates its file, so the next
        // call for the same name must number upward.
        let first = unique_download_path(&dir, "probe.txt");
        assert_eq!(first, dir.join("probe.txt"));
        assert!(first.exists(), "reservation creates the file");
        assert_eq!(
            unique_download_path(&dir, "probe.txt"),
            dir.join("probe (1).txt")
        );
        assert_eq!(
            unique_download_path(&dir, "probe.txt"),
            dir.join("probe (2).txt")
        );
        assert_eq!(unique_download_path(&dir, "README"), dir.join("README"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    // F17 deterministic loop/property tests for the download-name
    // sanitizer and policy (no cargo-fuzz on this toolchain).
    // Characterization findings pinned here, not hidden:
    //  - a 120-char name whose stem is a Windows reserved name gains
    //    the "_" prefix AFTER truncation, so it is 121 chars and
    //    re-sanitizing truncates it back to 120 (idempotence break
    //    for exactly that shape only);
    //  - unique_download_path loops forever on a missing/unwritable
    //    dir, so these loops only ever call it inside a real temp dir.

    struct LoopRng(u64);

    impl LoopRng {
        fn next(&mut self) -> u64 {
            let mut x = self.0;
            x ^= x >> 12;
            x ^= x << 25;
            x ^= x >> 27;
            self.0 = x;
            x.wrapping_mul(0x2545_F491_4F6C_DD1D)
        }
        fn below(&mut self, n: usize) -> usize {
            if n == 0 {
                0
            } else {
                (self.next() % n as u64) as usize
            }
        }
    }

    fn mutate_name(rng: &mut LoopRng, seeds: &[&str]) -> String {
        let mut s: String = seeds[rng.below(seeds.len())].to_owned();
        let fragments: &[&str] = &[
            "/", "\\", ":", "?", "*", "<", ">", "|", "\"", ".", " ", "\t", "CON", "exe", "txt",
            "\u{202e}", "\u{0}", "é", "漢",
        ];
        for _ in 0..rng.below(4) {
            if s.is_empty() {
                s.push_str(fragments[rng.below(fragments.len())]);
                continue;
            }
            let boundaries: Vec<usize> =
                s.char_indices().map(|(i, _)| i).chain([s.len()]).collect();
            let at = boundaries[rng.below(boundaries.len())];
            match rng.below(3) {
                0 => s.insert_str(at, fragments[rng.below(fragments.len())]),
                1 => {
                    if s.len() > 1 {
                        let end = boundaries[rng.below(boundaries.len())].max(at);
                        if end > at {
                            s.replace_range(at..end, fragments[rng.below(fragments.len())]);
                        }
                    }
                }
                _ => {
                    let dup: String = s[at..].chars().take(3).collect();
                    s.insert_str(at, &dup);
                }
            }
        }
        s
    }

    #[test]
    fn sanitize_download_name_loop_invariants() {
        const SEEDS: &[&str] = &[
            "",
            ".",
            "...",
            "/",
            "\\",
            "trailing/",
            "../../evil.txt",
            "C:\\Users\\x\\file.txt",
            "rep:ort?.txt",
            "CON",
            "con.txt",
            "COM1.dat",
            "COM10.txt",
            "console.txt",
            "report\u{202e}txt.exe",
            "setup.exe.",
            ".exe",
            "archive.tar.gz",
            "README",
        ];
        let long_a = "a".repeat(121);
        let seeds_with_long: Vec<&str> = SEEDS.iter().copied().chain([long_a.as_str()]).collect();
        const RESERVED: [&str; 22] = [
            "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7",
            "COM8", "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
        ];
        let mut rng = LoopRng(0xA076_1D64_78BD_642F);
        for case in 0..4_000 {
            let input = mutate_name(&mut rng, &seeds_with_long);
            let out = sanitize_download_name(&input);
            assert!(!out.is_empty(), "case {case}: never empty ({input:?})");
            assert!(
                !out.chars().any(|c| {
                    matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
                        || (c as u32) < 32
                        || ('\u{202a}'..='\u{202e}').contains(&c)
                        || ('\u{2066}'..='\u{2069}').contains(&c)
                        || c == '\u{200e}'
                        || c == '\u{200f}'
                }),
                "case {case}: forbidden char survived in {out:?} from {input:?}"
            );
            assert_eq!(
                out.trim(),
                out,
                "case {case}: no edge whitespace in {out:?}"
            );
            assert!(
                !out.starts_with('.') && !out.ends_with('.'),
                "case {case}: no edge dots in {out:?}"
            );
            // Length: <=120 chars, except the pinned 121-char shape
            // (120-char reserved stem + "_" prefix added afterwards).
            let stem_end = out.find('.').unwrap_or(out.len());
            let stem = &out[..stem_end];
            let reserved_after_prefix = stem
                .strip_prefix('_')
                .is_some_and(|s| RESERVED.iter().any(|r| s.eq_ignore_ascii_case(r)));
            assert!(
                out.chars().count() <= 120 || (out.chars().count() == 121 && reserved_after_prefix),
                "case {case}: length {} for {out:?} from {input:?}",
                out.chars().count()
            );
            // Idempotence except for the 121-char reserved shape.
            if out.chars().count() <= 120 {
                assert_eq!(
                    sanitize_download_name(&out),
                    out,
                    "case {case}: idempotent for {out:?}"
                );
            }
        }
        // Exhaustive reserved-name x extension cross-product.
        for name in RESERVED {
            for suffix in ["", ".txt", ".", " "] {
                let input = format!("{name}{suffix}");
                let out = sanitize_download_name(&input);
                assert!(
                    out.starts_with('_'),
                    "reserved {input:?} -> {out:?} must be prefixed"
                );
                assert!(
                    !out.chars()
                        .any(|c| matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')),
                    "reserved {input:?} -> {out:?} clean"
                );
            }
        }
    }

    #[test]
    fn download_policy_loop_invariants() {
        const URLS: &[&str] = &[
            "",
            "https://example.com/x",
            "HTTPS://x",
            "http://x",
            "http:foo",
            "://x",
            "javascript:alert(1)",
            "data:text/plain,hi",
            "blob:https://x/1",
            "file:///C:/x",
            "mailto:a@b.c",
        ];
        const NAMES: &[&str] = &[
            "a.txt",
            "setup.exe",
            "a.exe.txt",
            "a.txt.exe",
            ".exe",
            "a.",
            "archive.tar.gz",
            "script.sh",
            "invoice.pdf",
        ];
        let mut rng = LoopRng(0xE703_7ED1_A0B4_28DB);
        for case in 0..2_000 {
            let url = URLS[rng.below(URLS.len())];
            let raw_name = NAMES[rng.below(NAMES.len())];
            let name = sanitize_download_name(raw_name);
            let policy = download_policy(url, &name);
            let scheme_ok = download_scheme_allowed(url);
            if !scheme_ok {
                assert_eq!(
                    policy,
                    DownloadPolicy::Block,
                    "case {case}: disallowed scheme blocks ({url:?})"
                );
            } else if download_extension_risky(&name) {
                assert_eq!(
                    policy,
                    DownloadPolicy::SaveAs,
                    "case {case}: risky ext needs Save-As ({url:?} {name:?})"
                );
            } else {
                assert_eq!(
                    policy,
                    DownloadPolicy::AutoSave,
                    "case {case}: benign auto-saves ({url:?} {name:?})"
                );
            }
            // Temp naming is a pure suffix append.
            let temp = temp_download_name(&name);
            assert!(temp.ends_with(".crdownload"), "case {case}: temp suffix");
            assert_eq!(
                temp.strip_suffix(".crdownload"),
                Some(name.as_str()),
                "case {case}: temp round-trip"
            );
        }
    }

    #[test]
    fn unique_download_path_loop_invariants() {
        let base = std::env::temp_dir().join(format!("tessera-f17-loop-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).expect("loop temp dir");
        let mut rng = LoopRng(0x8EBC_6AF0_9C88_C6A3);
        const NAMES: &[&str] = &["a.txt", "archive.tar.gz", "README", "x", "b.bin"];
        for case in 0..60 {
            let dir = base.join(format!("case{case}"));
            std::fs::create_dir_all(&dir).expect("case dir");
            let name = NAMES[rng.below(NAMES.len())];
            let first = unique_download_path(&dir, name);
            assert_eq!(
                first.parent(),
                Some(dir.as_path()),
                "case {case}: contained"
            );
            assert_eq!(
                first.file_name().and_then(|n| n.to_str()),
                Some(name),
                "case {case}: first reservation is the plain name"
            );
            assert!(first.exists(), "case {case}: reservation creates the file");
            let second = unique_download_path(&dir, name);
            assert_eq!(
                second.parent(),
                Some(dir.as_path()),
                "case {case}: contained (2)"
            );
            assert_ne!(second, first, "case {case}: collision numbers upward");
            assert!(second.exists(), "case {case}: second reservation exists");
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn cert_error_message_names_host_and_blocked_connection() {
        assert_eq!(
            cert_error_message(-201, "https://127.0.0.1:8766/dialog-probe.html", None),
            "Certificate error (-201): connection blocked for 127.0.0.1"
        );
        assert_eq!(
            cert_error_message(-300, "not a url", None),
            "Certificate error (-300): connection blocked for unknown host"
        );
        assert_eq!(
            cert_error_message(
                -201,
                "https://127.0.0.1:8766/dialog-probe.html",
                Some("subject: CN=127.0.0.1; issuer: CN=127.0.0.1; expires: 2026-12-21"),
            ),
            "Certificate error (-201): connection blocked for 127.0.0.1 \
             (subject: CN=127.0.0.1; issuer: CN=127.0.0.1; expires: 2026-12-21)"
        );
        // Empty details are omitted entirely.
        assert_eq!(
            cert_error_message(-201, "https://example.com/", Some("")),
            "Certificate error (-201): connection blocked for example.com"
        );
    }

    #[test]
    fn basetime_ymd_converts_windows_epoch_microseconds() {
        use super::Basetime;
        // Unix epoch 1970-01-01T00:00Z in Windows-epoch microseconds.
        assert_eq!(
            basetime_ymd(Basetime {
                val: 11_644_473_600_000_000
            }),
            Some((1970, 1, 1))
        );
        // Leap day 2000-02-29T00:00Z (unix 951782400 + windows offset).
        assert_eq!(
            basetime_ymd(Basetime {
                val: 12_596_256_000_000_000
            }),
            Some((2000, 2, 29))
        );
        // Zero/negative are treated as unavailable, not 1601-01-01.
        assert_eq!(basetime_ymd(Basetime { val: 0 }), None);
        assert_eq!(basetime_ymd(Basetime { val: -1 }), None);
    }

    #[test]
    fn extension_browse_gate_only_for_synthetic_extension_tabs() {
        // Popup band (u64::MAX/2-key-1) and background band
        // (u64::MAX-key-1) may navigate to their own scheme; session
        // tabs (small ids) and the welcome (0) never may.
        assert!(super::extension_browse_allowed(
            "tessera-extension",
            (u64::MAX / 2) - 2
        ));
        assert!(super::extension_browse_allowed(
            "tessera-extension",
            u64::MAX - 1
        ));
        assert!(!super::extension_browse_allowed("tessera-extension", 1));
        assert!(!super::extension_browse_allowed("tessera-extension", 0));
        assert!(!super::extension_browse_allowed("https", u64::MAX - 1));
        assert!(!super::extension_browse_allowed("tessera", u64::MAX - 1));
    }

    #[test]
    fn extension_page_host_pins_only_valid_extension_urls() {
        let host = "0123456789abcdef0123456789abcdef";
        assert_eq!(
            super::extension_page_host_for_url(&format!(
                "tessera-extension://{host}/dashboard.html"
            )),
            Some(host.to_owned())
        );
        // Non-extension URLs, malformed hosts, and non-32-hex hosts
        // never pin a tab for extension-page browsing.
        assert_eq!(
            super::extension_page_host_for_url("https://example.com/"),
            None
        );
        assert_eq!(
            super::extension_page_host_for_url("tessera-extension://short/dashboard.html"),
            None
        );
        assert_eq!(
            super::extension_page_host_for_url(
                "tessera-extension://0123456789ABCDEF0123456789ABCDEF/dashboard.html"
            ),
            None
        );
        assert_eq!(super::extension_page_host_for_url("not a url"), None);
    }

    #[test]
    fn extension_page_browse_gate_pins_main_frame_to_one_host() {
        let host = "0123456789abcdef0123456789abcdef";
        let other = "fedcba9876543210fedcba9876543210";
        assert!(super::extension_page_browse_allowed(
            "tessera-extension",
            Some(host),
            true,
            Some(host)
        ));
        // Wrong host, missing pin, subframes, and other schemes fail closed.
        assert!(!super::extension_page_browse_allowed(
            "tessera-extension",
            Some(other),
            true,
            Some(host)
        ));
        assert!(!super::extension_page_browse_allowed(
            "tessera-extension",
            Some(host),
            true,
            None
        ));
        assert!(!super::extension_page_browse_allowed(
            "tessera-extension",
            Some(host),
            false,
            Some(host)
        ));
        assert!(!super::extension_page_browse_allowed(
            "https",
            Some(host),
            true,
            Some(host)
        ));
    }

    #[test]
    fn browse_scheme_allowlist_covers_web_and_blocks_external() {
        for allowed in ["http", "https", "file", "data", "blob", "about"] {
            assert!(super::browse_scheme_allowed(allowed), "{allowed}");
        }
        for blocked in [
            "mailto",
            "tel",
            "sms",
            "ftp",
            "ws",
            "wss",
            "none",
            "",
            "custom-scheme",
        ] {
            assert!(!super::browse_scheme_allowed(blocked), "{blocked}");
        }
    }

    #[test]
    fn url_scheme_extracts_parsed_and_fallback_schemes() {
        assert_eq!(url_scheme("https://example.com/a"), "https");
        assert_eq!(
            url_scheme("view-source:https://example.com/"),
            "view-source"
        );
        assert_eq!(url_scheme("mailto:someone@example.com"), "mailto");
        assert_eq!(url_scheme("tessera://settings"), "tessera");
        assert_eq!(url_scheme(""), "none");
        assert_eq!(url_scheme("/relative/path"), "none");
        assert_eq!(url_scheme("1bad://x"), "none");
    }

    #[test]
    fn before_browse_probe_line_flattens_controls_and_classifies() {
        use super::BrowseProbeFields;
        assert_eq!(
            before_browse_probe_line(&BrowseProbeFields {
                tab_id: 7,
                is_main: true,
                user_gesture: 1,
                transition: 1,
                method: "GET".to_owned(),
                url: "https://example.com/a?b=1".to_owned(),
                ..Default::default()
            }),
            "REQUEST_PROBE before_browse tab=7 main=true gesture=1 redirect=0 \
             transition=1 resource=0 method=GET scheme=https url=https://example.com/a?b=1"
        );
        // Embedded newlines in url/method cannot split the log line.
        let line = before_browse_probe_line(&BrowseProbeFields {
            tab_id: 7,
            user_gesture: 0,
            is_redirect: 1,
            transition: 1073741825,
            method: "GE\nT".to_owned(),
            url: "https://example.com/\nFORGED".to_owned(),
            ..Default::default()
        });
        assert!(!line.contains('\n'));
        assert!(line.contains("redirect=1"));
        assert!(line.contains("scheme=https"));
    }

    #[test]
    fn page_initiated_navigation_does_not_navigate_back() {
        // Link click: CEF moved to B, session still A, shell requested nothing.
        assert!(!should_navigate_to_session(A, None, Some(B), Some(A)));
    }

    #[test]
    fn shell_initiated_navigation_navigates() {
        // Omnibox/back/forward: session changed A -> C, CEF still on A.
        assert!(should_navigate_to_session(C, None, Some(A), Some(A)));
        assert!(should_navigate_to_session(C, Some(A), Some(A), Some(A)));
    }

    #[test]
    fn already_there_never_navigates() {
        // Sync already pulled the page-initiated URL into the session.
        assert!(!should_navigate_to_session(B, None, Some(B), Some(A)));
        assert!(!should_navigate_to_session(A, None, Some(A), Some(A)));
    }

    #[test]
    fn pending_shell_navigation_does_not_duplicate() {
        assert!(!should_navigate_to_session(C, Some(C), Some(A), Some(A)));
    }

    #[test]
    fn no_baseline_does_not_navigate() {
        // Tab just created: creation/`expected_url` owns the first load.
        assert!(!should_navigate_to_session(A, Some(A), None, None));
        assert!(!should_navigate_to_session(A, None, None, None));
    }

    #[test]
    fn redirect_does_not_navigate_back() {
        // CEF redirected A -> A/www variant; session still A.
        assert!(!should_navigate_to_session(
            "https://example.com",
            None,
            Some("https://example.com/"),
            Some("https://example.com"),
        ));
    }

    #[test]
    fn pending_space_key_upsert_updates_and_prunes_stale() {
        // First sync pends the key; a re-sync with a corrected key
        // must UPDATE it (first-write-wins would strand the tab in
        // the wrong Space context until registration).
        let mut pending: Vec<(u64, String)> = Vec::new();
        sync_pending_space_keys(&mut pending, &[(7, "id:1".to_owned())]);
        assert_eq!(pending, vec![(7, "id:1".to_owned())]);
        sync_pending_space_keys(&mut pending, &[(7, "id:2".to_owned())]);
        assert_eq!(
            pending,
            vec![(7, "id:2".to_owned())],
            "re-sync updates in place"
        );
        // New tabs append; tabs absent from the payload prune.
        sync_pending_space_keys(
            &mut pending,
            &[(7, "id:2".to_owned()), (9, "id:3".to_owned())],
        );
        assert_eq!(
            pending,
            vec![(7, "id:2".to_owned()), (9, "id:3".to_owned())]
        );
        sync_pending_space_keys(&mut pending, &[(9, "id:3".to_owned())]);
        assert_eq!(pending, vec![(9, "id:3".to_owned())], "stale tab pruned");
        sync_pending_space_keys(&mut pending, &[]);
        assert!(pending.is_empty(), "empty payload clears pendings");
    }
}
