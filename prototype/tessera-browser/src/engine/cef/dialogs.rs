use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, OnceLock};

use cef::rc::Rc;
use cef::{
    wrap_jsdialog_handler, Browser, CefString, ImplJsdialogCallback, ImplJsdialogHandler,
    JsdialogCallback, JsdialogHandler, JsdialogType, WrapJsdialogHandler,
};

use crate::engine::{JsDialogEvent, JsDialogKind, UiWaker};

use super::permission::{any_modal_pending, claim_tab_modal, refresh_tab_suspension};
use super::SharedState;
use crate::engine::cef_state::{CefState, ModalKind};

/// Pending custom JS dialog callbacks: request_id -> (tab_id, callback).
/// The callback is a refcounted CEF continuation (Clone + Send); it is
/// removed from the map before any `cont` runs (answer task or reset
/// completion), so a continuation that synchronously re-enters a handler
/// cannot deadlock on the registry lock. Entries CEF dismisses itself
/// (dialog-closed/close paths) are dropped without cont — CEF has
/// already resolved those.
#[derive(Default)]
pub(crate) struct JsDialogRegistry {
    pub(crate) callbacks: Mutex<HashMap<u64, (u64, JsdialogCallback)>>,
}

impl JsDialogRegistry {
    pub(crate) fn lock_callbacks(
        &self,
    ) -> std::sync::MutexGuard<'_, HashMap<u64, (u64, JsdialogCallback)>> {
        crate::engine::cef_state::lock(&self.callbacks)
    }

    pub(crate) fn remove(&self, request_id: u64) -> Option<(u64, JsdialogCallback)> {
        self.lock_callbacks().remove(&request_id)
    }

    /// Remove every pending dialog callback for a tab (reset/close paths).
    /// Returns them with the lock already dropped by the caller taking the
    /// returned vec, so `cont` calls made afterwards cannot deadlock.
    pub(crate) fn take_for_tab(&self, tab_id: u64) -> Vec<(u64, JsdialogCallback)> {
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
}

/// Register a custom JS dialog: store the callback clone, suspend the
/// tab's child HWND, and hand the request to the shell. Returns false when
/// there is no callback to continue or a dialog is already pending for the
/// tab (the caller then suppresses/falls back instead).
pub(super) fn begin_js_dialog(
    state: &CefState,
    tab_id: u64,
    shared: &Arc<Mutex<SharedState>>,
    waker: &UiWaker,
    mut event: JsDialogEvent,
    callback: Option<&mut JsdialogCallback>,
) -> bool {
    let Some(callback) = callback else {
        return false;
    };
    if state.lifecycle.shutting_down.load(Ordering::Acquire) {
        return false;
    }
    // Cross-registry exclusivity (F10, see begin_permission_prompt).
    if any_modal_pending(state, tab_id) {
        return false;
    }
    event.request_id = state.next_request_id.fetch_add(1, Ordering::Relaxed);
    {
        // Single lock acquisition for check-then-insert. (CEF serializes
        // these handlers on its UI thread, but one guard makes the
        // invariant local instead of relying on that.)
        let mut callbacks = state.js_dialogs.lock_callbacks();
        if callbacks.values().any(|(owner, _)| *owner == tab_id) {
            return false;
        }
        callbacks.insert(event.request_id, (tab_id, callback.clone()));
    }
    if !claim_tab_modal(shared, ModalKind::JsDialog) {
        state.js_dialogs.lock_callbacks().remove(&event.request_id);
        return false;
    }
    let request_id = event.request_id;
    if !waker.js_dialog(event) {
        // Event loop already gone: roll back so renderer JS is not left
        // blocked on a dialog nobody will ever present or answer.
        state.js_dialogs.lock_callbacks().remove(&request_id);
        refresh_tab_suspension(state, tab_id, shared);
        return false;
    }
    true
}

/// Temporary dialog-probe logging switch (`TESSERA_DIALOG_PROBE=1`).
static DIALOG_PROBE: OnceLock<bool> = OnceLock::new();

pub(super) fn dialog_probe_enabled() -> bool {
    *DIALOG_PROBE.get_or_init(|| std::env::var_os("TESSERA_DIALOG_PROBE").is_some())
}

/// Extension bridge switch: `TESSERA_EXT_DISABLE=1` turns off
/// synchronous bridge-prompt answering (escape hatch; normal
/// page prompts are unaffected either way).
static EXT_DISABLED: OnceLock<bool> = OnceLock::new();

pub(super) fn ext_disabled() -> bool {
    *EXT_DISABLED.get_or_init(|| std::env::var_os("TESSERA_EXT_DISABLE").is_some())
}

wrap_jsdialog_handler! {
    pub(super) struct CefJsDialogHandler {
        tab_id: u64,
        shared: Arc<Mutex<SharedState>>,
        waker: UiWaker,
        state: Arc<CefState>,
    }

    impl JsdialogHandler {
        fn on_jsdialog(
            &self,
            _browser: Option<&mut Browser>,
            origin_url: Option<&CefString>,
            dialog_type: JsdialogType,
            message_text: Option<&CefString>,
            default_prompt_text: Option<&CefString>,
            callback: Option<&mut JsdialogCallback>,
            suppress_message: Option<&mut ::std::os::raw::c_int>,
        ) -> ::std::os::raw::c_int {
            let message = message_text.map(CefString::to_string).unwrap_or_default();
            let default_text = default_prompt_text
                .map(CefString::to_string)
                .unwrap_or_default();
            let origin = origin_url.map(CefString::to_string).unwrap_or_default();
            if dialog_probe_enabled() {
                eprintln!(
                    "DIALOG_PROBE jsdialog tab={} origin={} type={:?} message={} default={}",
                    self.tab_id, origin, dialog_type, message, default_text,
                );
            }
            // Extension bridge (Task 4 transport (a), proven by spike):
            // the renderer is blocked in prompt() until we continue the
            // callback; answering synchronously from the host is exactly
            // the Ren transport semantics. Non-bridge prompts fall
            // through to the normal custom-dialog path below.
            if !ext_disabled()
                && dialog_type.get_raw() == 2
                && message.starts_with(tessera_extensions::bridge::PROMPT_PREFIX)
            {
                let view = if origin.starts_with("tessera-extension://") {
                    // Extension-page prompt: the host matches it by
                    // URL + token kind (page/background), not by tab.
                    // Background vs popup is indistinguishable here;
                    // the host's kind check (`url.starts_with(ext.url)`)
                    // accepts either view for page-kind tokens, and
                    // content-kind tokens are rejected for non-tabs.
                    tessera_extensions::host::ViewId::Tab(0)
                } else {
                    tessera_extensions::host::ViewId::Tab(
                        i64::try_from(self.tab_id).unwrap_or(0),
                    )
                };
                let mut ops = super::extensions::CefOps::new(
                    Arc::clone(&self.state),
                    self.waker.clone(),
                    0,
                );
                if let Some(reply) = super::extensions::answer_bridge_prompt(
                    &self.state, &mut ops, view, &origin, &message,
                ) {
                    if dialog_probe_enabled() {
                        eprintln!("EXT answering bridge prompt synchronously");
                    }
                    if let Some(callback) = callback {
                        let reply_cef = CefString::from(reply.as_str());
                        callback.cont(1, Some(&reply_cef));
                    }
                    return 1;
                }
            }
            // Custom dialog: register the callback and hand the request to
            // the shell (return 1); the shell answers later and the CEF
            // continuation runs from a posted UI-thread task — this handler
            // never blocks waiting for the user. A second dialog for the
            // same tab while one is pending is suppressed (the documented
            // anti-spam path) instead of executed immediately.
            let kind = match dialog_type.get_raw() {
                1 => JsDialogKind::Confirm,
                2 => JsDialogKind::Prompt,
                _ => JsDialogKind::Alert,
            };
            if self.state.lifecycle.shutting_down.load(Ordering::Acquire)
                || !begin_js_dialog(
                    &self.state,
                    self.tab_id,
                    &self.shared,
                    &self.waker,
                    JsDialogEvent {
                        request_id: 0,
                        tab_id: self.tab_id,
                        kind,
                        message,
                        default_text,
                        origin,
                    },
                    callback,
                )
            {
                if let Some(slot) = suppress_message {
                    *slot = 1;
                }
                return 0;
            }
            1
        }

        fn on_before_unload_dialog(
            &self,
            _browser: Option<&mut Browser>,
            message_text: Option<&CefString>,
            is_reload: ::std::os::raw::c_int,
            callback: Option<&mut JsdialogCallback>,
        ) -> ::std::os::raw::c_int {
            let message = message_text.map(CefString::to_string).unwrap_or_default();
            if dialog_probe_enabled() {
                eprintln!(
                    "DIALOG_PROBE before_unload tab={} is_reload={is_reload} message={}",
                    self.tab_id, message,
                );
            }
            if self.state.lifecycle.shutting_down.load(Ordering::Acquire) {
                // Stay, via our own continuation — never the native
                // default window (it can stall shutdown teardown).
                if let Some(callback) = callback {
                    callback.cont(0, None);
                }
                return 1;
            }
            let kind = JsDialogKind::BeforeUnload {
                is_reload: is_reload != 0,
            };
            // Clone for the fallback cont below; begin_js_dialog consumes
            // the borrow. Cloning only bumps the CEF refcount.
            let fallback = callback.as_deref().cloned();
            if begin_js_dialog(
                &self.state,
                self.tab_id,
                &self.shared,
                &self.waker,
                JsDialogEvent {
                    request_id: 0,
                    tab_id: self.tab_id,
                    kind,
                    message,
                    default_text: String::new(),
                    origin: String::new(),
                },
                callback,
            ) {
                1
            } else {
                // Never leak to CEF's native "Leave site?" default window:
                // stay deliberately and controllably instead.
                if let Some(callback) = fallback {
                    callback.cont(0, None);
                }
                1
            }
        }

        fn on_reset_dialog_state(&self, _browser: Option<&mut Browser>) {
            if dialog_probe_enabled() {
                eprintln!("DIALOG_PROBE reset_dialog_state tab={}", self.tab_id);
            }
            // CEF cancels pending dialogs here (e.g. on navigation). The
            // bindings do not say whether a stored custom callback must be
            // executed; completing it with success=0 is the safe choice —
            // the page JS unblocks as if the user cancelled (alert returns,
            // confirm=false, prompt=null, unload stayed) instead of hanging
            // the renderer on a callback nobody will ever answer.
            let pending = self.state.js_dialogs.take_for_tab(self.tab_id);
            refresh_tab_suspension(&self.state, self.tab_id, &self.shared);
            for (request_id, callback) in pending {
                callback.cont(0, None);
                self.waker.js_dialog_cancelled(request_id);
            }
        }

        fn on_dialog_closed(&self, _browser: Option<&mut Browser>) {
            if dialog_probe_enabled() {
                eprintln!("DIALOG_PROBE dialog_closed tab={}", self.tab_id);
            }
            // Normally this follows our own cont (registry already empty).
            // If a callback is still pending, CEF closed the dialog itself:
            // drop it without cont and let the shell dismiss its prompt.
            let pending = self.state.js_dialogs.take_for_tab(self.tab_id);
            if !pending.is_empty() {
                refresh_tab_suspension(&self.state, self.tab_id, &self.shared);
                for (request_id, _) in pending {
                    self.waker.js_dialog_cancelled(request_id);
                }
            }
        }
    }
}
