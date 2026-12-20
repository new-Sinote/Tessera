use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use super::SharedState;

/// Temporary popup-probe logging switch (`TESSERA_POPUP_PROBE=1`). Logs
/// `on_before_popup` parameters and popup `on_after_created` outcomes to
/// stderr; behavior is unchanged (always returns 0 = CEF default).
static POPUP_PROBE: OnceLock<bool> = OnceLock::new();

pub(super) fn popup_probe_enabled() -> bool {
    *POPUP_PROBE.get_or_init(|| std::env::var_os("TESSERA_POPUP_PROBE").is_some())
}

/// Per-popup `SharedState` awaiting shell adoption (see `on_before_popup`).
/// The popup browser is created by CEF immediately; the shell tab is
/// adopted asynchronously via `UiWaker::open_popup_tab`, and reconcile
/// takes the registered state so both sides share one `SharedState`.
#[derive(Default)]
pub(crate) struct PopupRegistry {
    pub(crate) shared_states: Mutex<HashMap<u64, Arc<Mutex<SharedState>>>>,
    /// popup_id -> (popup_tab_id, opener_tab_id) for abort/close cleanup.
    pub(crate) pending: Mutex<HashMap<::std::os::raw::c_int, (u64, u64)>>,
}

impl PopupRegistry {
    pub(crate) fn lock_shared_states(
        &self,
    ) -> std::sync::MutexGuard<'_, HashMap<u64, Arc<Mutex<SharedState>>>> {
        crate::engine::cef_state::lock(&self.shared_states)
    }

    pub(crate) fn lock_pending(
        &self,
    ) -> std::sync::MutexGuard<'_, HashMap<::std::os::raw::c_int, (u64, u64)>> {
        crate::engine::cef_state::lock(&self.pending)
    }

    pub(crate) fn take_shared(&self, tab_id: u64) -> Option<Arc<Mutex<SharedState>>> {
        self.lock_pending()
            .retain(|_, (popup_tab, _)| *popup_tab != tab_id);
        self.lock_shared_states().remove(&tab_id)
    }

    pub(crate) fn cleanup_registration(&self, tab_id: u64) {
        self.lock_pending()
            .retain(|_, (popup_tab, _)| *popup_tab != tab_id);
        self.lock_shared_states().remove(&tab_id);
    }

    pub(crate) fn cleanup_of_opener(&self, opener_tab_id: u64) {
        let popup_ids: Vec<u64> = self
            .lock_pending()
            .iter()
            .filter(|(_, (_, opener))| *opener == opener_tab_id)
            .map(|(_, (popup_tab, _))| *popup_tab)
            .collect();
        self.lock_pending()
            .retain(|_, (_, opener)| *opener != opener_tab_id);
        let mut shared = self.lock_shared_states();
        for popup_id in popup_ids {
            shared.remove(&popup_id);
        }
    }

    pub(crate) fn register(
        &self,
        popup_tab_id: u64,
        popup_url: &str,
        opener_bounds: Option<(i32, i32, i32, i32)>,
        create_posted: bool,
        private: bool,
        space_key: Option<String>,
    ) -> Arc<Mutex<SharedState>> {
        let shared = Arc::new(Mutex::new(SharedState {
            expected_url: Some(popup_url.to_owned()),
            last_session_url: Some(popup_url.to_owned()),
            create_posted,
            bounds: opener_bounds,
            private,
            space_key,
            ..SharedState::default()
        }));
        self.lock_shared_states()
            .insert(popup_tab_id, Arc::clone(&shared));
        shared
    }
}

pub(super) fn lock_popup_shared_states(
) -> std::sync::MutexGuard<'static, HashMap<u64, Arc<Mutex<SharedState>>>> {
    crate::engine::cef_state::lock(
        &crate::engine::cef_state::process_state()
            .popups
            .shared_states,
    )
}

/// Take a registered popup state for shell adoption (reconcile), also
/// dropping its pending-popup bookkeeping.
pub(super) fn take_popup_shared(tab_id: u64) -> Option<Arc<Mutex<SharedState>>> {
    crate::engine::cef_state::process_state()
        .popups
        .take_shared(tab_id)
}
