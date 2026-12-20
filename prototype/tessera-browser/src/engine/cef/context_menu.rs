use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, OnceLock};

use cef::{CefString, CefStringUserfree, RunContextMenuCallback};

use crate::engine::cef_state::ModalKind;
use crate::engine::{ContextMenuEvent, UiWaker};

use super::permission::{any_modal_pending, claim_tab_modal, refresh_tab_suspension};
use super::{SharedState, ENGINE_SHUTTING_DOWN, NEXT_JS_DIALOG_REQUEST};

/// Temporary context-menu probe logging switch (`TESSERA_CONTEXT_PROBE=1`).
static CONTEXT_PROBE: OnceLock<bool> = OnceLock::new();

pub(super) fn context_probe_enabled() -> bool {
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

pub(super) fn lock_context_menu_callbacks(
) -> std::sync::MutexGuard<'static, HashMap<u64, (u64, RunContextMenuCallback)>> {
    let callbacks = CONTEXT_MENU_CALLBACKS.get_or_init(|| Mutex::new(HashMap::new()));
    match callbacks.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

pub(super) fn context_menu_pending(tab_id: u64) -> bool {
    lock_context_menu_callbacks()
        .values()
        .any(|(owner, _)| *owner == tab_id)
}

/// Remove every pending context-menu callback for a tab, returning them
/// with the registry lock already dropped so callback release at the
/// call site cannot re-enter a handler under lock (same rule as the
/// JS-dialog take helper).
pub(super) fn take_context_menus_for_tab(tab_id: u64) -> Vec<(u64, RunContextMenuCallback)> {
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

pub(super) fn note_suppressed_context_menu(tab_id: u64) {
    let counts = CONTEXT_MENU_SUPPRESSED.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = match counts.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    *guard.entry(tab_id).or_insert(0) += 1;
}

pub(super) fn consume_suppressed_context_menu(tab_id: u64) -> bool {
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

pub(crate) fn userfree_to_string(value: &CefStringUserfree) -> String {
    CefString::from(value).to_string()
}

/// Register a custom context menu: store the callback, suspend the tab's
/// child HWND (the egui menu would otherwise be covered), hand the
/// snapshot to the shell. Returns false on shutdown, when another modal
/// is pending for the tab, or when the shell loop is gone (rolled back).
pub(super) fn begin_context_menu(
    tab_id: u64,
    shared: &Arc<Mutex<SharedState>>,
    waker: &UiWaker,
    mut event: ContextMenuEvent,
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
