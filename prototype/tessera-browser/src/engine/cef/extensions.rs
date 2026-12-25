//! CEF glue for the WebExtension host (Task 5): resource-type mapping,
//! scheme gating, the `BrowserOps` seam, prompt answering, the
//! `tessera-extension://` factory, DNR decisions, and first-run
//! bundled-extension install. The runtime itself lives in the
//! `tessera-extensions` crate (Ren port, MPL-2.0).
//!
//! Threading (tessera-cef-integration invariant 2): every entry point
//! here runs on CEF's UI thread. The host mutex is held only for the
//! duration of one host call, never across a CEF call that could
//! re-enter a handler.

use std::sync::{Arc, Mutex};

use cef::rc::Rc;
use cef::{
    browser_host_create_browser, post_task, wrap_resource_handler, wrap_scheme_handler_factory,
    wrap_task, Browser, BrowserSettings, Callback, CefString, Frame, ImplBrowser, ImplFrame,
    ImplRequest, ImplResourceHandler, ImplResponse, ImplSchemeHandlerFactory, ImplTask, Rect,
    Request, ResourceHandler, ResourceReadCallback, Response, RuntimeStyle, SchemeHandlerFactory,
    Task, ThreadId, WindowInfo, WrapResourceHandler, WrapSchemeHandlerFactory, WrapTask,
};
use tessera_extensions::core::dnr::{Outcome, RedirectTarget, ResourceType};
use tessera_extensions::host::{BrowserOps, ExtKey, TabInfo, TabUpdate, ViewId};

use super::handlers::CefClient;
use super::{userfree_to_string, SharedState, UiWaker};
use crate::engine::cef_state::CefState;

type HostHandle = Arc<Mutex<tessera_extensions::host::Host>>;

/// Lazily construct the extension host (once per process) and run
/// `startup` for persistent backgrounds. Called on the CEF UI thread
/// from `on_context_initialized` (see `handlers.rs`).
pub(super) fn ensure_host_started(state: &Arc<CefState>, ops: &mut CefOps) {
    let handle = ensure_host(state);
    let mut guard = crate::engine::cef_state::lock(&handle);
    guard.startup(ops);
}

/// Get (constructing on first use) the shared host handle.
/// DNR matches recorded this session (Task 7/8 shell seam). Shares
/// the built-in block counter's spirit: incremented only on an actual
/// DNR block decision in `evaluate_dnr`.
pub(super) static DNR_BLOCKED_COUNT: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

pub(crate) fn dnr_blocked_count() -> u64 {
    DNR_BLOCKED_COUNT.load(std::sync::atomic::Ordering::Acquire)
}

/// Installed-extension summaries for the shell (Task 8 panel).
pub(crate) fn extension_summaries(
    state: &Arc<CefState>,
) -> Vec<tessera_extensions::host::ExtSummary> {
    let handle = ensure_host(state);
    let guard = crate::engine::cef_state::lock(&handle);
    guard.extensions()
}

/// Whether any bundled/extension background is running (honest status
/// for the Engine page; Task 8 copy).
pub(crate) fn extensions_installed(state: &Arc<CefState>) -> bool {
    let handle = ensure_host(state);
    let guard = crate::engine::cef_state::lock(&handle);
    !guard.extensions().is_empty()
}

pub(super) fn ensure_host(state: &Arc<CefState>) -> HostHandle {
    let mut slot = crate::engine::cef_state::lock(&state.extensions);
    if let Some(handle) = slot.as_ref() {
        return Arc::clone(handle);
    }
    let root = crate::platform::extensions_dir()
        .unwrap_or_else(|_| std::env::temp_dir().join("tessera-extensions"));
    let storage = crate::platform::extension_storage_dir()
        .unwrap_or_else(|_| std::env::temp_dir().join("tessera-extension-storage"));
    let _ = std::fs::create_dir_all(&root);
    let _ = std::fs::create_dir_all(&storage);
    let host =
        tessera_extensions::host::Host::new(root, storage, "en_US", env!("CARGO_PKG_VERSION"));
    let resources = host.resources();
    {
        let mut res_slot = crate::engine::cef_state::lock(&state.extension_resources);
        if res_slot.is_none() {
            *res_slot = Some(resources);
        }
    }
    let handle = Arc::new(Mutex::new(host));
    *slot = Some(Arc::clone(&handle));
    handle
}

/// The shared `tessera-extension://` resources, if the host exists.
pub(super) fn extension_resources(
    state: &Arc<CefState>,
) -> Option<Arc<tessera_extensions::host::Resources>> {
    crate::engine::cef_state::lock(&state.extension_resources).clone()
}

/// Run `f` with the host locked. Used by Task 6+ engine seams
/// (install/enable/popup) that need host + ops together.
#[allow(dead_code)]
pub(super) fn with_host<R>(
    state: &Arc<CefState>,
    ops: &mut CefOps,
    f: impl FnOnce(&mut tessera_extensions::host::Host, &mut CefOps) -> R,
) -> R {
    let handle = ensure_host(state);
    let mut guard = crate::engine::cef_state::lock(&handle);
    f(&mut guard, ops)
}

/// Injection timing bucket for a content-script bundle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RunBucket {
    Start,
    End,
    Idle,
}

/// Classify a frame document URL for bundle filtering. Extension pages
/// and internal pages never receive content scripts.
pub(super) fn frame_injectable(url: &str) -> bool {
    url.starts_with("http://") || url.starts_with("https://") || url.starts_with("file://")
}

/// Whether a bundle mentioning the given run-at phase should inject
/// into a frame at the given lifecycle point. Pure â€” unit-tested.
pub(super) fn run_at_matches(bucket: RunBucket, bundle_run_at: &str) -> bool {
    match bucket {
        RunBucket::Start => bundle_run_at == "document_start",
        RunBucket::End => bundle_run_at == "document_end" || bundle_run_at == "document_idle",
        RunBucket::Idle => bundle_run_at == "document_idle",
    }
}

/// CEF-side `BrowserOps`. Holds only data needed to reach browsers:
/// engine state, the shell waker, the host window handle, and the
/// extension-tab id map (`Tab(i64)` ids are our tab ids as `i64`).
pub(crate) struct CefOps {
    pub state: Arc<CefState>,
    pub waker: UiWaker,
    pub parent_hwnd: isize,
}

impl CefOps {
    pub(super) fn new(state: Arc<CefState>, waker: UiWaker, parent_hwnd: isize) -> Self {
        Self {
            state,
            waker,
            parent_hwnd,
        }
    }

    fn tab_infos(&self) -> Vec<TabInfo> {
        Vec::new()
    }
}

impl BrowserOps for CefOps {
    fn tabs(&self) -> Vec<TabInfo> {
        self.tab_infos()
    }

    fn create_tab(&mut self, _url: &str, _active: bool, _pinned: bool) -> Result<TabInfo, String> {
        Err("extension tab creation is deferred to the popup slice".to_owned())
    }

    fn update_tab(&mut self, _tab_id: i64, _update: &TabUpdate) -> Result<TabInfo, String> {
        Err("extension tab update is deferred to the popup slice".to_owned())
    }

    fn remove_tab(&mut self, _tab_id: i64) -> Result<(), String> {
        Err("extension tab removal is deferred to the popup slice".to_owned())
    }

    fn reload_tab(&mut self, _tab_id: i64, _bypass_cache: bool) -> Result<(), String> {
        Ok(())
    }

    fn duplicate_tab(&mut self, _tab_id: i64) -> Result<TabInfo, String> {
        Err("extension tab duplication is deferred to the popup slice".to_owned())
    }

    fn evaluate(&mut self, view: ViewId, script: String, reply: Option<u64>) {
        // Fire-and-forget main-frame JS. The bridge relays results
        // itself (`__reply` prompt calls → `handle_prompt`), so the
        // host's `script_result` path is only for dev-probe parity;
        // `reply` ids arriving here are answered by the shim's own
        // reply call (async) or not at all (fire-and-forget paths).
        let tab_id = match view {
            ViewId::Tab(id) => match u64::try_from(id) {
                Ok(tab_id) => tab_id,
                Err(_) => return,
            },
            ViewId::Background(key) | ViewId::Popup(key) => background_tab_id(key),
        };
        if reply.is_some() {
            // Recorded for parity with Ren's scripting completion;
            // the completion value returns through the shim reply
            // channel (see bridge `execute_script_code`).
            let _ = reply;
        }
        let mut task = ExtEvalTask::new(tab_id, script);
        let _ = post_task(ThreadId::UI, Some(&mut task));
    }

    fn start_background(&mut self, ext: ExtKey, url: &str) {
        let mut task = CreateBackgroundTask::new(
            Arc::clone(&self.state),
            self.waker.clone(),
            self.parent_hwnd,
            url.to_owned(),
            ext,
        );
        let _ = post_task(ThreadId::UI, Some(&mut task));
    }

    fn stop_background(&mut self, _ext: ExtKey) {}

    fn open_popup(&mut self, ext: ExtKey, url: &str) {
        self.state
            .ext_popup_tab_id
            .store(popup_tab_id(ext), std::sync::atomic::Ordering::Release);
        let mut task = CreatePopupTask::new(
            Arc::clone(&self.state),
            self.waker.clone(),
            self.parent_hwnd,
            url.to_owned(),
            ext,
        );
        let _ = post_task(ThreadId::UI, Some(&mut task));
    }

    fn close_popup(&mut self, _ext: ExtKey) {
        close_extension_popup(&self.state);
    }

    fn notify(&mut self, _title: &str, _message: &str) {}

    fn ui_changed(&mut self) {
        self.waker.engine_wake();
    }

    fn content_scripts_changed(&mut self, _ext: ExtKey) {}
}

wrap_task! {
    pub(super) struct CreateBackgroundTask {
        state: Arc<CefState>,
        waker: UiWaker,
        parent_hwnd: isize,
        url: String,
        ext: ExtKey,
    }

    impl Task {
        fn execute(&self) {
            create_background_browser(
                &self.state,
                &self.waker,
                self.parent_hwnd,
                &self.url,
                self.ext,
            );
        }
    }
}

wrap_task! {
    pub(super) struct ExtEvalTask {
        tab_id: u64,
        script: String,
    }

    impl Task {
        fn execute(&self) {
            let browser = super::BROWSERS.with(|browsers| {
                browsers.borrow().get(&self.tab_id).cloned()
            });
            let Some(browser) = browser else {
                return;
            };
            let Some(frame) = browser.main_frame() else {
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

/// Deterministic synthetic tab id for an extension's background
/// browser: top-down from `u64::MAX` by extension key so session ids
/// (from 1) and the welcome (0) can never collide.
fn background_tab_id(key: ExtKey) -> u64 {
    u64::MAX - (key.0 as u64) - 1
}

/// Synthetic tab id for an extension popup browser: second band
/// below the background band (`u64::MAX/2 - key`) so popups never
/// collide with backgrounds or session tabs.
fn popup_tab_id(key: ExtKey) -> u64 {
    (u64::MAX / 2) - (key.0 as u64) - 1
}

/// Popup anchor rect in physical pixels (Task 7 v1: fixed under the
/// sidebar shield area; shell-measured anchoring refines later).
/// Kept in one place so the shell/engine agree on the size.
pub(super) const EXT_POPUP_RECT: (i32, i32, i32, i32) = (280, 60, 340, 480);

/// Create a hidden (bounds 1x1, never shown) CEF browser for an
/// extension background page.
fn create_background_browser(
    state: &Arc<CefState>,
    waker: &UiWaker,
    parent_hwnd: isize,
    url: &str,
    ext: ExtKey,
) {
    let tab_id = background_tab_id(ext);
    let shared = Arc::new(Mutex::new(SharedState {
        bounds: Some((0, 0, 1, 1)),
        visible: false,
        create_posted: true,
        ..SharedState::default()
    }));
    create_hidden_browser(state, waker, parent_hwnd, url, tab_id, &shared);
}

/// Create a CEF browser for an extension popup at `EXT_POPUP_RECT`,
/// shown on creation. The popup's `SharedState` is published into
/// `CefState` so show/hide can find it without the engine tab table.
fn create_popup_browser(
    state: &Arc<CefState>,
    waker: &UiWaker,
    parent_hwnd: isize,
    url: &str,
    ext: ExtKey,
) {
    let tab_id = popup_tab_id(ext);
    let shared = Arc::new(Mutex::new(SharedState {
        bounds: Some(EXT_POPUP_RECT),
        visible: true,
        create_posted: true,
        ..SharedState::default()
    }));
    {
        let mut slot = crate::engine::cef_state::lock(&state.ext_popup_shared);
        *slot = Some(Arc::clone(&shared));
    }
    create_hidden_browser(state, waker, parent_hwnd, url, tab_id, &shared);
    // Show once created (apply paints at EXT_POPUP_RECT).
    super::creation::apply_tab_window(tab_id, &shared);
}

fn create_hidden_browser(
    state: &Arc<CefState>,
    waker: &UiWaker,
    parent_hwnd: isize,
    url: &str,
    tab_id: u64,
    shared: &Arc<Mutex<SharedState>>,
) {
    let (runtime, window_info) = {
        let window_info = WindowInfo {
            runtime_style: RuntimeStyle::ALLOY,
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
        window_info.style &= !windows_sys::Win32::UI::WindowsAndMessaging::WS_VISIBLE;
        (RuntimeStyle::ALLOY, window_info)
    };
    let _ = runtime;
    let mut client = CefClient::new(
        tab_id,
        Arc::clone(shared),
        waker.clone(),
        url.to_owned(),
        parent_hwnd,
        false,
        Arc::clone(state),
    );
    let url_string = CefString::from(url);
    let _ = browser_host_create_browser(
        Some(&window_info),
        Some(&mut client),
        Some(&url_string),
        Some(&BrowserSettings::default()),
        None,
        None,
    );
    let _ = &shared;
}

wrap_task! {
    pub(super) struct ExtPopupVisibilityTask {
        state: Arc<CefState>,
        show: bool,
    }

    impl Task {
        fn execute(&self) {
            set_ext_popup_visible(&self.state, self.show);
        }
    }
}

/// Show/hide the popup child through the standard apply path
/// (`SW_SHOWNOACTIVATE` / `SW_HIDE` only).
fn set_ext_popup_visible(state: &Arc<CefState>, show: bool) {
    let shared = {
        let slot = crate::engine::cef_state::lock(&state.ext_popup_shared);
        slot.clone()
    };
    let Some(shared) = shared else {
        return;
    };
    {
        let mut guard = super::lock_state(&shared);
        guard.visible = show;
    }
    // Tab id for apply: derive from the published shared via the
    // browser map is engine-owned; use the popup band key stored by
    // `open_extension_popup` in `ext_popup_tab_id`.
    let tab_id = state
        .ext_popup_tab_id
        .load(std::sync::atomic::Ordering::Acquire);
    if tab_id != 0 {
        super::creation::apply_tab_window(tab_id, &shared);
    }
}

/// Engine seam (Task 7): open the first enabled extension's action
/// popup (uBOLite in practice). Returns false — honestly — when no
/// enabled extension with a popup exists yet.
pub(crate) fn open_extension_popup(state: &Arc<CefState>, ops: &mut CefOps) -> bool {
    let handle = ensure_host(state);
    let mut guard = crate::engine::cef_state::lock(&handle);
    for ext in guard.extensions() {
        if !ext.enabled {
            continue;
        }
        // `action_clicked` returns the popup URL when the action has
        // one (and fires onClicked otherwise).
        if let Some(url) = guard.action_clicked(ext.key, None, ops) {
            state
                .ext_popup_tab_id
                .store(popup_tab_id(ext.key), std::sync::atomic::Ordering::Release);
            let (waker, parent) = (ops.waker.clone(), ops.parent_hwnd);
            drop(guard);
            let mut task = CreatePopupTask::new(Arc::clone(state), waker, parent, url, ext.key);
            let _ = post_task(ThreadId::UI, Some(&mut task));
            return true;
        }
    }
    false
}

/// Engine seam (Task 7): hide the extension popup child.
pub(crate) fn close_extension_popup(state: &Arc<CefState>) {
    let mut task = ExtPopupVisibilityTask::new(Arc::clone(state), false);
    let _ = post_task(ThreadId::UI, Some(&mut task));
}

wrap_task! {
    pub(super) struct CreatePopupTask {
        state: Arc<CefState>,
        waker: UiWaker,
        parent_hwnd: isize,
        url: String,
        ext: ExtKey,
    }

    impl Task {
        fn execute(&self) {
            create_popup_browser(
                &self.state,
                &self.waker,
                self.parent_hwnd,
                &self.url,
                self.ext,
            );
        }
    }
}

/// Answer a bridge `prompt()` synchronously (Task 4 transport (a)).
/// Returns `Some(reply)` when the message is a bridge call for a known
/// extension; `None` means "not ours â€” show the normal dialog".
pub(super) fn answer_bridge_prompt(
    state: &Arc<CefState>,
    ops: &mut CefOps,
    view: ViewId,
    url: &str,
    message: &str,
) -> Option<String> {
    let handle = ensure_host(state);
    let mut guard = crate::engine::cef_state::lock(&handle);
    guard.handle_prompt(view, url, message, ops)
}

/// Evaluate DNR for one request and record the match. Never blocks on
/// I/O: the host lock covers only in-memory rule evaluation.
pub(super) fn evaluate_dnr(
    state: &Arc<CefState>,
    parts: &DnrRequestParts<'_>,
    url_str: &str,
    initiator_str: Option<&str>,
) -> DnrDecision {
    let Ok(url) = url::Url::parse(url_str) else {
        return DnrDecision::Pass;
    };
    let initiator = initiator_str.and_then(|s| url::Url::parse(s).ok());
    let info = build_request_info(parts, &url, initiator.as_ref());
    let handle = ensure_host(state);
    let guard = crate::engine::cef_state::lock(&handle);
    let outcome = guard.evaluate_request(&info);
    let ext_id = match &outcome {
        Outcome::Block { ext, .. }
        | Outcome::Allow { ext, .. }
        | Outcome::AllowAllRequests { ext, .. }
        | Outcome::UpgradeScheme { ext, .. }
        | Outcome::Redirect { ext, .. } => ext.to_string(),
        Outcome::None => String::new(),
    };
    drop(guard);
    let decision = dnr_decision(&outcome, &ext_id, &|ext, path| {
        let g = crate::engine::cef_state::lock(&handle);
        g.redirect_url(ext, &RedirectTarget::ExtensionPath(path.to_owned()))
    });
    if outcome != Outcome::None {
        let tab_id = parts.tab_id;
        let mut guard = crate::engine::cef_state::lock(&handle);
        guard.record_match(&outcome, tab_id);
    }
    if decision == DnrDecision::Block {
        DNR_BLOCKED_COUNT.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
    }
    decision
}

wrap_scheme_handler_factory! {
    pub(super) struct ExtensionSchemeFactory {
        state: Arc<CefState>,
    }

    impl SchemeHandlerFactory {
        fn create(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            _scheme_name: Option<&CefString>,
            request: Option<&mut Request>,
        ) -> Option<ResourceHandler> {
            let url = request
                .as_ref()
                .map(|r| userfree_to_string(&r.url()))
                .unwrap_or_default();
            let parsed = url::Url::parse(&url).ok()?;
            let host = parsed.host_str()?.to_owned();
            if !extension_scheme_host_allowed(&host) {
                return None;
            }
            let path_and_query = match parsed.query() {
                Some(query) => format!("{}?{query}", parsed.path()),
                None => parsed.path().to_owned(),
            };
            let initiator = frame
                .as_ref()
                .map(|f| userfree_to_string(&f.url()))
                .filter(|s| !s.is_empty())
                .and_then(|s| url::Url::parse(&s).ok());
            let resources = extension_resources(&self.state)?;
            match resources.load(&host, &path_and_query, initiator.as_ref()) {
                Ok(served) => Some(ExtensionResourceHandler::new(
                    200,
                    "OK".to_owned(),
                    served.mime,
                    served.body,
                    Arc::new(Mutex::new(0)),
                )),
                Err(tessera_extensions::host::LoadError::NotFound) => {
                    Some(not_found_handler())
                }
                Err(tessera_extensions::host::LoadError::Forbidden) => {
                    Some(ExtensionResourceHandler::new(
                        403,
                        "Forbidden".to_owned(),
                        "text/plain; charset=utf-8".to_owned(),
                        b"Forbidden".to_vec(),
                        Arc::new(Mutex::new(0)),
                    ))
                }
            }
        }
    }
}

fn not_found_handler() -> ResourceHandler {
    ExtensionResourceHandler::new(
        404,
        "Not Found".to_owned(),
        "text/plain; charset=utf-8".to_owned(),
        b"Not Found".to_vec(),
        Arc::new(Mutex::new(0)),
    )
}

wrap_resource_handler! {
    pub(super) struct ExtensionResourceHandler {
        status: i32,
        status_text: String,
        mime: String,
        body: Vec<u8>,
        cursor: Arc<Mutex<usize>>,
    }

    impl ResourceHandler {
        fn open(
            &self,
            _request: Option<&mut Request>,
            handle_request: Option<&mut ::std::os::raw::c_int>,
            _callback: Option<&mut Callback>,
        ) -> ::std::os::raw::c_int {
            if let Some(handle_request) = handle_request {
                *handle_request = 1;
            }
            1
        }

        fn response_headers(
            &self,
            response: Option<&mut Response>,
            response_length: Option<&mut i64>,
            _redirect_url: Option<&mut CefString>,
        ) {
            let Some(response) = response else {
                return;
            };
            response.set_status(self.status);
            response.set_status_text(Some(&CefString::from(self.status_text.as_str())));
            response.set_mime_type(Some(&CefString::from(self.mime.as_str())));
            if let Some(response_length) = response_length {
                *response_length = i64::try_from(self.body.len()).unwrap_or(-1);
            }
        }

        fn read(
            &self,
            data_out: *mut u8,
            bytes_to_read: ::std::os::raw::c_int,
            bytes_read: Option<&mut ::std::os::raw::c_int>,
            _callback: Option<&mut ResourceReadCallback>,
        ) -> ::std::os::raw::c_int {
            if bytes_to_read < 1 || data_out.is_null() {
                return 0;
            }
            let Some(bytes_read) = bytes_read else {
                return 0;
            };
            let mut cursor = crate::engine::cef_state::lock(&self.cursor);
            let start = (*cursor).min(self.body.len());
            let count = (bytes_to_read as usize).min(self.body.len() - start);
            if count > 0 {
                // SAFETY: CEF hands `data_out` as a writable buffer of at
                // least `bytes_to_read` bytes for this call (the _cef_
                // resource_handler_t::read contract), and `count` never
                // exceeds both that bound and the remaining body.
                unsafe {
                    std::ptr::copy_nonoverlapping(
                        self.body.as_ptr().add(start),
                        data_out,
                        count,
                    );
                }
                *cursor += count;
            }
            *bytes_read = i32::try_from(count).unwrap_or(0);
            i32::from(count > 0)
        }
    }
}

/// Register the `tessera-extension` scheme factory. Called from
/// `on_context_initialized` (UI thread). Returns CEF's result code.
pub(super) fn register_extension_factory(state: &Arc<CefState>) -> i32 {
    let mut factory = ExtensionSchemeFactory::new(Arc::clone(state));
    cef::register_scheme_handler_factory(
        Some(&CefString::from("tessera-extension")),
        None,
        Some(&mut factory),
    )
}

/// Install the bundled uBO Lite (unpacked, beside the exe) on first
/// run. Runs on the CEF UI thread from `ensure_host_started`; a no-op
/// when already installed or the bundle dir is absent.
pub(super) fn install_bundled_extensions(state: &Arc<CefState>, ops: &mut CefOps) {
    let marker = crate::platform::extensions_dir()
        .map(|d| d.join(".bundled-ublock-origin-lite"))
        .ok();
    if let Some(marker) = &marker {
        if marker.exists() {
            return;
        }
    }
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let Some(dir) = exe.parent() else {
        return;
    };
    let bundled = dir.join("extensions").join("ublock-origin-lite");
    if !bundled.is_dir() {
        return;
    }
    let handle = ensure_host(state);
    let mut guard = crate::engine::cef_state::lock(&handle);
    match guard.install(&bundled, ops) {
        Ok(_) => {
            if let Some(marker) = &marker {
                let _ = std::fs::write(marker, b"installed");
            }
        }
        Err(error) => {
            eprintln!("tessera: bundled uBO Lite install failed: {error}");
        }
    }
}

/// Map a pinned-CEF `cef_resource_type_t` raw value (see
/// `cef_types.h`: RT_MAIN_FRAME = 0 â€¦) onto the DNR resource type.
/// Unknown/raw values fail open to `Other` so a new CEF type never
/// silently becomes a blocking type.
pub(super) fn cef_resource_type_maps_to_dnr_type(raw: i32) -> ResourceType {
    match raw {
        0 => ResourceType::MainFrame,
        1 => ResourceType::SubFrame,
        2 => ResourceType::Stylesheet,
        3 => ResourceType::Script,
        4 | 12 => ResourceType::Image,
        5 => ResourceType::Font,
        6 => ResourceType::Other,
        7 | 17 => ResourceType::Object,
        8 => ResourceType::Media,
        9 | 10 | 15 => ResourceType::Other,
        13 => ResourceType::XmlHttpRequest,
        14 => ResourceType::Ping,
        16 => ResourceType::CspReport,
        _ => ResourceType::Other,
    }
}

/// Whether the `tessera-extension` scheme factory may serve `host` at
/// all. The host runtime is the authority for per-file rules
/// (web-accessible resources); this gate is the scheme-level first
/// line: only well-formed 32-hex extension hosts are routable.
/// What the resource-request handler should do with one request after
/// extension DNR evaluation (before the built-in blocker runs).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum DnrDecision {
    /// No extension rule decided: continue to the built-in blocker.
    Pass,
    /// An extension rule blocks this request.
    Block,
    /// An extension rule explicitly allows this request (built-in
    /// blocker must not second-guess it).
    Allow,
    /// Redirect the request to this URL.
    Redirect(String),
    /// Upgrade httpâ†’https per extension rules.
    UpgradeScheme,
}

/// Map a DNR `Outcome` onto a [`DnrDecision`], resolving extension-path
/// redirects through the host. `ext_id` is the winning extension's id.
pub(super) fn dnr_decision(
    outcome: &Outcome,
    ext_id: &str,
    resolve_extension_path: &dyn Fn(&str, &str) -> Option<String>,
) -> DnrDecision {
    match outcome {
        Outcome::None | Outcome::AllowAllRequests { .. } => DnrDecision::Pass,
        Outcome::Allow { .. } => DnrDecision::Allow,
        Outcome::Block { .. } => DnrDecision::Block,
        Outcome::UpgradeScheme { .. } => DnrDecision::UpgradeScheme,
        Outcome::Redirect { target, .. } => match target {
            RedirectTarget::Url(url) => DnrDecision::Redirect(url.clone()),
            RedirectTarget::ExtensionPath(path) => match resolve_extension_path(ext_id, path) {
                Some(url) => DnrDecision::Redirect(url),
                None => DnrDecision::Pass,
            },
        },
    }
}

/// Inputs for one DNR request-info build.
pub(super) struct DnrRequestParts<'a> {
    pub method: &'a str,
    pub resource_type: ResourceType,
    pub tab_id: Option<i64>,
}

/// Build the DNR `RequestInfo` for one CEF request, computing
/// third-party from host suffix rules.
pub(super) fn build_request_info<'a>(
    parts: &DnrRequestParts<'a>,
    url: &'a url::Url,
    initiator: Option<&'a url::Url>,
) -> tessera_extensions::core::dnr::RequestInfo<'a> {
    let third_party = match (url.host_str(), initiator.and_then(|u| u.host_str())) {
        (Some(host), Some(initiator_host)) => {
            !(host == initiator_host || host.ends_with(&format!(".{initiator_host}")))
        }
        _ => false,
    };
    tessera_extensions::core::dnr::RequestInfo {
        url,
        method: parts.method,
        resource_type: parts.resource_type,
        initiator,
        third_party,
        tab_id: parts.tab_id,
        allow_all: &[],
    }
}

/// Whether the `tessera-extension` scheme factory may serve `host` at
/// all. The host runtime is the authority for per-file rules
/// (web-accessible resources); this gate is the scheme-level first
/// line: only well-formed 32-hex extension hosts are routable.
pub(super) fn extension_scheme_host_allowed(host: &str) -> bool {
    host.len() == 32
        && host
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

#[cfg(test)]
mod tests {
    use super::{
        build_request_info, cef_resource_type_maps_to_dnr_type, dnr_decision,
        extension_scheme_host_allowed, DnrDecision, DnrRequestParts,
    };
    use tessera_extensions::core::dnr::{Outcome, RedirectTarget, ResourceType};

    #[test]
    fn cef_resource_type_maps_to_dnr_type_table() {
        use ResourceType::*;
        assert_eq!(cef_resource_type_maps_to_dnr_type(0), MainFrame);
        assert_eq!(cef_resource_type_maps_to_dnr_type(1), SubFrame);
        assert_eq!(cef_resource_type_maps_to_dnr_type(2), Stylesheet);
        assert_eq!(cef_resource_type_maps_to_dnr_type(3), Script);
        assert_eq!(cef_resource_type_maps_to_dnr_type(4), Image);
        assert_eq!(cef_resource_type_maps_to_dnr_type(5), Font);
        assert_eq!(cef_resource_type_maps_to_dnr_type(6), Other);
        assert_eq!(cef_resource_type_maps_to_dnr_type(7), Object);
        assert_eq!(cef_resource_type_maps_to_dnr_type(8), Media);
        assert_eq!(cef_resource_type_maps_to_dnr_type(9), Other);
        assert_eq!(cef_resource_type_maps_to_dnr_type(12), Image);
        assert_eq!(cef_resource_type_maps_to_dnr_type(13), XmlHttpRequest);
        assert_eq!(cef_resource_type_maps_to_dnr_type(14), Ping);
        assert_eq!(cef_resource_type_maps_to_dnr_type(16), CspReport);
        assert_eq!(cef_resource_type_maps_to_dnr_type(17), Object);
        assert_eq!(cef_resource_type_maps_to_dnr_type(99), Other);
        assert_eq!(cef_resource_type_maps_to_dnr_type(-1), Other);
    }

    #[test]
    fn dnr_decision_maps_outcomes() {
        let resolve = |ext: &str, path: &str| Some(format!("tessera-extension://{ext}{path}"));
        assert_eq!(
            dnr_decision(&Outcome::None, "e", &resolve),
            DnrDecision::Pass
        );
        assert_eq!(
            dnr_decision(
                &Outcome::Block {
                    ext: "e".into(),
                    rule_id: 1
                },
                "e",
                &resolve
            ),
            DnrDecision::Block
        );
        assert_eq!(
            dnr_decision(
                &Outcome::Allow {
                    ext: "e".into(),
                    rule_id: 2
                },
                "e",
                &resolve
            ),
            DnrDecision::Allow
        );
        assert_eq!(
            dnr_decision(
                &Outcome::UpgradeScheme {
                    ext: "e".into(),
                    rule_id: 3
                },
                "e",
                &resolve
            ),
            DnrDecision::UpgradeScheme
        );
        assert_eq!(
            dnr_decision(
                &Outcome::Redirect {
                    ext: "e".into(),
                    rule_id: 4,
                    target: RedirectTarget::Url("https://cdn.example/x.js".into())
                },
                "e",
                &resolve
            ),
            DnrDecision::Redirect("https://cdn.example/x.js".into())
        );
        assert_eq!(
            dnr_decision(
                &Outcome::Redirect {
                    ext: "e".into(),
                    rule_id: 5,
                    target: RedirectTarget::ExtensionPath("/blocked.html".into())
                },
                "e",
                &resolve
            ),
            DnrDecision::Redirect("tessera-extension://e/blocked.html".into())
        );
        // Unresolvable extension path fails open.
        let unresolved = |_ext: &str, _path: &str| None;
        assert_eq!(
            dnr_decision(
                &Outcome::Redirect {
                    ext: "e".into(),
                    rule_id: 6,
                    target: RedirectTarget::ExtensionPath("/x".into())
                },
                "e",
                &unresolved
            ),
            DnrDecision::Pass
        );
    }

    #[test]
    fn build_request_info_marks_third_party_by_host_suffix() {
        let parts = DnrRequestParts {
            method: "get",
            resource_type: ResourceType::Script,
            tab_id: Some(7),
        };
        let url = url::Url::parse("https://cdn.ads.example/pixel.js").expect("url parses");
        let same = url::Url::parse("https://ads.example/page").expect("url parses");
        let info = build_request_info(&parts, &url, Some(&same));
        assert!(!info.third_party, "subdomain of initiator is first-party");
        let other = url::Url::parse("https://news.example/").expect("url parses");
        let info = build_request_info(&parts, &url, Some(&other));
        assert!(info.third_party, "unrelated host is third-party");
        let info = build_request_info(&parts, &url, None);
        assert!(!info.third_party, "no initiator fails open first-party");
        assert_eq!(info.tab_id, Some(7));
    }

    #[test]
    fn frame_injectable_only_web_and_file() {
        use super::frame_injectable;
        assert!(frame_injectable("https://example.com/"));
        assert!(frame_injectable("http://127.0.0.1:18765/page.html"));
        assert!(frame_injectable("file:///C:/page.html"));
        assert!(!frame_injectable("tessera-extension://abc/popup.html"));
        assert!(!frame_injectable("tessera://newtab"));
        assert!(!frame_injectable("about:blank"));
        assert!(!frame_injectable(""));
    }

    #[test]
    fn run_at_matches_buckets() {
        use super::{run_at_matches, RunBucket};
        assert!(run_at_matches(RunBucket::Start, "document_start"));
        assert!(!run_at_matches(RunBucket::Start, "document_idle"));
        assert!(run_at_matches(RunBucket::End, "document_end"));
        assert!(run_at_matches(RunBucket::End, "document_idle"));
        assert!(!run_at_matches(RunBucket::End, "document_start"));
        assert!(run_at_matches(RunBucket::Idle, "document_idle"));
        assert!(!run_at_matches(RunBucket::Idle, "document_end"));
    }

    #[test]
    fn extension_scheme_host_gate_requires_32_lower_hex() {
        let good = "0123456789abcdef0123456789abcdef";
        assert!(extension_scheme_host_allowed(good));
        assert!(!extension_scheme_host_allowed(""));
        assert!(!extension_scheme_host_allowed("welcome"));
        assert!(!extension_scheme_host_allowed(
            "0123456789ABCDEF0123456789ABCDEF"
        ));
        assert!(!extension_scheme_host_allowed(
            "0123456789abcdef0123456789abcdeg"
        ));
        assert!(!extension_scheme_host_allowed(
            "0123456789abcdef0123456789abcdef00"
        ));
    }
}
