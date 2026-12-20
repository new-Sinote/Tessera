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
static POPUP_SHARED_STATES: OnceLock<Mutex<HashMap<u64, Arc<Mutex<SharedState>>>>> =
    OnceLock::new();

/// popup_id -> (popup_tab_id, opener_tab_id) for abort/close cleanup.
static POPUP_PENDING: OnceLock<Mutex<HashMap<::std::os::raw::c_int, (u64, u64)>>> = OnceLock::new();

fn popup_shared_states() -> &'static Mutex<HashMap<u64, Arc<Mutex<SharedState>>>> {
    POPUP_SHARED_STATES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn popup_pending() -> &'static Mutex<HashMap<::std::os::raw::c_int, (u64, u64)>> {
    POPUP_PENDING.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(super) fn lock_popup_shared_states(
) -> std::sync::MutexGuard<'static, HashMap<u64, Arc<Mutex<SharedState>>>> {
    match popup_shared_states().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

pub(super) fn lock_popup_pending(
) -> std::sync::MutexGuard<'static, HashMap<::std::os::raw::c_int, (u64, u64)>> {
    match popup_pending().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// Take a registered popup state for shell adoption (reconcile), also
/// dropping its pending-popup bookkeeping.
pub(super) fn take_popup_shared(tab_id: u64) -> Option<Arc<Mutex<SharedState>>> {
    lock_popup_pending().retain(|_, (popup_tab, _)| *popup_tab != tab_id);
    lock_popup_shared_states().remove(&tab_id)
}

/// Drop pending/state registrations for a popup tab (abort/close paths).
pub(super) fn cleanup_popup_registration(tab_id: u64) {
    lock_popup_pending().retain(|_, (popup_tab, _)| *popup_tab != tab_id);
    lock_popup_shared_states().remove(&tab_id);
}

/// Drop registrations for popups whose opener just closed. Their creation
/// either already failed (abort may still arrive later and must find
/// nothing) or is about to be aborted; keeping the shared state would leak
/// one Arc per occurrence.
pub(super) fn cleanup_popups_of_opener(opener_tab_id: u64) {
    let popup_ids: Vec<u64> = lock_popup_pending()
        .iter()
        .filter(|(_, (_, opener))| *opener == opener_tab_id)
        .map(|(_, (popup_tab, _))| *popup_tab)
        .collect();
    lock_popup_pending().retain(|_, (_, opener)| *opener != opener_tab_id);
    let mut shared = lock_popup_shared_states();
    for popup_id in popup_ids {
        shared.remove(&popup_id);
    }
}

/// Register the shared state for a soon-to-be-adopted popup tab and return
/// it. `create_posted` is true when CEF itself is creating the browser
/// right now (`on_before_popup`, so reconcile must not queue a second
/// creation) and false when the shell's normal create path will create
/// it after adoption (`on_open_urlfrom_tab`).
pub(super) fn register_popup_shared_state(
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
    lock_popup_shared_states().insert(popup_tab_id, Arc::clone(&shared));
    shared
}
