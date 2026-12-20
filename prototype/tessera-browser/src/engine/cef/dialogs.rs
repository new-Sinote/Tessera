use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use cef::JsdialogCallback;

use crate::engine::{JsDialogEvent, UiWaker};

use super::permission::{any_modal_pending, claim_tab_modal, refresh_tab_suspension};
use super::{SharedState, ENGINE_SHUTTING_DOWN};
use crate::engine::cef_state::ModalKind;

/// Pending custom JS dialog callbacks: request_id -> (tab_id, callback).
/// The callback is a refcounted CEF continuation (Clone + Send); it is
/// removed from the map before any `cont` runs (answer task or reset
/// completion), so a continuation that synchronously re-enters a handler
/// cannot deadlock on the registry lock. Entries CEF dismisses itself
/// (dialog-closed/close paths) are dropped without cont — CEF has
/// already resolved those.
static JS_DIALOG_CALLBACKS: OnceLock<Mutex<HashMap<u64, (u64, JsdialogCallback)>>> =
    OnceLock::new();
pub(crate) static NEXT_JS_DIALOG_REQUEST: AtomicU64 = AtomicU64::new(1);

pub(super) fn lock_js_dialog_callbacks(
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
pub(super) fn begin_js_dialog(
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
pub(super) fn take_js_dialogs_for_tab(tab_id: u64) -> Vec<(u64, JsdialogCallback)> {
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

pub(super) fn dialog_probe_enabled() -> bool {
    *DIALOG_PROBE.get_or_init(|| std::env::var_os("TESSERA_DIALOG_PROBE").is_some())
}
