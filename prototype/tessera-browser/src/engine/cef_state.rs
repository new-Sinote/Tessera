//! Engine-owned state types for the CEF backend (F16).
//!
//! Extracted from `cef.rs` (mechanical move, no behaviour change):
//! the typed load-failure classification (F7) and the single modal
//! owner (F10) are pure value types with no FFI or thread affinity.
//!
//! `CefState` is the engine-owned home created by `CefEngine::new`:
//! one `Arc<CefState>` is held by the engine and cloned into every
//! CEF handler and task, so the registries live exactly as long as
//! the engine. There is no process-wide provider.

/// Typed load failure (F7): classified from CEF error codes so the
/// shell can show a plain-language error page per failure mode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadFailure {
    /// Renderer process terminated (crash / OOM kill), not eviction.
    Crashed { detail: String },
    /// DNS resolution failed (ERR_NAME_NOT_RESOLVED = -105).
    Dns { url: String, detail: String },
    /// Certificate/TLS failure (ERR_CERT_* = -200..-220, -714/-716).
    Tls { url: String, detail: String },
    /// No network / address unreachable / timed out.
    Offline { url: String, detail: String },
    /// Anything else (HTTP-level, aborted-by-policy is filtered earlier).
    Failed { url: String, detail: String },
}

impl LoadFailure {
    /// Short headline for the error page.
    pub fn headline(&self) -> &'static str {
        match self {
            LoadFailure::Crashed { .. } => "This page crashed",
            LoadFailure::Dns { .. } => "Site not found",
            LoadFailure::Tls { .. } => "Secure connection failed",
            LoadFailure::Offline { .. } => "You're offline",
            LoadFailure::Failed { .. } => "Could not load page",
        }
    }

    /// Plain-language explanation (no invented specifics).
    pub fn explanation(&self) -> String {
        match self {
            LoadFailure::Crashed { .. } => {
                "The page's renderer stopped. Your other tabs are unaffected — reload to try again.".to_owned()
            }
            LoadFailure::Dns { .. } => {
                "Tessera could not find this site's address. Check the spelling, or your connection, then try again.".to_owned()
            }
            LoadFailure::Tls { .. } => {
                "The site's security certificate could not be verified, so Tessera did not load it. This can mean a misconfigured or impersonated site.".to_owned()
            }
            LoadFailure::Offline { .. } => {
                "Tessera could not reach the network. Check your connection, then try again.".to_owned()
            }
            LoadFailure::Failed { .. } => {
                "The page could not be loaded. Try again, or check the address.".to_owned()
            }
        }
    }

    pub fn url(&self) -> &str {
        match self {
            LoadFailure::Crashed { .. } => "",
            LoadFailure::Dns { url, .. }
            | LoadFailure::Tls { url, .. }
            | LoadFailure::Offline { url, .. }
            | LoadFailure::Failed { url, .. } => url,
        }
    }

    pub fn detail(&self) -> &str {
        match self {
            LoadFailure::Crashed { detail }
            | LoadFailure::Dns { detail, .. }
            | LoadFailure::Tls { detail, .. }
            | LoadFailure::Offline { detail, .. }
            | LoadFailure::Failed { detail, .. } => detail,
        }
    }
}

/// Classify a CEF error code into a typed failure (F7). Pure; tested.
pub fn classify_load_error(code: i32, url: String, detail: String) -> LoadFailure {
    match code {
        -105 => LoadFailure::Dns { url, detail },
        -106 | -109 | -118 | -21 | -7 => LoadFailure::Offline { url, detail },
        -220..=-200 | -714 | -716 => LoadFailure::Tls { url, detail },
        _ => LoadFailure::Failed { url, detail },
    }
}

/// Which shell modal currently owns a tab's child HWND (F10).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModalKind {
    JsDialog,
    ContextMenu,
    Permission,
}

/// Single modal owner for a tab (F10): one counter + kind gating child
/// visibility and page focus for JS dialogs, context menus and
/// permission prompts. Replaces the parallel `dialog_suspended` bool
/// writes. MISTAKES #41 class: while active, the hidden child must
/// never (re)take OS focus, and releasing one modal must not unsuspend
/// while another claim is still held (count > 0).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ModalOwner {
    kind: Option<ModalKind>,
    count: u32,
}

impl ModalOwner {
    /// Claim the slot. Same-kind re-claim increments the counter; a
    /// different kind while held is refused (returns false, no change).
    pub fn claim(&mut self, kind: ModalKind) -> bool {
        match self.kind {
            None if self.count == 0 => {
                self.kind = Some(kind);
                self.count = 1;
                true
            }
            Some(held) if held == kind => {
                self.count += 1;
                true
            }
            _ => false,
        }
    }

    /// Release one claim of `kind`; mismatched/absent releases are no-ops.
    pub fn release(&mut self, kind: ModalKind) {
        if self.kind != Some(kind) || self.count == 0 {
            return;
        }
        self.count -= 1;
        if self.count == 0 {
            self.kind = None;
        }
    }

    pub fn reset(&mut self) {
        *self = ModalOwner::default();
    }

    pub fn is_active(&self) -> bool {
        self.count > 0
    }

    pub fn kind(&self) -> Option<ModalKind> {
        self.kind
    }

    pub fn count(&self) -> u32 {
        self.count
    }

    /// MISTAKES #41: page focus eligibility is blocked while modal active.
    pub fn blocks_page_focus(&self) -> bool {
        self.is_active()
    }
}

/// Whether a tab's native CEF child should be visible right now.
///
/// The child must stay visible behind the shell's context menu popup
/// (the menu is a separate top-level window, so hiding the child only
/// exposes the transparent GPUI backdrop). JS dialogs and permission
/// prompts still hide it so the shell dialog owns the content area,
/// page errors keep the shell's error page visible, and non-web tabs
/// have no CEF child to show. Extension popups no longer hide tab
/// children either: the popup is its own child raised above them.
pub fn tab_child_visible(
    is_web: bool,
    in_active_or_pane: bool,
    modal_kind: Option<ModalKind>,
    error_suspended: bool,
) -> bool {
    is_web
        && in_active_or_pane
        && !error_suspended
        && matches!(modal_kind, None | Some(ModalKind::ContextMenu))
}

/// Focus arriving on a non-popup browser while the extension popup is
/// open means the press landed in the page: dismiss the popup. Focus
/// on the popup's own browser (or while the popup is closed) leaves it.
pub fn focus_should_dismiss_ext_popup(ext_popup_open: bool, is_popup_browser: bool) -> bool {
    ext_popup_open && !is_popup_browser
}

use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, AtomicU64, AtomicUsize};
use std::sync::{Arc, Mutex, MutexGuard};

use super::cef::context_menu::ContextMenuRegistry;
use super::cef::contexts::ContextRegistry;
use super::cef::dialogs::JsDialogRegistry;
use super::cef::downloads::DownloadRegistry;
use super::cef::permission::PermissionRegistry;
use super::cef::popup::PopupRegistry;
use super::cef::request::CertRegistry;

/// Poison-recovering mutex lock (the pattern every CEF registry used
/// inline): a poisoned registry stays usable instead of wedging the
/// CEF UI thread.
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    match mutex.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// Lifecycle counters (F16): native-browser lifetime and shutdown
/// signalling shared between the engine and CEF handlers/tasks.
#[derive(Debug, Default)]
pub(crate) struct LifecycleCounters {
    pub(crate) open_browsers: AtomicUsize,
    /// Total `do_close` calls received; shutdown waits for one per closing tab
    /// before destroying the parent window (see `CefEngine::shutdown`).
    pub(crate) do_close_count: AtomicUsize,
    /// Set once app shutdown begins. Mid-run tab closes destroy their CEF child
    /// HWND in `do_close`; during shutdown the parent-destruction path owns it.
    pub(crate) shutting_down: AtomicBool,
}

/// Engine-owned state container (F16). Created once by
/// `CefEngine::new` and held in an `Arc` for the engine's lifetime;
/// handlers and tasks receive clones of that `Arc`.
pub(crate) struct CefState {
    pub(crate) js_dialogs: JsDialogRegistry,
    pub(crate) permissions: PermissionRegistry,
    pub(crate) context_menu: ContextMenuRegistry,
    pub(crate) popups: PopupRegistry,
    pub(crate) downloads: DownloadRegistry,
    pub(crate) contexts: ContextRegistry,
    pub(crate) certs: CertRegistry,
    /// WebExtension host (Task 5): the Ren-ported runtime. `None` until
    /// the first `with_host`/`ensure_host` call on the CEF UI thread;
    /// the `Mutex` only serializes construction — all host mutation
    /// happens on the CEF UI thread (handler affinity), so the guard
    /// is never held across CEF calls that could re-enter.
    pub(crate) extensions: Mutex<Option<Arc<std::sync::Mutex<tessera_extensions::host::Host>>>>,
    /// `tessera-extension://` resources shared with handler threads.
    pub(crate) extension_resources: Mutex<Option<Arc<tessera_extensions::host::Resources>>>,
    /// Extension popup browser `SharedState` (Task 7): published by
    /// `create_popup_browser` so show/hide finds it without the
    /// engine tab table. `None` until the first popup opens.
    pub(crate) ext_popup_shared: Mutex<Option<Arc<Mutex<super::cef::SharedState>>>>,
    /// Synthetic tab id of the live extension popup (0 = none).
    pub(crate) ext_popup_tab_id: AtomicU64,
    /// Mirrors `CefEngine::ext_popup_open` for CEF handlers: true while
    /// the extension action popup is open. Focus arriving on a regular
    /// tab browser meanwhile means the user pressed in the page, so
    /// `CefFocusHandler` asks the shell to dismiss the popup. Release on
    /// publish / Acquire on read.
    pub(crate) ext_popup_open: AtomicBool,
    /// Hidden background browsers by extension key (Task 9 lifecycle):
    /// lets `stop_background` mark the exact shared state closed before
    /// closing it, and lets a later lazy start reuse/replace it safely.
    pub(crate) ext_background_shared: Mutex<
        std::collections::HashMap<
            tessera_extensions::host::ExtKey,
            Arc<Mutex<super::cef::SharedState>>,
        >,
    >,
    /// Session-tab snapshot for `BrowserOps::tabs()` (Task 7): the
    /// winit-thread engine publishes ordered `TabInfo`s here on every
    /// reconcile/feedback pass; CEF-UI-thread host calls read it.
    /// Empty until the first publish (extension pages then see no
    /// tabs — honest, never faked).
    /// One-shot CEF-UI-thread maintenance timer for the extension host:
    /// true while a `HostTickTask` is pending so startup, install,
    /// enable, uninstall, and the tick's own reschedule share exactly
    /// one timer chain.
    pub(crate) ext_tick_armed: AtomicBool,
    pub(crate) ext_tab_snapshot: Mutex<Vec<tessera_extensions::host::TabInfo>>,
    /// Phase 6E: per-host Shields overrides (read-only snapshot
    /// synced from the shell at engine init; empty = defaults).
    /// The CEF UI thread only reads `disable_param_stripping`.
    pub(crate) shields:
        Mutex<std::collections::HashMap<String, crate::core::shields::SiteShieldsOverride>>,
    /// Opt-in Prism sidecar handoff for eligible public GET downloads.
    /// Synced from shell settings; the download handler only reads it.
    pub(crate) prism_downloads: AtomicBool,
    pub(crate) lifecycle: LifecycleCounters,
    pub(crate) next_request_id: AtomicU64,
    /// CEF identifier of the dedicated welcome browser (0 = none yet).
    /// Recorded on the UI thread at `on_after_created`, read by the
    /// scheme factory gate; cleared at `on_before_close`.
    pub(crate) welcome_browser_id: AtomicI32,
    /// Validated welcome-page actions waiting for the shell to drain
    /// (`Engine::take_welcome_actions`). Pushed on the CEF UI thread by
    /// the scheme factory; the guard is dropped before the wake.
    pub(crate) welcome_actions:
        Mutex<std::collections::VecDeque<crate::core::welcome_action::WelcomeAction>>,
    /// Host-fetched welcome Essentials favicons (PNG bytes by
    /// normalized host), served at `/favicon/<host>` after bundled
    /// starters. Memory-only, capped at [`MAX_WELCOME_FAVICONS`].
    pub(crate) welcome_favicons: Mutex<std::collections::HashMap<String, Vec<u8>>>,
    /// Hosts with a CEF `download_image` fetch currently in flight
    /// (dedupes repeated adds; cleared by the fetch callback).
    /// Maps host -> generation token of the claiming fetch, so a
    /// stale callback can only release its own slot (Task 9).
    pub(crate) welcome_favicon_inflight: Mutex<std::collections::HashMap<String, u64>>,
    /// Shell waker published by the engine at construction (before CEF
    /// init registers the scheme factory), so factory-created actions
    /// can wake the shell. `None` only in preflight helper states that
    /// never register the factory.
    pub(crate) waker: Mutex<Option<super::UiWaker>>,
    /// Top-level shell parent HWND published before CEF init. CEF
    /// handlers (context-initialized extension install, bridge prompt
    /// answering) construct `CefOps` off this value so background/page
    /// browsers they start parent to the real shell window instead of a
    /// null HWND (which made background creation fail silently).
    pub(crate) parent_hwnd: AtomicIsize,
}

impl Default for CefState {
    fn default() -> Self {
        Self {
            js_dialogs: JsDialogRegistry::default(),
            permissions: PermissionRegistry::default(),
            context_menu: ContextMenuRegistry::default(),
            popups: PopupRegistry::default(),
            downloads: DownloadRegistry::default(),
            contexts: ContextRegistry::default(),
            certs: CertRegistry::default(),
            extensions: Mutex::new(None),
            extension_resources: Mutex::new(None),
            ext_popup_shared: Mutex::new(None),
            ext_popup_tab_id: AtomicU64::new(0),
            ext_popup_open: AtomicBool::new(false),
            ext_background_shared: Mutex::new(std::collections::HashMap::new()),
            ext_tick_armed: AtomicBool::new(false),
            ext_tab_snapshot: Mutex::new(Vec::new()),
            shields: Mutex::new(std::collections::HashMap::new()),
            prism_downloads: AtomicBool::new(false),
            lifecycle: LifecycleCounters::default(),
            next_request_id: AtomicU64::new(1),
            welcome_browser_id: AtomicI32::new(0),
            welcome_actions: Mutex::new(std::collections::VecDeque::new()),
            welcome_favicons: Mutex::new(std::collections::HashMap::new()),
            welcome_favicon_inflight: Mutex::new(std::collections::HashMap::new()),
            waker: Mutex::new(None),
            parent_hwnd: AtomicIsize::new(0),
        }
    }
}

/// Cap on validated welcome actions awaiting shell drain. The page
/// sends discrete preview events (radio changes) and the shell drains
/// on every wake, so 64 is a wide margin; beyond that the shell is
/// wedged and dropping the newest action beats growing memory without
/// bound on the CEF UI thread.
pub(crate) const WELCOME_ACTION_QUEUE_CAP: usize = 64;

/// Cap on cached host-fetched welcome favicons. Each entry is already
/// bounded by the PNG size cap (`MAX_ICON_PNG_BYTES`); this caps the
/// host count so a long welcome session cannot grow the cache without
/// bound. New hosts past the cap are refused (letter fallback).
pub(crate) const MAX_WELCOME_FAVICONS: usize = 64;

impl CefState {
    /// Queue one validated welcome action for the shell. Returns
    /// `false` (action dropped, queue unchanged) when the queue is
    /// already at [`WELCOME_ACTION_QUEUE_CAP`] — drop-newest, so the
    /// oldest pending action (often the terminal one) still lands.
    pub(crate) fn push_welcome_action(
        &self,
        action: crate::core::welcome_action::WelcomeAction,
    ) -> bool {
        let mut queue = lock(&self.welcome_actions);
        if queue.len() >= WELCOME_ACTION_QUEUE_CAP {
            return false;
        }
        queue.push_back(action);
        true
    }

    /// Clear the recorded welcome browser id only when the closing
    /// browser is the recorded one (Task 4 ruling 6). A stale close
    /// from a superseded welcome browser must not evict a newer
    /// welcome browser's id. Returns whether the id was cleared.
    pub(crate) fn clear_welcome_browser_id(&self, closing_id: i32) -> bool {
        use std::sync::atomic::Ordering;
        if closing_id == 0 {
            return false;
        }
        self.welcome_browser_id
            .compare_exchange(closing_id, 0, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
    }

    /// Cached host-fetched favicon bytes for `host`, if any.
    pub(crate) fn welcome_favicon(&self, host: &str) -> Option<Vec<u8>> {
        lock(&self.welcome_favicons).get(host).cloned()
    }

    /// Store fetched favicon bytes. Returns `false` (nothing stored)
    /// when the cache is at [`MAX_WELCOME_FAVICONS`] and `host` is new;
    /// refreshing an existing host always succeeds.
    pub(crate) fn cache_welcome_favicon(&self, host: &str, bytes: Vec<u8>) -> bool {
        let mut cache = lock(&self.welcome_favicons);
        if !cache.contains_key(host) && cache.len() >= MAX_WELCOME_FAVICONS {
            return false;
        }
        cache.insert(host.to_owned(), bytes);
        true
    }

    /// Claim the in-flight slot for `host`, returning its generation
    /// token. Returns `None` when the host is already cached or a
    /// fetch is already running for it.
    pub(crate) fn begin_welcome_favicon_fetch(&self, host: &str) -> Option<u64> {
        use std::sync::atomic::Ordering;
        if self.welcome_favicon(host).is_some() {
            return None;
        }
        let mut inflight = lock(&self.welcome_favicon_inflight);
        if inflight.contains_key(host) {
            return None;
        }
        let generation = self.next_request_id.fetch_add(1, Ordering::Relaxed);
        inflight.insert(host.to_owned(), generation);
        Some(generation)
    }

    /// Release the in-flight slot for `host` only when `generation`
    /// is the current claim, so a stale callback cannot release a
    /// newer fetch's slot (fetch finished or failed, so a later add
    /// may retry). Returns whether the slot was released.
    pub(crate) fn finish_welcome_favicon_fetch(&self, host: &str, generation: u64) -> bool {
        let mut inflight = lock(&self.welcome_favicon_inflight);
        if inflight.get(host) == Some(&generation) {
            inflight.remove(host);
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::Ordering;

    #[test]
    fn cef_state_instances_have_independent_registries() {
        let first = CefState::default();
        let second = CefState::default();
        lock(&first.certs.denied).insert("example.com".to_owned());
        assert!(lock(&first.certs.denied).contains("example.com"));
        assert!(!lock(&second.certs.denied).contains("example.com"));
        assert_eq!(first.next_request_id.fetch_add(1, Ordering::Relaxed), 1);
        assert_eq!(first.next_request_id.fetch_add(1, Ordering::Relaxed), 2);
        assert_eq!(second.next_request_id.fetch_add(1, Ordering::Relaxed), 1);
    }

    #[test]
    fn tab_child_visible_only_for_active_web_page_without_blocking_modal() {
        use super::{tab_child_visible, ModalKind};

        // Normal page content: visible.
        assert!(tab_child_visible(true, true, None, false));
        // Context menu is a separate popup window; keep the page visible.
        assert!(tab_child_visible(
            true,
            true,
            Some(ModalKind::ContextMenu),
            false
        ));
        // JS dialogs and permission prompts hide the child.
        assert!(!tab_child_visible(
            true,
            true,
            Some(ModalKind::JsDialog),
            false
        ));
        assert!(!tab_child_visible(
            true,
            true,
            Some(ModalKind::Permission),
            false
        ));
        // Error page and non-web internal pages own the content area.
        assert!(!tab_child_visible(true, true, None, true));
        assert!(!tab_child_visible(false, true, None, false));
        assert!(!tab_child_visible(true, false, None, false));
        // Even behind a context menu, the hidden gates win.
        assert!(!tab_child_visible(
            true,
            false,
            Some(ModalKind::ContextMenu),
            false
        ));
        assert!(!tab_child_visible(
            true,
            true,
            Some(ModalKind::ContextMenu),
            true
        ));
    }

    #[test]
    fn ext_popup_dismiss_requires_open_popup_and_non_popup_browser() {
        use super::focus_should_dismiss_ext_popup;
        assert!(!focus_should_dismiss_ext_popup(false, false));
        assert!(!focus_should_dismiss_ext_popup(false, true));
        assert!(focus_should_dismiss_ext_popup(true, false));
        assert!(!focus_should_dismiss_ext_popup(true, true));
    }

    #[test]
    fn ext_popup_open_flag_defaults_false_and_is_independent_per_engine() {
        let first = CefState::default();
        let second = CefState::default();
        assert!(!first.ext_popup_open.load(Ordering::Acquire));
        first.ext_popup_open.store(true, Ordering::Release);
        assert!(first.ext_popup_open.load(Ordering::Acquire));
        assert!(!second.ext_popup_open.load(Ordering::Acquire));
    }

    #[test]
    fn welcome_browser_id_compare_clears_only_for_closing_browser() {
        // Task 4 ruling (Task 1 lifecycle hardening): on_before_close
        // clears the recorded welcome id only when the closing
        // browser is the recorded one — a stale close must not evict
        // a newer welcome browser.
        let state = CefState::default();
        state.welcome_browser_id.store(7, Ordering::Release);
        assert!(
            !state.clear_welcome_browser_id(9),
            "a different browser closing must not clear"
        );
        assert_eq!(state.welcome_browser_id.load(Ordering::Acquire), 7);
        assert!(state.clear_welcome_browser_id(7), "owner close clears");
        assert_eq!(state.welcome_browser_id.load(Ordering::Acquire), 0);
        assert!(
            !state.clear_welcome_browser_id(7),
            "clearing an already-empty id is a no-op"
        );
    }

    #[test]
    fn welcome_favicon_cache_bounds_and_inflight_dedup() {
        let state = CefState::default();
        let generation = state
            .begin_welcome_favicon_fetch("news.ycombinator.com")
            .expect("first fetch claims the slot");
        assert!(
            state
                .begin_welcome_favicon_fetch("news.ycombinator.com")
                .is_none(),
            "second fetch while in flight is deduped"
        );
        assert!(state.cache_welcome_favicon("news.ycombinator.com", vec![1, 2, 3]));
        assert!(state.finish_welcome_favicon_fetch("news.ycombinator.com", generation));
        assert_eq!(
            state.welcome_favicon("news.ycombinator.com"),
            Some(vec![1, 2, 3])
        );
        assert!(
            state
                .begin_welcome_favicon_fetch("news.ycombinator.com")
                .is_none(),
            "cached host needs no fetch"
        );
        // Bound: past the cap new hosts are refused; existing may refresh.
        let state = CefState::default();
        for i in 0..MAX_WELCOME_FAVICONS {
            assert!(state.cache_welcome_favicon(&format!("h{i}.example.com"), vec![1]));
        }
        assert!(!state.cache_welcome_favicon("overflow.example.com", vec![1]));
        assert!(
            state.cache_welcome_favicon("h0.example.com", vec![2]),
            "existing host may refresh its bytes"
        );
        assert_eq!(state.welcome_favicon("h0.example.com"), Some(vec![2]));
    }

    #[test]
    fn welcome_favicon_inflight_slot_releases_only_for_its_generation() {
        // Task 9 carried minor: a stale fetch callback must not
        // release a newer fetch's in-flight slot for the same host.
        let state = CefState::default();
        let first = state
            .begin_welcome_favicon_fetch("news.ycombinator.com")
            .expect("first fetch claims the slot");
        assert!(
            state
                .begin_welcome_favicon_fetch("news.ycombinator.com")
                .is_none(),
            "second fetch while in flight is deduped"
        );
        assert!(
            !state.finish_welcome_favicon_fetch("news.ycombinator.com", first + 999),
            "a foreign generation must not release the slot"
        );
        assert!(
            state
                .begin_welcome_favicon_fetch("news.ycombinator.com")
                .is_none(),
            "slot still held after foreign finish"
        );
        assert!(
            state.finish_welcome_favicon_fetch("news.ycombinator.com", first),
            "owning generation releases the slot"
        );
        let second = state
            .begin_welcome_favicon_fetch("news.ycombinator.com")
            .expect("slot free after owner finish");
        assert_ne!(second, first, "each claim is a fresh generation");
    }

    #[test]
    fn welcome_action_queue_caps_and_drops_newest() {
        use crate::core::welcome_action::WelcomeAction;
        let state = CefState::default();
        for i in 0..WELCOME_ACTION_QUEUE_CAP {
            assert!(
                state.push_welcome_action(WelcomeAction::PreviewPreset(format!("p{i}"))),
                "push {i} fits"
            );
        }
        assert!(
            !state.push_welcome_action(WelcomeAction::Skip),
            "overflow push is dropped (newest), never queued"
        );
        let queue = lock(&state.welcome_actions);
        assert_eq!(queue.len(), WELCOME_ACTION_QUEUE_CAP);
        assert_eq!(
            queue.front(),
            Some(&WelcomeAction::PreviewPreset("p0".to_owned())),
            "oldest retained"
        );
        assert!(
            queue.iter().all(|action| *action != WelcomeAction::Skip),
            "the dropped newest action is absent"
        );
    }
}
