use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, OnceLock};

use cef::rc::Rc;
use cef::{
    wrap_permission_handler, Browser, CefString, Frame, ImplMediaAccessCallback,
    ImplPermissionHandler, ImplPermissionPromptCallback, MediaAccessCallback, PermissionHandler,
    PermissionPromptCallback, PermissionRequestResult, WrapPermissionHandler,
};

use crate::engine::{PermissionPromptEvent, UiWaker};

use super::super::cef_state::{CefState, ModalKind};
use super::{lock_state, SharedState, ENGINE_SHUTTING_DOWN};

/// Temporary permission-probe logging switch (`TESSERA_PERMISSION_PROBE=1`).
static PERMISSION_PROBE: OnceLock<bool> = OnceLock::new();

pub(super) fn permission_probe_enabled() -> bool {
    *PERMISSION_PROBE.get_or_init(|| {
        std::env::var("TESSERA_PERMISSION_PROBE")
            .map(|value| value == "1")
            .unwrap_or(false)
    })
}

pub(crate) enum PermissionCallback {
    Media(MediaAccessCallback),
    Prompt(PermissionPromptCallback),
}

pub(crate) struct PermissionEntry {
    pub(super) tab_id: u64,
    pub(super) cef_prompt_id: Option<u64>,
    // Stored at registration so the answer task conts the ENTRY's mask,
    // never a caller-supplied one (handler-side verification).
    pub(super) permissions: u32,
    pub(super) callback: PermissionCallback,
}

/// Pending permission callbacks by request id. Same lifecycle rules as the
/// JS dialog registry: remove before cont, never execute from the winit
/// thread, exactly-once completion.
#[derive(Default)]
pub(crate) struct PermissionRegistry {
    pub(crate) callbacks: Mutex<HashMap<u64, PermissionEntry>>,
}

impl PermissionRegistry {
    pub(crate) fn lock_callbacks(
        &self,
    ) -> std::sync::MutexGuard<'_, HashMap<u64, PermissionEntry>> {
        crate::engine::cef_state::lock(&self.callbacks)
    }

    pub(crate) fn remove(&self, request_id: u64) -> Option<PermissionEntry> {
        self.lock_callbacks().remove(&request_id)
    }

    pub(crate) fn insert_if_absent_for_tab(&self, request_id: u64, entry: PermissionEntry) -> bool {
        let mut callbacks = self.lock_callbacks();
        if callbacks
            .values()
            .any(|existing| existing.tab_id == entry.tab_id)
        {
            return false;
        }
        callbacks.insert(request_id, entry);
        true
    }

    pub(crate) fn take_for_tab(&self, tab_id: u64) -> Vec<(u64, PermissionEntry)> {
        let mut callbacks = self.lock_callbacks();
        let ids: Vec<u64> = callbacks
            .iter()
            .filter(|(_, entry)| entry.tab_id == tab_id)
            .map(|(id, _)| *id)
            .collect();
        ids.into_iter()
            .filter_map(|id| callbacks.remove(&id).map(|entry| (id, entry)))
            .collect()
    }
}

fn permission_pending_for_tab(state: &CefState, tab_id: u64) -> bool {
    state
        .permissions
        .lock_callbacks()
        .values()
        .any(|entry| entry.tab_id == tab_id)
}

fn js_dialog_pending(state: &CefState, tab_id: u64) -> bool {
    state
        .js_dialogs
        .lock_callbacks()
        .values()
        .any(|(owner, _)| *owner == tab_id)
}

fn context_menu_pending_for(state: &CefState, tab_id: u64) -> bool {
    state.context_menu.pending_for_tab(tab_id)
}

/// F10: is any shell modal (JS dialog, context menu, permission
/// prompt) pending for this tab? The one exclusivity check all three
/// begin paths share.
pub(super) fn any_modal_pending(state: &CefState, tab_id: u64) -> bool {
    js_dialog_pending(state, tab_id)
        || permission_pending_for_tab(state, tab_id)
        || context_menu_pending_for(state, tab_id)
}

/// Claim the tab's single modal slot (F10). False when a different
/// modal kind already owns it.
pub(super) fn claim_tab_modal(shared: &Arc<Mutex<SharedState>>, kind: ModalKind) -> bool {
    lock_state(shared).modal.claim(kind)
}

/// F10 single suspend path: reset the modal owner once no modal
/// registry holds an entry for the tab. Called by every answer,
/// dismissal and rollback path after its registry entry is removed.
pub(super) fn refresh_tab_suspension(
    state: &CefState,
    tab_id: u64,
    shared: &Arc<Mutex<SharedState>>,
) {
    if !any_modal_pending(state, tab_id) {
        lock_state(shared).modal.reset();
    }
}

/// Register a permission prompt: store the callback, suspend the tab's
/// child HWND (same mechanism as JS dialogs), hand the request to the
/// shell. Returns false on shutdown, when another prompt is already
/// pending for the tab, or when the shell event loop is gone (rolled
/// back) — callers then deny via their fallback clone.
pub(super) fn begin_permission_prompt(
    state: &CefState,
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
    if any_modal_pending(state, event.tab_id) {
        return false;
    }
    event.request_id = state.next_request_id.fetch_add(1, Ordering::Relaxed);
    if !state.permissions.insert_if_absent_for_tab(
        event.request_id,
        PermissionEntry {
            tab_id: event.tab_id,
            cef_prompt_id,
            permissions: event.permissions,
            callback,
        },
    ) {
        return false;
    }
    if !claim_tab_modal(shared, ModalKind::Permission) {
        state.permissions.remove(event.request_id);
        return false;
    }
    let request_id = event.request_id;
    let tab_id = event.tab_id;
    if !waker.permission_prompt(event) {
        state.permissions.remove(request_id);
        refresh_tab_suspension(state, tab_id, shared);
        return false;
    }
    true
}

wrap_permission_handler! {
    pub(super) struct CefPermissionHandler {
        tab_id: u64,
        shared: Arc<Mutex<SharedState>>,
        waker: UiWaker,
        state: Arc<CefState>,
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
                &self.state,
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
                &self.state,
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
                let mut callbacks = self.state.permissions.lock_callbacks();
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
                refresh_tab_suspension(&self.state, self.tab_id, &self.shared);
                self.waker.permission_cancelled(request_id);
            }
        }
    }
}
