//! CEF (Chromium Embedded Framework) backend for Tessera.
//!
//! Each web tab owns one windowed CEF browser created as a child HWND of the
//! winit window. CEF runs a separate UI thread (`multi_threaded_message_loop`)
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
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use cef::args::Args;
use cef::*;
use egui::{Align2, Color32, CornerRadius, FontId, Rect as EguiRect, Ui};
use egui_glow::EguiGlow;
use url::Url;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DestroyWindow, GetForegroundWindow, IsWindowVisible, SetWindowPos, ShowWindow, SWP_NOACTIVATE,
    SWP_NOOWNERZORDER, SWP_NOZORDER, SW_HIDE, SW_SHOWNOACTIVATE,
};
use winit::event::WindowEvent;
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::Window;

use super::cef_state::{ModalKind, ModalOwner};
use super::focus::FocusState;
use super::geometry::ViewportGeometry;
use super::ActiveViewState;
use super::{same_url, JsDialogEvent, JsDialogKind, PermissionPromptEvent, ShellShortcut, UiWaker};

const CEF_DISPLAY_VERSION: &str = "158.1.1";

fn lock_state(shared: &Arc<Mutex<SharedState>>) -> MutexGuard<'_, SharedState> {
    match shared.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

fn cef_cache_dir() -> std::path::PathBuf {
    let root = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    root.join("Tessera").join("cef-cache")
}

static INIT: OnceLock<Result<(), String>> = OnceLock::new();
static SHUTDOWN_DONE: AtomicBool = AtomicBool::new(false);
static OPEN_BROWSERS: AtomicUsize = AtomicUsize::new(0);
/// Total `do_close` calls received; shutdown waits for one per closing tab
/// before destroying the parent window (see `CefEngine::shutdown`).
static DO_CLOSE_COUNT: AtomicUsize = AtomicUsize::new(0);
/// Set once app shutdown begins. Mid-run tab closes destroy their CEF child
/// HWND in `do_close`; during shutdown the parent-destruction path owns it.
static ENGINE_SHUTTING_DOWN: AtomicBool = AtomicBool::new(false);

/// Temporary popup-probe logging switch (`TESSERA_POPUP_PROBE=1`). Logs
/// `on_before_popup` parameters and popup `on_after_created` outcomes to
/// stderr; behavior is unchanged (always returns 0 = CEF default).
static POPUP_PROBE: OnceLock<bool> = OnceLock::new();

fn popup_probe_enabled() -> bool {
    *POPUP_PROBE.get_or_init(|| std::env::var_os("TESSERA_POPUP_PROBE").is_some())
}

/// Per-popup `SharedState` awaiting shell adoption (see `on_before_popup`).
/// The popup browser is created by CEF immediately; the shell tab is
/// adopted asynchronously via `UiWaker::open_popup_tab`, and reconcile
/// takes the registered state so both sides share one `SharedState`.
static POPUP_SHARED_STATES: OnceLock<Mutex<HashMap<u64, Arc<Mutex<SharedState>>>>> =
    OnceLock::new();

/// popup_id -> (popup_tab_id, opener_tab_id) for abort/close cleanup.
static POPUP_PENDING: OnceLock<Mutex<HashMap<::std::os::raw::c_int, (u64, u64)>>> = OnceLock::new();

fn popup_shared_states() -> &'static Mutex<HashMap<u64, Arc<Mutex<SharedState>>>> {
    POPUP_SHARED_STATES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn popup_pending() -> &'static Mutex<HashMap<::std::os::raw::c_int, (u64, u64)>> {
    POPUP_PENDING.get_or_init(|| Mutex::new(HashMap::new()))
}

fn lock_popup_shared_states(
) -> std::sync::MutexGuard<'static, HashMap<u64, Arc<Mutex<SharedState>>>> {
    match popup_shared_states().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

fn lock_popup_pending() -> std::sync::MutexGuard<'static, HashMap<::std::os::raw::c_int, (u64, u64)>>
{
    match popup_pending().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// Take a registered popup state for shell adoption (reconcile), also
/// dropping its pending-popup bookkeeping.
fn take_popup_shared(tab_id: u64) -> Option<Arc<Mutex<SharedState>>> {
    lock_popup_pending().retain(|_, (popup_tab, _)| *popup_tab != tab_id);
    lock_popup_shared_states().remove(&tab_id)
}

/// Drop pending/state registrations for a popup tab (abort/close paths).
fn cleanup_popup_registration(tab_id: u64) {
    lock_popup_pending().retain(|_, (popup_tab, _)| *popup_tab != tab_id);
    lock_popup_shared_states().remove(&tab_id);
}

/// Drop registrations for popups whose opener just closed. Their creation
/// either already failed (abort may still arrive later and must find
/// nothing) or is about to be aborted; keeping the shared state would leak
/// one Arc per occurrence.
fn cleanup_popups_of_opener(opener_tab_id: u64) {
    let popup_ids: Vec<u64> = lock_popup_pending()
        .iter()
        .filter(|(_, (_, opener))| *opener == opener_tab_id)
        .map(|(_, (popup_tab, _))| *popup_tab)
        .collect();
    lock_popup_pending().retain(|_, (_, opener)| *opener != opener_tab_id);
    let mut shared = lock_popup_shared_states();
    for popup_id in popup_ids {
        shared.remove(&popup_id);
    }
}

/// Register the shared state for a soon-to-be-adopted popup tab and return
/// it. `create_posted` is true when CEF itself is creating the browser
/// right now (`on_before_popup`, so reconcile must not queue a second
/// creation) and false when the shell's normal create path will create
/// it after adoption (`on_open_urlfrom_tab`).
fn register_popup_shared_state(
    popup_tab_id: u64,
    popup_url: &str,
    opener_bounds: Option<(i32, i32, i32, i32)>,
    create_posted: bool,
    private: bool,
    space_key: Option<String>,
) -> Arc<Mutex<SharedState>> {
    let shared = Arc::new(Mutex::new(SharedState {
        expected_url: Some(popup_url.to_owned()),
        last_session_url: Some(popup_url.to_owned()),
        create_posted,
        bounds: opener_bounds,
        private,
        space_key,
        ..SharedState::default()
    }));
    lock_popup_shared_states().insert(popup_tab_id, Arc::clone(&shared));
    shared
}

thread_local! {
    // CEF wrapper objects are not safe to move between threads; the map is
    // only touched from CEF's UI thread (tasks and callbacks).
    static BROWSERS: RefCell<HashMap<u64, Browser>> = RefCell::new(HashMap::new());
}

/// Re-exported from `cef_state` (F16): external paths such as
/// `cef::LoadFailure` are unchanged.
pub use super::cef_state::{classify_load_error, LoadFailure};

/// State shared between the egui/winit thread, CEF callbacks and CEF UI tasks.
struct SharedState {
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
    /// hidden (egui dialog/menu/prompt on top) and page focus is blocked.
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
    /// Last-known DevTools state for this tab's browser (R5), refreshed
    /// on CEF's UI thread from `has_dev_tools` by the show/close/query
    /// DevTools tasks; the winit thread only reads this cached value.
    dev_tools_open: bool,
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
            dev_tools_open: false,
            js_eval_results: std::collections::HashMap::new(),
        }
    }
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

/// CEF 148+ requires every process to pin an API version through
/// `cef_api_hash` before any other CEF call; otherwise the first vtable
/// dispatch aborts with "called with invalid version -1".
fn pin_api_version() {
    let _ = api_hash(sys::CEF_API_VERSION_LAST, 0);
}

/// Windows sandbox context handed over by CEF's `bootstrap.exe` via
/// the client DLL's `RunWinMain` entry (sandbox feature). Stored as
/// `usize` because the raw pointer must cross the entry boundary into
/// `execute_process`/`initialize` calls made later on this thread.
/// Null in the plain (non-sandbox) binary path.
static SANDBOX_INFO: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

pub fn set_sandbox_info(info: *mut u8) {
    SANDBOX_INFO.store(info as usize, Ordering::Release);
}

fn sandbox_info() -> *mut u8 {
    SANDBOX_INFO.load(Ordering::Acquire) as *mut u8
}

/// Process-wide CEF helper check. Must be called before any winit window or
/// event loop exists: CEF launches helper processes by re-running this
/// executable with `--type=...`, and `execute_process` runs them.
pub fn preflight() -> Option<i32> {
    // Check the process arguments directly: no CEF API may be called before
    // `execute_process` / `initialize` decides which role this process has.
    let is_helper = std::env::args()
        .skip(1)
        .any(|arg| arg == "--type" || arg.starts_with("--type="));
    if !is_helper {
        return None;
    }
    pin_api_version();
    let args = Args::new();
    let code = execute_process(Some(args.as_main_args()), None, sandbox_info());
    if code >= 0 {
        Some(code)
    } else {
        None
    }
}

/// Write `crash_reporter.cfg` beside the exe if missing (R2). Local
/// storage only: no ServerURL, so crash dumps stay on this machine
/// under `%LOCALAPPDATA%\Tessera\User Data` (AppName). Best-effort —
/// a failure here must never block startup.
fn write_crash_reporter_config() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let Some(dir) = exe.parent() else {
        return;
    };
    let path = dir.join("crash_reporter.cfg");
    if path.exists() {
        return;
    }
    let config = format!(
        "[Config]\nProductName=Tessera\nProductVersion={}\nAppName=Tessera\nMaxDatabaseSizeInMb=20\nMaxDatabaseAgeInDays=5\n",
        env!("CARGO_PKG_VERSION")
    );
    if let Err(err) = std::fs::write(&path, config) {
        eprintln!("tessera: crash_reporter.cfg write failed: {err}");
    }
}

/// R5 DevTools gate: human-facing DevTools and the remote-debugging
/// port are opt-in only, via `TESSERA_DEVTOOLS=1` (or `true`). Read
/// once at first use so a running process cannot toggle it.
static DEVTOOLS_ENABLED: OnceLock<bool> = OnceLock::new();

/// Pure parsing for the `TESSERA_DEVTOOLS` gate: true only for `1` or
/// `true` (case-insensitive, surrounding whitespace ignored).
fn devtools_gate(env_value: Option<&str>) -> bool {
    env_value.is_some_and(|value| {
        let value = value.trim();
        value.eq_ignore_ascii_case("1") || value.eq_ignore_ascii_case("true")
    })
}

pub fn devtools_enabled() -> bool {
    *DEVTOOLS_ENABLED.get_or_init(|| {
        let value = std::env::var("TESSERA_DEVTOOLS").ok();
        devtools_gate(value.as_deref())
    })
}

fn ensure_initialized() -> Result<(), String> {
    let result = INIT.get_or_init(|| {
        pin_api_version();
        let cache_dir = cef_cache_dir();
        std::fs::create_dir_all(&cache_dir)
            .map_err(|error| format!("cannot create CEF cache directory: {error}"))?;
        let cache_path = cache_dir.to_string_lossy().into_owned();
        write_crash_reporter_config();
        // Parse/load the adblock engine once (serialized cache in the
        // CEF cache dir; EasyList parse is ~100ms, paid at startup).
        let _ = ADBLOCK_ENGINE.get_or_init(|| load_adblock_engine(&cache_dir));

        let settings = Settings {
            // Sandbox builds (bootstrap.exe + client DLL) run with the
            // Chromium sandbox; plain binary builds cannot (no token).
            no_sandbox: if cfg!(feature = "sandbox") { 0 } else { 1 },
            multi_threaded_message_loop: 1,
            // R5: remote debugging shares the DevTools env gate; 0
            // (CEF default, port closed) unless explicitly opted in.
            remote_debugging_port: if devtools_enabled() { 9222 } else { 0 },
            cache_path: CefString::from(cache_path.as_str()),
            root_cache_path: CefString::from(cache_path.as_str()),
            // Surface CEF warnings in dev builds (sandbox/GPU/fallback
            // diagnostics); release stays quiet.
            log_severity: if cfg!(debug_assertions) {
                LogSeverity::WARNING
            } else {
                LogSeverity::DISABLE
            },
            ..Default::default()
        };

        let args = Args::new();
        let mut app = CefHostApp::new();
        let code = initialize(
            Some(args.as_main_args()),
            Some(&settings),
            Some(&mut app),
            sandbox_info(),
        );
        // CEF's C API returns 1 (true) on success and 0 on failure.
        if code == 0 {
            return Err("cef_initialize returned 0 (failure)".to_owned());
        }
        Ok(())
    });
    match result {
        Ok(()) => Ok(()),
        Err(error) => Err(error.clone()),
    }
}

wrap_app! {
    struct CefHostApp;

    impl App {
        /// R2: hardware GPU is attempted by default. The software
        /// compositor (`--disable-gpu`) is only forced when
        /// `TESSERA_DISABLE_GPU=1` — the escape hatch for machines
        /// where the GPU helper fails (historically `0x80000003` at
        /// startup in the test environment; see probes doc).
        fn on_before_command_line_processing(
            &self,
            process_type: Option<&CefString>,
            command_line: Option<&mut CommandLine>,
        ) {
            // F4 safe mode: software rendering for this run (persisted
            // settings untouched; extensions/CSS don't exist yet).
            let safe_mode = std::env::args().any(|arg| arg == "--safe-mode");
            if !safe_mode && std::env::var("TESSERA_DISABLE_GPU").as_deref() != Ok("1") {
                return;
            }
            // Browser process only: helpers inherit browser switches,
            // and CEF warns against modifying non-browser command lines.
            let is_browser_process = match process_type {
                None => true,
                Some(kind) => CefString::to_string(kind).is_empty(),
            };
            if !is_browser_process {
                return;
            }
            if let Some(command_line) = command_line {
                command_line.append_switch(Some(&CefString::from("disable-gpu")));
            }
        }

        fn browser_process_handler(&self) -> Option<BrowserProcessHandler> {
            Some(CefBrowserProcessHandler::new())
        }
    }
}

wrap_browser_process_handler! {
    struct CefBrowserProcessHandler;

    impl BrowserProcessHandler {}
}

wrap_client! {
    struct CefClient {
        tab_id: u64,
        shared: Arc<Mutex<SharedState>>,
        waker: UiWaker,
        initial_url: String,
        parent_hwnd: isize,
        popup: bool,
    }

    impl Client {
        fn display_handler(&self) -> Option<DisplayHandler> {
            Some(CefDisplayHandler::new(
                Arc::clone(&self.shared),
                self.waker.clone(),
            ))
        }

        fn audio_handler(&self) -> Option<AudioHandler> {
            Some(CefAudioHandler::new(
                self.tab_id,
                Arc::clone(&self.shared),
                self.waker.clone(),
            ))
        }

        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(CefLifeSpanHandler::new(
                self.tab_id,
                Arc::clone(&self.shared),
                self.waker.clone(),
                self.initial_url.clone(),
                self.parent_hwnd,
                self.popup,
            ))
        }

        fn load_handler(&self) -> Option<LoadHandler> {
            Some(CefLoadHandler::new(
                self.tab_id,
                Arc::clone(&self.shared),
                self.waker.clone(),
            ))
        }

        fn keyboard_handler(&self) -> Option<KeyboardHandler> {
            Some(CefKeyboardHandler::new(
                Arc::clone(&self.shared),
                self.waker.clone(),
            ))
        }

        fn focus_handler(&self) -> Option<FocusHandler> {
            Some(CefFocusHandler::new(
                Arc::clone(&self.shared),
                self.waker.clone(),
            ))
        }

        fn jsdialog_handler(&self) -> Option<JsdialogHandler> {
            Some(CefJsDialogHandler::new(
                self.tab_id,
                Arc::clone(&self.shared),
                self.waker.clone(),
            ))
        }

        fn dialog_handler(&self) -> Option<DialogHandler> {
            Some(CefDialogHandler::new(self.tab_id))
        }

        fn request_handler(&self) -> Option<RequestHandler> {
            Some(CefRequestHandler::new(
                self.tab_id,
                Arc::clone(&self.shared),
                self.waker.clone(),
            ))
        }

        fn permission_handler(&self) -> Option<PermissionHandler> {
            Some(CefPermissionHandler::new(
                self.tab_id,
                Arc::clone(&self.shared),
                self.waker.clone(),
            ))
        }

        fn download_handler(&self) -> Option<DownloadHandler> {
            Some(CefDownloadHandler::new(
                self.tab_id,
                Arc::clone(&self.shared),
                self.waker.clone(),
            ))
        }

        fn drag_handler(&self) -> Option<DragHandler> {
            Some(CefDragHandler::new(self.tab_id))
        }

        fn context_menu_handler(&self) -> Option<ContextMenuHandler> {
            Some(CefContextMenuHandler::new(
                self.tab_id,
                Arc::clone(&self.shared),
                self.waker.clone(),
            ))
        }

        fn find_handler(&self) -> Option<FindHandler> {
            Some(CefFindHandler::new(
                Arc::clone(&self.shared),
                self.waker.clone(),
            ))
        }

        fn print_handler(&self) -> Option<PrintHandler> {
            // Defaults only (handler is Linux-scoped; Windows Alloy
            // bypasses it — see CefPrintHandler).
            Some(CefPrintHandler::new())
        }
    }
}

/// Temporary context-menu probe logging switch (`TESSERA_CONTEXT_PROBE=1`).
static CONTEXT_PROBE: OnceLock<bool> = OnceLock::new();

fn context_probe_enabled() -> bool {
    *CONTEXT_PROBE.get_or_init(|| {
        std::env::var("TESSERA_CONTEXT_PROBE")
            .map(|value| value == "1")
            .unwrap_or(false)
    })
}

/// Pending custom context-menu callbacks: request_id -> (tab_id, callback).
/// Same lifecycle rules as the JS-dialog/permission registries.
static CONTEXT_MENU_CALLBACKS: OnceLock<Mutex<HashMap<u64, (u64, RunContextMenuCallback)>>> =
    OnceLock::new();

fn lock_context_menu_callbacks(
) -> std::sync::MutexGuard<'static, HashMap<u64, (u64, RunContextMenuCallback)>> {
    let callbacks = CONTEXT_MENU_CALLBACKS.get_or_init(|| Mutex::new(HashMap::new()));
    match callbacks.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

fn context_menu_pending(tab_id: u64) -> bool {
    lock_context_menu_callbacks()
        .values()
        .any(|(owner, _)| *owner == tab_id)
}

/// Remove every pending context-menu callback for a tab, returning them
/// with the registry lock already dropped so callback release at the
/// call site cannot re-enter a handler under lock (same rule as the
/// JS-dialog take helper).
fn take_context_menus_for_tab(tab_id: u64) -> Vec<(u64, RunContextMenuCallback)> {
    let mut callbacks = lock_context_menu_callbacks();
    let ids: Vec<u64> = callbacks
        .iter()
        .filter(|(_, (owner, _))| *owner == tab_id)
        .map(|(id, _)| *id)
        .collect();
    ids.into_iter()
        .filter_map(|id| callbacks.remove(&id).map(|(_, cb)| (id, cb)))
        .collect()
}

/// Count of suppressed run_context_menu invocations per tab (completed
/// immediately with cont(0) because another modal was pending). CEF
/// fires on_context_menu_dismissed for those too, and that callback
/// carries no id — without this counter the dismissed handler could
/// mistake a suppressed invocation's dismissal for the pending menu's
/// and drop the real entry.
static CONTEXT_MENU_SUPPRESSED: OnceLock<Mutex<HashMap<u64, usize>>> = OnceLock::new();

fn note_suppressed_context_menu(tab_id: u64) {
    let counts = CONTEXT_MENU_SUPPRESSED.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = match counts.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    *guard.entry(tab_id).or_insert(0) += 1;
}

fn consume_suppressed_context_menu(tab_id: u64) -> bool {
    let counts = CONTEXT_MENU_SUPPRESSED.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = match counts.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    match guard.get_mut(&tab_id) {
        Some(count) if *count > 0 => {
            *count -= 1;
            true
        }
        _ => false,
    }
}

fn userfree_to_string(value: &CefStringUserfree) -> String {
    CefString::from(value).to_string()
}

/// Register a custom context menu: store the callback, suspend the tab's
/// child HWND (the egui menu would otherwise be covered), hand the
/// snapshot to the shell. Returns false on shutdown, when another modal
/// is pending for the tab, or when the shell loop is gone (rolled back).
fn begin_context_menu(
    tab_id: u64,
    shared: &Arc<Mutex<SharedState>>,
    waker: &UiWaker,
    mut event: super::ContextMenuEvent,
    callback: &RunContextMenuCallback,
) -> bool {
    if ENGINE_SHUTTING_DOWN.load(Ordering::Acquire) || any_modal_pending(tab_id) {
        return false;
    }
    event.request_id = NEXT_JS_DIALOG_REQUEST.fetch_add(1, Ordering::Relaxed);
    lock_context_menu_callbacks().insert(event.request_id, (tab_id, callback.clone()));
    if !claim_tab_modal(shared, ModalKind::ContextMenu) {
        lock_context_menu_callbacks().remove(&event.request_id);
        return false;
    }
    let request_id = event.request_id;
    if !waker.context_menu(event) {
        lock_context_menu_callbacks().remove(&request_id);
        refresh_tab_suspension(tab_id, shared);
        return false;
    }
    true
}

wrap_context_menu_handler! {
    struct CefContextMenuHandler {
        tab_id: u64,
        shared: Arc<Mutex<SharedState>>,
        waker: UiWaker,
    }

    impl ContextMenuHandler {
        fn on_before_context_menu(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            params: Option<&mut ContextMenuParams>,
            model: Option<&mut MenuModel>,
        ) {
            // The default model is left untouched and unused: the shell
            // builds its menu from the params snapshot in run_context_menu.
            if context_probe_enabled() {
                if let Some(params) = params {
                    eprintln!(
                        "CONTEXT_PROBE before tab={} x={} y={} type_flags={:?} link={} src={} page={} selection={:?} editable={} media={:?} model_count={}",
                        self.tab_id,
                        params.xcoord(),
                        params.ycoord(),
                        params.type_flags(),
                        userfree_to_string(&params.link_url()),
                        userfree_to_string(&params.source_url()),
                        userfree_to_string(&params.page_url()),
                        userfree_to_string(&params.selection_text()),
                        params.is_editable(),
                        params.media_type(),
                        model.map(|model| model.count() as i32).unwrap_or(-1),
                    );
                }
            }
        }

        fn run_context_menu(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            params: Option<&mut ContextMenuParams>,
            _model: Option<&mut MenuModel>,
            callback: Option<&mut RunContextMenuCallback>,
        ) -> ::std::os::raw::c_int {
            let Some(callback) = callback else {
                return 0;
            };
            let Some(params) = params else {
                return 0;
            };
            let edit_bits = cef::sys::cef_context_menu_edit_state_flags_t::from(
                params.edit_state_flags(),
            )
            .0;
            let event = super::ContextMenuEvent {
                request_id: 0,
                tab_id: self.tab_id,
                x: params.xcoord(),
                y: params.ycoord(),
                link_url: userfree_to_string(&params.link_url()),
                unfiltered_link_url: userfree_to_string(&params.unfiltered_link_url()),
                source_url: userfree_to_string(&params.source_url()),
                page_url: userfree_to_string(&params.page_url()),
                selection_text: userfree_to_string(&params.selection_text()),
                is_editable: params.is_editable() != 0,
                can_undo: edit_bits & 1 != 0,
                can_redo: edit_bits & 2 != 0,
                can_cut: edit_bits & 4 != 0,
                can_copy: edit_bits & 8 != 0,
                can_paste: edit_bits & 16 != 0,
                can_delete: edit_bits & 32 != 0,
                can_select_all: edit_bits & 64 != 0,
            };
            if context_probe_enabled() {
                eprintln!(
                    "CONTEXT_PROBE run_context_menu tab={} x={} y={} link={}",
                    self.tab_id, event.x, event.y, event.link_url
                );
            }
            if begin_context_menu(self.tab_id, &self.shared, &self.waker, event, callback) {
                1
            } else {
                // Another modal is pending (or shutdown/rollback): show
                // no menu at all rather than CEF's default over a hidden
                // shell modal stack. Count it so the following
                // on_context_menu_dismissed is not mistaken for the
                // pending menu's dismissal.
                note_suppressed_context_menu(self.tab_id);
                callback.cont(0, EventFlags::default());
                1
            }
        }

        fn on_context_menu_command(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _params: Option<&mut ContextMenuParams>,
            command_id: ::std::os::raw::c_int,
            _event_flags: EventFlags,
        ) -> ::std::os::raw::c_int {
            if context_probe_enabled() {
                eprintln!(
                    "CONTEXT_PROBE command tab={} id={command_id} (default handling)",
                    self.tab_id
                );
            }
            0
        }

        fn on_context_menu_dismissed(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
        ) {
            if context_probe_enabled() {
                eprintln!("CONTEXT_PROBE dismissed tab={}", self.tab_id);
            }
            if consume_suppressed_context_menu(self.tab_id) {
                return;
            }
            for (request_id, _) in take_context_menus_for_tab(self.tab_id) {
                self.waker.context_menu_cancelled(request_id);
            }
            refresh_tab_suspension(self.tab_id, &self.shared);
        }
    }
}

/// Temporary drag-probe logging switch (`TESSERA_DRAG_PROBE=1`). The
/// handler is logging-only in the probe phase: it returns 0 (allow the
/// drag, CEF default) and records what entered the browser.
static DRAG_PROBE: OnceLock<bool> = OnceLock::new();

fn drag_probe_enabled() -> bool {
    *DRAG_PROBE.get_or_init(|| {
        std::env::var("TESSERA_DRAG_PROBE")
            .map(|value| value == "1")
            .unwrap_or(false)
    })
}

// Drag policy: allow every drag type into web content (links, text
// fragments, OS files) — probed live for internal link/text drags; no
// type filtering in M1. The handler exists to make that an explicit
// decision (and to log via TESSERA_DRAG_PROBE), not a missing getter.
wrap_drag_handler! {
    struct CefDragHandler {
        tab_id: u64,
    }

    impl DragHandler {
        fn on_drag_enter(
            &self,
            _browser: Option<&mut Browser>,
            drag_data: Option<&mut DragData>,
            mask: DragOperationsMask,
        ) -> ::std::os::raw::c_int {
            if drag_probe_enabled() {
                let (is_link, is_file, is_fragment, link, file) = match drag_data {
                    Some(data) => (
                        data.is_link() != 0,
                        data.is_file() != 0,
                        data.is_fragment() != 0,
                        userfree_to_string(&data.link_url()),
                        userfree_to_string(&data.file_name()),
                    ),
                    None => (false, false, false, String::new(), String::new()),
                };
                // Note: get_file_name covers files dragged OUT of the
                // browser; inbound OS files arrive via get_file_names(),
                // which the safe CefStringList wrapper cannot read back.
                // is_file still distinguishes the case in logs.
                eprintln!(
                    "DRAG_PROBE drag_enter tab={} mask={mask:?} link={is_link} file={is_file} fragment={is_fragment} link_url={link} file_name={file}",
                    self.tab_id
                );
            }
            0
        }
    }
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

/// R3 adblock: bundled EasyList snapshot (`assets/easylist.txt`,
/// fetched 2026-12-19 from easylist.to; an `easylist.txt` beside the
/// exe overrides it for updates). Parsed once at engine init and
/// cached serialized (`easylist.bin`) in the CEF cache dir. Local
/// only — no runtime list fetching yet.
static ADBLOCK_ENGINE: OnceLock<Option<Arc<adblock::Engine>>> = OnceLock::new();
static ADBLOCK_ENABLED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
static ADBLOCK_BLOCKED_COUNT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn adblock_enabled() -> bool {
    ADBLOCK_ENABLED.load(Ordering::Acquire)
}

pub fn set_adblock_enabled(enabled: bool) {
    ADBLOCK_ENABLED.store(enabled, Ordering::Release);
}

pub fn adblock_blocked_count() -> u64 {
    ADBLOCK_BLOCKED_COUNT.load(Ordering::Acquire)
}

/// R6 privacy enforcement switches (settings-synced atomics, same
/// pattern as adblock). Defaults match `PrivacySettings` defaults.
static BLOCK_THIRD_PARTY_COOKIES: AtomicBool = AtomicBool::new(true);
static HTTPS_FIRST: AtomicBool = AtomicBool::new(true);
static BLOCK_FINGERPRINTING: AtomicBool = AtomicBool::new(true);

pub fn block_third_party_cookies_enabled() -> bool {
    BLOCK_THIRD_PARTY_COOKIES.load(Ordering::Acquire)
}

pub fn set_block_third_party_cookies(enabled: bool) {
    BLOCK_THIRD_PARTY_COOKIES.store(enabled, Ordering::Release);
}

pub fn https_first_enabled() -> bool {
    HTTPS_FIRST.load(Ordering::Acquire)
}

pub fn set_https_first(enabled: bool) {
    HTTPS_FIRST.store(enabled, Ordering::Release);
}

pub fn block_fingerprinting_enabled() -> bool {
    BLOCK_FINGERPRINTING.load(Ordering::Acquire)
}

pub fn set_block_fingerprinting(enabled: bool) {
    BLOCK_FINGERPRINTING.store(enabled, Ordering::Release);
}

/// HTTPS-first upgrade (R6): an `http://` main-frame navigation becomes
/// `https://` (same host/port/path/query/fragment). Returns the upgraded
/// URL when an upgrade applies. Pure and unit-tested.
fn https_upgrade(url: &str) -> Option<String> {
    let rest = url.strip_prefix("http://")?;
    if rest.is_empty() || rest.starts_with('/') {
        return None;
    }
    Some(format!("https://{rest}"))
}

/// Third-party determination for the cookie filter (R6): a cookie is
/// third-party when the request's first-party-for-cookies origin host
/// differs from the cookie's domain host (scheme ignored). Empty or
/// unparsable values fail open (first-party) — blocking there would
/// break same-site flows CEF already vetted. Pure and unit-tested.
fn is_third_party_cookie(first_party_url: &str, cookie_domain: &str) -> bool {
    let first_host = url_host(first_party_url);
    let cookie_host = url_host(cookie_domain);
    match (first_host, cookie_host) {
        (Some(first), Some(cookie)) => !(first == cookie || cookie.ends_with(&format!(".{first}"))),
        _ => false,
    }
}

/// Hello-consented, exact-origin vault lookup for HTTP auth (R6
/// step 6). Runs on the CEF UI thread from `auth_credentials`; the
/// profile store is opened read-only per challenge (cheap, rare) so
/// no shell handle crosses threads. Returns (username, password)
/// only on consent + unseal success; every failure is None (deny).
fn vault_http_auth(origin_url: &str, host: &str, port: i32) -> Option<(String, String)> {
    // Exact-origin key: prefer the challenge origin; fall back to
    // host[:port] reconstruction for origin-less challenges.
    let origin = crate::core::vault::origin_of(origin_url).unwrap_or_else(|| {
        if port > 0 && port != 443 && port != 80 {
            format!("https://{host}:{port}")
        } else {
            format!("https://{host}")
        }
    });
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
    let text = String::from_utf8_lossy(&plaintext);
    let (user, pass) = text.split_once('\n')?;
    Some((user.to_owned(), pass.to_owned()))
}

/// Best-effort fingerprinting reduction injected on main-frame load
/// end (R6). Reduces entropy of the cheapest identifying signals;
/// pages can still read coarse data (UA, screen size) — this is
/// reduction, not invisibility, and the setting copy says so.
const FINGERPRINT_REDUCTION_SCRIPT: &str = "\
try{Object.defineProperty(navigator,'webdriver',{get:()=>undefined,configurable:true});}catch(e){}\
try{Object.defineProperty(navigator,'languages',{get:()=>['en-US','en'],configurable:true});}catch(e){}\
try{Object.defineProperty(navigator,'hardwareConcurrency',{get:()=>4,configurable:true});}catch(e){}\
try{Object.defineProperty(navigator,'deviceMemory',{get:()=>8,configurable:true});}catch(e){}\
try{const _gl=()=>{const c=document.createElement('canvas');return c.getContext('webgl')||c.getContext('experimental-webgl');};\
if(!window.__tesseraFp){window.__tesseraFp=1;const orig=HTMLCanvasElement.prototype.toDataURL;\
HTMLCanvasElement.prototype.toDataURL=function(){try{const x=document.createElement('canvas');x.width=this.width;x.height=this.height;const ctx=x.getContext('2d');ctx.drawImage(this,0,0);return orig.call(x);}catch(e){return orig.apply(this,arguments);}};}}catch(e){}";

fn url_host(value: &str) -> Option<String> {
    let rest = value
        .split_once("://")
        .map(|(_, rest)| rest)
        .unwrap_or(value);
    let authority = rest.split(['/', '?', '#']).next()?;
    let hostport = authority.rsplit('@').next()?;
    let host = if let Some(after) = hostport.strip_prefix('[') {
        after.split(']').next()?
    } else {
        hostport.split(':').next()?
    };
    let host = host
        .trim_start_matches('.')
        .trim_end_matches('.')
        .to_ascii_lowercase();
    if host.is_empty() {
        None
    } else {
        Some(host)
    }
}

/// FNV-1a 64-bit hash — cache-invalidation fingerprint for the list
/// text (not security-relevant; std's SipHash would also do).
fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn load_adblock_engine(cache_dir: &std::path::Path) -> Option<Arc<adblock::Engine>> {
    // Resolve the list text first so the serialized cache can be
    // validated against it: an external easylist.txt (or a new bundled
    // snapshot in a new build) must not be shadowed forever by a stale
    // easylist.bin from the persistent CEF cache dir.
    let text = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("easylist.txt")))
        .and_then(|path| std::fs::read_to_string(path).ok())
        .unwrap_or_else(|| include_str!("../../assets/easylist.txt").to_owned());
    let fingerprint = format!("{:016x}", fnv1a64(text.as_bytes()));
    let bin_path = cache_dir.join("easylist.bin");
    let meta_path = cache_dir.join("easylist.bin.meta");
    let cache_valid = std::fs::read_to_string(&meta_path)
        .map(|stored| stored.trim() == fingerprint)
        .unwrap_or(false);
    if cache_valid {
        if let Ok(bytes) = std::fs::read(&bin_path) {
            let mut engine = adblock::Engine::new_with_list_text(String::new());
            if engine.deserialize(&bytes).is_ok() {
                return Some(Arc::new(engine));
            }
            eprintln!("tessera: adblock serialized cache unreadable; reparsing list");
        }
    }
    let engine = adblock::Engine::new_with_list_text(text);
    if let Err(err) = std::fs::write(&bin_path, engine.serialize()) {
        eprintln!("tessera: adblock cache write failed: {err}");
    } else {
        let _ = std::fs::write(&meta_path, &fingerprint);
    }
    Some(Arc::new(engine))
}

fn adblock_engine() -> Option<&'static Arc<adblock::Engine>> {
    ADBLOCK_ENGINE.get().and_then(|engine| engine.as_ref())
}

/// Map a CEF `cef_resource_type_t` discriminant to an adblock-rust
/// request-type string.
fn adblock_request_type(resource_type: i32) -> &'static str {
    match resource_type {
        0 => "document",
        1 => "subdocument",
        2 => "stylesheet",
        3 => "script",
        4 | 12 => "image",
        5 => "font",
        7 | 17 => "object",
        8 => "media",
        13 => "xmlhttprequest",
        14 => "ping",
        16 => "csp_report",
        _ => "other",
    }
}

wrap_cookie_access_filter! {
    struct CefThirdPartyCookieFilter {
    }

    impl CookieAccessFilter {
        fn can_send_cookie(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            cookie: Option<&Cookie>,
        ) -> ::std::os::raw::c_int {
            third_party_cookie_decision(request, cookie)
        }

        fn can_save_cookie(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _response: Option<&mut Response>,
            cookie: Option<&Cookie>,
        ) -> ::std::os::raw::c_int {
            third_party_cookie_decision(request, cookie)
        }
    }
}

/// R6 third-party cookie decision: 1 = allow, 0 = block. Blocks only
/// when the setting is on and the cookie is cross-site relative to the
/// request's first-party origin. Unparsable pieces fail open.
fn third_party_cookie_decision(
    request: Option<&mut Request>,
    cookie: Option<&Cookie>,
) -> ::std::os::raw::c_int {
    if !block_third_party_cookies_enabled() {
        return 1;
    }
    let Some(request) = request else { return 1 };
    let Some(cookie) = cookie else { return 1 };
    let first_party = userfree_to_string(&request.first_party_for_cookies());
    let domain = CefString::to_string(&cookie.domain);
    if is_third_party_cookie(&first_party, &domain) {
        0
    } else {
        1
    }
}

wrap_resource_request_handler! {
    struct CefResourceRequestHandler {
        is_navigation: bool,
        request_initiator: String,
        waker: UiWaker,
    }

    impl ResourceRequestHandler {
        fn on_protocol_execution(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            allow_os_execution: Option<&mut ::std::os::raw::c_int>,
        ) {
            // S6: a page wants to hand off to an OS app. Never allow
            // silently — deny first, then let the shell prompt with
            // the exact URL + target app; only an explicit user
            // answer may re-launch (see core::protocol).
            if let Some(allow) = allow_os_execution {
                *allow = 0;
            }
            let url = request
                .as_ref()
                .map(|r| userfree_to_string(&r.url()))
                .unwrap_or_default();
            let scheme = crate::core::protocol::scheme_of(&url);
            if crate::core::protocol::scheme_offerable(&scheme) {
                let command = crate::core::protocol::target_command(&scheme);
                let app = crate::core::protocol::target_label(&scheme, command.as_deref());
                // Route to the shell prompt via a toast-shaped wake:
                // the shell owns consent UI. Until that lands, the
                // handoff is denied (safe default) and probe-logged.
                if request_probe_enabled() {
                    eprintln!(
                        "REQUEST_PROBE protocol_execution_denied scheme={scheme} app={app} url={url}"
                    );
                }
                self.waker.engine_wake();
            } else if request_probe_enabled() {
                eprintln!("REQUEST_PROBE protocol_execution_blocked scheme={scheme} url={url}");
            }
        }

        fn cookie_access_filter(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _request: Option<&mut Request>,
        ) -> Option<CookieAccessFilter> {
            // R6: only install the filter when blocking is on; None
            // keeps CEF defaults untouched.
            if block_third_party_cookies_enabled() {
                Some(CefThirdPartyCookieFilter::new())
            } else {
                None
            }
        }

        fn on_before_resource_load(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _callback: Option<&mut Callback>,
        ) -> ReturnValue {
            if self.is_navigation || !adblock_enabled() {
                return ReturnValue::CONTINUE;
            }
            let Some(engine) = adblock_engine() else {
                return ReturnValue::CONTINUE;
            };
            let Some(request) = request else {
                return ReturnValue::CONTINUE;
            };
            let url = userfree_to_string(&request.url());
            if url.is_empty() {
                return ReturnValue::CONTINUE;
            }
            let source = {
                let referrer = userfree_to_string(&request.referrer_url());
                if referrer.is_empty() {
                    self.request_initiator.clone()
                } else {
                    referrer
                }
            };
            if source.is_empty() {
                // No initiator/referrer: adblock-rust would treat the
                // request as third-party, over-matching third-party-only
                // rules (e.g. favicons). Fail open instead.
                return ReturnValue::CONTINUE;
            }
            let resource = request.resource_type();
            let resource_raw: cef::sys::cef_resource_type_t = *resource.as_ref();
            let method = userfree_to_string(&request.method());
            let Ok(blocking_request) = adblock::request::Request::new(
                &url,
                &source,
                adblock_request_type(resource_raw as i32),
                if method.is_empty() { "GET" } else { &method },
            ) else {
                return ReturnValue::CONTINUE;
            };
            if engine.check_network_request(&blocking_request).should_block() {
                let count =
                    ADBLOCK_BLOCKED_COUNT.fetch_add(1, Ordering::AcqRel) + 1;
                if request_probe_enabled() {
                    eprintln!("REQUEST_PROBE adblock_blocked url={url}");
                }
                // Wake at most every 16 blocks (settings counter
                // refresh); per-request wakes storm the UI thread.
                if count.is_multiple_of(16) {
                    self.waker.engine_wake();
                }
                return ReturnValue::CANCEL;
            }
            ReturnValue::CONTINUE
        }
    }
}

/// R0 #3 download policy outcome for one download.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DownloadPolicy {
    /// Ordinary types auto-save to the Downloads folder as before.
    AutoSave,
    /// Executable/script types never auto-save: the user must pick a
    /// destination in the native Save-As dialog first.
    SaveAs,
    /// Schemes that can never legitimately be downloads are refused.
    Block,
}

/// Schemes from which downloads may proceed. Everything else
/// (`javascript:`, `mailto:`, custom app schemes, …) is refused in
/// `can_download` before Chromium starts a transfer.
fn download_scheme_allowed(url: &str) -> bool {
    matches!(
        url_scheme(url).as_str(),
        "http" | "https" | "blob" | "data" | "file"
    )
}

/// Executable/script extensions that must not auto-save silently.
/// Matched on the sanitized suggested name's final extension.
fn download_extension_risky(name: &str) -> bool {
    let Some(index) = name.rfind('.') else {
        return false;
    };
    if index == 0 {
        return false;
    }
    let ext = &name[index + 1..];
    [
        "exe",
        "msi",
        "msp",
        "msix",
        "msixbundle",
        "appx",
        "appxbundle",
        "appref-ms",
        "bat",
        "cmd",
        "com",
        "scr",
        "pif",
        "ps1",
        "psm1",
        "vbs",
        "vbe",
        "js",
        "jse",
        "wsf",
        "wsh",
        "jar",
        "dll",
        "drv",
        "sys",
        "reg",
        "lnk",
        "hta",
        "cpl",
        "inf",
        "msc",
        "gadget",
        "application",
        "shb",
    ]
    .iter()
    .any(|risky| ext.eq_ignore_ascii_case(risky))
}

/// Pure policy decision: scheme gate first, then risky-extension
/// routing. `name` must already be sanitized.
fn download_policy(url: &str, name: &str) -> DownloadPolicy {
    if !download_scheme_allowed(url) {
        return DownloadPolicy::Block;
    }
    if download_extension_risky(name) {
        return DownloadPolicy::SaveAs;
    }
    DownloadPolicy::AutoSave
}

/// Reserve a non-existing path for `name` inside `dir`, appending
/// ` (1)`, ` (2)`, … before the extension on collision. Reservation is
/// atomic (`create_new`): the empty file is created here so concurrent
/// same-name downloads cannot receive the same destination, and a
/// pre-planted symlink at the candidate path fails the reservation
/// instead of being followed. CEF then writes into the reserved file.
/// The name itself (already sanitized) cannot escape `dir`; the symlink
/// case is a local-filesystem precondition only.
#[cfg(test)]
fn unique_download_path(dir: &std::path::Path, name: &str) -> std::path::PathBuf {
    reserve_unique_path(dir, name).0
}

/// Atomically reserve `name` in `dir` and return (path, creation time).
/// The creation time is read from the file we just created, so the
/// identity check in finalize/remove is real (never UNIX_EPOCH).
fn reserve_unique_path(
    dir: &std::path::Path,
    name: &str,
) -> (std::path::PathBuf, std::time::SystemTime) {
    let try_reserve = |candidate: &std::path::Path| {
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(candidate)
            .is_ok()
    };
    let created_of = |path: &std::path::Path| {
        std::fs::metadata(path)
            .and_then(|meta| meta.created())
            .unwrap_or(std::time::SystemTime::UNIX_EPOCH)
    };
    let candidate = dir.join(name);
    if try_reserve(&candidate) {
        let created = created_of(&candidate);
        return (candidate, created);
    }
    let (stem, ext) = match name.rfind('.') {
        Some(index) if index > 0 => (&name[..index], &name[index..]),
        _ => (name, ""),
    };
    let mut suffix = 1_u64;
    loop {
        let numbered = dir.join(format!("{stem} ({suffix}){ext}"));
        if try_reserve(&numbered) {
            let created = created_of(&numbered);
            return (numbered, created);
        }
        suffix += 1;
    }
}

/// F11: reserve the final path AND its `.crdownload` temp atomically.
/// Returns (final_path, final_name, temp_path, temp_created). The
/// temp file is created by us (real creation time for the identity
/// check); the final placeholder is NOT created — rename fills it.
/// Numbering derives from the final name so temps stay unique too:
/// `probe (1).txt` / `probe (1).txt.crdownload`.
fn reserve_download_temp(
    dir: &std::path::Path,
    name: &str,
) -> (
    std::path::PathBuf,
    String,
    std::path::PathBuf,
    std::time::SystemTime,
) {
    // Number on the FINAL name first, then derive the temp name
    // from it, so stripping ".crdownload" always yields the final
    // name (`probe (1).txt.crdownload` -> `probe (1).txt`).
    let (stem, ext) = match name.rfind('.') {
        Some(index) if index > 0 => (&name[..index], &name[index..]),
        _ => (name, ""),
    };
    let mut suffix = 0_u64;
    loop {
        let final_name = if suffix == 0 {
            name.to_owned()
        } else {
            format!("{stem} ({suffix}){ext}")
        };
        let temp_name = temp_download_name(&final_name);
        let (temp_path, created) = reserve_unique_path(dir, &temp_name);
        let reserved_name = temp_path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if reserved_name == temp_name {
            let final_path = dir.join(&final_name);
            return (final_path, final_name, temp_path, created);
        }
        suffix += 1;
    }
}

/// Reserved download paths by CEF download id: (owning tab, path).
/// Reservation creates the target file before CEF writes (atomicity), so
/// an unfinished download would otherwise leave a 0-byte or partial file
/// behind: terminal updates remove the entry (canceled/interrupted also
/// delete the file), and browser close deletes any still-reserved files
/// for the tab — CEF silently abandons downloads on browser destruction
/// without a terminal update (probed live: connection aborted, no
/// canceled/interrupted callback).
/// Keyed by (owning tab, CEF download id) so a cancel on one tab can
/// never delete another tab's reserved file even if CEF ids collide.
/// The stored creation time is the file identity check before deletion:
/// a path the user replaced after reservation must not be unlinked.
/// Value: (path, creation time at reservation).
/// F11: final destination per in-flight download: (final path, final
/// name). Set in on_before_download (auto-save and Save-As paths),
/// consumed in on_download_updated on completion.
type DownloadFinals = HashMap<(u64, u32), (std::path::PathBuf, String)>;
static DOWNLOAD_FINALS: OnceLock<Mutex<DownloadFinals>> = OnceLock::new();

fn lock_download_finals() -> std::sync::MutexGuard<'static, DownloadFinals> {
    let finals = DOWNLOAD_FINALS.get_or_init(|| Mutex::new(HashMap::new()));
    match finals.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

type ReservedDownloadKey = (u64, u32);
type ReservedDownloads = HashMap<ReservedDownloadKey, (std::path::PathBuf, std::time::SystemTime)>;

static DOWNLOAD_RESERVED: OnceLock<Mutex<ReservedDownloads>> = OnceLock::new();

fn lock_download_reserved() -> std::sync::MutexGuard<'static, ReservedDownloads> {
    let reserved = DOWNLOAD_RESERVED.get_or_init(|| Mutex::new(HashMap::new()));
    match reserved.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// Terminal download records queued by CEF threads for the shell to
/// persist on the main thread (the profile DB is main-thread only).
static DOWNLOAD_RECORDS: OnceLock<Mutex<Vec<crate::core::storage::DownloadRecord>>> =
    OnceLock::new();

fn lock_download_records(
) -> std::sync::MutexGuard<'static, Vec<crate::core::storage::DownloadRecord>> {
    let records = DOWNLOAD_RECORDS.get_or_init(|| Mutex::new(Vec::new()));
    match records.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// Drain queued terminal download records (called on the main thread).
pub fn take_download_records() -> Vec<crate::core::storage::DownloadRecord> {
    std::mem::take(&mut *lock_download_records())
}

/// In-progress download snapshot for the downloads page (R3):
/// owning tab, CEF download id, latest record + live callback.
pub struct ActiveDownload {
    pub tab_id: u64,
    pub id: u32,
    pub record: crate::core::storage::DownloadRecord,
}

type ActiveDownloads =
    HashMap<(u64, u32), (crate::core::storage::DownloadRecord, DownloadItemCallback)>;

static DOWNLOAD_ACTIVE: OnceLock<Mutex<ActiveDownloads>> = OnceLock::new();

fn lock_download_active() -> std::sync::MutexGuard<'static, ActiveDownloads> {
    let active = DOWNLOAD_ACTIVE.get_or_init(|| Mutex::new(HashMap::new()));
    match active.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// Snapshot of in-progress downloads (called on the main thread).
pub fn active_downloads() -> Vec<ActiveDownload> {
    lock_download_active()
        .iter()
        .map(|(&(tab_id, id), (record, _))| ActiveDownload {
            tab_id,
            id,
            record: record.clone(),
        })
        .collect()
}

/// Cancel/pause/resume an in-progress download (called on the main
/// thread; the CEF callback itself runs on the UI thread via task).
pub fn download_action(tab_id: u64, id: u32, action: DownloadAction) {
    let mut task = DownloadActionTask::new(tab_id, id, action as i32);
    let _ = post_task(ThreadId::UI, Some(&mut task));
}

#[derive(Debug, Clone, Copy)]
pub enum DownloadAction {
    Cancel = 0,
    Pause = 1,
    Resume = 2,
}

fn download_now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or(0)
}

/// Remove every reserved path belonging to a tab (browser closing),
/// returning (path, creation time) pairs for identity-checked deletion.
fn take_download_reserved_for_tab(tab_id: u64) -> Vec<(std::path::PathBuf, std::time::SystemTime)> {
    let mut reserved = lock_download_reserved();
    let keys: Vec<(u64, u32)> = reserved
        .keys()
        .copied()
        .filter(|(owner, _)| *owner == tab_id)
        .collect();
    keys.into_iter()
        .filter_map(|key| reserved.remove(&key))
        .collect()
}

/// F11: in-progress (temp) name for a download. Pure; tested.
fn temp_download_name(final_name: &str) -> String {
    format!("{final_name}.crdownload")
}

/// F11 completion action: rename the verified temp file into place.
/// Identity check (`created`): a path
/// the user replaced after reservation is never clobbered/moved.
/// Best-effort: failures are logged under the probe flag, never fatal.
fn finalize_download_file(
    temp: &std::path::Path,
    final_path: &std::path::Path,
    created: std::time::SystemTime,
) {
    let unchanged = std::fs::metadata(temp)
        .and_then(|meta| meta.created())
        .map(|current| current == created)
        .unwrap_or(false);
    if !unchanged {
        if download_probe_enabled() {
            eprintln!(
                "DOWNLOAD_PROBE cannot finalize replaced download file {}",
                temp.display()
            );
        }
        return;
    }
    if std::fs::rename(temp, final_path).is_err() {
        // Cross-volume or locked: fall back to copy+remove so the user
        // still gets their file under the final name.
        if let Err(error) = std::fs::copy(temp, final_path).and_then(|_| std::fs::remove_file(temp))
        {
            if download_probe_enabled() {
                eprintln!(
                    "DOWNLOAD_PROBE cannot finalize download {} -> {}: {error}",
                    temp.display(),
                    final_path.display()
                );
            }
        }
    }
}

/// F11: delete a canceled/interrupted download's partial file only when
/// it is 0 bytes — a partial with data stays for a possible resume
/// (CEF does not report resumable interruptions here, so the record
/// says interrupted; the bytes are never silently destroyed).
/// Identity-checked like `finalize_download_file`.
fn remove_zero_byte_reserved(path: &std::path::Path, created: std::time::SystemTime) {
    let zero = std::fs::metadata(path)
        .map(|meta| meta.created().ok() == Some(created) && meta.len() == 0)
        .unwrap_or(false);
    if !zero {
        return;
    }
    if let Err(error) = std::fs::remove_file(path) {
        if download_probe_enabled() {
            eprintln!(
                "DOWNLOAD_PROBE cannot delete zero-byte partial {}: {error}",
                path.display()
            );
        }
    }
}

/// M1 download destination: the user's Downloads folder. A settings
/// override arrives with the M4 downloads UI.
fn default_download_dir() -> std::path::PathBuf {
    match std::env::var_os("USERPROFILE") {
        Some(profile) => std::path::PathBuf::from(profile).join("Downloads"),
        None => std::env::temp_dir().join("Downloads"),
    }
}

wrap_download_handler! {
    struct CefDownloadHandler {
        tab_id: u64,
        shared: Arc<Mutex<SharedState>>,
        waker: UiWaker,
    }

    impl DownloadHandler {
        fn can_download(
            &self,
            _browser: Option<&mut Browser>,
            url: Option<&CefString>,
            request_method: Option<&CefString>,
        ) -> ::std::os::raw::c_int {
            // R0 #3 policy (scheme half): refuse non-download schemes
            // outright; extension routing happens in on_before_download.
            let url_text = url.map(CefString::to_string).unwrap_or_default();
            let allowed = download_scheme_allowed(&url_text);
            if download_probe_enabled() {
                let host = Url::parse(&url_text)
                    .ok()
                    .and_then(|parsed| parsed.host_str().map(ToOwned::to_owned))
                    .unwrap_or_else(|| "unknown host".to_owned());
                eprintln!(
                    "DOWNLOAD_PROBE can_download tab={} host={} method={} allowed={allowed}",
                    self.tab_id,
                    host,
                    request_method
                        .map(CefString::to_string)
                        .unwrap_or_default(),
                );
            }
            if allowed { 1 } else { 0 }
        }

        fn on_before_download(
            &self,
            _browser: Option<&mut Browser>,
            download_item: Option<&mut DownloadItem>,
            suggested_name: Option<&CefString>,
            callback: Option<&mut BeforeDownloadCallback>,
        ) -> ::std::os::raw::c_int {
            let Some(callback) = callback else {
                // Nothing to continue with; Alloy default handling cancels.
                return 0;
            };
            let suggested = suggested_name
                .map(CefString::to_string)
                .unwrap_or_default();
            let name = sanitize_download_name(&suggested);
            let item_url = download_item
                .as_ref()
                .map(|item| userfree_to_string(&item.url()))
                .unwrap_or_default();
            // R0 #3 policy (extension half): risky types route to the
            // native Save-As dialog instead of silently auto-saving.
            match download_policy(&item_url, &name) {
                DownloadPolicy::Block => {
                    if download_probe_enabled() {
                        eprintln!(
                            "DOWNLOAD_PROBE before_download tab={} suggested={suggested:?} policy=block url={item_url}",
                            self.tab_id
                        );
                    }
                    // Alloy default for return 0 is cancel.
                    return 0;
                }
                DownloadPolicy::SaveAs => {
                    let dir = default_download_dir();
                    if std::fs::create_dir_all(&dir).is_err() {
                        if download_probe_enabled() {
                            eprintln!(
                                "DOWNLOAD_PROBE before_download tab={} policy=save-as cannot create download dir {}",
                                self.tab_id,
                                dir.display()
                            );
                        }
                        return 0;
                    }
                    if download_probe_enabled() {
                        eprintln!(
                            "DOWNLOAD_PROBE before_download tab={} suggested={suggested:?} policy=save-as url={item_url}",
                            self.tab_id
                        );
                    }
                    // Suggest the default Downloads path; the dialog
                    // owns the final choice (and any overwrite prompt).
                    // No reservation file is created: nothing is
                    // written until the user confirms, and canceling
                    // the dialog cancels the download. The user-picked
                    // path is CEF's own final name on completion, so
                    // the temp suffix is stripped back off (F11).
                    let suggested_path = dir.join(&name);
                    if let Some(item) = download_item.as_ref() {
                        let id = item.id();
                        if id != 0 && item.is_valid() != 0 {
                            lock_download_finals().insert(
                                (self.tab_id, id),
                                (suggested_path.clone(), name.clone()),
                            );
                        }
                    }
                    let path_text = suggested_path.to_string_lossy().into_owned();
                    callback.cont(Some(&CefString::from(path_text.as_str())), 1);
                    return 1;
                }
                DownloadPolicy::AutoSave => {}
            }
            let dir = default_download_dir();
            if std::fs::create_dir_all(&dir).is_err() {
                if download_probe_enabled() {
                    eprintln!(
                        "DOWNLOAD_PROBE before_download tab={} cannot create download dir {}",
                        self.tab_id,
                        dir.display()
                    );
                }
                // Alloy default handling for return 0 is cancel — the
                // honest outcome for an unwritable destination.
                return 0;
            }
            // F11: reserve final+temp atomically. CEF writes to the
            // temp (.crdownload) file we just created; on completion
            // it is renamed to the final name. Redirects cannot
            // change the destination: fixed here, in the user's folder.
            let (path, final_name, temp_path, created) = reserve_download_temp(&dir, &name);
            let _ = &final_name;
            if let Some(item) = download_item {
                let id = item.id();
                if id != 0 && item.is_valid() != 0 {
                    lock_download_reserved()
                        .insert((self.tab_id, id), (temp_path.clone(), created));
                    lock_download_finals().insert((self.tab_id, id), (path.clone(), final_name));
                }
            }
            if download_probe_enabled() {
                eprintln!(
                    "DOWNLOAD_PROBE before_download tab={} suggested={suggested:?} saved_as={}",
                    self.tab_id,
                    path.display()
                );
            }
            let path_text = temp_path.to_string_lossy().into_owned();
            callback.cont(Some(&CefString::from(path_text.as_str())), 0);
            1
        }

        fn on_download_updated(
            &self,
            _browser: Option<&mut Browser>,
            download_item: Option<&mut DownloadItem>,
            callback: Option<&mut DownloadItemCallback>,
        ) {
            let Some(item) = download_item else {
                return;
            };
            let complete = item.is_complete() != 0;
            let canceled = item.is_canceled() != 0;
            let interrupted = item.is_interrupted() != 0;
            // Private tabs: downloads still happen (explicit user
            // action) but are never recorded or listed — no DB trace.
            let is_private = lock_state(&self.shared).private;
            if download_probe_enabled() {
                eprintln!(
                    "DOWNLOAD_PROBE updated tab={} id={} received={} total={} complete={complete} canceled={canceled} interrupted={interrupted}",
                    self.tab_id,
                    item.id(),
                    item.received_bytes(),
                    item.total_bytes(),
                );
            }
            // F11 terminal handling:
            // - complete: identity-checked rename temp -> final
            //   (symmetric cleanup of reserved+finals, incl. SaveAs
            //   entries that have no reserved temp).
            // - canceled: delete a 0-byte partial; keep data partials.
            // - interrupted: keep reserved+finals+active so Resume
            //   can continue; queue NO terminal DB record yet.
            let mut record_path: Option<String> = None;
            if complete {
                let reserved = lock_download_reserved().remove(&(self.tab_id, item.id()));
                if let Some((final_path, _final_name)) =
                    lock_download_finals().remove(&(self.tab_id, item.id()))
                {
                    if let Some((reserved_path, created)) = reserved {
                        finalize_download_file(&reserved_path, &final_path, created);
                    }
                    record_path = Some(final_path.to_string_lossy().into_owned());
                }
            }
            if canceled {
                if let Some((reserved_path, created)) =
                    lock_download_reserved().remove(&(self.tab_id, item.id()))
                {
                    remove_zero_byte_reserved(&reserved_path, created);
                }
                lock_download_finals().remove(&(self.tab_id, item.id()));
            }
            if interrupted {
                // Zero-byte interrupted partials are useless; a
                // data-bearing partial stays resumable.
                let zero = lock_download_reserved()
                    .get(&(self.tab_id, item.id()))
                    .is_some_and(|(path, created)| {
                        std::fs::metadata(path)
                            .map(|m| m.created().ok() == Some(*created) && m.len() == 0)
                            .unwrap_or(false)
                    });
                if zero {
                    if let Some((reserved_path, created)) =
                        lock_download_reserved().remove(&(self.tab_id, item.id()))
                    {
                        remove_zero_byte_reserved(&reserved_path, created);
                    }
                    lock_download_finals().remove(&(self.tab_id, item.id()));
                }
            }
            if complete || canceled {
                if is_private {
                    lock_download_active().remove(&(self.tab_id, item.id()));
                    self.waker.engine_wake();
                    return;
                }
                lock_download_active().remove(&(self.tab_id, item.id()));
                // Queue a terminal record for the shell to persist on
                // the main thread (CEF threads never touch the DB).
                let state = if complete { "complete" } else { "canceled" };
                lock_download_records().push(crate::core::storage::DownloadRecord {
                    id: 0,
                    url: userfree_to_string(&item.url()),
                    path: record_path.unwrap_or_else(|| userfree_to_string(&item.full_path())),
                    received_bytes: item.received_bytes(),
                    total_bytes: item.total_bytes(),
                    state: state.to_owned(),
                    updated_at_ms: download_now_ms(),
                });
                self.waker.engine_wake();
            } else if let Some(callback) = callback.filter(|_| !is_private) {
                // Track in-progress downloads (latest callback wins) so
                // the downloads page can show progress and offer
                // pause/resume/cancel. Interrupted (resumable) rows
                // land here too: state "interrupted" with Resume.
                let state = if interrupted {
                    "interrupted"
                } else if item.is_paused() != 0 {
                    "paused"
                } else {
                    "in_progress"
                };
                lock_download_active().insert(
                    (self.tab_id, item.id()),
                    (
                        crate::core::storage::DownloadRecord {
                            id: 0,
                            url: userfree_to_string(&item.url()),
                            path: userfree_to_string(&item.full_path()),
                            received_bytes: item.received_bytes(),
                            total_bytes: item.total_bytes(),
                            state: state.to_owned(),
                            updated_at_ms: download_now_ms(),
                        },
                        callback.clone(),
                    ),
                );
                // Wake the shell so an open Downloads page repaints
                // progress/state without unrelated input.
                self.waker.engine_wake();
            }
        }
    }
}

/// Temporary permission-probe logging switch (`TESSERA_PERMISSION_PROBE=1`).
static PERMISSION_PROBE: OnceLock<bool> = OnceLock::new();

fn permission_probe_enabled() -> bool {
    *PERMISSION_PROBE.get_or_init(|| {
        std::env::var("TESSERA_PERMISSION_PROBE")
            .map(|value| value == "1")
            .unwrap_or(false)
    })
}

enum PermissionCallback {
    Media(MediaAccessCallback),
    Prompt(PermissionPromptCallback),
}

struct PermissionEntry {
    tab_id: u64,
    cef_prompt_id: Option<u64>,
    // Stored at registration so the answer task conts the ENTRY's mask,
    // never a caller-supplied one (handler-side verification).
    permissions: u32,
    callback: PermissionCallback,
}

/// Pending permission callbacks by request id. Same lifecycle rules as the
/// JS dialog registry: remove before cont, never execute from the winit
/// thread, exactly-once completion.
static PERMISSION_CALLBACKS: OnceLock<Mutex<HashMap<u64, PermissionEntry>>> = OnceLock::new();

fn lock_permission_callbacks() -> std::sync::MutexGuard<'static, HashMap<u64, PermissionEntry>> {
    let callbacks = PERMISSION_CALLBACKS.get_or_init(|| Mutex::new(HashMap::new()));
    match callbacks.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

fn permission_pending_for_tab(tab_id: u64) -> bool {
    lock_permission_callbacks()
        .values()
        .any(|entry| entry.tab_id == tab_id)
}

fn js_dialog_pending(tab_id: u64) -> bool {
    lock_js_dialog_callbacks()
        .values()
        .any(|(owner, _)| *owner == tab_id)
}

/// F10: is any shell modal (JS dialog, context menu, permission
/// prompt) pending for this tab? The one exclusivity check all three
/// begin paths share.
fn any_modal_pending(tab_id: u64) -> bool {
    js_dialog_pending(tab_id) || permission_pending_for_tab(tab_id) || context_menu_pending(tab_id)
}

/// Claim the tab's single modal slot (F10). False when a different
/// modal kind already owns it.
fn claim_tab_modal(shared: &Arc<Mutex<SharedState>>, kind: ModalKind) -> bool {
    lock_state(shared).modal.claim(kind)
}

/// F10 single suspend path: reset the modal owner once no modal
/// registry holds an entry for the tab. Called by every answer,
/// dismissal and rollback path after its registry entry is removed.
fn refresh_tab_suspension(tab_id: u64, shared: &Arc<Mutex<SharedState>>) {
    if !any_modal_pending(tab_id) {
        lock_state(shared).modal.reset();
    }
}

fn take_permissions_for_tab(tab_id: u64) -> Vec<(u64, PermissionEntry)> {
    let mut callbacks = lock_permission_callbacks();
    let ids: Vec<u64> = callbacks
        .iter()
        .filter(|(_, entry)| entry.tab_id == tab_id)
        .map(|(id, _)| *id)
        .collect();
    ids.into_iter()
        .filter_map(|id| callbacks.remove(&id).map(|entry| (id, entry)))
        .collect()
}

/// Register a permission prompt: store the callback, suspend the tab's
/// child HWND (same mechanism as JS dialogs), hand the request to the
/// shell. Returns false on shutdown, when another prompt is already
/// pending for the tab, or when the shell event loop is gone (rolled
/// back) — callers then deny via their fallback clone.
fn begin_permission_prompt(
    shared: &Arc<Mutex<SharedState>>,
    waker: &UiWaker,
    mut event: PermissionPromptEvent,
    cef_prompt_id: Option<u64>,
    callback: PermissionCallback,
) -> bool {
    if ENGINE_SHUTTING_DOWN.load(Ordering::Acquire) {
        return false;
    }
    // Cross-registry exclusivity (F10): a JS dialog and a permission
    // prompt for the same tab must never be pending at once (both
    // suspend the same child HWND; answering one must not unsuspend
    // the other).
    if any_modal_pending(event.tab_id) {
        return false;
    }
    event.request_id = NEXT_JS_DIALOG_REQUEST.fetch_add(1, Ordering::Relaxed);
    {
        let mut callbacks = lock_permission_callbacks();
        if callbacks.values().any(|entry| entry.tab_id == event.tab_id) {
            return false;
        }
        callbacks.insert(
            event.request_id,
            PermissionEntry {
                tab_id: event.tab_id,
                cef_prompt_id,
                permissions: event.permissions,
                callback,
            },
        );
    }
    if !claim_tab_modal(shared, ModalKind::Permission) {
        lock_permission_callbacks().remove(&event.request_id);
        return false;
    }
    let request_id = event.request_id;
    let tab_id = event.tab_id;
    if !waker.permission_prompt(event) {
        lock_permission_callbacks().remove(&request_id);
        refresh_tab_suspension(tab_id, shared);
        return false;
    }
    true
}

wrap_permission_handler! {
    struct CefPermissionHandler {
        tab_id: u64,
        shared: Arc<Mutex<SharedState>>,
        waker: UiWaker,
    }

    impl PermissionHandler {
        fn on_request_media_access_permission(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            requesting_origin: Option<&CefString>,
            requested_permissions: u32,
            callback: Option<&mut MediaAccessCallback>,
        ) -> ::std::os::raw::c_int {
            let origin = requesting_origin
                .map(CefString::to_string)
                .unwrap_or_default();
            if permission_probe_enabled() {
                eprintln!(
                    "PERMISSION_PROBE media tab={} origin={} mask={requested_permissions}",
                    self.tab_id, origin,
                );
            }
            let Some(callback_ref) = callback else {
                // No callback to complete: defer to CEF default handling
                // (Alloy denies) instead of claiming we handled it.
                return 0;
            };
            let fallback = callback_ref.clone();
            let begun = begin_permission_prompt(
                &self.shared,
                &self.waker,
                PermissionPromptEvent {
                    request_id: 0,
                    tab_id: self.tab_id,
                    origin: origin.clone(),
                    permissions: requested_permissions,
                    media: true,
                },
                None,
                PermissionCallback::Media(callback_ref.clone()),
            );
            if !begun {
                // Deny by default: already-pending prompt, shutdown, or a
                // dead shell loop. Never fall through to CEF default
                // handling (return 0) — Alloy would deny too, but silently.
                fallback.cancel();
            }
            1
        }

        fn on_show_permission_prompt(
            &self,
            _browser: Option<&mut Browser>,
            prompt_id: u64,
            requesting_origin: Option<&CefString>,
            requested_permissions: u32,
            callback: Option<&mut PermissionPromptCallback>,
        ) -> ::std::os::raw::c_int {
            let origin = requesting_origin
                .map(CefString::to_string).unwrap_or_default();
            if permission_probe_enabled() {
                eprintln!(
                    "PERMISSION_PROBE prompt tab={} prompt_id={prompt_id} origin={} mask={requested_permissions}",
                    self.tab_id, origin,
                );
            }
            let Some(callback_ref) = callback else {
                return 0;
            };
            let fallback = callback_ref.clone();
            let begun = begin_permission_prompt(
                &self.shared,
                &self.waker,
                PermissionPromptEvent {
                    request_id: 0,
                    tab_id: self.tab_id,
                    origin: origin.clone(),
                    permissions: requested_permissions,
                    media: false,
                },
                Some(prompt_id),
                PermissionCallback::Prompt(callback_ref.clone()),
            );
            if !begun {
                fallback.cont(PermissionRequestResult::DENY);
            }
            1
        }

        fn on_dismiss_permission_prompt(
            &self,
            _browser: Option<&mut Browser>,
            prompt_id: u64,
            result: PermissionRequestResult,
        ) {
            if permission_probe_enabled() {
                eprintln!(
                    "PERMISSION_PROBE dismiss tab={} prompt_id={prompt_id} result={result:?}",
                    self.tab_id
                );
            }
            // CEF dismissed it itself (navigation/closure): drop the
            // stored callback without cont and dismiss the shell prompt.
            let request_id = {
                let mut callbacks = lock_permission_callbacks();
                // prompt_id scope is undocumented; match this handler's
                // own tab as well so a same-id prompt in another tab can
                // never be removed by mistake.
                let found = callbacks
                    .iter()
                    .find(|(_, entry)| {
                        entry.cef_prompt_id == Some(prompt_id) && entry.tab_id == self.tab_id
                    })
                    .map(|(id, _)| *id);
                if let Some(id) = found {
                    callbacks.remove(&id);
                }
                found
            };
            if let Some(request_id) = request_id {
                refresh_tab_suspension(self.tab_id, &self.shared);
                self.waker.permission_cancelled(request_id);
            }
        }
    }
}

/// What `on_open_urlfrom_tab` should do for one call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OpenUrlAction {
    /// Not a new-tab intent: let the source browser navigate.
    ProceedSource,
    /// Intercept into a managed tab (and cancel the source navigation).
    Intercept,
    /// New-tab intent we refuse: cancel, never yank the source tab.
    CancelOnly,
}

fn open_urlfrom_tab_action(
    disposition: i32,
    user_gesture: bool,
    url_empty: bool,
    shutting_down: bool,
) -> OpenUrlAction {
    if !(3..=6).contains(&disposition) {
        return OpenUrlAction::ProceedSource;
    }
    if shutting_down || !user_gesture || url_empty {
        return OpenUrlAction::CancelOnly;
    }
    OpenUrlAction::Intercept
}

/// Temporary request-probe logging switch (`TESSERA_REQUEST_PROBE=1`).
static REQUEST_PROBE: OnceLock<bool> = OnceLock::new();

fn request_probe_enabled() -> bool {
    *REQUEST_PROBE.get_or_init(|| {
        std::env::var("TESSERA_REQUEST_PROBE")
            .map(|value| value == "1")
            .unwrap_or(false)
    })
}

/// Scheme of `url` for probe classification: the parsed scheme when the
/// URL parses, a lowercased scheme-like prefix before `:` when it does
/// not, else `"none"`.
fn url_scheme(url: &str) -> String {
    if let Ok(parsed) = Url::parse(url) {
        return parsed.scheme().to_owned();
    }
    match url.split_once(':') {
        Some((prefix, _))
            if !prefix.is_empty()
                && prefix
                    .chars()
                    .next()
                    .is_some_and(|ch| ch.is_ascii_alphabetic())
                && prefix
                    .chars()
                    .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '+' | '-' | '.')) =>
        {
            prefix.to_ascii_lowercase()
        }
        _ => "none".to_owned(),
    }
}

/// R2 navigation scheme allowlist, applied in `on_before_browse` to
/// main-frame and subframe requests alike. Everything outside this
/// set (mailto:, tel:, custom app schemes, unknown, empty) is canceled
/// before CEF acts on it. `tessera://` never reaches CEF (shell-internal).
fn browse_scheme_allowed(scheme: &str) -> bool {
    matches!(
        scheme,
        "http" | "https" | "file" | "data" | "blob" | "about"
    )
}

/// Fields of one `on_before_browse` observation, grouped so the probe
/// line builder stays a single pure function.
#[derive(Default)]
struct BrowseProbeFields {
    tab_id: u64,
    is_main: bool,
    user_gesture: i32,
    is_redirect: i32,
    transition: i32,
    resource_type: i32,
    method: String,
    url: String,
}

/// One `before_browse` probe line. Pure so the format (incl. scheme
/// extraction and control-character flattening) is unit-testable.
fn before_browse_probe_line(fields: &BrowseProbeFields) -> String {
    format!(
        "REQUEST_PROBE before_browse tab={} main={} gesture={} \
         redirect={} transition={} resource={} \
         method={} scheme={} url={}",
        fields.tab_id,
        fields.is_main,
        fields.user_gesture,
        fields.is_redirect,
        fields.transition,
        fields.resource_type,
        clean_cert_name(fields.method.clone()),
        url_scheme(&fields.url),
        clean_cert_name(fields.url.clone())
    )
}

/// What a certificate error code means for the user-facing message. The
/// numeric code is CEF's `cef_errorcode_t`; `details` carries the
/// presented certificate's subject/issuer/expiry when CEF provides
/// them (informational only — it never implies the cert was validated).
fn cert_error_message(code: i32, request_url: &str, details: Option<&str>) -> String {
    let host = Url::parse(request_url)
        .ok()
        .and_then(|url| url.host_str().map(ToOwned::to_owned))
        .unwrap_or_else(|| "unknown host".to_owned());
    let suffix = details
        .filter(|text| !text.is_empty())
        .map(|text| format!(" ({text})"))
        .unwrap_or_default();
    format!("Certificate error ({code}): connection blocked for {host}{suffix}")
}

/// Convert a CEF basetime (microseconds since the Windows epoch) to a
/// UTC calendar date. Calls the sys-level conversion directly: the
/// safe wrapper (`time_from_basetime`) clones its out-param, converts
/// the clone, and never copies back — the caller's struct stays zeroed
/// (verified live against the pinned bindings).
fn basetime_ymd(value: Basetime) -> Option<(i32, i32, i32)> {
    if value.val <= 0 {
        return None;
    }
    let mut time = cef::sys::_cef_time_t {
        year: 0,
        month: 0,
        day_of_week: 0,
        day_of_month: 0,
        hour: 0,
        minute: 0,
        second: 0,
        millisecond: 0,
    };
    // SAFETY: `time` is a live, exclusively owned struct passed by
    // mutable pointer for the duration of the call; `value` is converted
    // by value. The C function writes only through the out pointer.
    let rc = unsafe { cef::sys::cef_time_from_basetime(value.into(), &mut time) };
    if rc == 0 {
        return None;
    }
    if time.year <= 0 || !(1..=12).contains(&time.month) || !(1..=31).contains(&time.day_of_month) {
        return None;
    }
    Some((time.year, time.month, time.day_of_month))
}

/// Trim a cert-derived name and flatten control characters (incl.
/// newlines) to spaces so it is safe for single-line display/logging.
fn clean_cert_name(raw: String) -> String {
    raw.chars()
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .collect::<String>()
        .trim()
        .to_owned()
}

/// Extract human-readable details from the presented certificate, if
/// any. Every absent/empty field is skipped; `None` when nothing
/// usable was provided.
fn cert_details(ssl_info: Option<&Sslinfo>) -> Option<String> {
    let cert = ssl_info.and_then(|info| info.x509_certificate())?;
    let mut parts = Vec::new();
    if let Some(subject) = cert.subject() {
        let name = clean_cert_name(userfree_to_string(&subject.display_name()));
        if !name.is_empty() {
            parts.push(format!("subject: {name}"));
        }
    }
    if let Some(issuer) = cert.issuer() {
        let name = clean_cert_name(userfree_to_string(&issuer.display_name()));
        if !name.is_empty() {
            parts.push(format!("issuer: {name}"));
        }
    }
    if let Some((year, month, day)) = basetime_ymd(cert.valid_expiry()) {
        parts.push(format!("expires: {year:04}-{month:02}-{day:02}"));
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("; "))
    }
}

/// Does `url` belong to the page this tab is currently showing/loading?
/// Matches the full URL or just the origin (auth challenges arrive by
/// origin). Guards the single-slot `SharedState.error` from cross-talk:
/// a subresource/proxy failure on a healthy page, or a late IO-thread
/// auth callback landing after a re-navigation, must not stamp its
/// error onto the wrong page.
fn tab_url_matches(state: &SharedState, url: &str) -> bool {
    let candidates = [state.current_url.as_deref(), state.expected_url.as_deref()];
    candidates.into_iter().flatten().any(|candidate| {
        same_url(candidate, url)
            || match (Url::parse(candidate), Url::parse(url)) {
                (Ok(current), Ok(other)) => current.origin() == other.origin(),
                _ => false,
            }
    })
}

/// F8: hosts whose certificate we refused in this session. A later
/// navigation to the same origin is cancelled in `on_before_browse`
/// before CEF can show its Proceed interstitial — the shell's typed
/// TLS error page (F7) is the only surface, so nothing auto-continues
/// and there is no silent downgrade. Session-only by design (a restart
/// clears it; the user explicitly re-navigating re-asks Chromium).
static CERT_DENIED_HOSTS: OnceLock<Mutex<std::collections::HashSet<String>>> = OnceLock::new();

fn cert_denied_hosts() -> &'static Mutex<std::collections::HashSet<String>> {
    CERT_DENIED_HOSTS.get_or_init(|| Mutex::new(std::collections::HashSet::new()))
}

fn remember_cert_denied(host: &str) {
    if host.is_empty() {
        return;
    }
    let mut guard = match cert_denied_hosts().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    guard.insert(host.to_ascii_lowercase());
}

fn cert_host_denied(host: &str) -> bool {
    let guard = match cert_denied_hosts().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    guard.contains(&host.to_ascii_lowercase())
}

/// Lowercase host of a URL (empty when unparseable). Pure; tested (F8).
fn host_of_url(url: &str) -> String {
    Url::parse(url)
        .ok()
        .and_then(|parsed| parsed.host_str().map(ToOwned::to_owned))
        .unwrap_or_default()
        .to_ascii_lowercase()
}

/// Set the typed failure (+ text mirror) only when it belongs to this
/// tab's current navigation and the tab was not closed by the shell.
fn set_tab_failure(shared: &Arc<Mutex<SharedState>>, url: &str, failure: LoadFailure) {
    let mut state = lock_state(shared);
    if !state.closed && tab_url_matches(&state, url) {
        state.error = Some(failure.detail().to_owned());
        state.failure = Some(failure);
        state.error_suspended = true;
    }
}

/// Set the tab's shell error only when the failure belongs to this tab's
/// current navigation and the tab was not closed by the shell.
fn set_tab_error(shared: &Arc<Mutex<SharedState>>, url: &str, message: String) {
    let mut state = lock_state(shared);
    if !state.closed && tab_url_matches(&state, url) {
        state.error = Some(message);
    }
}

wrap_request_handler! {
    struct CefRequestHandler {
        tab_id: u64,
        shared: Arc<Mutex<SharedState>>,
        waker: UiWaker,
    }

    impl RequestHandler {
        fn resource_request_handler(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _request: Option<&mut Request>,
            is_navigation: ::std::os::raw::c_int,
            _is_download: ::std::os::raw::c_int,
            request_initiator: Option<&CefString>,
            _disable_default_handling: Option<&mut ::std::os::raw::c_int>,
        ) -> Option<ResourceRequestHandler> {
            // R3+R6: intercept when adblock OR third-party-cookie
            // blocking is on; both fully off returns None (CEF
            // defaults untouched).
            if !adblock_enabled() && !block_third_party_cookies_enabled() {
                return None;
            }
            Some(CefResourceRequestHandler::new(
                is_navigation != 0,
                request_initiator
                    .map(CefString::to_string)
                    .unwrap_or_default(),
                self.waker.clone(),
            ))
        }

        fn on_before_browse(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            user_gesture: ::std::os::raw::c_int,
            is_redirect: ::std::os::raw::c_int,
        ) -> ::std::os::raw::c_int {
            // R2 scheme allowlist (from the Task 5 probe): navigation
            // requests outside {http, https, file, data, blob, about}
            // are canceled here — mailto:/tel:/custom app schemes from
            // page content never start a navigation (no OS hand-off,
            // no error-page navigation). The request is read-only per
            // the CEF contract; we only read url/method/transition/
            // resource-type and never mutate it. Probe logging (Task 5)
            // is unchanged aside from the new `blocked` outcome.
            let url = request
                .as_ref()
                .map(|request| userfree_to_string(&request.url()))
                .unwrap_or_default();
            let scheme = url_scheme(&url);
            let allowed = browse_scheme_allowed(&scheme);
            // F8: a host whose certificate was refused earlier this
            // session never reaches Chromium again — cancel here and
            // show the typed TLS error page. Never silently continued,
            // never downgraded to http.
            if allowed
                && scheme == "https"
                && frame.as_ref().is_some_and(|frame| frame.is_main() != 0)
            {
                let host = host_of_url(&url);
                if cert_host_denied(&host) {
                    let detail = format!(
                        "Certificate refused earlier in this session: connection blocked for {host}"
                    );
                    let mut state = lock_state(&self.shared);
                    if !state.closed {
                        state.error = Some(detail.clone());
                        state.failure = Some(LoadFailure::Tls { url: url.clone(), detail });
                        state.error_suspended = true;
                    }
                    drop(state);
                    self.waker.engine_wake();
                    if request_probe_enabled() {
                        eprintln!(
                            "REQUEST_PROBE before_browse_cert_denied tab={} host={host}",
                            self.tab_id
                        );
                    }
                    return 1;
                }
            }
            // R6 HTTPS-first: upgrade insecure main-frame navigations
            // by canceling and loading the https URL in this tab.
            // Subresources/redirects are left to page/HSTS handling.
            if allowed
                && https_first_enabled()
                && scheme == "http"
                && is_redirect == 0
                && frame.as_ref().is_some_and(|frame| frame.is_main() != 0)
            {
                if let Some(upgraded) = https_upgrade(&url) {
                    if let Some(frame) = frame {
                        frame.load_url(Some(&CefString::from(upgraded.as_str())));
                    }
                    return 1;
                }
            }
            if request_probe_enabled() {
                let is_main = frame.as_ref().is_some_and(|frame| frame.is_main() != 0);
                let (method, transition, resource_type) = match request.as_ref() {
                    Some(request) => {
                        let transition_type = request.transition_type();
                        let transition_raw: cef::sys::cef_transition_type_t =
                            *transition_type.as_ref();
                        let resource = request.resource_type();
                        let resource_raw: cef::sys::cef_resource_type_t = *resource.as_ref();
                        (
                            userfree_to_string(&request.method()),
                            transition_raw as i32,
                            resource_raw as i32,
                        )
                    }
                    None => (String::new(), -1, -1),
                };
                eprintln!(
                    "{}",
                    before_browse_probe_line(&BrowseProbeFields {
                        tab_id: self.tab_id,
                        is_main,
                        user_gesture,
                        is_redirect,
                        transition,
                        resource_type,
                        method,
                        url,
                    })
                );
                if !allowed {
                    eprintln!(
                        "REQUEST_PROBE before_browse_blocked tab={} scheme={scheme}",
                        self.tab_id
                    );
                }
            }
            if allowed { 0 } else { 1 }
        }

        fn on_open_urlfrom_tab(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            target_url: Option<&CefString>,
            target_disposition: WindowOpenDisposition,
            user_gesture: ::std::os::raw::c_int,
        ) -> ::std::os::raw::c_int {
            // Ctrl/middle-click intents arrive here (not on_before_popup):
            // route new-tab dispositions into managed tabs and cancel the
            // same-tab navigation. Everything else proceeds in the source
            // browser exactly as before.
            let url = target_url.map(CefString::to_string).unwrap_or_default();
            let disposition = target_disposition.get_raw();
            if request_probe_enabled() {
                eprintln!(
                    "REQUEST_PROBE open_urlfrom_tab tab={} disposition={disposition} gesture={user_gesture} url={url}",
                    self.tab_id
                );
            }
            match open_urlfrom_tab_action(
                disposition,
                user_gesture != 0,
                url.is_empty(),
                ENGINE_SHUTTING_DOWN.load(Ordering::Acquire),
            ) {
                // Not a new-tab intent: proceed in the source browser.
                OpenUrlAction::ProceedSource => 0,
                // New-tab intent we refuse (no gesture/shutdown/empty):
                // cancel rather than yank the current tab to the URL.
                OpenUrlAction::CancelOnly => 1,
                OpenUrlAction::Intercept => {
                    let popup_tab_id = crate::core::allocate_tab_id();
                    let (opener_bounds, opener_private, opener_space_key) = {
                        let state = lock_state(&self.shared);
                        (state.bounds, state.private, state.space_key.clone())
                    };
                    // No CEF-created browser here: the shell create path
                    // builds it after adoption (create_posted=false).
                    register_popup_shared_state(
                        popup_tab_id,
                        &url,
                        opener_bounds,
                        false,
                        opener_private,
                        opener_space_key,
                    );
                    let activate = disposition != 4; // not NEW_BACKGROUND_TAB
                    if !self.waker.open_popup_tab(
                        popup_tab_id,
                        self.tab_id,
                        url,
                        activate,
                        opener_private,
                    ) {
                        // Shell loop gone: roll back the registration so
                        // it cannot leak; the navigation is still canceled.
                        cleanup_popup_registration(popup_tab_id);
                    }
                    1
                }
            }
        }

        fn on_certificate_error(
            &self,
            _browser: Option<&mut Browser>,
            cert_error: Errorcode,
            request_url: Option<&CefString>,
            ssl_info: Option<&mut Sslinfo>,
            callback: Option<&mut Callback>,
        ) -> ::std::os::raw::c_int {
            // Policy (F8): Tessera never continues a bad-cert request —
            // return 1 and execute the callback's cancel() ourselves
            // (cont() would CONTINUE it). The typed TLS failure hides
            // the CEF child (error_suspended), so Chromium's own SSL
            // interstitial — and its Proceed link — is never reachable
            // in the shell; the shell error page (F7) with the accurate
            // ssl_info details is the only surface. The host is
            // remembered for the session, so later navigations are
            // cancelled in on_before_browse before CEF can re-ask.
            // Nothing is ever auto-continued or downgraded to http.
            let url = request_url.map(CefString::to_string).unwrap_or_default();
            let code = cef::sys::cef_errorcode_t::from(cert_error) as i32;
            let details = cert_details(ssl_info.as_deref());
            if request_probe_enabled() {
                eprintln!(
                    "REQUEST_PROBE certificate_error tab={} code={code} details={}",
                    self.tab_id,
                    details.as_deref().unwrap_or("")
                );
            }
            remember_cert_denied(&host_of_url(&url));
            set_tab_failure(
                &self.shared,
                &url,
                LoadFailure::Tls {
                    url: url.clone(),
                    detail: cert_error_message(code, &url, details.as_deref()),
                },
            );
            if let Some(callback) = callback {
                callback.cancel();
            }
            self.waker.engine_wake();
            1
        }

        fn auth_credentials(
            &self,
            _browser: Option<&mut Browser>,
            origin_url: Option<&CefString>,
            is_proxy: ::std::os::raw::c_int,
            host: Option<&CefString>,
            port: ::std::os::raw::c_int,
            realm: Option<&CefString>,
            scheme: Option<&CefString>,
            callback: Option<&mut AuthCallback>,
        ) -> ::std::os::raw::c_int {
            // Policy: when CEF does consult this callback (proxy and
            // subresource challenges), authentication is denied in M1
            // (return 0 = cancel immediately, documented; no credentials
            // are ever supplied implicitly). Live-probed caveat: main-frame
            // basic auth in this Alloy build never reaches this handler —
            // Chromium shows its own sign-in dialog (explicit user typing)
            // and Cancel yields the 401 body. That Chromium default is
            // accepted for main-frame auth in M1; a shell prompt that owns
            // the flow end-to-end is M6 polish.
            let host_text = host.map(CefString::to_string).unwrap_or_default();
            let origin_text = origin_url.map(CefString::to_string).unwrap_or_default();
            if request_probe_enabled() {
                eprintln!(
                    "REQUEST_PROBE auth_credentials tab={} origin={} is_proxy={is_proxy} host={} port={port} realm={} scheme={}",
                    self.tab_id,
                    origin_text,
                    host_text,
                    realm.map(CefString::to_string).unwrap_or_default(),
                    scheme.map(CefString::to_string).unwrap_or_default(),
                );
            }
            // R6 step 6: vault-backed HTTP auth. Only for server (not
            // proxy) challenges with a callback, after Hello consent,
            // and only at the exact origin — the stored sealed blob is
            // unsealed here (contains "username\npassword"). Any
            // failure falls through to the deny path below; nothing is
            // ever supplied without consent + exact-origin match.
            if is_proxy == 0 {
                if let Some(callback) = callback {
                    if let Some((username, password)) =
                        vault_http_auth(&origin_text, &host_text, port)
                    {
                        callback.cont(
                            Some(&CefString::from(username.as_str())),
                            Some(&CefString::from(password.as_str())),
                        );
                        return 1;
                    }
                }
            }
            set_tab_error(
                &self.shared,
                &origin_text,
                format!("Authentication required for {host_text} (no saved sign-in for this site)"),
            );
            self.waker.engine_wake();
            0
        }

        fn on_select_client_certificate(
            &self,
            _browser: Option<&mut Browser>,
            is_proxy: ::std::os::raw::c_int,
            host: Option<&CefString>,
            port: ::std::os::raw::c_int,
            certificates: Option<&[Option<X509Certificate>]>,
            _callback: Option<&mut SelectClientCertificateCallback>,
        ) -> ::std::os::raw::c_int {
            // Policy: present no client certificate in M1. Return 1 without
            // calling Select — documented as "continue without using any
            // certificate" — which also suppresses CEF's default selection
            // dialog (returning 0 would show it when a list is offered).
            if request_probe_enabled() {
                eprintln!(
                    "REQUEST_PROBE select_client_certificate tab={} is_proxy={is_proxy} host={} port={port} certs={}",
                    self.tab_id,
                    host.map(CefString::to_string).unwrap_or_default(),
                    certificates.map(<[Option<X509Certificate>]>::len).unwrap_or(0),
                );
            }
            1
        }

        fn on_render_process_terminated(
            &self,
            _browser: Option<&mut Browser>,
            status: TerminationStatus,
            error_code: ::std::os::raw::c_int,
            error_string: Option<&CefString>,
        ) {
            // Surface renderer crashes as a load error instead of a frozen
            // page. Only the error slot is touched: a renderer crash does
            // not kill the browser or its HWND, and clearing created/hwnd
            // here would wedge the tab permanently (nothing re-sets them
            // except on_after_created, which will not fire again for this
            // browser). Memory-eviction terminations are proactive reclaim,
            // not crashes, and get no error. Shell-closed tabs are skipped
            // entirely (on_before_close owns that path).
            // TS_EVICTED_FOR_MEMORY == 6 in cef_termination_status_t; the
            // safe wrapper's get_raw() yields the i32 discriminant.
            let evicted = status.get_raw() == 6;
            let detail = error_string
                .map(CefString::to_string)
                .filter(|text| !text.trim().is_empty())
                .unwrap_or_else(|| format!("exit code {error_code}"));
            if request_probe_enabled() {
                eprintln!(
                    "REQUEST_PROBE render_process_terminated tab={} status={status:?} detail={detail}",
                    self.tab_id
                );
            }
            // The renderer is gone: any pending JS dialog callback for
            // this tab is dead — drop it and dismiss the shell prompt
            // (same cleanup as on_before_close).
            for (request_id, _) in take_js_dialogs_for_tab(self.tab_id) {
                self.waker.js_dialog_cancelled(request_id);
            }
            for (request_id, entry) in take_permissions_for_tab(self.tab_id) {
                if let PermissionCallback::Media(callback) = entry.callback {
                    callback.cancel();
                }
                self.waker.permission_cancelled(request_id);
            }
            for (request_id, _) in take_context_menus_for_tab(self.tab_id) {
                self.waker.context_menu_cancelled(request_id);
            }
            refresh_tab_suspension(self.tab_id, &self.shared);
            {
                let mut state = lock_state(&self.shared);
                if !state.closed && !evicted {
                    state.failure = Some(LoadFailure::Crashed { detail: detail.clone() });
                    state.error_suspended = true;
                    state.error = Some(format!("Page crashed ({detail})"));
                }
            }
            self.waker.engine_wake();
        }
    }
}

/// Pending custom JS dialog callbacks: request_id -> (tab_id, callback).
/// The callback is a refcounted CEF continuation (Clone + Send); it is
/// removed from the map before any `cont` runs (answer task or reset
/// completion), so a continuation that synchronously re-enters a handler
/// cannot deadlock on the registry lock. Entries CEF dismisses itself
/// (dialog-closed/close paths) are dropped without cont — CEF has
/// already resolved those.
static JS_DIALOG_CALLBACKS: OnceLock<Mutex<HashMap<u64, (u64, JsdialogCallback)>>> =
    OnceLock::new();
static NEXT_JS_DIALOG_REQUEST: AtomicU64 = AtomicU64::new(1);

fn lock_js_dialog_callbacks(
) -> std::sync::MutexGuard<'static, HashMap<u64, (u64, JsdialogCallback)>> {
    let callbacks = JS_DIALOG_CALLBACKS.get_or_init(|| Mutex::new(HashMap::new()));
    match callbacks.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// Register a custom JS dialog: store the callback clone, suspend the
/// tab's child HWND, and hand the request to the shell. Returns false when
/// there is no callback to continue or a dialog is already pending for the
/// tab (the caller then suppresses/falls back instead).
fn begin_js_dialog(
    tab_id: u64,
    shared: &Arc<Mutex<SharedState>>,
    waker: &UiWaker,
    mut event: JsDialogEvent,
    callback: Option<&mut JsdialogCallback>,
) -> bool {
    let Some(callback) = callback else {
        return false;
    };
    if ENGINE_SHUTTING_DOWN.load(Ordering::Acquire) {
        return false;
    }
    // Cross-registry exclusivity (F10, see begin_permission_prompt).
    if any_modal_pending(tab_id) {
        return false;
    }
    event.request_id = NEXT_JS_DIALOG_REQUEST.fetch_add(1, Ordering::Relaxed);
    {
        // Single lock acquisition for check-then-insert. (CEF serializes
        // these handlers on its UI thread, but one guard makes the
        // invariant local instead of relying on that.)
        let mut callbacks = lock_js_dialog_callbacks();
        if callbacks.values().any(|(owner, _)| *owner == tab_id) {
            return false;
        }
        callbacks.insert(event.request_id, (tab_id, callback.clone()));
    }
    if !claim_tab_modal(shared, ModalKind::JsDialog) {
        lock_js_dialog_callbacks().remove(&event.request_id);
        return false;
    }
    let request_id = event.request_id;
    if !waker.js_dialog(event) {
        // Event loop already gone: roll back so renderer JS is not left
        // blocked on a dialog nobody will ever present or answer.
        lock_js_dialog_callbacks().remove(&request_id);
        refresh_tab_suspension(tab_id, shared);
        return false;
    }
    true
}

/// Remove every pending dialog callback for a tab (reset/close paths).
/// Returns them with the lock already dropped by the caller taking the
/// returned vec, so `cont` calls made afterwards cannot deadlock.
fn take_js_dialogs_for_tab(tab_id: u64) -> Vec<(u64, JsdialogCallback)> {
    let mut callbacks = lock_js_dialog_callbacks();
    let ids: Vec<u64> = callbacks
        .iter()
        .filter(|(_, (owner, _))| *owner == tab_id)
        .map(|(id, _)| *id)
        .collect();
    ids.into_iter()
        .filter_map(|id| callbacks.remove(&id).map(|(_, cb)| (id, cb)))
        .collect()
}

/// Temporary dialog-probe logging switch (`TESSERA_DIALOG_PROBE=1`).
static DIALOG_PROBE: OnceLock<bool> = OnceLock::new();

fn dialog_probe_enabled() -> bool {
    *DIALOG_PROBE.get_or_init(|| std::env::var_os("TESSERA_DIALOG_PROBE").is_some())
}

wrap_jsdialog_handler! {
    struct CefJsDialogHandler {
        tab_id: u64,
        shared: Arc<Mutex<SharedState>>,
        waker: UiWaker,
    }

    impl JsdialogHandler {
        fn on_jsdialog(
            &self,
            _browser: Option<&mut Browser>,
            origin_url: Option<&CefString>,
            dialog_type: JsdialogType,
            message_text: Option<&CefString>,
            default_prompt_text: Option<&CefString>,
            callback: Option<&mut JsdialogCallback>,
            suppress_message: Option<&mut ::std::os::raw::c_int>,
        ) -> ::std::os::raw::c_int {
            let message = message_text.map(CefString::to_string).unwrap_or_default();
            let default_text = default_prompt_text
                .map(CefString::to_string)
                .unwrap_or_default();
            let origin = origin_url.map(CefString::to_string).unwrap_or_default();
            if dialog_probe_enabled() {
                eprintln!(
                    "DIALOG_PROBE jsdialog tab={} origin={} type={:?} message={} default={}",
                    self.tab_id, origin, dialog_type, message, default_text,
                );
            }
            // Custom dialog: register the callback and hand the request to
            // the shell (return 1); the shell answers later and the CEF
            // continuation runs from a posted UI-thread task — this handler
            // never blocks waiting for the user. A second dialog for the
            // same tab while one is pending is suppressed (the documented
            // anti-spam path) instead of executed immediately.
            let kind = match dialog_type.get_raw() {
                1 => JsDialogKind::Confirm,
                2 => JsDialogKind::Prompt,
                _ => JsDialogKind::Alert,
            };
            if ENGINE_SHUTTING_DOWN.load(Ordering::Acquire)
                || !begin_js_dialog(
                    self.tab_id,
                    &self.shared,
                    &self.waker,
                    JsDialogEvent {
                        request_id: 0,
                        tab_id: self.tab_id,
                        kind,
                        message,
                        default_text,
                        origin,
                    },
                    callback,
                )
            {
                if let Some(slot) = suppress_message {
                    *slot = 1;
                }
                return 0;
            }
            1
        }

        fn on_before_unload_dialog(
            &self,
            _browser: Option<&mut Browser>,
            message_text: Option<&CefString>,
            is_reload: ::std::os::raw::c_int,
            callback: Option<&mut JsdialogCallback>,
        ) -> ::std::os::raw::c_int {
            let message = message_text.map(CefString::to_string).unwrap_or_default();
            if dialog_probe_enabled() {
                eprintln!(
                    "DIALOG_PROBE before_unload tab={} is_reload={is_reload} message={}",
                    self.tab_id, message,
                );
            }
            if ENGINE_SHUTTING_DOWN.load(Ordering::Acquire) {
                // Stay, via our own continuation — never the native
                // default window (it can stall shutdown teardown).
                if let Some(callback) = callback {
                    callback.cont(0, None);
                }
                return 1;
            }
            let kind = JsDialogKind::BeforeUnload {
                is_reload: is_reload != 0,
            };
            // Clone for the fallback cont below; begin_js_dialog consumes
            // the borrow. Cloning only bumps the CEF refcount.
            let fallback = callback.as_deref().cloned();
            if begin_js_dialog(
                self.tab_id,
                &self.shared,
                &self.waker,
                JsDialogEvent {
                    request_id: 0,
                    tab_id: self.tab_id,
                    kind,
                    message,
                    default_text: String::new(),
                    origin: String::new(),
                },
                callback,
            ) {
                1
            } else {
                // Never leak to CEF's native "Leave site?" default window:
                // stay deliberately and controllably instead.
                if let Some(callback) = fallback {
                    callback.cont(0, None);
                }
                1
            }
        }

        fn on_reset_dialog_state(&self, _browser: Option<&mut Browser>) {
            if dialog_probe_enabled() {
                eprintln!("DIALOG_PROBE reset_dialog_state tab={}", self.tab_id);
            }
            // CEF cancels pending dialogs here (e.g. on navigation). The
            // bindings do not say whether a stored custom callback must be
            // executed; completing it with success=0 is the safe choice —
            // the page JS unblocks as if the user cancelled (alert returns,
            // confirm=false, prompt=null, unload stayed) instead of hanging
            // the renderer on a callback nobody will ever answer.
            let pending = take_js_dialogs_for_tab(self.tab_id);
            refresh_tab_suspension(self.tab_id, &self.shared);
            for (request_id, callback) in pending {
                callback.cont(0, None);
                self.waker.js_dialog_cancelled(request_id);
            }
        }

        fn on_dialog_closed(&self, _browser: Option<&mut Browser>) {
            if dialog_probe_enabled() {
                eprintln!("DIALOG_PROBE dialog_closed tab={}", self.tab_id);
            }
            // Normally this follows our own cont (registry already empty).
            // If a callback is still pending, CEF closed the dialog itself:
            // drop it without cont and let the shell dismiss its prompt.
            let pending = take_js_dialogs_for_tab(self.tab_id);
            if !pending.is_empty() {
                refresh_tab_suspension(self.tab_id, &self.shared);
                for (request_id, _) in pending {
                    self.waker.js_dialog_cancelled(request_id);
                }
            }
        }
    }
}

// File chooser policy (probed): CEF's default implementation shows the
// native Windows picker, selection and cancel both behaved correctly in
// live testing, and a custom egui picker would be strictly worse. The
// handler therefore explicitly returns 0 (use default) — an accepted
// default, logged behind `TESSERA_DIALOG_PROBE`, not an unwired gap.
wrap_dialog_handler! {
    struct CefDialogHandler {
        tab_id: u64,
    }

    impl DialogHandler {
        fn on_file_dialog(
            &self,
            _browser: Option<&mut Browser>,
            mode: FileDialogMode,
            title: Option<&CefString>,
            default_file_path: Option<&CefString>,
            accept_filters: Option<&mut CefStringList>,
            _accept_extensions: Option<&mut CefStringList>,
            _accept_descriptions: Option<&mut CefStringList>,
            _callback: Option<&mut FileDialogCallback>,
        ) -> ::std::os::raw::c_int {
            if dialog_probe_enabled() {
                eprintln!(
                    "DIALOG_PROBE file_dialog tab={} mode={:?} title={} default_path={} filters_present={}",
                    self.tab_id,
                    mode,
                    title.map(CefString::to_string).unwrap_or_default(),
                    default_file_path
                        .map(CefString::to_string)
                        .unwrap_or_default(),
                    accept_filters.is_some(),
                );
            }
            0
        }
    }
}

wrap_find_handler! {
    struct CefFindHandler {
        shared: Arc<Mutex<SharedState>>,
        waker: UiWaker,
    }

    impl FindHandler {
        fn on_find_result(
            &self,
            _browser: Option<&mut Browser>,
            _identifier: ::std::os::raw::c_int,
            count: ::std::os::raw::c_int,
            _selection_rect: Option<&Rect>,
            active_match_ordinal: ::std::os::raw::c_int,
            _final_update: ::std::os::raw::c_int,
        ) {
            {
                let mut state = lock_state(&self.shared);
                state.find_count = count;
                state.find_active_ordinal = active_match_ordinal;
            }
            self.waker.engine_wake();
        }
    }
}

wrap_print_handler! {
    struct CefPrintHandler {
    }

    impl PrintHandler {
        // All defaults. The pinned header scopes this handler to
        // Linux; on Windows Alloy the print dialog/job flow bypasses
        // it entirely (live-verified: native dialog appears). Kept
        // minimal so no custom dialog behavior can interfere.
    }
}

wrap_audio_handler! {
    struct CefAudioHandler {
        tab_id: u64,
        shared: Arc<Mutex<SharedState>>,
        waker: UiWaker,
    }

    impl AudioHandler {
        fn on_audio_stream_started(
            &self,
            _browser: Option<&mut Browser>,
            _audio_parameters: Option<&AudioParameters>,
            _channels: ::std::os::raw::c_int,
        ) {
            let mut state = lock_state(&self.shared);
            if !state.audible {
                state.audible = true;
                drop(state);
                self.waker.engine_wake();
            }
        }

        fn on_audio_stream_stopped(&self, _browser: Option<&mut Browser>) {
            let mut state = lock_state(&self.shared);
            if state.audible {
                state.audible = false;
                drop(state);
                self.waker.engine_wake();
            }
        }
    }
}

wrap_display_handler! {
    struct CefDisplayHandler {
        shared: Arc<Mutex<SharedState>>,
        waker: UiWaker,
    }

    impl DisplayHandler {
        fn on_address_change(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            url: Option<&CefString>,
        ) {
            let Some(frame) = frame else {
                return;
            };
            if frame.is_main() == 0 {
                return;
            }
            let Some(url) = url else {
                return;
            };
            let text = url.to_string();
            let mut state = lock_state(&self.shared);
            // Ignore the initial blank document if a real navigation is
            // already expected.
            if text == "about:blank"
                && state
                    .expected_url
                    .as_deref()
                    .is_some_and(|expected| expected != "about:blank")
            {
                return;
            }
            if state.current_url.as_deref() != Some(text.as_str()) {
                state.current_url = Some(text);
                drop(state);
                self.waker.engine_wake();
            }
        }

        fn on_media_access_change(
            &self,
            _browser: Option<&mut Browser>,
            has_video_access: ::std::os::raw::c_int,
            has_audio_access: ::std::os::raw::c_int,
        ) {
            // F15 in-use chips: mirror CEF's capture state into
            // SharedState and wake the shell (toolbar indicators).
            let video = has_video_access != 0;
            let audio = has_audio_access != 0;
            let mut state = lock_state(&self.shared);
            if state.media_video != video || state.media_audio != audio {
                state.media_video = video;
                state.media_audio = audio;
                drop(state);
                self.waker.engine_wake();
            }
        }

        fn on_title_change(&self, _browser: Option<&mut Browser>, title: Option<&CefString>) {
            let title = title
                .map(CefString::to_string)
                .filter(|title| !title.trim().is_empty());
            let mut state = lock_state(&self.shared);
            if state.title != title {
                state.title = title;
                drop(state);
                self.waker.engine_wake();
            }
        }
    }
}

wrap_load_handler! {
    struct CefLoadHandler {
        tab_id: u64,
        shared: Arc<Mutex<SharedState>>,
        waker: UiWaker,
    }

    impl LoadHandler {
        fn on_load_start(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            _transition_type: TransitionType,
        ) {
            let is_main = frame.as_ref().is_some_and(|frame| frame.is_main() != 0);
            if !is_main {
                return;
            }
            // A main-frame navigation dismisses pending permission
            // prompts. General prompts get CEF's own dismiss callback,
            // but media prompts have none — without this cleanup their
            // registry entry, shell prompt, and child suspension would
            // orphan on the dead document.
            for (request_id, entry) in take_permissions_for_tab(self.tab_id) {
                if let PermissionCallback::Media(callback) = entry.callback {
                    callback.cancel();
                }
                self.waker.permission_cancelled(request_id);
            }
            for (request_id, _) in take_context_menus_for_tab(self.tab_id) {
                self.waker.context_menu_cancelled(request_id);
            }
            refresh_tab_suspension(self.tab_id, &self.shared);
        }
        fn on_load_end(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            _http_status_code: i32,
        ) {
            // R6 fingerprinting reduction (best-effort, main frame):
            // narrow the most abused signals pages read without consent.
            // Canvas/WebGL *content* is left alone (breaking it breaks
            // legitimate graphics); we reduce identifying surface.
            if block_fingerprinting_enabled()
                && frame.as_ref().is_some_and(|frame| frame.is_main() != 0)
            {
                if let Some(frame) = &frame {
                    frame.execute_java_script(
                        Some(&CefString::from(FINGERPRINT_REDUCTION_SCRIPT)),
                        None,
                        0,
                    );
                }
            }
            let reset = {
                let mut state = lock_state(&self.shared);
                let is_main = frame.as_ref().is_some_and(|frame| frame.is_main() != 0);
                if state.reset_scroll_on_load && is_main {
                    state.reset_scroll_on_load = false;
                    true
                } else {
                    false
                }
            };
            if reset {
                if let Some(frame) = frame {
                    // CEF/Chromium preserves the scroll offset across a
                    // reload; reset it once the new document has loaded so a
                    // reload returns the page to the top.
                    frame.execute_java_script(
                        Some(&CefString::from(
                            "window.scrollTo(0, 0);\
                             document.documentElement.scrollTop = 0;\
                             document.body.scrollTop = 0;",
                        )),
                        None,
                        0,
                    );
                }
            }
        }

        fn on_loading_state_change(
            &self,
            _browser: Option<&mut Browser>,
            is_loading: i32,
            _can_go_back: i32,
            _can_go_forward: i32,
        ) {
            let mut state = lock_state(&self.shared);
            let loading = is_loading != 0;
            if loading && state.error.is_some() {
                state.error = None;
                state.failure = None;
                state.error_suspended = false;
                drop(state);
                self.waker.engine_wake();
            }
        }

        fn on_load_error(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            error_code: Errorcode,
            error_text: Option<&CefString>,
            failed_url: Option<&CefString>,
        ) {
            if frame.is_some_and(|frame| frame.is_main() == 0) {
                return;
            }
            let code = cef::sys::cef_errorcode_t::from(error_code);
            if code == cef::sys::cef_errorcode_t::ERR_ABORTED {
                return;
            }
            let message = error_text
                .map(CefString::to_string)
                .filter(|text| !text.trim().is_empty())
                .unwrap_or_else(|| format!("Load failed ({})", code as i32));
            let failed_url_text = failed_url.map(CefString::to_string);
            let mut state = lock_state(&self.shared);
            // Same guard as set_tab_error: never stamp a load error onto a
            // shell-closed tab or a different navigation's page.
            let applies = !state.closed
                && failed_url_text
                    .as_deref()
                    .filter(|url| !url.is_empty())
                    .map(|url| tab_url_matches(&state, url))
                    .unwrap_or(true);
            if applies && state.error.as_deref() != Some(message.as_str()) {
                state.failure = Some(classify_load_error(
                    code as i32,
                    failed_url_text.clone().unwrap_or_default(),
                    message.clone(),
                ));
                state.error_suspended = true;
                state.error = Some(message);
                drop(state);
                self.waker.engine_wake();
            }
        }
    }
}

wrap_keyboard_handler! {
    struct CefKeyboardHandler {
        shared: Arc<Mutex<SharedState>>,
        waker: UiWaker,
    }

    impl KeyboardHandler {
        fn on_pre_key_event(
            &self,
            _browser: Option<&mut Browser>,
            event: Option<&KeyEvent>,
            _os_event: Option<&mut cef::sys::MSG>,
            is_keyboard_shortcut: Option<&mut i32>,
        ) -> i32 {
            let Some(event) = event else {
                return 0;
            };
            // CEF's RAWKEYDOWN corresponds to a Windows WM_KEYDOWN; handling
            // it here forwards shell shortcuts before the page consumes them.
            if event.type_ != KeyEventType::RAWKEYDOWN {
                return 0;
            }
            let ctrl = event.modifiers & 4 != 0; // EVENTFLAG_CONTROL_DOWN
            let alt = event.modifiers & 8 != 0; // EVENTFLAG_ALT_DOWN
            let shift = event.modifiers & 2 != 0; // EVENTFLAG_SHIFT_DOWN
            let key = event.windows_key_code as u32;
            // Esc closes the find bar (only while it is open on this
            // tab); otherwise Esc belongs to the page.
            const VK_ESCAPE: u32 = 0x1B;
            if key == VK_ESCAPE
                && !ctrl
                && !alt
                && !shift
                && lock_state(&self.shared).find_bar_open
            {
                self.waker.shortcut(ShellShortcut::CloseFind);
                if let Some(flag) = is_keyboard_shortcut {
                    *flag = 1;
                }
                return 1;
            }
            let Some(shortcut) = ShellShortcut::from_virtual_key(ctrl, alt, shift, key) else {
                return 0;
            };
            self.waker.shortcut(shortcut);
            if let Some(flag) = is_keyboard_shortcut {
                *flag = 1;
            }
            1
        }
    }
}

wrap_focus_handler! {
    struct CefFocusHandler {
        shared: Arc<Mutex<SharedState>>,
        waker: UiWaker,
    }

    impl FocusHandler {
        fn on_got_focus(&self, _browser: Option<&mut Browser>) {
            let mut state = lock_state(&self.shared);
            state.page_focus = true;
            if state.programmatic_focus {
                state.programmatic_focus = false;
            } else {
                state.focus_epoch = state.focus_epoch.wrapping_add(1);
            }
            drop(state);
            self.waker.engine_wake();
        }
    }
}

wrap_life_span_handler! {
    struct CefLifeSpanHandler {
        tab_id: u64,
        shared: Arc<Mutex<SharedState>>,
        waker: UiWaker,
        initial_url: String,
        parent_hwnd: isize,
        popup: bool,
    }

    impl LifeSpanHandler {
        fn on_before_popup(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            popup_id: ::std::os::raw::c_int,
            target_url: Option<&CefString>,
            target_frame_name: Option<&CefString>,
            target_disposition: WindowOpenDisposition,
            user_gesture: ::std::os::raw::c_int,
            popup_features: Option<&PopupFeatures>,
            window_info: Option<&mut WindowInfo>,
            client: Option<&mut Option<Client>>,
            _settings: Option<&mut BrowserSettings>,
            _extra_info: Option<&mut Option<DictionaryValue>>,
            no_javascript_access: Option<&mut ::std::os::raw::c_int>,
        ) -> ::std::os::raw::c_int {
            let url = target_url.map(CefString::to_string).unwrap_or_default();
            let name = target_frame_name
                .map(CefString::to_string)
                .unwrap_or_default();
            let disposition = target_disposition.get_raw();
            if popup_probe_enabled() {
                let features = popup_features
                    .map(|f| format!("x={} y={} w={} h={}", f.x, f.y, f.width, f.height))
                    .unwrap_or_else(|| "none".to_owned());
                eprintln!(
                    "POPUP_PROBE before_popup tab={} popup_id={popup_id} url={url} name={name} disposition={disposition} gesture={user_gesture} features={features} no_js_access={}",
                    self.tab_id,
                    no_javascript_access.map(|v| *v).unwrap_or(-1),
                );
            }
            // Policy: unsolicited (non-gesture) popups are cancelled here;
            // Chromium also blocks most of them before this callback (probe
            // case 5), so this is a second line of defense. Only true
            // new-window dispositions are allowed (allowlist): 3
            // NEW_FOREGROUND_TAB, 4 NEW_BACKGROUND_TAB, 5 NEW_POPUP,
            // 6 NEW_WINDOW. Everything else — current/singleton/switch-to
            // tab (1/2/10), save-to-disk (7), unknown (0), off-the-record
            // (8), ignore-action (9), picture-in-picture (11), split view
            // (12) — is cancelled rather than turned into a popup browser;
            // the denylist version leaked OTR/error requests into normal
            // profile tabs. Popups racing app shutdown are cancelled too:
            // the shell event loop and parent HWND are going away.
            if ENGINE_SHUTTING_DOWN.load(Ordering::Acquire)
                || user_gesture == 0
                || !(3..=6).contains(&disposition)
            {
                return 1;
            }
            // Without a client slot we cannot give the popup its own client,
            // and falling back to the opener's client is exactly the state-
            // sharing corruption the probe documented (MISTAKES 40). Cancel
            // instead of allowing that.
            if client.is_none() || window_info.is_none() {
                return 1;
            }
            let popup_tab_id = crate::core::allocate_tab_id();
            let popup_url = if url.is_empty() {
                "about:blank".to_owned()
            } else {
                url
            };
            let (opener_bounds, opener_private, opener_space_key) = {
                let state = lock_state(&self.shared);
                (state.bounds, state.private, state.space_key.clone())
            };
            // CEF is creating this browser now; reconcile must not queue
            // a second creation for the adopted tab.
            let popup_shared = register_popup_shared_state(
                popup_tab_id,
                &popup_url,
                opener_bounds,
                true,
                opener_private,
                opener_space_key,
            );
            lock_popup_pending().insert(popup_id, (popup_tab_id, self.tab_id));
            // CEF creates the popup browser (preserving window.opener and
            // postMessage) using this dedicated client with its own state —
            // never cancel-and-reopen via our own create_browser.
            if let Some(client_slot) = client {
                *client_slot = Some(CefClient::new(
                    popup_tab_id,
                    popup_shared,
                    self.waker.clone(),
                    popup_url.clone(),
                    self.parent_hwnd,
                    true,
                ));
            }
            if let Some(info) = window_info {
                let (x, y, w, h) = opener_bounds.unwrap_or((0, 0, 800, 600));
                let rect = Rect {
                    x,
                    y,
                    width: w,
                    height: h,
                };
                let parent = cef::sys::HWND(self.parent_hwnd as *mut cef::sys::HWND__);
                let taken = std::mem::take(info);
                let mut child = taken.set_as_child(parent, &rect);
                child.runtime_style = RuntimeStyle::ALLOY;
                child.style &= !windows_sys::Win32::UI::WindowsAndMessaging::WS_VISIBLE;
                *info = child;
            }
            let activate = disposition != 4; // not NEW_BACKGROUND_TAB
            self.waker.open_popup_tab(
                popup_tab_id,
                self.tab_id,
                popup_url,
                activate,
                opener_private,
            );
            0
        }

        fn on_before_popup_aborted(
            &self,
            _browser: Option<&mut Browser>,
            popup_id: ::std::os::raw::c_int,
        ) {
            if popup_probe_enabled() {
                eprintln!(
                    "POPUP_PROBE aborted tab={} popup_id={popup_id}",
                    self.tab_id
                );
            }
            if let Some((popup_tab_id, _)) = lock_popup_pending().remove(&popup_id) {
                lock_popup_shared_states().remove(&popup_tab_id);
            }
        }

        fn on_after_created(&self, browser: Option<&mut Browser>) {
            // Pending-popup bookkeeping is fulfilled as soon as CEF calls us
            // for this browser (SYS cleanup points: aborted / after-created /
            // opener before-close) — do it before any early return below.
            lock_popup_pending().retain(|_, (popup_tab, _)| *popup_tab != self.tab_id);
            let Some(browser) = browser else {
                // No browser will arrive for this attempt: record a
                // creation failure (bounded retry on next user action).
                {
                    let mut state = lock_state(&self.shared);
                    state.create_error =
                        Some("CEF did not provide a browser for creation".to_owned());
                    state.create_posted = false;
                }
                self.waker.engine_wake();
                return;
            };
            let Some(host) = browser.host() else {
                // A browser object exists but has no host (contract-
                // violating CEF path). Register it anyway and treat the
                // tab as created: resetting create_posted here would let
                // reconcile build a second browser beside this orphan,
                // whose eventual on_before_close would then evict the
                // live entry and corrupt the shutdown count. With the
                // browser registered, reload/navigation proceed through
                // the existing Browser/Frame APIs and teardown is normal.
                let inserted = BROWSERS.with(|browsers| {
                    browsers
                        .borrow_mut()
                        .insert(self.tab_id, browser.clone())
                        .is_none()
                });
                if inserted {
                    OPEN_BROWSERS.fetch_add(1, Ordering::AcqRel);
                }
                {
                    let mut state = lock_state(&self.shared);
                    state.created = true;
                    state.create_error = None;
                    state.error = None;
                state.failure = None;
                state.error_suspended = false;
                }
                self.waker.engine_wake();
                return;
            };
            let hwnd = host.window_handle().0 as isize;
            {
                let state = lock_state(&self.shared);
                if state.closed {
                    drop(state);
                    host.close_browser(1);
                    return;
                }
            }
            let inserted = BROWSERS.with(|browsers| {
                browsers
                    .borrow_mut()
                    .insert(self.tab_id, browser.clone())
                    .is_none()
            });
            if inserted {
                OPEN_BROWSERS.fetch_add(1, Ordering::AcqRel);
            }
            if popup_probe_enabled() {
                eprintln!(
                    "POPUP_PROBE after_created tab={} identifier={} is_popup={} inserted_new={inserted}",
                    self.tab_id,
                    browser.identifier(),
                    browser.is_popup()
                );
            }
            let pending_navigation = {
                let mut state = lock_state(&self.shared);
                state.created = true;
                state.hwnd = Some(hwnd);
                // A fresh browser supersedes any stale failure state.
                state.create_error = None;
                state.error = None;
                state.failure = None;
                state.error_suspended = false;
                state.discarded = false;
                state.dev_tools_open = false;
                state
                    .expected_url
                    .clone()
                    .filter(|expected| !same_url(expected, &self.initial_url))
            };
            // Apply any zoom requested before this browser existed.
            {
                let mut state = lock_state(&self.shared);
                if state.applied_zoom_level != Some(state.desired_zoom_level) {
                    let desired = state.desired_zoom_level;
                    host.set_zoom_level(desired);
                    state.applied_zoom_level = Some(desired);
                }
            }
            if let Some(url) = pending_navigation {
                if let Some(frame) = browser.main_frame() {
                    frame.load_url(Some(&CefString::from(url.as_str())));
                }
            }
            apply_tab_window(self.tab_id, &self.shared);
            self.waker.engine_wake();
        }

        fn do_close(&self, browser: Option<&mut Browser>) -> ::std::os::raw::c_int {
            // Returning 1 tells CEF the app completes browser teardown itself.
            // The default 0 would make CEF send WM_CLOSE to the top-level
            // winit parent and wait for it to be destroyed, which never
            // happens while the main thread is blocked in shutdown, so
            // on_before_close would never fire. During app shutdown the shell
            // destroys the top-level parent window (see `shutdown`), which
            // destroys the CEF child windows and drives on_before_close.
            // For a mid-run tab close the parent stays alive, so the app's
            // share of the contract is destroying this browser's child HWND
            // here; without it the orphaned HWND stays painted over the
            // shell forever. The winit main thread keeps pumping messages
            // mid-run, so cross-thread destroy notifications to the parent
            // are serviced (unlike in shutdown, where it is blocked).
            DO_CLOSE_COUNT.fetch_add(1, Ordering::AcqRel);
            if !ENGINE_SHUTTING_DOWN.load(Ordering::Acquire) {
                if let Some(browser) = browser {
                    if let Some(host) = browser.host() {
                        let hwnd = host.window_handle().0 as isize;
                        if hwnd != 0 {
                            // SAFETY: `hwnd` is the live windowed browser
                            // child HWND reported by CEF for this browser;
                            // do_close runs on the CEF UI thread that owns
                            // it, and CEF expects the app to tear the browser
                            // window down when do_close returns true.
                            unsafe {
                                let _ = DestroyWindow(hwnd as *mut core::ffi::c_void);
                            }
                        }
                    }
                }
            }
            1
        }

        fn on_before_close(&self, _browser: Option<&mut Browser>) {
            let closed_by_shell = lock_state(&self.shared).closed;
            // A popup page that closed itself must stay closed: keep its
            // registered shared state as a tombstone (closed=true below) so
            // a reconcile that runs before the PageClosedTab shell event is
            // processed adopts the dead state instead of creating a fresh
            // browser and resurrecting the popup URL. Normal tabs keep the
            // old behavior (reconcile may recreate a browser CEF closed).
            let self_closed_popup = self.popup && !closed_by_shell;
            if self_closed_popup {
                lock_popup_pending().retain(|_, (popup_tab, _)| *popup_tab != self.tab_id);
            } else {
                cleanup_popup_registration(self.tab_id);
            }
            cleanup_popups_of_opener(self.tab_id);
            // A dialog pending on a closing tab can never be answered;
            // drop its callback (renderer is going away) and dismiss the
            // shell prompt.
            for (request_id, _) in take_js_dialogs_for_tab(self.tab_id) {
                self.waker.js_dialog_cancelled(request_id);
            }
            for (request_id, entry) in take_permissions_for_tab(self.tab_id) {
                if let PermissionCallback::Media(callback) = entry.callback {
                    callback.cancel();
                }
                self.waker.permission_cancelled(request_id);
            }
            for (request_id, _) in take_context_menus_for_tab(self.tab_id) {
                self.waker.context_menu_cancelled(request_id);
            }
            // Unfinished downloads die with the browser without any
            // terminal update (probed); delete their 0-byte partials
            // only (F11). Completed downloads already removed their
            // entries.
            for (reserved_path, created) in take_download_reserved_for_tab(self.tab_id) {
                remove_zero_byte_reserved(&reserved_path, created);
            }
            lock_download_finals().retain(|key, _| key.0 != self.tab_id);
            // Same for the active-download registry: no terminal update
            // will ever arrive for this tab's downloads.
            lock_download_active().retain(|key, _| key.0 != self.tab_id);
            let removed = BROWSERS.with(|browsers| browsers.borrow_mut().remove(&self.tab_id));
            if removed.is_some() {
                OPEN_BROWSERS.fetch_sub(1, Ordering::AcqRel);
            }
            {
                let mut state = lock_state(&self.shared);
                state.created = false;
                state.hwnd = None;
                state.applied_focus = Some(false);
                state.want_focus = false;
                state.page_focus = false;
                state.programmatic_focus = false;
                state.modal.reset();
                state.applied_zoom_level = None;
                state.create_error = None;
                state.dev_tools_open = false;
                if self_closed_popup {
                    state.closed = true;
                    state.create_posted = true;
                } else {
                    state.create_posted = false;
                }
            }
            drop(removed);
            if !closed_by_shell {
                // The page closed itself (popup window.close()): tell the
                // shell to close this tab, or reconcile would recreate its
                // browser and resurrect the page. Shell-initiated closes set
                // `closed=true` first (drop_tab/shutdown), so they skip this.
                self.waker.page_closed_tab(self.tab_id);
            }
            self.waker.engine_wake();
        }
    }
}

wrap_task! {
    struct CreateTabTask {
        tab_id: u64,
        shared: Arc<Mutex<SharedState>>,
        parent_hwnd: isize,
        url: String,
        waker: UiWaker,
    }

    impl Task {
        fn execute(&self) {
            create_browser(
                self.tab_id,
                &self.shared,
                self.parent_hwnd,
                &self.url,
                &self.waker,
            );
        }
    }
}

wrap_task! {
    struct NavigateTask {
        tab_id: u64,
        url: String,
    }

    impl Task {
        fn execute(&self) {
            let browser = BROWSERS.with(|browsers| browsers.borrow().get(&self.tab_id).cloned());
            let Some(browser) = browser else {
                return;
            };
            if let Some(frame) = browser.main_frame() {
                frame.load_url(Some(&CefString::from(self.url.as_str())));
            }
        }
    }
}

wrap_task! {
    struct ReloadTask {
        tab_id: u64,
    }

    impl Task {
        fn execute(&self) {
            let browser = BROWSERS.with(|browsers| browsers.borrow().get(&self.tab_id).cloned());
            if let Some(browser) = browser {
                browser.reload();
            }
        }
    }
}

wrap_task! {
    struct ApplyWindowTask {
        tab_id: u64,
        shared: Arc<Mutex<SharedState>>,
    }

    impl Task {
        fn execute(&self) {
            apply_tab_window(self.tab_id, &self.shared);
        }
    }
}

wrap_task! {
    struct CloseTabTask {
        tab_id: u64,
    }

    impl Task {
        fn execute(&self) {
            let browser = BROWSERS.with(|browsers| browsers.borrow().get(&self.tab_id).cloned());
            let Some(browser) = browser else {
                return;
            };
            if let Some(host) = browser.host() {
                if !ENGINE_SHUTTING_DOWN.load(Ordering::Acquire) {
                    let hwnd = host.window_handle().0 as isize;
                    if hwnd != 0 {
                        // Hide first: `do_close` returning 1 makes the app
                        // responsible for teardown, and until it completes the
                        // child HWND would otherwise stay painted over the shell
                        // (the tab is already gone from the shell's tab strip).
                        // SAFETY: `hwnd` is the live CEF child HWND for this
                        // browser; this task runs on CEF's UI thread, which owns
                        // the window, and SW_HIDE only hides it.
                        unsafe {
                            let _ = ShowWindow(hwnd as *mut core::ffi::c_void, SW_HIDE);
                        }
                    }
                }
                host.close_browser(1);
            }
        }
    }
}

wrap_task! {
    struct FindTask {
        tab_id: u64,
        text: String,
        forward: bool,
        find_next: bool,
    }

    impl Task {
        fn execute(&self) {
            let browser =
                BROWSERS.with(|browsers| browsers.borrow().get(&self.tab_id).cloned());
            let Some(browser) = browser else {
                return;
            };
            if let Some(host) = browser.host() {
                let text = CefString::from(self.text.as_str());
                host.find(
                    Some(&text),
                    if self.forward { 1 } else { 0 },
                    0,
                    if self.find_next { 1 } else { 0 },
                );
            }
        }
    }
}

wrap_task! {
    struct StopFindTask {
        tab_id: u64,
    }

    impl Task {
        fn execute(&self) {
            let browser =
                BROWSERS.with(|browsers| browsers.borrow().get(&self.tab_id).cloned());
            let Some(browser) = browser else {
                return;
            };
            if let Some(host) = browser.host() {
                host.stop_finding(1);
            }
        }
    }
}

wrap_task! {
    struct ZoomTask {
        tab_id: u64,
        shared: Arc<Mutex<SharedState>>,
    }

    impl Task {
        fn execute(&self) {
            // Read the *desired* level at execution time: if no browser
            // exists yet (creation still in flight), applied stays
            // unset and the shell's frame check reposts; on_after_created
            // also applies the desired level. Marking applied only here
            // (on a live browser) is what makes the retry sound.
            let desired = lock_state(&self.shared).desired_zoom_level;
            let browser =
                BROWSERS.with(|browsers| browsers.borrow().get(&self.tab_id).cloned());
            let Some(browser) = browser else {
                return;
            };
            if let Some(host) = browser.host() {
                host.set_zoom_level(desired);
                lock_state(&self.shared).applied_zoom_level = Some(desired);
            }
        }
    }
}

wrap_task! {
    struct ClearSiteDataTask {
        origin: String,
    }

    impl Task {
        fn execute(&self) {
            // R6 step 10 (engine side): delete cookies for the origin
            // in the global + per-Space contexts. Runs on CEF UI thread.
            let url = CefString::from(self.origin.as_str());
            if let Some(manager) = cookie_manager_get_global_manager(None) {
                let _ = manager.delete_cookies(Some(&url), None, None);
                let _ = manager.flush_store(None);
            }
            // Per-Space managers: create_context returns the shared
            // instance for that cache path; deleting there covers
            // non-legacy Spaces. Errors are ignored (best-effort).
            for space_name in ["Research", "Personal"] {
                if let Some(context) = space_request_context(space_name) {
                    if let Some(manager) = context.cookie_manager(None) {
                        let _ = manager.delete_cookies(Some(&url), None, None);
                    }
                }
            }
        }
    }
}

wrap_task! {
    // G2/dev probe: evaluate JS in the tab's main frame and stash the
    // stringified result in SharedState under `request_id`. The shell
    // reads it via `CefEngine::take_js_eval_result`. Dev-only caller
    // (env-gated in `app.rs`); the script text is fixed by the caller.
    struct EvalJsTask {
        tab_id: u64,
        shared: Arc<Mutex<SharedState>>,
        request_id: u64,
        script: String,
    }

    impl Task {
        fn execute(&self) {
            let browser =
                BROWSERS.with(|browsers| browsers.borrow().get(&self.tab_id).cloned());
            let Some(browser) = browser else {
                let mut state = lock_state(&self.shared);
                state.js_eval_results.insert(self.request_id, "<no-browser>".to_owned());
                return;
            };
            let Some(frame) = browser.main_frame() else {
                let mut state = lock_state(&self.shared);
                state.js_eval_results.insert(self.request_id, "<no-frame>".to_owned());
                return;
            };
            frame.execute_java_script(
                Some(&CefString::from(self.script.as_str())),
                None,
                0,
            );
        }
    }
}

// G2 probe observer: collects CDP method results into the tab's
// SharedState sink. Runs on CEF's UI thread (DevTools message delivery).
wrap_dev_tools_message_observer! {
    struct EvalProbeObserver {
        shared: Arc<Mutex<SharedState>>,
        request_id: u64,
    }

    impl DevToolsMessageObserver {
        fn on_dev_tools_method_result(
            &self,
            _browser: Option<&mut Browser>,
            _message_id: ::std::os::raw::c_int,
            _success: ::std::os::raw::c_int,
            result: Option<&[u8]>,
        ) {
            let text = result.map(|bytes| String::from_utf8_lossy(bytes).into_owned())
                .unwrap_or_default();
            lock_state(&self.shared)
                .js_eval_results
                .insert(self.request_id, text);
        }
    }
}

wrap_task! {
    // G2/dev probe (CDP): attach a DevTools observer, evaluate the
    // expression via Runtime.evaluate, and stash the JSON result in
    // SharedState under `request_id`. Dev-only caller (env-gated).
    struct EvalJsCdpTask {
        tab_id: u64,
        shared: Arc<Mutex<SharedState>>,
        request_id: u64,
        expression: String,
    }

    impl Task {
        fn execute(&self) {
            let browser =
                BROWSERS.with(|browsers| browsers.borrow().get(&self.tab_id).cloned());
            let Some(browser) = browser else {
                lock_state(&self.shared)
                    .js_eval_results
                    .insert(self.request_id, "{\"error\":\"no-browser\"}".to_owned());
                return;
            };
            let Some(host) = browser.host() else {
                lock_state(&self.shared)
                    .js_eval_results
                    .insert(self.request_id, "{\"error\":\"no-host\"}".to_owned());
                return;
            };
            let mut observer = EvalProbeObserver::new(Arc::clone(&self.shared), self.request_id);
            let _registration = host.add_dev_tools_message_observer(Some(&mut observer));
            let message = format!(
                "{{\"id\":1,\"method\":\"Runtime.evaluate\",\"params\":{{\"expression\":{},\"returnByValue\":true}}}}",
                serde_json::to_string(&self.expression).unwrap_or_else(|_| "\"\"".to_owned())
            );
            let _ = host.send_dev_tools_message(Some(message.as_bytes()));
        }
    }
}

wrap_task! {
    struct PrintTask {
        tab_id: u64,
    }

    impl Task {
        fn execute(&self) {
            let browser =
                BROWSERS.with(|browsers| browsers.borrow().get(&self.tab_id).cloned());
            let Some(browser) = browser else {
                return;
            };
            if let Some(host) = browser.host() {
                host.print();
            }
        }
    }
}

wrap_task! {
    struct ShowDevToolsTask {
        tab_id: u64,
        shared: Arc<Mutex<SharedState>>,
    }

    impl Task {
        fn execute(&self) {
            let browser =
                BROWSERS.with(|browsers| browsers.borrow().get(&self.tab_id).cloned());
            let Some(browser) = browser else {
                lock_state(&self.shared).dev_tools_open = false;
                return;
            };
            if let Some(host) = browser.host() {
                // Default WindowInfo (new top-level OS window, not a
                // child of the shell) in the same ALLOY runtime style
                // as tab browsers; no client/settings/inspect point,
                // so CEF uses its defaults for the DevTools browser.
                let window_info = WindowInfo {
                    runtime_style: RuntimeStyle::ALLOY,
                    ..Default::default()
                };
                host.show_dev_tools(Some(&window_info), None, None, None);
                lock_state(&self.shared).dev_tools_open = host.has_dev_tools() != 0;
            }
        }
    }
}

wrap_task! {
    struct CloseDevToolsTask {
        tab_id: u64,
        shared: Arc<Mutex<SharedState>>,
    }

    impl Task {
        fn execute(&self) {
            let browser =
                BROWSERS.with(|browsers| browsers.borrow().get(&self.tab_id).cloned());
            let Some(browser) = browser else {
                lock_state(&self.shared).dev_tools_open = false;
                return;
            };
            if let Some(host) = browser.host() {
                host.close_dev_tools();
                lock_state(&self.shared).dev_tools_open = host.has_dev_tools() != 0;
            }
        }
    }
}

wrap_task! {
    struct QueryDevToolsTask {
        tab_id: u64,
        shared: Arc<Mutex<SharedState>>,
    }

    impl Task {
        fn execute(&self) {
            // Refresh the cached flag from CEF (covers the user
            // closing the DevTools window directly, which no shell
            // action observes).
            let browser =
                BROWSERS.with(|browsers| browsers.borrow().get(&self.tab_id).cloned());
            let open = browser
                .as_ref()
                .and_then(|browser| browser.host())
                .is_some_and(|host| host.has_dev_tools() != 0);
            lock_state(&self.shared).dev_tools_open = open;
        }
    }
}

wrap_task! {
    struct DownloadActionTask {
        tab_id: u64,
        id: u32,
        action: i32,
    }

    impl Task {
        fn execute(&self) {
            let callback = {
                let active = lock_download_active();
                active.get(&(self.tab_id, self.id)).map(|(_, cb)| cb.clone())
            };
            let Some(callback) = callback else {
                return;
            };
            match self.action {
                0 => callback.cancel(),
                1 => callback.pause(),
                _ => callback.resume(),
            }
        }
    }
}

wrap_task! {
    struct JsDialogAnswerTask {
        request_id: u64,
        tab_id: u64,
        shared: Option<Arc<Mutex<SharedState>>>,
        success: ::std::os::raw::c_int,
        user_input: Option<String>,
        waker: UiWaker,
    }

    impl Task {
        fn execute(&self) {
            // Remove first (lock dropped) so a cont that synchronously
            // re-enters a dialog handler cannot deadlock on the registry.
            // Only the task that actually owned the callback may clear the
            // suspension: a stale answer task (its dialog was reset while
            // it sat in the queue) must not unsuspend a newer dialog that
            // began in the meantime (review C1).
            let removed = lock_js_dialog_callbacks().remove(&self.request_id);
            let owned = removed
                .as_ref()
                .is_some_and(|(owner_tab, _)| *owner_tab == self.tab_id);
            if owned {
                if let Some(shared) = &self.shared {
                    refresh_tab_suspension(self.tab_id, shared);
                }
            }
            if let Some((_, callback)) = removed {
                let input = self.user_input.as_deref().map(CefString::from);
                callback.cont(self.success, input.as_ref());
            }
            if let Some(shared) = &self.shared {
                apply_tab_window(self.tab_id, shared);
            }
            self.waker.engine_wake();
        }
    }
}

wrap_task! {
    struct PermissionAnswerTask {
        request_id: u64,
        tab_id: u64,
        shared: Option<Arc<Mutex<SharedState>>>,
        allowed: bool,
        requested_permissions: u32,
        waker: UiWaker,
    }

    impl Task {
        fn execute(&self) {
            // Remove first (lock dropped) so a cont that synchronously
            // re-enters a handler cannot deadlock (same rule as JS dialogs).
            let removed = lock_permission_callbacks().remove(&self.request_id);
            let owned = removed
                .as_ref()
                .is_some_and(|entry| entry.tab_id == self.tab_id);
            if owned {
                if let Some(shared) = &self.shared {
                    refresh_tab_suspension(self.tab_id, shared);
                }
            }
            if let Some(entry) = removed {
                match entry.callback {
                    PermissionCallback::Media(callback) => {
                        if self.allowed {
                            // getUserMedia-path cont requires the full
                            // requested mask (sys-doc contract) — use the
                            // ENTRY's registered mask, not the caller's.
                            callback.cont(entry.permissions);
                        } else {
                            callback.cancel();
                        }
                    }
                    PermissionCallback::Prompt(callback) => {
                        callback.cont(if self.allowed {
                            PermissionRequestResult::ACCEPT
                        } else {
                            PermissionRequestResult::DENY
                        });
                    }
                }
            }
            if let Some(shared) = &self.shared {
                apply_tab_window(self.tab_id, shared);
            }
            self.waker.engine_wake();
        }
    }
}

wrap_task! {
    struct ContextMenuAnswerTask {
        request_id: u64,
        tab_id: u64,
        shared: Option<Arc<Mutex<SharedState>>>,
        command: Option<i32>,
        waker: UiWaker,
    }

    impl Task {
        fn execute(&self) {
            let removed = lock_context_menu_callbacks().remove(&self.request_id);
            let owned = removed
                .as_ref()
                .is_some_and(|(owner_tab, _)| *owner_tab == self.tab_id);
            if owned {
                if let Some(shared) = &self.shared {
                    refresh_tab_suspension(self.tab_id, shared);
                }
            }
            if let Some((_, callback)) = removed {
                match self.command {
                    Some(command_id) => callback.cont(command_id, EventFlags::default()),
                    None => callback.cancel(),
                }
            }
            if let Some(shared) = &self.shared {
                apply_tab_window(self.tab_id, shared);
            }
            self.waker.engine_wake();
        }
    }
}

/// Shared ephemeral request context for private tabs (R1 #10):
/// no persistent cookies, empty cache path (in-memory). Created
/// lazily on the CEF UI thread (first private browser creation);
/// clones are refcounted wrappers.
static PRIVATE_CONTEXT: OnceLock<Option<RequestContext>> = OnceLock::new();

fn private_request_context() -> Option<RequestContext> {
    PRIVATE_CONTEXT
        .get_or_init(|| {
            let settings = RequestContextSettings {
                persist_session_cookies: 0,
                ..Default::default()
            };
            request_context_create_context(Some(&settings), None)
        })
        .clone()
}

/// Per-Space request contexts (R4d): each non-legacy Space gets its own
/// persistent context under `cef-cache/spaces/<slug>-<hash8>/` (identity
/// is the cache path — CEF has no context name). F1: keyed by stable
/// Space id (`id:<n>`); the slug segment is cosmetic (hash kept only
/// for on-disk continuity of pre-F1 dirs — new dirs use the id form
/// via `space_cache_dir_for_key`). The legacy Space keeps the global
/// context so pre-R4d cookies/storage stay valid. Created lazily on
/// the CEF UI thread; `None` results are cached too (fail closed).
static SPACE_CONTEXTS: OnceLock<Mutex<std::collections::HashMap<String, Option<RequestContext>>>> =
    OnceLock::new();

fn space_cache_dir(space_name: &str) -> std::path::PathBuf {
    // Legacy (pre-F1) name-keyed dir: FNV-1a hash + slug. Kept only so
    // existing on-disk contexts are found after migration; new keys
    // use `space_cache_dir_for_key`.
    let mut hash: u32 = 0x811c_9dc5;
    for byte in space_name.bytes() {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    let slug: String = space_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .take(32)
        .collect();
    cef_cache_dir()
        .join("spaces")
        .join(format!("{slug}-{hash:08x}"))
}

/// F1 id-keyed cache dir for a stable Space isolation key (`id:<n>`).
/// Falls back to the legacy name dir when the key is not in id form.
fn space_cache_dir_for_key(space_key: &str) -> std::path::PathBuf {
    match space_key.strip_prefix("id:") {
        Some(id) if !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) => {
            cef_cache_dir().join("spaces").join(format!("space-{id}"))
        }
        _ => space_cache_dir(space_key),
    }
}

fn space_request_context(space_key: &str) -> Option<RequestContext> {
    let contexts = SPACE_CONTEXTS.get_or_init(|| Mutex::new(std::collections::HashMap::new()));
    let mut guard = match contexts.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    if let Some(cached) = guard.get(space_key) {
        return cached.clone();
    }
    let cache_dir = space_cache_dir_for_key(space_key);
    let _ = std::fs::create_dir_all(&cache_dir);
    let cache_path_string = cache_dir.to_string_lossy().into_owned();
    let settings = RequestContextSettings {
        cache_path: cef::CefString::from(cache_path_string.as_str()),
        persist_session_cookies: 0,
        ..Default::default()
    };
    let created = request_context_create_context(Some(&settings), None);
    guard.insert(space_key.to_owned(), created.clone());
    created
}

fn create_browser(
    tab_id: u64,
    shared: &Arc<Mutex<SharedState>>,
    parent_hwnd: isize,
    url: &str,
    waker: &UiWaker,
) {
    let (is_private, space_key) = {
        let state = lock_state(shared);
        // Load errors must not block (re)creation of a not-yet-created
        // browser; creation failures live in create_error instead.
        if state.closed || state.created || state.hwnd.is_some() {
            return;
        }
        (state.private, state.space_key.clone())
    };

    let runtime = RuntimeStyle::ALLOY;
    let window_info = WindowInfo {
        runtime_style: runtime,
        ..Default::default()
    };
    let parent = cef::sys::HWND(parent_hwnd as *mut cef::sys::HWND__);
    let placeholder = Rect {
        x: 0,
        y: 0,
        width: 1,
        height: 1,
    };
    let mut window_info = window_info.set_as_child(parent, &placeholder);
    // Keep the child hidden until `apply_tab_window` has its real bounds.
    window_info.style &= !windows_sys::Win32::UI::WindowsAndMessaging::WS_VISIBLE;

    let mut client = CefClient::new(
        tab_id,
        Arc::clone(shared),
        waker.clone(),
        url.to_owned(),
        parent_hwnd,
        false,
    );
    let url_string = CefString::from(url);
    let browser_settings = BrowserSettings::default();
    // F1/R4d context choice: private overrides everything (ephemeral);
    // a non-legacy Space gets its persistent per-Space context keyed by
    // stable Space id; the legacy Space (id 0 sentinel / unknown) uses
    // the global context (None). Both non-global paths fail closed.
    let space_context_name = if is_private {
        None
    } else {
        space_key
            .as_deref()
            .filter(|key| !key.is_empty() && *key != "id:0")
    };
    let mut private_context = if is_private {
        match private_request_context() {
            Some(context) => Some(context),
            None => {
                // Fail closed: never fall back to the persistent global
                // context for a private tab.
                let mut state = lock_state(shared);
                if !state.created {
                    state.create_error = Some("private browsing context unavailable".to_owned());
                    state.create_posted = false;
                }
                drop(state);
                waker.engine_wake();
                return;
            }
        }
    } else if let Some(space_name) = space_context_name {
        match space_request_context(space_name) {
            Some(context) => Some(context),
            None => {
                let mut state = lock_state(shared);
                if !state.created {
                    state.create_error = Some("space browsing context unavailable".to_owned());
                    state.create_posted = false;
                }
                drop(state);
                waker.engine_wake();
                return;
            }
        }
    } else {
        None
    };
    let result = browser_host_create_browser(
        Some(&window_info),
        Some(&mut client),
        Some(&url_string),
        Some(&browser_settings),
        None,
        private_context.as_mut(),
    );
    if result == 0 {
        let mut state = lock_state(shared);
        // Defensive: if a callback ever raced ahead of this return and a
        // browser was created, do not stamp a creation error over it.
        if state.created {
            return;
        }
        state.create_error = Some("CEF could not create the browser view".to_owned());
        // No browser will ever arrive to clear the in-flight marker;
        // reset it (the create_error gate still prevents an automatic
        // retry loop until a user action clears the error).
        state.create_posted = false;
        drop(state);
        waker.engine_wake();
    }
}

fn apply_needed(state: &SharedState) -> bool {
    let Some(bounds) = state.bounds else {
        return false;
    };
    if state.applied_bounds != Some(bounds)
        || state.applied_visible != Some(state.visible)
        || state.applied_focus != Some(state.want_focus)
        || (!state.want_focus && state.page_focus)
    {
        return true;
    }
    // R4b: CEF re-hides a secondary split pane's child window shortly
    // after creation (its internal hidden state starts true because
    // WindowInfo is created without WS_VISIBLE), even though our
    // apply already showed it — applied_visible reads true while
    // IsWindowVisible is false, leaving a black pane. Re-applying
    // re-shows it; a manual ShowWindow sticks, so this converges.
    state.visible
        && state.hwnd.is_some_and(|hwnd| {
            hwnd != 0
                    // SAFETY: `hwnd` is this tab's live CEF child handle
                    // (stored at creation, cleared on close); visibility
                    // queries only read window metadata.
                    && unsafe { IsWindowVisible(hwnd as *mut core::ffi::c_void) } == 0
        })
}

fn post_apply_task(tab_id: u64, shared: &Arc<Mutex<SharedState>>) {
    let mut task = ApplyWindowTask::new(tab_id, Arc::clone(shared));
    let _ = post_task(ThreadId::UI, Some(&mut task));
}

/// Apply the tab's desired bounds, visibility and focus on CEF's UI thread.
fn apply_tab_window(tab_id: u64, shared: &Arc<Mutex<SharedState>>) {
    if currently_on(ThreadId::UI) == 0 {
        post_apply_task(tab_id, shared);
        return;
    }
    let (bounds, visible, want_focus, applied_bounds, applied_visible, applied_focus) = {
        let state = lock_state(shared);
        if state.closed || !state.created {
            return;
        }
        let Some(bounds) = state.bounds else {
            return;
        };
        (
            bounds,
            state.visible,
            state.want_focus,
            state.applied_bounds,
            state.applied_visible,
            state.applied_focus,
        )
    };
    let browser = BROWSERS.with(|browsers| browsers.borrow().get(&tab_id).cloned());
    let Some(browser) = browser else {
        return;
    };
    let Some(host) = browser.host() else {
        return;
    };
    let hwnd = host.window_handle().0 as isize;
    if hwnd == 0 {
        return;
    }
    let (x, y, width, height) = bounds;
    let mut moved = false;
    if applied_bounds != Some(bounds) {
        // SAFETY: `hwnd` is this live CEF child window's handle. `SetWindowPos`
        // repositions/resizes only that child inside its parent; the flags
        // keep z-order and activation unchanged.
        unsafe {
            SetWindowPos(
                hwnd as *mut core::ffi::c_void,
                std::ptr::null_mut(),
                x,
                y,
                width,
                height,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            );
        }
        let mut state = lock_state(shared);
        state.applied_bounds = Some(bounds);
        moved = true;
    }
    // R4b: also re-show when CEF hid the child behind our back
    // (applied_visible already reads desired, but the OS window is
    // hidden) — see `apply_needed`.
    // SAFETY: `hwnd` is the live CEF child handle obtained above.
    let os_hidden = visible && unsafe { IsWindowVisible(hwnd as *mut core::ffi::c_void) } == 0;
    if applied_visible != Some(visible) || os_hidden {
        // SAFETY: `hwnd` is the live CEF child window handle obtained above.
        // `SW_SHOWNOACTIVATE` displays it without taking focus from egui.
        unsafe {
            ShowWindow(
                hwnd as *mut core::ffi::c_void,
                if visible { SW_SHOWNOACTIVATE } else { SW_HIDE },
            );
        }
        let mut state = lock_state(shared);
        state.applied_visible = Some(visible);
    }
    if visible && moved {
        host.was_resized();
        host.notify_screen_info_changed();
    }
    let want_focus_now = want_focus;
    if !want_focus_now {
        let (need_blur, applied_already) = {
            let state = lock_state(shared);
            (state.page_focus, state.applied_focus)
        };
        if need_blur || applied_already == Some(true) {
            // R4b: don't blur a *visible* secondary split pane through
            // CEF — together with the re-show guard in `apply_needed`
            // this keeps secondary panes painted (a CEF blur after our
            // ShowWindow can re-hide the child). OS keyboard routing
            // still follows the window with real OS focus (the focused
            // pane), so skipping the CEF blur here is safe; the
            // bookkeeping below still runs.
            if !visible {
                host.set_focus(0);
            }
            let mut state = lock_state(shared);
            state.applied_focus = Some(false);
            state.page_focus = false;
            state.programmatic_focus = false;
        } else if applied_already != Some(false) {
            let mut state = lock_state(shared);
            state.applied_focus = Some(false);
        }
    } else {
        let already_page_focus = lock_state(shared).page_focus;
        if !already_page_focus {
            let mut state = lock_state(shared);
            state.programmatic_focus = true;
            drop(state);
            host.set_focus(1);
        }
        let mut state = lock_state(shared);
        state.applied_focus = Some(true);
    }
    let _ = applied_focus;
}

/// Return OS keyboard focus from a CEF/WebView2 child to the parent window
/// (and therefore the egui chrome). Called on the winit thread.
fn focus_parent_window(parent_hwnd: isize) {
    if parent_hwnd == 0 {
        return;
    }
    // SAFETY: the parent HWND belongs to this winit window on the calling
    // thread; `SetFocus` only changes keyboard focus within this thread's
    // message queue.
    unsafe {
        SetFocus(parent_hwnd as *mut core::ffi::c_void);
    }
}

/// One split pane handed to reconcile: (tab id, physical rect, focused).
pub type PaneSpec = (u64, (i32, i32, i32, i32), bool);

/// The CEF windowed backend.
pub struct CefEngine {
    window: Rc<Window>,
    parent_hwnd: isize,
    waker: UiWaker,
    tabs: HashMap<u64, CefTab>,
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
    /// The focused pane is painted through `paint_active_content`;
    /// absent entries mean "use the full content rect" (no split).
    pane_bounds: HashMap<u64, (i32, i32, i32, i32)>,
    focus: FocusState,
    window_title: String,
    last_focus_epoch: u64,
    shutting_down: bool,
    /// Engine-owned state (F16): created with the engine; the CEF
    /// callback registries still held as file-scope globals will
    /// move here once handlers can reach it (see cef_state docs).
    #[allow(dead_code)]
    state: super::cef_state::CefState,
}

impl CefEngine {
    pub fn new(window: Rc<Window>, waker: UiWaker) -> Result<Self, String> {
        ensure_initialized()?;
        let handle = window
            .window_handle()
            .map_err(|error| format!("window handle unavailable: {error}"))?;
        let RawWindowHandle::Win32(win32) = handle.as_raw() else {
            return Err("CEF requires a Win32 window".to_owned());
        };
        let parent_hwnd = win32.hwnd.get();
        Ok(Self {
            window,
            parent_hwnd,
            waker,
            tabs: HashMap::new(),
            pending_private: Vec::new(),
            pending_space_keys: Vec::new(),
            pending_expected_urls: Vec::new(),
            active_tab: None,
            pane_bounds: HashMap::new(),
            focus: FocusState::new(),
            window_title: "Tessera".to_owned(),
            last_focus_epoch: 0,
            shutting_down: false,
            state: super::cef_state::CefState::default(),
        })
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
        for (tab_id, space_name) in keys {
            if let Some(tab) = self.tabs.get(tab_id) {
                let mut state = lock_state(&tab.shared);
                if state.space_key.as_deref() != Some(space_name.as_str()) {
                    state.space_key = Some(space_name.clone());
                }
            } else if self.pending_space_keys.iter().all(|(id, _)| id != tab_id) {
                self.pending_space_keys.push((*tab_id, space_name.clone()));
            }
        }
        // Drop pending entries for tabs no longer known to the shell.
        self.pending_space_keys
            .retain(|(id, _)| keys.iter().any(|(known, _)| known == id));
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

    /// OS window drag for the parent window through winit itself
    /// (posted `WM_NCLBUTTONDOWN/HTCAPTION` with winit's dragging
    /// guard). Must be called on the creating (winit) thread — the
    /// titlebar runs there.
    pub fn drag_parent_window(&self) -> Result<(), String> {
        self.window
            .drag_window()
            .map_err(|err| format!("window drag failed: {err}"))
    }

    pub fn display_version(&self) -> String {
        CEF_DISPLAY_VERSION.to_owned()
    }

    pub fn web_rendering_available(&self) -> bool {
        true
    }

    pub fn spin(&mut self) {}

    pub fn on_engine_wake(&mut self) {
        self.window.request_redraw();
    }

    pub fn shutdown(&mut self) {
        if self.shutting_down {
            return;
        }
        self.shutting_down = true;
        ENGINE_SHUTTING_DOWN.store(true, Ordering::Release);
        self.active_tab = None;
        let tabs = std::mem::take(&mut self.tabs);
        let do_close_base = DO_CLOSE_COUNT.load(Ordering::Acquire);
        let expected_do_close = do_close_base + tabs.len();
        for (id, tab) in tabs {
            {
                let mut state = lock_state(&tab.shared);
                state.closed = true;
            }
            let mut task = CloseTabTask::new(id);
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
        while DO_CLOSE_COUNT.load(Ordering::Acquire) < expected_do_close
            && OPEN_BROWSERS.load(Ordering::Acquire) > 0
            && Instant::now() < do_close_deadline
        {
            std::thread::sleep(Duration::from_millis(10));
        }
        if self.parent_hwnd != 0 {
            // SAFETY: `parent_hwnd` is this app's winit top-level window,
            // created on the calling thread; shutdown runs on that same
            // thread during Runtime drop, before the window object drops.
            unsafe {
                let _ = DestroyWindow(self.parent_hwnd as *mut core::ffi::c_void);
            }
        }
        let deadline = Instant::now() + Duration::from_millis(5_000);
        while OPEN_BROWSERS.load(Ordering::Acquire) > 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        let open = OPEN_BROWSERS.load(Ordering::Acquire);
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
                if let Some(shared) = take_popup_shared(*id) {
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
            let states = lock_popup_shared_states();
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
            let mut states = lock_popup_shared_states();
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
            let epoch = active_id
                .and_then(|id| self.tabs.get(&id))
                .map(|tab| lock_state(&tab.shared).focus_epoch)
                .unwrap_or(0);
            self.last_focus_epoch = epoch;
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
                        let shared = take_popup_shared(tab_id).unwrap_or_else(|| {
                            Arc::new(Mutex::new(SharedState {
                                expected_url: Some(parsed.to_string()),
                                last_session_url: Some(parsed.to_string()),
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
                self.pane_bounds.insert(focused, *bounds);
            }
        }
        for (pane_id, pane_bounds, _focused) in panes {
            if Some(*pane_id) == active_id {
                continue;
            }
            if !self.tabs.contains_key(pane_id) {
                let shared = take_popup_shared(*pane_id)
                    .unwrap_or_else(|| Arc::new(Mutex::new(SharedState::default())));
                if let Some(index) = self
                    .pending_expected_urls
                    .iter()
                    .position(|(id, _)| id == pane_id)
                {
                    let (_, expected) = self.pending_expected_urls.remove(index);
                    lock_state(&shared).expected_url = Some(expected);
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
        // split panes, and not while a custom JS dialog is open (the
        // child HWND would cover the shell's dialog).
        for (id, tab) in &self.tabs {
            let mut state = lock_state(&tab.shared);
            let in_panes = panes.iter().any(|(pane_id, _, _)| pane_id == id);
            let desired_visible = is_web
                && (Some(*id) == active_id || in_panes)
                && !state.modal.is_active()
                && !state.error_suspended;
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
            self.window.request_redraw();
        }
        changed
    }

    pub fn take_download_records(&mut self) -> Vec<crate::core::storage::DownloadRecord> {
        take_download_records()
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
        );
        if post_task(ThreadId::UI, Some(&mut task)) == 0 {
            // Could not queue the continuation (engine closing): leave the
            // registration in place. Removing it here would drop a CEF
            // callback wrapper on the winit thread, and at shutdown the
            // renderer goes away with the process anyway.
        }
        self.window.request_redraw();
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
        );
        if post_task(ThreadId::UI, Some(&mut task)) == 0 {
            // Engine closing: leave the registration (see answer_js_dialog).
        }
        self.window.request_redraw();
    }

    /// Answer a custom context menu from the shell (see Engine facade).
    /// The continuation runs on CEF's UI thread via a posted task.
    pub fn answer_context_menu(&mut self, request_id: u64, tab_id: u64, command: Option<i32>) {
        let shared = self.tabs.get(&tab_id).map(|tab| Arc::clone(&tab.shared));
        let mut task =
            ContextMenuAnswerTask::new(request_id, tab_id, shared, command, self.waker.clone());
        if post_task(ThreadId::UI, Some(&mut task)) == 0 {
            // Engine closing: leave the registration (see answer_js_dialog).
        }
        self.window.request_redraw();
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
            self.window.request_redraw();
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
        let mut task = CloseTabTask::new(tab_id);
        let _ = post_task(ThreadId::UI, Some(&mut task));
    }

    /// Whether the engine currently has a live browser for this tab.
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
    pub fn clear_site_data(&mut self, origin: &str) -> bool {
        let mut task = ClearSiteDataTask::new(origin.to_owned());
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

    pub fn paint_active_content(&mut self, ui: &mut Ui, content_rect: EguiRect) {
        let painter = ui.painter().clone();
        painter.rect_filled(content_rect, CornerRadius::ZERO, Color32::BLACK);
        let ppp = ui.ctx().pixels_per_point();
        let viewport = ViewportGeometry::from_points(
            content_rect.min.x,
            content_rect.min.y,
            content_rect.width(),
            content_rect.height(),
            ppp,
        );
        let Some(viewport) = viewport else {
            return;
        };
        let Some(tab_id) = self.active_tab else {
            painter.text(
                content_rect.center(),
                Align2::CENTER_CENTER,
                "No page",
                FontId::proportional(20.0),
                Color32::from_rgb(140, 140, 140),
            );
            return;
        };
        let Some(shared) = self.tabs.get(&tab_id).map(|tab| Arc::clone(&tab.shared)) else {
            painter.text(
                content_rect.center(),
                Align2::CENTER_CENTER,
                "Could not open this address",
                FontId::proportional(18.0),
                Color32::from_rgb(140, 140, 140),
            );
            return;
        };

        // R4b: when splitting, the focused pane occupies only its
        // sub-rect (recorded by reconcile); paint the error/loading
        // text inside that sub-rect and size the child to it. The
        // pixels-per-point conversion above already produced physical
        // pixels for the full rect; pane bounds are physical too.
        let pane_rect = self
            .pane_bounds
            .get(&tab_id)
            .and_then(|(x, y, w, h)| {
                if *w > 0 && *h > 0 {
                    Some(EguiRect::from_min_size(
                        egui::Pos2::new(*x as f32 / ppp.max(0.01), *y as f32 / ppp.max(0.01)),
                        egui::Vec2::new(*w as f32 / ppp.max(0.01), *h as f32 / ppp.max(0.01)),
                    ))
                } else {
                    None
                }
            })
            .unwrap_or(content_rect);
        let bounds = self.pane_bounds.get(&tab_id).copied().unwrap_or((
            viewport.left_px.round() as i32,
            viewport.top_px.round() as i32,
            viewport.width_px as i32,
            viewport.height_px as i32,
        ));
        {
            let mut state = lock_state(&shared);
            state.bounds = Some(bounds);
        }
        self.request_ready_applies();

        let (created, error, create_error) = {
            let state = lock_state(&shared);
            (
                state.created,
                state.error.clone(),
                state.create_error.clone(),
            )
        };
        if let Some(reason) = create_error {
            painter.text(
                pane_rect.center(),
                Align2::CENTER_CENTER,
                format!("Could not create page: {reason}"),
                FontId::proportional(18.0),
                Color32::from_rgb(170, 170, 170),
            );
        } else if let Some(reason) = error {
            painter.text(
                pane_rect.center(),
                Align2::CENTER_CENTER,
                format!("Could not load page: {reason}"),
                FontId::proportional(18.0),
                Color32::from_rgb(170, 170, 170),
            );
        } else if !created {
            painter.text(
                pane_rect.center(),
                Align2::CENTER_CENTER,
                "Starting CEF...",
                FontId::proportional(18.0),
                Color32::from_rgb(140, 140, 140),
            );
        }
    }

    pub fn on_address_submitted(&mut self) {
        let mut focus = self.focus;
        focus.on_address_submitted();
        if self.focus != focus {
            self.focus = focus;
            self.apply_page_focus();
            self.window.request_redraw();
        }
    }

    /// Move OS keyboard focus to the winit parent window. Called on the
    /// winit thread when a custom JS dialog opens: the CEF child still
    /// holds focus while it is being hidden for the dialog, and keystrokes
    /// (prompt typing, Enter/Esc) must reach egui, not the hidden child.
    pub fn focus_shell(&self) {
        focus_parent_window(self.parent_hwnd);
    }

    /// Explicitly hand keyboard ownership back to the page after a shell
    /// dialog (prompt) that took egui focus is dismissed.
    pub fn restore_page_focus(&mut self) {
        let mut focus = self.focus;
        focus.on_dialog_dismissed();
        if self.focus != focus {
            self.focus = focus;
            self.apply_page_focus();
        }
    }

    pub fn sync_focus_from_egui(&mut self, ctx: &egui::Context) {
        if self.handle_focus_epoch(ctx) {
            self.window.request_redraw();
        }
        let has_egui_focus = ctx.memory(|memory| memory.focused()).is_some();
        if self.focus.egui_has_focus() != has_egui_focus {
            let was_page = self.focus.page_has_keyboard();
            let mut focus = self.focus;
            focus.on_egui_focus(has_egui_focus);
            self.focus = focus;
            if was_page && !self.focus.page_has_keyboard() {
                focus_parent_window(self.parent_hwnd);
            }
            self.apply_page_focus();
            self.window.request_redraw();
        }
    }

    pub fn handle_window_event(&mut self, event: &WindowEvent, egui: &mut EguiGlow) -> bool {
        if let WindowEvent::Focused(focused) = event {
            // Winit reports the parent window as unfocused when OS keyboard
            // focus moves to the CEF child HWND. The app window is still the
            // foreground window in that case, so treat it as focused; only a
            // real foreground change (for example Alt+Tab) clears focus.
            // SAFETY: `GetForegroundWindow` takes no pointers and returns the
            // current foreground top-level HWND or null.
            let parent_is_foreground =
                unsafe { GetForegroundWindow() == self.parent_hwnd as *mut core::ffi::c_void };
            let effective = *focused || parent_is_foreground;
            let mut focus = self.focus;
            focus.on_window_focus(effective);
            if focus != self.focus {
                self.focus = focus;
                self.apply_page_focus();
                self.window.request_redraw();
            }
        }
        let response = egui.on_window_event(&self.window, event);
        if response.repaint {
            self.window.request_redraw();
        }
        false
    }

    pub fn sync_ime(&mut self, _egui_allow_ime: bool) {}

    pub fn update_cursor(&mut self, _egui_cursor: egui::CursorIcon) {}

    pub fn set_window_title(&mut self, title: &str) {
        if self.window_title != title {
            self.window_title.clear();
            self.window_title.push_str(title);
            self.window.set_title(title);
        }
    }

    fn handle_focus_epoch(&mut self, ctx: &egui::Context) -> bool {
        let Some(active_id) = self.active_tab else {
            return false;
        };
        let Some(tab) = self.tabs.get(&active_id) else {
            return false;
        };
        let epoch = lock_state(&tab.shared).focus_epoch;
        if epoch == self.last_focus_epoch {
            return false;
        }
        self.last_focus_epoch = epoch;
        let mut focus = self.focus;
        focus.on_page_click();
        self.focus = focus;
        ctx.memory_mut(|memory| {
            memory.stop_text_input();
            memory.surrender_focus(crate::ui::omnibox_id());
        });
        self.apply_page_focus();
        true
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
            let mut task = CloseTabTask::new(id);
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
        basetime_ymd, before_browse_probe_line, cert_error_message, cert_host_denied,
        classify_load_error, devtools_gate, download_extension_risky, download_policy,
        download_scheme_allowed, finalize_download_file, host_of_url, open_urlfrom_tab_action,
        remember_cert_denied, remove_zero_byte_reserved, reserve_download_temp,
        sanitize_download_name, should_create_browser, should_navigate_to_session,
        temp_download_name, unique_download_path, url_scheme, DownloadPolicy, LoadFailure,
        ModalKind, ModalOwner, OpenUrlAction, FINGERPRINT_REDUCTION_SCRIPT,
    };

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
        assert!(!cert_host_denied("f8-denied-test.invalid"));
        remember_cert_denied("F8-Denied-Test.INVALID");
        assert!(cert_host_denied("f8-denied-test.invalid"));
        assert!(cert_host_denied("F8-DENIED-TEST.INVALID"));
        assert!(!cert_host_denied("other-test.invalid"));
        remember_cert_denied("");
        assert!(!cert_host_denied(""));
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
    fn adblock_request_type_maps_cef_resource_types() {
        assert_eq!(super::adblock_request_type(0), "document");
        assert_eq!(super::adblock_request_type(1), "subdocument");
        assert_eq!(super::adblock_request_type(2), "stylesheet");
        assert_eq!(super::adblock_request_type(3), "script");
        assert_eq!(super::adblock_request_type(4), "image");
        assert_eq!(super::adblock_request_type(5), "font");
        assert_eq!(super::adblock_request_type(8), "media");
        assert_eq!(super::adblock_request_type(12), "image");
        assert_eq!(super::adblock_request_type(13), "xmlhttprequest");
        assert_eq!(super::adblock_request_type(14), "ping");
        assert_eq!(super::adblock_request_type(16), "csp_report");
        assert_eq!(super::adblock_request_type(99), "other");
        assert_eq!(super::adblock_request_type(-1), "other");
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
}
