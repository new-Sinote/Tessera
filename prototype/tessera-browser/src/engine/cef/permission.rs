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

use super::super::cef_state::ModalKind;
use super::{
    context_menu_pending, lock_js_dialog_callbacks, lock_state, SharedState, ENGINE_SHUTTING_DOWN,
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

pub(super) fn lock_permission_callbacks(
) -> std::sync::MutexGuard<'static, HashMap<u64, PermissionEntry>> {
    crate::engine::cef_state::lock(
        &crate::engine::cef_state::process_state()
            .permissions
            .callbacks,
    )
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
    event.request_id = crate::engine::cef_state::process_state()
        .next_request_id
        .fetch_add(1, Ordering::Relaxed);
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

wrap_permission_handler! {
    pub(super) struct CefPermissionHandler {
        tab_id: u64,
        shared: Arc<Mutex<SharedState>>,
        waker: UiWaker,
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
                let mut callbacks = lock_permission_callbacks();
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
                refresh_tab_suspension(self.tab_id, &self.shared);
                self.waker.permission_cancelled(request_id);
            }
        }
    }
}
