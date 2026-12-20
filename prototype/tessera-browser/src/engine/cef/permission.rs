use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, OnceLock};

use cef::{MediaAccessCallback, PermissionPromptCallback};

use crate::engine::{PermissionPromptEvent, UiWaker};

use super::super::cef_state::ModalKind;
use super::{
    context_menu_pending, lock_js_dialog_callbacks, lock_state, SharedState, ENGINE_SHUTTING_DOWN,
    NEXT_JS_DIALOG_REQUEST,
};

/// Temporary permission-probe logging switch (`TESSERA_PERMISSION_PROBE=1`).
static PERMISSION_PROBE: OnceLock<bool> = OnceLock::new();

pub(super) fn permission_probe_enabled() -> bool {
    *PERMISSION_PROBE.get_or_init(|| {
        std::env::var("TESSERA_PERMISSION_PROBE")
            .map(|value| value == "1")
            .unwrap_or(false)
    })
}

pub(super) enum PermissionCallback {
    Media(MediaAccessCallback),
    Prompt(PermissionPromptCallback),
}

pub(super) struct PermissionEntry {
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
static PERMISSION_CALLBACKS: OnceLock<Mutex<HashMap<u64, PermissionEntry>>> = OnceLock::new();

pub(super) fn lock_permission_callbacks(
) -> std::sync::MutexGuard<'static, HashMap<u64, PermissionEntry>> {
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
pub(super) fn any_modal_pending(tab_id: u64) -> bool {
    js_dialog_pending(tab_id) || permission_pending_for_tab(tab_id) || context_menu_pending(tab_id)
}

/// Claim the tab's single modal slot (F10). False when a different
/// modal kind already owns it.
pub(super) fn claim_tab_modal(shared: &Arc<Mutex<SharedState>>, kind: ModalKind) -> bool {
    lock_state(shared).modal.claim(kind)
}

/// F10 single suspend path: reset the modal owner once no modal
/// registry holds an entry for the tab. Called by every answer,
/// dismissal and rollback path after its registry entry is removed.
pub(super) fn refresh_tab_suspension(tab_id: u64, shared: &Arc<Mutex<SharedState>>) {
    if !any_modal_pending(tab_id) {
        lock_state(shared).modal.reset();
    }
}

pub(super) fn take_permissions_for_tab(tab_id: u64) -> Vec<(u64, PermissionEntry)> {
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
pub(super) fn begin_permission_prompt(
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
