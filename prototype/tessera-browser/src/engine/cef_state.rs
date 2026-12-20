//! Engine-owned state types for the CEF backend (F16).
//!
//! Extracted from `cef.rs` (mechanical move, no behaviour change):
//! the typed load-failure classification (F7) and the single modal
//! owner (F10) are pure value types with no FFI or thread affinity.
//!
//! `CefState` is the engine-owned home created by `CefEngine::new`.
//! The CEF callback registries now live here (F16 slice 1): the
//! existing free functions in the owning `cef::*` modules delegate to
//! the process-wide `CefState` from `process_state()`, so handler
//! constructors and call sites are unchanged. Threading an
//! `Arc<CefState>` through every handler constructor is a later
//! slice; the lifecycle globals move here after that.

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

use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use super::cef::context_menu::ContextMenuRegistry;
use super::cef::contexts::ContextRegistry;
use super::cef::dialogs::JsDialogRegistry;
use super::cef::downloads::DownloadRegistry;
use super::cef::network::AdblockRegistry;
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

/// Lifecycle counters (F16): the process-wide open-browser /
/// do-close / shutting-down globals move here in a later slice; this
/// slice only makes the counters constructible inside `CefState`.
#[allow(dead_code)]
#[derive(Debug, Default)]
pub(crate) struct LifecycleCounters {
    pub(crate) open_browsers: AtomicUsize,
    pub(crate) do_close_count: AtomicUsize,
    pub(crate) shutting_down: AtomicBool,
}

/// Engine-owned state container (F16). Created by `CefEngine::new`
/// and held for the engine's lifetime; the registry fields are also
/// reachable process-wide via `process_state()` (F16 slice 1) so the
/// existing free-function registry accessors delegate here without
/// handler-constructor changes.
pub(crate) struct CefState {
    pub(crate) js_dialogs: JsDialogRegistry,
    pub(crate) permissions: PermissionRegistry,
    pub(crate) context_menu: ContextMenuRegistry,
    pub(crate) popups: PopupRegistry,
    pub(crate) downloads: DownloadRegistry,
    pub(crate) contexts: ContextRegistry,
    pub(crate) certs: CertRegistry,
    pub(crate) adblock: AdblockRegistry,
    #[allow(dead_code)] // read from F16 slice 4 (lifecycle globals)
    pub(crate) lifecycle: LifecycleCounters,
    pub(crate) next_request_id: AtomicU64,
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
            adblock: AdblockRegistry::default(),
            lifecycle: LifecycleCounters::default(),
            next_request_id: AtomicU64::new(1),
        }
    }
}

/// Process-wide `CefState` (F16 slice 1): the single instance every
/// delegated registry accessor reaches. `CefEngine` holds an `Arc`
/// clone of this same instance.
static PROCESS_STATE: OnceLock<Arc<CefState>> = OnceLock::new();

pub(crate) fn process_state() -> &'static CefState {
    PROCESS_STATE.get_or_init(|| Arc::new(CefState::default()))
}

pub(crate) fn process_state_arc() -> Arc<CefState> {
    Arc::clone(PROCESS_STATE.get_or_init(|| Arc::new(CefState::default())))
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
}
