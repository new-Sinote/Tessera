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
use std::time::Instant;

use cef::rc::Rc;
use cef::{
    browser_host_create_browser, post_delayed_task, post_task, wrap_resource_handler,
    wrap_scheme_handler_factory, wrap_task, Browser, BrowserSettings, Callback, CefString, Frame,
    ImplBrowser, ImplBrowserHost, ImplFrame, ImplRequest, ImplResourceHandler, ImplResponse,
    ImplSchemeHandlerFactory, ImplTask, Rect, Request, ResourceHandler, ResourceReadCallback,
    Response, RuntimeStyle, SchemeHandlerFactory, Task, ThreadId, WindowInfo, WrapResourceHandler,
    WrapSchemeHandlerFactory, WrapTask,
};
use tessera_extensions::core::dnr::{Outcome, RedirectTarget, ResourceType};
use tessera_extensions::host::{BrowserOps, ExtKey, TabInfo, TabUpdate, ViewId};

use super::handlers::CefClient;
use super::{lock_state, userfree_to_string, SharedState, UiWaker};
use crate::engine::cef_state::CefState;

type HostHandle = Arc<Mutex<tessera_extensions::host::Host>>;

/// Lazily construct the extension host (once per process) and run
/// `startup` for persistent backgrounds. Called on the CEF UI thread
/// from `on_context_initialized` (see `handlers.rs`).
pub(super) fn ensure_host_started(state: &Arc<CefState>, ops: &mut CefOps) {
    let handle = ensure_host(state);
    // Domain-scoped factories (Task 7 fix): CEF only honored the
    // match-all factory for top-level navigations, not subresources,
    // so the popup rendered as view-source. Installed dir names in
    // the profile extensions dir ARE the 32-hex hosts.
    if let Ok(dir) = crate::platform::extensions_dir() {
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let Some(host) = name.to_str() else {
                    continue;
                };
                if extension_scheme_host_allowed(host) {
                    let _ = register_extension_factory_for_host(state, host);
                }
            }
        }
    }
    let mut guard = crate::engine::cef_state::lock(&handle);
    guard.startup(ops);
    drop(guard);
    // Host lifecycle (Task 9): serve storage debounce, alarms, and idle
    // background shutdown on CEF's UI thread while extensions exist.
    schedule_host_tick(state, HOST_TICK_MAX_MS as i64);
}

/// Host maintenance cadence ceiling while any extension is installed.
/// The host debounces dirty storage by one second and computes alarm and
/// idle-background deadlines; polling at this ceiling serves them promptly
/// without hooking every host mutator.
pub(super) const HOST_TICK_MAX_MS: u64 = 500;
const HOST_TICK_MIN_MS: u64 = 10;

/// Post the next host maintenance tick on CEF's UI thread. No-op once
/// shutdown has begun so no timer outlives the engine.
pub(super) fn schedule_host_tick(state: &Arc<CefState>, delay_ms: i64) {
    if state
        .lifecycle
        .shutting_down
        .load(std::sync::atomic::Ordering::Acquire)
    {
        return;
    }
    // Exactly one pending tick: callers on the shell thread (install,
    // enable, uninstall) and the UI-thread tick's own reschedule fold
    // into the armed task instead of growing parallel timer chains.
    if state
        .ext_tick_armed
        .swap(true, std::sync::atomic::Ordering::AcqRel)
    {
        return;
    }
    let mut task = HostTickTask::new(Arc::clone(state));
    if post_delayed_task(ThreadId::UI, Some(&mut task), delay_ms.max(0)) == 0 {
        state
            .ext_tick_armed
            .store(false, std::sync::atomic::Ordering::Release);
    }
}

/// Delay until the next host tick: clamp the earliest host deadline into
/// the polling band so sooner deadlines (storage flush, alarms, idle
/// background stop) are served promptly without spinning.
pub(super) fn host_tick_delay_ms(now: Instant, deadline: Option<Instant>) -> i64 {
    let delay = deadline
        .map(|d| {
            d.saturating_duration_since(now)
                .as_millis()
                .min(u128::from(HOST_TICK_MAX_MS)) as u64
        })
        .unwrap_or(HOST_TICK_MAX_MS);
    delay.clamp(HOST_TICK_MIN_MS, HOST_TICK_MAX_MS) as i64
}

wrap_task! {
    pub(super) struct HostTickTask {
        state: Arc<CefState>,
    }

    impl Task {
        fn execute(&self) {
            run_host_tick(&self.state);
        }
    }
}

fn run_host_tick(state: &Arc<CefState>) {
    if state
        .lifecycle
        .shutting_down
        .load(std::sync::atomic::Ordering::Acquire)
    {
        return;
    }
    state
        .ext_tick_armed
        .store(false, std::sync::atomic::Ordering::Release);
    let handle = ensure_host(state);
    let next = {
        let mut host = crate::engine::cef_state::lock(&handle);
        if host.extensions().is_empty() {
            // No extensions installed: stop the timer (zero timers for
            // absent features). Installing again restarts it.
            None
        } else {
            let waker = crate::engine::cef_state::lock(&state.waker)
                .clone()
                .unwrap_or_else(|| {
                    UiWaker::with_sender(
                        Arc::new(|_| true),
                        Arc::new(std::sync::atomic::AtomicBool::new(false)),
                    )
                });
            let mut ops = CefOps::new(Arc::clone(state), waker);
            host.tick(Instant::now(), &mut ops);
            Some(host.next_deadline())
        }
    };
    let Some(deadline) = next else {
        return;
    };
    schedule_host_tick(state, host_tick_delay_ms(Instant::now(), deadline));
}

/// Flush every extension's dirty storage before CEF teardown. Safe from
/// the shell thread: locks the host handle only and performs plain file
/// writes (no CEF calls). No-op when the host was never constructed.
pub(super) fn shutdown_host(state: &Arc<CefState>) {
    let handle = crate::engine::cef_state::lock(&state.extensions).clone();
    if let Some(handle) = handle {
        let mut host = crate::engine::cef_state::lock(&handle);
        host.shutdown();
    }
}

/// Get (constructing on first use) the shared host handle.
/// DNR matches recorded this session (Task 7/8 shell seam): incremented
/// only on an actual DNR block decision in `evaluate_dnr`.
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
pub(super) fn with_host<R>(
    state: &Arc<CefState>,
    ops: &mut CefOps,
    f: impl FnOnce(&mut tessera_extensions::host::Host, &mut CefOps) -> R,
) -> R {
    let handle = ensure_host(state);
    let mut guard = crate::engine::cef_state::lock(&handle);
    f(&mut guard, ops)
}

/// Engine seam (Task 8): install or update an extension from a
/// packaged file or unpacked folder. Runs on the calling thread; ops
/// posts browser work to the CEF UI thread.
pub(crate) fn install_extension(
    state: &Arc<CefState>,
    ops: &mut CefOps,
    path: &std::path::Path,
) -> Result<ExtKey, String> {
    with_host(state, ops, |host, ops| host.install(path, ops))
}

/// Engine seam (Task 8): enable or disable one installed extension
/// (suspends/resumes DNR rules and content scripts in the host).
pub(crate) fn set_extension_enabled(
    state: &Arc<CefState>,
    ops: &mut CefOps,
    key: ExtKey,
    enabled: bool,
) {
    with_host(state, ops, |host, ops| host.set_enabled(key, enabled, ops));
}

/// Engine seam (Task 8): uninstall one extension, stopping it and
/// deleting its files and stored data.
pub(crate) fn uninstall_extension(
    state: &Arc<CefState>,
    ops: &mut CefOps,
    key: ExtKey,
) -> Result<(), String> {
    with_host(state, ops, |host, ops| host.uninstall(key, ops))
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
        RunBucket::End => bundle_run_at == "document_end",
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

/// URL policy for tabs an extension creates (`tabs.create`,
/// `runtime.openOptionsPage`, `windows.create`): http(s)/about pages
/// and well-formed extension pages only. Everything else fails closed.
pub(super) fn extension_created_tab_url(raw: &str) -> Option<url::Url> {
    let parsed = url::Url::parse(raw).ok()?;
    let allowed = match parsed.scheme() {
        "http" | "https" | "about" => true,
        "tessera-extension" => parsed.host_str().is_some_and(extension_scheme_host_allowed),
        _ => false,
    };
    allowed.then_some(parsed)
}

impl CefOps {
    pub(super) fn new(state: Arc<CefState>, waker: UiWaker) -> Self {
        let parent_hwnd = state.parent_hwnd.load(std::sync::atomic::Ordering::Acquire);
        Self {
            state,
            waker,
            parent_hwnd,
        }
    }

    fn tab_infos(&self) -> Vec<TabInfo> {
        crate::engine::cef_state::lock(&self.state.ext_tab_snapshot).clone()
    }
}

impl BrowserOps for CefOps {
    fn tabs(&self) -> Vec<TabInfo> {
        self.tab_infos()
    }

    fn create_tab(&mut self, url: &str, active: bool, pinned: bool) -> Result<TabInfo, String> {
        let parsed =
            extension_created_tab_url(url).ok_or_else(|| "Unsupported tab URL".to_owned())?;
        let tabs = self.tab_infos();
        let opener = tabs.iter().find(|tab| tab.active).or_else(|| tabs.first());
        let opener_tab_id = opener
            .and_then(|tab| u64::try_from(tab.id).ok())
            .unwrap_or(0);
        let private = opener.is_some_and(|tab| tab.incognito);
        let index = i64::try_from(tabs.len()).map_err(|_| "Tab index overflow".to_owned())?;
        let tab_id = crate::core::allocate_tab_id();
        let normalized = parsed.to_string();
        if !self.waker.open_extension_tab(
            tab_id,
            opener_tab_id,
            normalized.clone(),
            active,
            pinned,
            private,
        ) {
            return Err("Browser event loop unavailable".to_owned());
        }
        Ok(TabInfo {
            id: i64::try_from(tab_id).map_err(|_| "Tab id overflow".to_owned())?,
            index,
            window_id: 1,
            active,
            pinned,
            highlighted: active,
            incognito: private,
            url: normalized,
            title: String::new(),
            fav_icon_url: String::new(),
            status: "loading".to_owned(),
            discarded: false,
            audible: false,
            muted_info: Default::default(),
            width: 0,
            height: 0,
            last_accessed: 0.0,
        })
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
            ViewId::Background(key) => background_tab_id(key),
            ViewId::Popup(key) => popup_tab_id(key),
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
            0,
        );
        let _ = post_task(ThreadId::UI, Some(&mut task));
    }

    fn stop_background(&mut self, ext: ExtKey) {
        let mut task = StopBackgroundTask::new(Arc::clone(&self.state), ext);
        let _ = post_task(ThreadId::UI, Some(&mut task));
    }

    fn open_popup(&mut self, ext: ExtKey, url: &str) {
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

    fn content_scripts_changed(&mut self, _ext: ExtKey) {
        // Called while the host mutex is held: repush on the UI thread
        // after the guard drops so `collect_bundles` can lock the host.
        let mut task = PushBundlesTask::new(Arc::clone(&self.state));
        let _ = post_task(ThreadId::UI, Some(&mut task));
    }
}

wrap_task! {
    pub(super) struct PushBundlesTask {
        state: Arc<CefState>,
    }

    impl Task {
        fn execute(&self) {
            super::renderer::push_bundles_to_all_tabs(&self.state);
        }
    }
}

wrap_task! {
    pub(super) struct CreateBackgroundTask {
        state: Arc<CefState>,
        waker: UiWaker,
        parent_hwnd: isize,
        url: String,
        ext: ExtKey,
        retries: u32,
    }

    impl Task {
        fn execute(&self) {
            create_background_browser(
                &self.state,
                &self.waker,
                self.parent_hwnd,
                &self.url,
                self.ext,
                self.retries,
            );
        }
    }
}

wrap_task! {
    pub(super) struct StopBackgroundTask {
        state: Arc<CefState>,
        ext: ExtKey,
    }

    impl Task {
        fn execute(&self) {
            close_background_browser(&self.state, self.ext);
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

/// Inverse of [`background_tab_id`]: recover the extension key from a
/// synthetic background browser tab id. Session tabs (and welcome 0)
/// live far below the upper band and return `None`.
pub(super) fn background_key_for_tab(tab_id: u64) -> Option<ExtKey> {
    if tab_id <= u64::MAX / 2 {
        return None;
    }
    let key = u64::MAX - tab_id - 1;
    u32::try_from(key).ok().map(ExtKey)
}

/// Inverse of [`popup_tab_id`]: recover the extension key from a
/// synthetic popup browser tab id (second band, just below the
/// midpoint but far above any session tab id).
pub(super) fn popup_key_for_tab(tab_id: u64) -> Option<ExtKey> {
    if !(u64::MAX / 4..u64::MAX / 2).contains(&tab_id) {
        return None;
    }
    let key = (u64::MAX / 2) - tab_id - 1;
    u32::try_from(key).ok().map(ExtKey)
}

/// Host `ViewId` for an extension-owned synthetic browser (background
/// or action popup). Session tabs and the welcome browser return
/// `None` and are handled as [`ViewId::Tab`] by the caller.
pub(super) fn extension_view_for_tab(tab_id: u64) -> Option<ViewId> {
    if let Some(key) = background_key_for_tab(tab_id) {
        Some(ViewId::Background(key))
    } else {
        popup_key_for_tab(tab_id).map(ViewId::Popup)
    }
}

/// A new main-frame document is starting in an extension background or
/// popup browser: forget the previous document's shim instances and
/// fail pending replies to them.
pub(super) fn reset_extension_view(state: &Arc<CefState>, waker: &UiWaker, view: ViewId) {
    let handle = ensure_host(state);
    let mut guard = crate::engine::cef_state::lock(&handle);
    let mut ops = CefOps::new(Arc::clone(state), waker.clone());
    guard.view_reset(view, false, &mut ops);
}

/// The extension background page finished loading its main frame:
/// flush messages queued while the background was starting.
pub(super) fn notify_background_loaded(state: &Arc<CefState>, waker: &UiWaker, key: ExtKey) {
    let handle = ensure_host(state);
    let mut guard = crate::engine::cef_state::lock(&handle);
    let mut ops = CefOps::new(Arc::clone(state), waker.clone());
    guard.background_loaded(key, &mut ops);
}

/// Popup anchor rect in physical pixels (Task 7 v1: fixed under the
/// sidebar shield area; shell-measured anchoring refines later).
/// Kept in one place so the shell/engine agree on the size.
pub(super) const EXT_POPUP_RECT: (i32, i32, i32, i32) = (280, 60, 340, 480);

/// Bound on close-then-recreate retries for a hidden background browser
/// (25 ms apart, ~2 s total) so a fresh lazy start never overlaps the
/// same synthetic tab id while the previous browser is still closing.
const BACKGROUND_RETRY_LIMIT: u32 = 80;
const BACKGROUND_RETRY_MS: i64 = 25;

/// Create a hidden (bounds 1x1, never shown) CEF browser for an
/// extension background page, or reuse a still-live one after an idle
/// stop reset the host's lazy-start state. Runs on the CEF UI thread.
fn create_background_browser(
    state: &Arc<CefState>,
    waker: &UiWaker,
    parent_hwnd: isize,
    url: &str,
    ext: ExtKey,
    retries: u32,
) {
    let tab_id = background_tab_id(ext);
    let existing = {
        let slots = crate::engine::cef_state::lock(&state.ext_background_shared);
        slots.get(&ext).cloned()
    };
    if let Some(shared) = existing {
        let (closed, created, create_posted) = {
            let guard = lock_state(&shared);
            (guard.closed, guard.created, guard.create_posted)
        };
        let browser = super::BROWSERS.with(|browsers| browsers.borrow().get(&tab_id).cloned());
        if !closed {
            if created && browser.is_some() {
                // A live hidden background browser: navigate it to a
                // fresh background document for the new lazy-start.
                if let Some(browser) = browser {
                    if let Some(frame) = browser.main_frame() {
                        frame.load_url(Some(&CefString::from(url)));
                    }
                }
                return;
            }
            if create_posted && !created {
                // Creation is already in flight; its initial URL loads.
                return;
            }
        }
        if browser.is_some() && retries < BACKGROUND_RETRY_LIMIT {
            // Previous browser still closing (idle stop, disable, or
            // reload): retry shortly instead of overlapping its tab id.
            let mut task = CreateBackgroundTask::new(
                Arc::clone(state),
                waker.clone(),
                parent_hwnd,
                url.to_owned(),
                ext,
                retries + 1,
            );
            let _ = post_delayed_task(ThreadId::UI, Some(&mut task), BACKGROUND_RETRY_MS);
            return;
        }
    }
    let shared = Arc::new(Mutex::new(SharedState {
        bounds: Some((0, 0, 1, 1)),
        visible: false,
        create_posted: true,
        ..SharedState::default()
    }));
    {
        let mut slots = crate::engine::cef_state::lock(&state.ext_background_shared);
        slots.insert(ext, Arc::clone(&shared));
    }
    create_hidden_browser(state, waker, parent_hwnd, url, tab_id, &shared);
}

/// Close one hidden background browser (host idle stop, disable,
/// reload, uninstall). Marks its shared state closed first so a
/// still-pending creation or close never pokes the shell's tab list.
fn close_background_browser(state: &Arc<CefState>, ext: ExtKey) {
    let shared = {
        let slots = crate::engine::cef_state::lock(&state.ext_background_shared);
        slots.get(&ext).cloned()
    };
    if let Some(shared) = shared {
        let mut guard = lock_state(&shared);
        guard.closed = true;
        guard.visible = false;
    }
    let tab_id = background_tab_id(ext);
    let browser = super::BROWSERS.with(|browsers| browsers.borrow().get(&tab_id).cloned());
    if let Some(browser) = browser {
        if let Some(host) = browser.host() {
            host.close_browser(1);
        }
    }
}

/// What an extension popup open request should do with the popup
/// slot. Pure so the reuse/leak rule is unit-tested.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PopupOpenAction {
    /// Show (and refresh) the already-created popup browser.
    Reuse,
    /// Creation is already in flight; only make it visible.
    WaitForCreate,
    /// No live popup browser exists: create a fresh one.
    Create,
}

fn popup_open_action(
    same_slot: bool,
    closed: bool,
    created: bool,
    create_posted: bool,
) -> PopupOpenAction {
    if !same_slot || closed {
        PopupOpenAction::Create
    } else if created {
        PopupOpenAction::Reuse
    } else if create_posted {
        PopupOpenAction::WaitForCreate
    } else {
        PopupOpenAction::Create
    }
}

/// Raise the popup child to the top of its siblings (the active tab
/// child is created earlier and would otherwise paint over it).
pub(super) fn raise_ext_popup_window(hwnd: isize) {
    if hwnd == 0 {
        return;
    }
    // SAFETY: `hwnd` is this popup's live CEF child handle (stored at
    // creation). Z-order only; NOACTIVATE keeps keyboard focus put.
    unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            SetWindowPos, HWND_TOP, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
        };
        let _ = SetWindowPos(
            hwnd as *mut core::ffi::c_void,
            HWND_TOP,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

/// Create/sync the single extension popup browser. Reopening reuses
/// the hidden browser (refresh inside the same child) instead of
/// creating a second CEF browser under the same synthetic tab id —
/// that leaked hidden popup children/renderers and let a stale
/// `on_before_close` evict the newer popup entry.
fn open_or_create_popup_browser(
    state: &Arc<CefState>,
    waker: &UiWaker,
    parent_hwnd: isize,
    url: &str,
    ext: ExtKey,
) {
    let tab_id = popup_tab_id(ext);
    let current_tab_id = state
        .ext_popup_tab_id
        .load(std::sync::atomic::Ordering::Acquire);
    let existing = {
        let slot = crate::engine::cef_state::lock(&state.ext_popup_shared);
        slot.as_ref().cloned()
    };
    if let Some(shared) = existing {
        let (closed, created, create_posted) = {
            let guard = lock_state(&shared);
            (guard.closed, guard.created, guard.create_posted)
        };
        match popup_open_action(current_tab_id == tab_id, closed, created, create_posted) {
            PopupOpenAction::Reuse => {
                show_existing_popup_browser(waker, &shared, tab_id, url);
                return;
            }
            PopupOpenAction::WaitForCreate => {
                let mut guard = lock_state(&shared);
                guard.visible = true;
                drop(guard);
                super::creation::apply_tab_window(tab_id, &shared);
                waker.engine_wake();
                return;
            }
            PopupOpenAction::Create => {
                destroy_ext_popup_browser(state, &shared, current_tab_id);
            }
        }
    }
    let shared = Arc::new(Mutex::new(SharedState {
        bounds: Some(EXT_POPUP_RECT),
        visible: true,
        create_posted: true,
        ext_popup: true,
        ..SharedState::default()
    }));
    {
        let mut slot = crate::engine::cef_state::lock(&state.ext_popup_shared);
        *slot = Some(Arc::clone(&shared));
    }
    state
        .ext_popup_tab_id
        .store(tab_id, std::sync::atomic::Ordering::Release);
    // No apply here: the browser does not exist yet. `on_after_created`
    // (lifespan) applies bounds/visibility from SharedState and raises
    // the popup above any tab child.
    create_hidden_browser(state, waker, parent_hwnd, url, tab_id, &shared);
}

/// Show the existing hidden popup browser, raise it, and reload the
/// popup page against current tab state.
fn show_existing_popup_browser(
    waker: &UiWaker,
    shared: &Arc<Mutex<SharedState>>,
    tab_id: u64,
    url: &str,
) {
    {
        let mut guard = lock_state(shared);
        guard.visible = true;
    }
    super::creation::apply_tab_window(tab_id, shared);
    let hwnd = { lock_state(shared).hwnd };
    if let Some(hwnd) = hwnd {
        raise_ext_popup_window(hwnd);
    }
    let browser = super::BROWSERS.with(|browsers| browsers.borrow().get(&tab_id).cloned());
    if let Some(browser) = browser {
        if let Some(frame) = browser.main_frame() {
            frame.load_url(Some(&CefString::from(url)));
        }
    }
    waker.engine_wake();
}

/// Tear down a stale/replaced popup browser's shared state and close
/// its CEF browser (if one is live) so its hidden child cannot leak.
fn destroy_ext_popup_browser(state: &Arc<CefState>, shared: &Arc<Mutex<SharedState>>, tab_id: u64) {
    {
        let mut guard = lock_state(shared);
        guard.closed = true;
        guard.visible = false;
    }
    {
        let mut slot = crate::engine::cef_state::lock(&state.ext_popup_shared);
        if slot
            .as_ref()
            .is_some_and(|current| Arc::ptr_eq(current, shared))
        {
            *slot = None;
        }
    }
    if tab_id != 0
        && state
            .ext_popup_tab_id
            .load(std::sync::atomic::Ordering::Acquire)
            == tab_id
    {
        state
            .ext_popup_tab_id
            .store(0, std::sync::atomic::Ordering::Release);
    }
    if tab_id == 0 {
        return;
    }
    let browser = super::BROWSERS.with(|browsers| browsers.borrow().get(&tab_id).cloned());
    if let Some(browser) = browser {
        if let Some(host) = browser.host() {
            host.close_browser(1);
        }
    }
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
        let mut guard = lock_state(&shared);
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
        if show {
            // Raise above sibling CEF children. NOACTIVATE keeps
            // focus where it is (opening the popup must not steal
            // keyboard focus from the shell).
            let hwnd = { lock_state(&shared).hwnd };
            if let Some(hwnd) = hwnd {
                raise_ext_popup_window(hwnd);
            }
        }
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
            open_or_create_popup_browser(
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
        if super::request::request_probe_enabled() {
            eprintln!("REQUEST_PROBE dnr_blocked url={url_str}");
        }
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
                Ok(served) => {
                    Some(ExtensionResourceHandler::new(
                        200,
                        "OK".to_owned(),
                        served.mime,
                        served.body,
                        Arc::new(Mutex::new(0)),
                    ))
                }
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
            // CEF's set_mime_type takes a bare MIME type; parameters
            // (`; charset=...`) appear to make it fall back to
            // text/plain sniffing (Task 7 live diagnosis: popup
            // rendered as view-source with charset, welcome's bare
            // `text/html` renders). Strip parameters here; the
            // document's own <meta charset> still applies.
            let bare_mime = self.mime.split(';').next().unwrap_or(self.mime.as_str()).trim();
            response.set_mime_type(Some(&CefString::from(bare_mime)));
            // NOTE: no header map on purpose — matches the working
            // welcome handler shape. (A Content-Type map entry was
            // tried during Task 7 diagnosis; it was not the cause —
            // the charset-parameterized MIME type was.)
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
///
/// `domain_name = None` (match-all) was tried first (Task 7): the
/// *document* served correctly (status 200, `text/html`), but
/// subresources (css/js) never reached the factory and the page
/// rendered as view-source — CEF only matches domain-less factories
/// for the top-level navigation in practice. The working welcome
/// factory registers an explicit domain, so we register one factory
/// per known extension host instead (plus a match-all fallback).
pub(super) fn register_extension_factory(state: &Arc<CefState>) -> i32 {
    // Match-all fallback (top-level navigations for hosts installed
    // after startup). Per-host domain factories are registered in
    // `ensure_host_started` — CEF only matches those for subresources.
    let mut factory = ExtensionSchemeFactory::new(Arc::clone(state));
    cef::register_scheme_handler_factory(
        Some(&CefString::from("tessera-extension")),
        None,
        Some(&mut factory),
    )
}

/// Register a domain-scoped factory for one extension host (the
/// subresource-matching path CEF actually honors). Called after the
/// host loads its extensions.
pub(super) fn register_extension_factory_for_host(state: &Arc<CefState>, host: &str) -> i32 {
    let mut factory = ExtensionSchemeFactory::new(Arc::clone(state));
    cef::register_scheme_handler_factory(
        Some(&CefString::from("tessera-extension")),
        Some(&CefString::from(host)),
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
/// extension DNR evaluation (Task 9: DNR is the only blocking path).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum DnrDecision {
    /// No extension rule decided: continue the request.
    Pass,
    /// An extension rule blocks this request.
    Block,
    /// An extension rule explicitly allows this request.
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
        extension_created_tab_url, extension_scheme_host_allowed, host_tick_delay_ms, DnrDecision,
        DnrRequestParts, HOST_TICK_MAX_MS,
    };

    #[test]
    fn extension_created_tab_url_policy_fails_closed() {
        let host = "0123456789abcdef0123456789abcdef";
        assert_eq!(
            extension_created_tab_url(&format!("tessera-extension://{host}/dashboard.html"))
                .map(|url| url.to_string()),
            Some(format!("tessera-extension://{host}/dashboard.html"))
        );
        assert!(extension_created_tab_url("https://example.com/page").is_some());
        assert!(extension_created_tab_url("http://example.com/").is_some());
        assert!(extension_created_tab_url("about:blank").is_some());
        assert!(extension_created_tab_url("javascript:alert(1)").is_none());
        assert!(extension_created_tab_url("file:///C:/Windows/win.ini").is_none());
        assert!(extension_created_tab_url("data:text/html,hi").is_none());
        assert!(extension_created_tab_url("tessera-extension://short/page.html").is_none());
        assert!(extension_created_tab_url("").is_none());
    }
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
        assert!(!run_at_matches(RunBucket::End, "document_idle"));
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

    #[test]
    fn synthetic_extension_tab_ids_round_trip_to_views() {
        use super::{
            background_key_for_tab, background_tab_id, extension_view_for_tab, popup_key_for_tab,
            popup_tab_id,
        };
        use tessera_extensions::host::{ExtKey, ViewId};
        let key = ExtKey(7);
        assert_eq!(background_key_for_tab(background_tab_id(key)), Some(key));
        assert_eq!(popup_key_for_tab(popup_tab_id(key)), Some(key));
        assert_eq!(
            extension_view_for_tab(background_tab_id(key)),
            Some(ViewId::Background(key))
        );
        assert_eq!(
            extension_view_for_tab(popup_tab_id(key)),
            Some(ViewId::Popup(key))
        );
        for ordinary in [0, 1, 42, u64::MAX / 4 - 1] {
            assert_eq!(extension_view_for_tab(ordinary), None);
        }
    }

    #[test]
    fn popup_open_reuses_live_slot_and_recreates_dead_one() {
        use super::{popup_open_action, PopupOpenAction};
        // Normal reopen: same extension slot, browser alive and shown
        // or hidden -> reuse (never create a second browser under the
        // same synthetic tab id).
        assert_eq!(
            popup_open_action(true, false, true, true),
            PopupOpenAction::Reuse
        );
        // Creation still in flight -> just mark visible.
        assert_eq!(
            popup_open_action(true, false, false, true),
            PopupOpenAction::WaitForCreate
        );
        // Different extension slot -> replace.
        assert_eq!(
            popup_open_action(false, false, true, true),
            PopupOpenAction::Create
        );
        // Closed or never-created-but-not-posted slot -> recreate.
        assert_eq!(
            popup_open_action(true, true, true, true),
            PopupOpenAction::Create
        );
        assert_eq!(
            popup_open_action(true, false, false, false),
            PopupOpenAction::Create
        );
    }

    #[test]
    fn host_tick_delay_clamps_to_polling_band() {
        use std::time::{Duration, Instant};
        let now = Instant::now();
        assert_eq!(host_tick_delay_ms(now, None), HOST_TICK_MAX_MS as i64);
        assert_eq!(host_tick_delay_ms(now, Some(now)), 10);
        assert_eq!(
            host_tick_delay_ms(now, Some(now + Duration::from_millis(120))),
            120
        );
        assert_eq!(
            host_tick_delay_ms(now, Some(now + Duration::from_secs(5))),
            HOST_TICK_MAX_MS as i64
        );
        assert_eq!(
            host_tick_delay_ms(now, Some(now - Duration::from_secs(1))),
            10
        );
    }
}
