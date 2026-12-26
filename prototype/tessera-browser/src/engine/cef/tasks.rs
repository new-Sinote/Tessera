use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

use cef::rc::Rc;
use cef::{
    cookie_manager_get_global_manager, wrap_dev_tools_message_observer, wrap_task, Browser,
    CefString, DevToolsMessageObserver, EventFlags, ImplBrowser, ImplBrowserHost,
    ImplCookieManager, ImplDevToolsMessageObserver, ImplDownloadItemCallback, ImplFrame,
    ImplJsdialogCallback, ImplMediaAccessCallback, ImplPermissionPromptCallback,
    ImplRequestContext, ImplRunContextMenuCallback, ImplTask, PermissionRequestResult,
    RuntimeStyle, Task, WindowInfo, WrapDevToolsMessageObserver, WrapTask,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE};

use crate::engine::cef_state::CefState;

use super::context_menu::userfree_to_string;
use super::permission::{refresh_tab_suspension, PermissionCallback};
use super::{
    apply_tab_window, create_browser, lock_state, SharedState, UiWaker, BROWSERS, WELCOME_TAB_ID,
};

wrap_task! {
    pub(super) struct CreateTabTask {
        tab_id: u64,
        shared: Arc<Mutex<SharedState>>,
        parent_hwnd: isize,
        url: String,
        waker: UiWaker,
        state: Arc<CefState>,
    }

    impl Task {
        fn execute(&self) {
            create_browser(
                &self.state,
                self.tab_id,
                &self.shared,
                self.parent_hwnd,
                &self.url,
                &self.waker,
            );
        }
    }
}

wrap_task! {
    pub(super) struct NavigateTask {
        tab_id: u64,
        url: String,
    }

    impl Task {
        fn execute(&self) {
            let browser = BROWSERS.with(|browsers| browsers.borrow().get(&self.tab_id).cloned());
            let Some(browser) = browser else {
                return;
            };
            if let Some(frame) = browser.main_frame() {
                frame.load_url(Some(&CefString::from(self.url.as_str())));
            }
        }
    }
}

wrap_task! {
    pub(super) struct SetAudioMutedTask {
        tab_id: u64,
        muted: bool,
    }

    impl Task {
        fn execute(&self) {
            let browser = BROWSERS.with(|browsers| browsers.borrow().get(&self.tab_id).cloned());
            if let Some(browser) = browser {
                if let Some(host) = browser.host() {
                    host.set_audio_muted(i32::from(self.muted));
                }
            }
        }
    }
}

wrap_task! {
    // Welcome Essentials (Task 5): fetch a custom host's own
    // /favicon.ico through CEF's image downloader on the welcome
    // browser (its request context), never a third-party favicon API.
    // The host is re-validated + normalized at task entry (Task 9
    // carried minor), so this task never trusts its caller.
    pub(super) struct FetchWelcomeFaviconTask {
        host: String,
        state: Arc<CefState>,
    }

    impl Task {
        fn execute(&self) {
            let probe = super::scheme::scheme_probe_enabled();
            let Some(host) = super::scheme::normalized_favicon_host(&self.host) else {
                if probe {
                    eprintln!("SCHEME_PROBE welcome favicon invalid host rejected at task entry");
                }
                return;
            };
            if super::scheme::starter_favicon(&host).is_some() {
                if probe {
                    eprintln!("SCHEME_PROBE welcome favicon starter host={host}");
                }
                return;
            }
            let Some(generation) = self.state.begin_welcome_favicon_fetch(&host) else {
                if probe {
                    eprintln!("SCHEME_PROBE welcome favicon deduped host={host}");
                }
                return;
            };
            let browser = BROWSERS.with(|browsers| {
                browsers.borrow().get(&WELCOME_TAB_ID).cloned()
            });
            let Some(browser_host) = browser.and_then(|browser| browser.host()) else {
                if probe {
                    eprintln!("SCHEME_PROBE welcome favicon no-welcome-browser host={host}");
                }
                self.state.finish_welcome_favicon_fetch(&host, generation);
                return;
            };
            let url = format!("https://{host}/favicon.ico");
            let mut callback =
                super::handlers::CefWelcomeFaviconCallback::new(
                    host.clone(),
                    generation,
                    Arc::clone(&self.state),
                );
            if probe {
                eprintln!("SCHEME_PROBE welcome favicon download host={host} url={url}");
            }
            browser_host.download_image(
                Some(&CefString::from(url.as_str())),
                1,
                64,
                0,
                Some(&mut callback),
            );
        }
    }
}

wrap_task! {
    // Host-to-page push (Task 8): evaluate one validated script on
    // the welcome browser's main frame only. The caller built the
    // script through `welcome_import_preview_script` (payload
    // parsed + re-serialized), and the frame URL is re-checked
    // here so a navigated-away welcome browser never receives it.
    pub(super) struct WelcomeScriptTask {
        script: String,
    }

    impl Task {
        fn execute(&self) {
            let browser = BROWSERS.with(|browsers| {
                browsers.borrow().get(&WELCOME_TAB_ID).cloned()
            });
            let Some(frame) = browser.and_then(|browser| browser.main_frame()) else {
                return;
            };
            let frame_url = userfree_to_string(&frame.url());
            if !crate::core::welcome_action::is_welcome_document_url(&frame_url) {
                return;
            }
            frame.execute_java_script(
                Some(&CefString::from(self.script.as_str())),
                None,
                0,
            );
        }
    }
}

wrap_task! {
    // Detected-browsers push: run existence-only detection and push
    // the display names to the welcome page's main frame. Posted from
    // the load handler's welcome main-frame load-end so the page JS
    // exists; the frame URL is re-checked here before executing, and
    // the script is built only through the validated scheme builder
    // (exact ids/names/flags only — profile paths never cross).
    pub(super) struct WelcomeDetectedTask {}

    impl Task {
        fn execute(&self) {
            let detected =
                crate::platform::browser_detect::detect_installed_browsers_env();
            let entries: Vec<serde_json::Value> = detected
                .iter()
                .filter(|b| !b.stable_id().is_empty())
                .map(|b| {
                    serde_json::json!({
                        "id": b.stable_id(),
                        "name": b.display_name,
                        "origin": crate::platform::browser_detect::origin_group_id(b.origin),
                        "importable": b.profile_dir.is_some(),
                    })
                })
                .collect();
            let payload = serde_json::json!(entries).to_string();
            let Some(script) = super::scheme::welcome_detected_script(&payload) else {
                return;
            };
            let browser = BROWSERS.with(|browsers| {
                browsers.borrow().get(&WELCOME_TAB_ID).cloned()
            });
            let Some(frame) = browser.and_then(|browser| browser.main_frame()) else {
                return;
            };
            let frame_url = userfree_to_string(&frame.url());
            if !crate::core::welcome_action::is_welcome_document_url(&frame_url) {
                return;
            }
            frame.execute_java_script(
                Some(&CefString::from(script.as_str())),
                None,
                0,
            );
        }
    }
}

wrap_task! {
    pub(super) struct ReloadTask {
        tab_id: u64,
    }

    impl Task {
        fn execute(&self) {
            let browser = BROWSERS.with(|browsers| browsers.borrow().get(&self.tab_id).cloned());
            if let Some(browser) = browser {
                browser.reload();
            }
        }
    }
}

wrap_task! {
    pub(super) struct ApplyWindowTask {
        tab_id: u64,
        shared: Arc<Mutex<SharedState>>,
    }

    impl Task {
        fn execute(&self) {
            apply_tab_window(self.tab_id, &self.shared);
        }
    }
}

wrap_task! {
    pub(super) struct CloseTabTask {
        tab_id: u64,
        state: Arc<CefState>,
    }

    impl Task {
        fn execute(&self) {
            let browser = BROWSERS.with(|browsers| browsers.borrow().get(&self.tab_id).cloned());
            let Some(browser) = browser else {
                return;
            };
            if let Some(host) = browser.host() {
                if !self.state.lifecycle.shutting_down.load(Ordering::Acquire) {
                    let hwnd = host.window_handle().0 as isize;
                    if hwnd != 0 {
                        // Hide first: `do_close` returning 1 makes the app
                        // responsible for teardown, and until it completes the
                        // child HWND would otherwise stay painted over the shell
                        // (the tab is already gone from the shell's tab strip).
                        // SAFETY: `hwnd` is the live CEF child HWND for this
                        // browser; this task runs on CEF's UI thread, which owns
                        // the window, and SW_HIDE only hides it.
                        unsafe {
                            let _ = ShowWindow(hwnd as *mut core::ffi::c_void, SW_HIDE);
                        }
                    }
                }
                host.close_browser(1);
            }
        }
    }
}

wrap_task! {
    pub(super) struct FindTask {
        tab_id: u64,
        text: String,
        forward: bool,
        find_next: bool,
    }

    impl Task {
        fn execute(&self) {
            let browser =
                BROWSERS.with(|browsers| browsers.borrow().get(&self.tab_id).cloned());
            let Some(browser) = browser else {
                return;
            };
            if let Some(host) = browser.host() {
                let text = CefString::from(self.text.as_str());
                host.find(
                    Some(&text),
                    if self.forward { 1 } else { 0 },
                    0,
                    if self.find_next { 1 } else { 0 },
                );
            }
        }
    }
}

wrap_task! {
    pub(super) struct StopFindTask {
        tab_id: u64,
    }

    impl Task {
        fn execute(&self) {
            let browser =
                BROWSERS.with(|browsers| browsers.borrow().get(&self.tab_id).cloned());
            let Some(browser) = browser else {
                return;
            };
            if let Some(host) = browser.host() {
                host.stop_finding(1);
            }
        }
    }
}

wrap_task! {
    pub(super) struct ZoomTask {
        tab_id: u64,
        shared: Arc<Mutex<SharedState>>,
    }

    impl Task {
        fn execute(&self) {
            // Read the *desired* level at execution time: if no browser
            // exists yet (creation still in flight), applied stays
            // unset and the shell's frame check reposts; on_after_created
            // also applies the desired level. Marking applied only here
            // (on a live browser) is what makes the retry sound.
            let desired = lock_state(&self.shared).desired_zoom_level;
            let browser =
                BROWSERS.with(|browsers| browsers.borrow().get(&self.tab_id).cloned());
            let Some(browser) = browser else {
                return;
            };
            if let Some(host) = browser.host() {
                host.set_zoom_level(desired);
                lock_state(&self.shared).applied_zoom_level = Some(desired);
            }
        }
    }
}

wrap_task! {
    pub(super) struct ClearSiteDataTask {
        origin: String,
        space_key: String,
        state: Arc<CefState>,
    }

    impl Task {
        fn execute(&self) {
            // F3 scoped forget: cookies for ONE origin in ONE Space
            // context only (global for ""/id:0, else that Space's
            // id-keyed context). Runs on CEF UI thread. Best-effort.
            let url = CefString::from(self.origin.as_str());
            let context = if self.space_key.is_empty() || self.space_key == "id:0" {
                cef::request_context_get_global_context()
            } else {
                self.state.contexts.space_context(&self.space_key)
            };
            // M1 (audit): HTTP cache is per-context, not per-origin,
            // in CEF — clearing it would wipe the whole Space. We
            // delete cookies only and say so in the task comment;
            // cache eviction on forget is intentionally not done.
            let _ = &context;
            let manager = match &context {
                Some(context) => context.cookie_manager(None),
                None => cookie_manager_get_global_manager(None),
            };
            if let Some(manager) = manager {
                let _ = manager.delete_cookies(Some(&url), None, None);
                let _ = manager.flush_store(None);
            }
        }
    }
}

wrap_task! {
    // G2/dev probe: evaluate JS in the tab's main frame and stash the
    // stringified result in SharedState under `request_id`. The shell
    // reads it via `CefEngine::take_js_eval_result`. Dev-only caller
    // (env-gated in `app.rs`); the script text is fixed by the caller.
    pub(super) struct EvalJsTask {
        tab_id: u64,
        shared: Arc<Mutex<SharedState>>,
        request_id: u64,
        script: String,
    }

    impl Task {
        fn execute(&self) {
            let browser =
                BROWSERS.with(|browsers| browsers.borrow().get(&self.tab_id).cloned());
            let Some(browser) = browser else {
                let mut state = lock_state(&self.shared);
                state.js_eval_results.insert(self.request_id, "<no-browser>".to_owned());
                return;
            };
            let Some(frame) = browser.main_frame() else {
                let mut state = lock_state(&self.shared);
                state.js_eval_results.insert(self.request_id, "<no-frame>".to_owned());
                return;
            };
            frame.execute_java_script(
                Some(&CefString::from(self.script.as_str())),
                None,
                0,
            );
        }
    }
}

// G2 probe observer: collects CDP method results into the tab's
// SharedState sink. Runs on CEF's UI thread (DevTools message delivery).
wrap_dev_tools_message_observer! {
    pub(super) struct EvalProbeObserver {
        shared: Arc<Mutex<SharedState>>,
        request_id: u64,
    }

    impl DevToolsMessageObserver {
        fn on_dev_tools_method_result(
            &self,
            _browser: Option<&mut Browser>,
            _message_id: ::std::os::raw::c_int,
            _success: ::std::os::raw::c_int,
            result: Option<&[u8]>,
        ) {
            let text = result.map(|bytes| String::from_utf8_lossy(bytes).into_owned())
                .unwrap_or_default();
            lock_state(&self.shared)
                .js_eval_results
                .insert(self.request_id, text);
        }
    }
}

wrap_task! {
    // G2/dev probe (CDP): attach a DevTools observer, evaluate the
    // expression via Runtime.evaluate, and stash the JSON result in
    // SharedState under `request_id`. Dev-only caller (env-gated).
    pub(super) struct EvalJsCdpTask {
        tab_id: u64,
        shared: Arc<Mutex<SharedState>>,
        request_id: u64,
        expression: String,
    }

    impl Task {
        fn execute(&self) {
            let browser =
                BROWSERS.with(|browsers| browsers.borrow().get(&self.tab_id).cloned());
            let Some(browser) = browser else {
                lock_state(&self.shared)
                    .js_eval_results
                    .insert(self.request_id, "{\"error\":\"no-browser\"}".to_owned());
                return;
            };
            let Some(host) = browser.host() else {
                lock_state(&self.shared)
                    .js_eval_results
                    .insert(self.request_id, "{\"error\":\"no-host\"}".to_owned());
                return;
            };
            let mut observer = EvalProbeObserver::new(Arc::clone(&self.shared), self.request_id);
            let _registration = host.add_dev_tools_message_observer(Some(&mut observer));
            let message = format!(
                "{{\"id\":1,\"method\":\"Runtime.evaluate\",\"params\":{{\"expression\":{},\"returnByValue\":true}}}}",
                serde_json::to_string(&self.expression).unwrap_or_else(|_| "\"\"".to_owned())
            );
            let _ = host.send_dev_tools_message(Some(message.as_bytes()));
        }
    }
}

wrap_task! {
    pub(super) struct PrintTask {
        tab_id: u64,
    }

    impl Task {
        fn execute(&self) {
            let browser =
                BROWSERS.with(|browsers| browsers.borrow().get(&self.tab_id).cloned());
            let Some(browser) = browser else {
                return;
            };
            if let Some(host) = browser.host() {
                host.print();
            }
        }
    }
}

wrap_task! {
    pub(super) struct ShowDevToolsTask {
        tab_id: u64,
        shared: Arc<Mutex<SharedState>>,
    }

    impl Task {
        fn execute(&self) {
            let browser =
                BROWSERS.with(|browsers| browsers.borrow().get(&self.tab_id).cloned());
            let Some(browser) = browser else {
                lock_state(&self.shared).dev_tools_open = false;
                return;
            };
            if let Some(host) = browser.host() {
                // Default WindowInfo (new top-level OS window, not a
                // child of the shell) in the same ALLOY runtime style
                // as tab browsers; no client/settings/inspect point,
                // so CEF uses its defaults for the DevTools browser.
                let window_info = WindowInfo {
                    runtime_style: RuntimeStyle::ALLOY,
                    ..Default::default()
                };
                host.show_dev_tools(Some(&window_info), None, None, None);
                lock_state(&self.shared).dev_tools_open = host.has_dev_tools() != 0;
            }
        }
    }
}

wrap_task! {
    pub(super) struct CloseDevToolsTask {
        tab_id: u64,
        shared: Arc<Mutex<SharedState>>,
    }

    impl Task {
        fn execute(&self) {
            let browser =
                BROWSERS.with(|browsers| browsers.borrow().get(&self.tab_id).cloned());
            let Some(browser) = browser else {
                lock_state(&self.shared).dev_tools_open = false;
                return;
            };
            if let Some(host) = browser.host() {
                host.close_dev_tools();
                lock_state(&self.shared).dev_tools_open = host.has_dev_tools() != 0;
            }
        }
    }
}

wrap_task! {
    pub(super) struct QueryDevToolsTask {
        tab_id: u64,
        shared: Arc<Mutex<SharedState>>,
    }

    impl Task {
        fn execute(&self) {
            // Refresh the cached flag from CEF (covers the user
            // closing the DevTools window directly, which no shell
            // action observes).
            let browser =
                BROWSERS.with(|browsers| browsers.borrow().get(&self.tab_id).cloned());
            let open = browser
                .as_ref()
                .and_then(|browser| browser.host())
                .is_some_and(|host| host.has_dev_tools() != 0);
            lock_state(&self.shared).dev_tools_open = open;
        }
    }
}

wrap_task! {
    pub(crate) struct PrismHandoffTask {
        payload: super::downloads::PrismHandoff,
        state: Arc<CefState>,
        waker: UiWaker,
    }

    impl Task {
        fn execute(&self) {
            let arg_refs: Vec<&str> = self.payload.args.iter().map(|a| a.as_str()).collect();
            let handed_off =
                super::downloads::spawn_prism_helper(&self.payload.helper, &arg_refs).is_ok();
            if handed_off {
                let key = (self.payload.tab_id, self.payload.id);
                let already_active = self.state.downloads.lock_active().contains_key(&key);
                if !already_active {
                    self.state.downloads.lock_active().insert(
                        key,
                        (
                            crate::core::storage::DownloadRecord {
                                id: 0,
                                url: self.payload.url.clone(),
                                path: self.payload.name.clone(),
                                received_bytes: 0,
                                total_bytes: -1,
                                state: "prism_handoff".to_owned(),
                                updated_at_ms: super::downloads::download_now_ms(),
                            },
                            // No CEF callback: Prism owns this download.
                            None,
                        ),
                    );
                }
            }
            self.waker.engine_wake();
        }
    }
}

wrap_task! {
    pub(super) struct DownloadActionTask {
        tab_id: u64,
        id: u32,
        action: i32,
        state: Arc<CefState>,
    }

    impl Task {
        fn execute(&self) {
            let callback = {
                let active = self.state.downloads.lock_active();
                active
                    .get(&(self.tab_id, self.id))
                    .and_then(|(_, cb)| cb.clone())
            };
            let Some(callback) = callback else {
                return;
            };
            match self.action {
                0 => callback.cancel(),
                1 => callback.pause(),
                _ => callback.resume(),
            }
        }
    }
}

wrap_task! {
    pub(super) struct JsDialogAnswerTask {
        request_id: u64,
        tab_id: u64,
        shared: Option<Arc<Mutex<SharedState>>>,
        success: ::std::os::raw::c_int,
        user_input: Option<String>,
        waker: UiWaker,
        state: Arc<CefState>,
    }

    impl Task {
        fn execute(&self) {
            // Remove first (lock dropped) so a cont that synchronously
            // re-enters a dialog handler cannot deadlock on the registry.
            // Only the task that actually owned the callback may clear the
            // suspension: a stale answer task (its dialog was reset while
            // it sat in the queue) must not unsuspend a newer dialog that
            // began in the meantime (review C1).
            let removed = self.state.js_dialogs.remove(self.request_id);
            let owned = removed
                .as_ref()
                .is_some_and(|(owner_tab, _)| *owner_tab == self.tab_id);
            if owned {
                if let Some(shared) = &self.shared {
                    refresh_tab_suspension(&self.state, self.tab_id, shared);
                }
            }
            if let Some((_, callback)) = removed {
                let input = self.user_input.as_deref().map(CefString::from);
                callback.cont(self.success, input.as_ref());
            }
            if let Some(shared) = &self.shared {
                apply_tab_window(self.tab_id, shared);
            }
            self.waker.engine_wake();
        }
    }
}

wrap_task! {
    pub(super) struct PermissionAnswerTask {
        request_id: u64,
        tab_id: u64,
        shared: Option<Arc<Mutex<SharedState>>>,
        allowed: bool,
        requested_permissions: u32,
        waker: UiWaker,
        state: Arc<CefState>,
    }

    impl Task {
        fn execute(&self) {
            // Remove first (lock dropped) so a cont that synchronously
            // re-enters a handler cannot deadlock (same rule as JS dialogs).
            let removed = self.state.permissions.remove(self.request_id);
            let owned = removed
                .as_ref()
                .is_some_and(|entry| entry.tab_id == self.tab_id);
            if owned {
                if let Some(shared) = &self.shared {
                    refresh_tab_suspension(&self.state, self.tab_id, shared);
                }
            }
            if let Some(entry) = removed {
                match entry.callback {
                    PermissionCallback::Media(callback) => {
                        if self.allowed {
                            // getUserMedia-path cont requires the full
                            // requested mask (sys-doc contract) — use the
                            // ENTRY's registered mask, not the caller's.
                            callback.cont(entry.permissions);
                        } else {
                            callback.cancel();
                        }
                    }
                    PermissionCallback::Prompt(callback) => {
                        callback.cont(if self.allowed {
                            PermissionRequestResult::ACCEPT
                        } else {
                            PermissionRequestResult::DENY
                        });
                    }
                }
            }
            if let Some(shared) = &self.shared {
                apply_tab_window(self.tab_id, shared);
            }
            self.waker.engine_wake();
        }
    }
}

wrap_task! {
    pub(super) struct ContextMenuAnswerTask {
        request_id: u64,
        tab_id: u64,
        shared: Option<Arc<Mutex<SharedState>>>,
        command: Option<i32>,
        waker: UiWaker,
        state: Arc<CefState>,
    }

    impl Task {
        fn execute(&self) {
            let removed = self.state.context_menu.remove(self.request_id);
            let owned = removed
                .as_ref()
                .is_some_and(|(owner_tab, _)| *owner_tab == self.tab_id);
            if owned {
                if let Some(shared) = &self.shared {
                    refresh_tab_suspension(&self.state, self.tab_id, shared);
                }
            }
            if let Some((_, callback)) = removed {
                match self.command {
                    Some(command_id) => callback.cont(command_id, EventFlags::default()),
                    None => callback.cancel(),
                }
            }
            if let Some(shared) = &self.shared {
                apply_tab_window(self.tab_id, shared);
            }
            self.waker.engine_wake();
        }
    }
}
