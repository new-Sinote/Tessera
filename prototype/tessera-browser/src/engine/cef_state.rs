//! Engine-owned state types for the CEF backend (F16).
//!
//! Extracted from `cef.rs` (mechanical move, no behaviour change):
//! the typed load-failure classification (F7) and the single modal
//! owner (F10) are pure value types with no FFI or thread affinity.
//!
//! `CefState` is the engine-owned home created by `CefEngine::new`.
//! The CEF callback registries that remain file-scope `OnceLock`
//! globals in `cef.rs` cannot be moved here yet: CEF invokes those
//! callbacks as free functions on its UI thread, and each handler is
//! constructed with only `(tab_id, shared, waker)` — there is no
//! back-pointer to the `CefEngine` instance. Migrating them requires
//! threading an `Arc<CefState>` through every handler constructor and
//! is a behaviour-risking refactor deferred to a dedicated change;
//! see the F16 commit message.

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

/// Engine-owned state container (F16). Created by `CefEngine::new`
/// and held for the engine's lifetime. The CEF-callback registries
/// that are still file-scope globals (see module docs) will move
/// here once handlers can reach this instance; the field is
/// deliberately empty today so the migration has a single home and
/// the engine owns its state struct from construction.
#[derive(Debug, Default)]
pub struct CefState {}
