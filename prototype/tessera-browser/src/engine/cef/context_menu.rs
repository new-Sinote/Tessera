use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, OnceLock};

use cef::{CefString, CefStringUserfree, RunContextMenuCallback};

use crate::engine::cef_state::ModalKind;
use crate::engine::{ContextMenuEvent, UiWaker};

use crate::engine::cef_state::CefState;

use super::permission::{any_modal_pending, claim_tab_modal, refresh_tab_suspension};
use super::{SharedState, ENGINE_SHUTTING_DOWN};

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
#[derive(Default)]
pub(crate) struct ContextMenuRegistry {
    pub(crate) callbacks: Mutex<HashMap<u64, (u64, RunContextMenuCallback)>>,
    pub(crate) suppressed: Mutex<HashMap<u64, usize>>,
}

impl ContextMenuRegistry {
    pub(crate) fn lock_callbacks(
        &self,
    ) -> std::sync::MutexGuard<'_, HashMap<u64, (u64, RunContextMenuCallback)>> {
        crate::engine::cef_state::lock(&self.callbacks)
    }

    pub(crate) fn remove(&self, request_id: u64) -> Option<(u64, RunContextMenuCallback)> {
        self.lock_callbacks().remove(&request_id)
    }

    pub(crate) fn pending_for_tab(&self, tab_id: u64) -> bool {
        self.lock_callbacks()
            .values()
            .any(|(owner, _)| *owner == tab_id)
    }

    pub(crate) fn take_for_tab(&self, tab_id: u64) -> Vec<(u64, RunContextMenuCallback)> {
        let mut callbacks = self.lock_callbacks();
        let ids: Vec<u64> = callbacks
            .iter()
            .filter(|(_, (owner, _))| *owner == tab_id)
            .map(|(id, _)| *id)
            .collect();
        ids.into_iter()
            .filter_map(|id| callbacks.remove(&id).map(|(_, cb)| (id, cb)))
            .collect()
    }

    pub(crate) fn note_suppressed(&self, tab_id: u64) {
        let mut guard = crate::engine::cef_state::lock(&self.suppressed);
        *guard.entry(tab_id).or_insert(0) += 1;
    }

    pub(crate) fn consume_suppressed(&self, tab_id: u64) -> bool {
        let mut guard = crate::engine::cef_state::lock(&self.suppressed);
        match guard.get_mut(&tab_id) {
            Some(count) if *count > 0 => {
                *count -= 1;
                true
            }
            _ => false,
        }
    }
}

/// Count of suppressed run_context_menu invocations per tab (completed
/// immediately with cont(0) because another modal was pending). CEF
/// fires on_context_menu_dismissed for those too, and that callback
/// carries no id — without this counter the dismissed handler could
/// mistake a suppressed invocation's dismissal for the pending menu's
/// and drop the real entry. Tracked on ContextMenuRegistry::suppressed.
pub(crate) fn userfree_to_string(value: &CefStringUserfree) -> String {
    CefString::from(value).to_string()
}

/// Register a custom context menu: store the callback, suspend the tab's
/// child HWND (the egui menu would otherwise be covered), hand the
/// snapshot to the shell. Returns false on shutdown, when another modal
/// is pending for the tab, or when the shell loop is gone (rolled back).
pub(super) fn begin_context_menu(
    state: &CefState,
    tab_id: u64,
    shared: &Arc<Mutex<SharedState>>,
    waker: &UiWaker,
    mut event: ContextMenuEvent,
    callback: &RunContextMenuCallback,
) -> bool {
    if ENGINE_SHUTTING_DOWN.load(Ordering::Acquire) || any_modal_pending(state, tab_id) {
        return false;
    }
    event.request_id = state.next_request_id.fetch_add(1, Ordering::Relaxed);
    state
        .context_menu
        .lock_callbacks()
        .insert(event.request_id, (tab_id, callback.clone()));
    if !claim_tab_modal(shared, ModalKind::ContextMenu) {
        state.context_menu.remove(event.request_id);
        return false;
    }
    let request_id = event.request_id;
    if !waker.context_menu(event) {
        state.context_menu.remove(request_id);
        refresh_tab_suspension(state, tab_id, shared);
        return false;
    }
    true
}
