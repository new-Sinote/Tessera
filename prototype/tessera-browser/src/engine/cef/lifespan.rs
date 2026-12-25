use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

use cef::rc::Rc;
use cef::{
    wrap_life_span_handler, Browser, BrowserSettings, CefString, Client, DictionaryValue, Frame,
    ImplBrowser, ImplBrowserHost, ImplFrame, ImplLifeSpanHandler, ImplMediaAccessCallback,
    LifeSpanHandler, PopupFeatures, Rect, RuntimeStyle, WindowInfo, WindowOpenDisposition,
    WrapLifeSpanHandler,
};
use windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow;

use super::downloads::remove_zero_byte_reserved;
use super::permission::PermissionCallback;
use super::popup::popup_probe_enabled;
use super::{
    apply_tab_window, lock_state, same_url, CefClient, SharedState, UiWaker, BROWSERS,
    WELCOME_TAB_ID,
};

wrap_life_span_handler! {
    pub(super) struct CefLifeSpanHandler {
        tab_id: u64,
        shared: Arc<Mutex<SharedState>>,
        waker: UiWaker,
        initial_url: String,
        parent_hwnd: isize,
        popup: bool,
        state: Arc<crate::engine::cef_state::CefState>,
    }

    impl LifeSpanHandler {
        fn on_before_popup(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            popup_id: ::std::os::raw::c_int,
            target_url: Option<&CefString>,
            target_frame_name: Option<&CefString>,
            target_disposition: WindowOpenDisposition,
            user_gesture: ::std::os::raw::c_int,
            popup_features: Option<&PopupFeatures>,
            window_info: Option<&mut WindowInfo>,
            client: Option<&mut Option<Client>>,
            _settings: Option<&mut BrowserSettings>,
            _extra_info: Option<&mut Option<DictionaryValue>>,
            no_javascript_access: Option<&mut ::std::os::raw::c_int>,
        ) -> ::std::os::raw::c_int {
            let url = target_url.map(CefString::to_string).unwrap_or_default();
            let name = target_frame_name
                .map(CefString::to_string)
                .unwrap_or_default();
            let disposition = target_disposition.get_raw();
            if popup_probe_enabled() {
                let features = popup_features
                    .map(|f| format!("x={} y={} w={} h={}", f.x, f.y, f.width, f.height))
                    .unwrap_or_else(|| "none".to_owned());
                eprintln!(
                    "POPUP_PROBE before_popup tab={} popup_id={popup_id} url={url} name={name} disposition={disposition} gesture={user_gesture} features={features} no_js_access={}",
                    self.tab_id,
                    no_javascript_access.map(|v| *v).unwrap_or(-1),
                );
            }
            // Policy: unsolicited (non-gesture) popups are cancelled here;
            // Chromium also blocks most of them before this callback (probe
            // case 5), so this is a second line of defense. Only true
            // new-window dispositions are allowed (allowlist): 3
            // NEW_FOREGROUND_TAB, 4 NEW_BACKGROUND_TAB, 5 NEW_POPUP,
            // 6 NEW_WINDOW. Everything else — current/singleton/switch-to
            // tab (1/2/10), save-to-disk (7), unknown (0), off-the-record
            // (8), ignore-action (9), picture-in-picture (11), split view
            // (12) — is cancelled rather than turned into a popup browser;
            // the denylist version leaked OTR/error requests into normal
            // profile tabs. Popups racing app shutdown are cancelled too:
            // the shell event loop and parent HWND are going away.
            if self.state.lifecycle.shutting_down.load(Ordering::Acquire)
                || user_gesture == 0
                || !(3..=6).contains(&disposition)
            {
                return 1;
            }
            // Without a client slot we cannot give the popup its own client,
            // and falling back to the opener's client is exactly the state-
            // sharing corruption the probe documented (MISTAKES 40). Cancel
            // instead of allowing that.
            if client.is_none() || window_info.is_none() {
                return 1;
            }
            let popup_tab_id = crate::core::allocate_tab_id();
            let popup_url = if url.is_empty() {
                "about:blank".to_owned()
            } else {
                url
            };
            let (opener_bounds, opener_private, opener_space_key) = {
                let state = lock_state(&self.shared);
                (state.bounds, state.private, state.space_key.clone())
            };
            // CEF is creating this browser now; reconcile must not queue
            // a second creation for the adopted tab.
            let popup_shared = self.state.popups.register(
                popup_tab_id,
                &popup_url,
                opener_bounds,
                true,
                opener_private,
                opener_space_key,
            );
            self.state
                .popups
                .lock_pending()
                .insert(popup_id, (popup_tab_id, self.tab_id));
            // CEF creates the popup browser (preserving window.opener and
            // postMessage) using this dedicated client with its own state —
            // never cancel-and-reopen via our own create_browser.
            if let Some(client_slot) = client {
                *client_slot = Some(CefClient::new(
                    popup_tab_id,
                    popup_shared,
                    self.waker.clone(),
                    popup_url.clone(),
                    self.parent_hwnd,
                    true,
                    Arc::clone(&self.state),
                ));
            }
            if let Some(info) = window_info {
                let (x, y, w, h) = opener_bounds.unwrap_or((0, 0, 800, 600));
                let rect = Rect {
                    x,
                    y,
                    width: w,
                    height: h,
                };
                let parent = cef::sys::HWND(self.parent_hwnd as *mut cef::sys::HWND__);
                let taken = std::mem::take(info);
                let mut child = taken.set_as_child(parent, &rect);
                child.runtime_style = RuntimeStyle::ALLOY;
                child.style &= !windows_sys::Win32::UI::WindowsAndMessaging::WS_VISIBLE;
                *info = child;
            }
            let activate = disposition != 4; // not NEW_BACKGROUND_TAB
            self.waker.open_popup_tab(
                popup_tab_id,
                self.tab_id,
                popup_url,
                activate,
                opener_private,
            );
            0
        }

        fn on_before_popup_aborted(
            &self,
            _browser: Option<&mut Browser>,
            popup_id: ::std::os::raw::c_int,
        ) {
            if popup_probe_enabled() {
                eprintln!(
                    "POPUP_PROBE aborted tab={} popup_id={popup_id}",
                    self.tab_id
                );
            }
            if let Some((popup_tab_id, _)) = self.state.popups.lock_pending().remove(&popup_id) {
                self.state.popups.lock_shared_states().remove(&popup_tab_id);
            }
        }

        fn on_after_created(&self, browser: Option<&mut Browser>) {
            // Pending-popup bookkeeping is fulfilled as soon as CEF calls us
            // for this browser (SYS cleanup points: aborted / after-created /
            // opener before-close) — do it before any early return below.
            self.state
                .popups
                .lock_pending()
                .retain(|_, (popup_tab, _)| *popup_tab != self.tab_id);
            let Some(browser) = browser else {
                // No browser will arrive for this attempt: record a
                // creation failure (bounded retry on next user action).
                {
                    let mut state = lock_state(&self.shared);
                    state.create_error =
                        Some("CEF did not provide a browser for creation".to_owned());
                    state.create_posted = false;
                }
                self.waker.engine_wake();
                return;
            };
            if self.tab_id == WELCOME_TAB_ID {
                // Recorded before any load dispatch so the scheme factory
                // gate can recognize the welcome browser's requests.
                self.state
                    .welcome_browser_id
                    .store(browser.identifier(), Ordering::Release);
            }
            // WebExtension bundles (Task 6): push content-script bundles
            // to this browser's renderer (process message; the renderer
            // caches them). Background/popup browsers get them too.
            {
                let bundles = super::renderer::collect_bundles(&self.state);
                if !bundles.is_empty() {
                    if let Some(mut frame) = browser.main_frame() {
                        super::renderer::push_bundles_to_frame(&mut frame, &bundles);
                    }
                }
            }
            let Some(host) = browser.host() else {
                // A browser object exists but has no host (contract-
                // violating CEF path). Register it anyway and treat the
                // tab as created: resetting create_posted here would let
                // reconcile build a second browser beside this orphan,
                // whose eventual on_before_close would then evict the
                // live entry and corrupt the shutdown count. With the
                // browser registered, reload/navigation proceed through
                // the existing Browser/Frame APIs and teardown is normal.
                let inserted = BROWSERS.with(|browsers| {
                    browsers
                        .borrow_mut()
                        .insert(self.tab_id, browser.clone())
                        .is_none()
                });
                if inserted {
                    self.state.lifecycle.open_browsers.fetch_add(1, Ordering::AcqRel);
                }
                {
                    let mut state = lock_state(&self.shared);
                    state.created = true;
                    state.create_error = None;
                    state.error = None;
                state.failure = None;
                state.error_suspended = false;
                }
                self.waker.engine_wake();
                return;
            };
            let hwnd = host.window_handle().0 as isize;
            {
                let state = lock_state(&self.shared);
                if state.closed {
                    drop(state);
                    host.close_browser(1);
                    return;
                }
            }
            let inserted = BROWSERS.with(|browsers| {
                browsers
                    .borrow_mut()
                    .insert(self.tab_id, browser.clone())
                    .is_none()
            });
            if inserted {
                self.state.lifecycle.open_browsers.fetch_add(1, Ordering::AcqRel);
            }
            if popup_probe_enabled() {
                eprintln!(
                    "POPUP_PROBE after_created tab={} identifier={} is_popup={} inserted_new={inserted}",
                    self.tab_id,
                    browser.identifier(),
                    browser.is_popup()
                );
            }
            let pending_navigation = {
                let mut state = lock_state(&self.shared);
                state.created = true;
                state.hwnd = Some(hwnd);
                // A fresh browser supersedes any stale failure state.
                state.create_error = None;
                state.error = None;
                state.failure = None;
                state.error_suspended = false;
                state.discarded = false;
                state.dev_tools_open = false;
                state
                    .expected_url
                    .clone()
                    .filter(|expected| !same_url(expected, &self.initial_url))
            };
            // Apply any zoom requested before this browser existed.
            {
                let mut state = lock_state(&self.shared);
                if state.applied_zoom_level != Some(state.desired_zoom_level) {
                    let desired = state.desired_zoom_level;
                    host.set_zoom_level(desired);
                    state.applied_zoom_level = Some(desired);
                }
            }
            if let Some(url) = pending_navigation {
                if let Some(frame) = browser.main_frame() {
                    frame.load_url(Some(&CefString::from(url.as_str())));
                }
            }
            apply_tab_window(self.tab_id, &self.shared);
            if lock_state(&self.shared).ext_popup {
                // Extension popup: the tab child is hidden while the
                // popup is open, but raise it anyway so a late-shown
                // sibling can never cover it.
                super::extensions::raise_ext_popup_window(hwnd);
            }
            self.waker.engine_wake();
        }

        fn do_close(&self, browser: Option<&mut Browser>) -> ::std::os::raw::c_int {
            // Returning 1 tells CEF the app completes browser teardown itself.
            // The default 0 would make CEF send WM_CLOSE to the top-level
            // winit parent and wait for it to be destroyed, which never
            // happens while the main thread is blocked in shutdown, so
            // on_before_close would never fire. During app shutdown the shell
            // destroys the top-level parent window (see `shutdown`), which
            // destroys the CEF child windows and drives on_before_close.
            // For a mid-run tab close the parent stays alive, so the app's
            // share of the contract is destroying this browser's child HWND
            // here; without it the orphaned HWND stays painted over the
            // shell forever. The winit main thread keeps pumping messages
            // mid-run, so cross-thread destroy notifications to the parent
            // are serviced (unlike in shutdown, where it is blocked).
            self.state.lifecycle.do_close_count.fetch_add(1, Ordering::AcqRel);
            if !self.state.lifecycle.shutting_down.load(Ordering::Acquire) {
                if let Some(browser) = browser {
                    if let Some(host) = browser.host() {
                        let hwnd = host.window_handle().0 as isize;
                        if hwnd != 0 {
                            // SAFETY: `hwnd` is the live windowed browser
                            // child HWND reported by CEF for this browser;
                            // do_close runs on the CEF UI thread that owns
                            // it, and CEF expects the app to tear the browser
                            // window down when do_close returns true.
                            unsafe {
                                let _ = DestroyWindow(hwnd as *mut core::ffi::c_void);
                            }
                        }
                    }
                }
            }
            1
        }

        fn on_before_close(&self, browser: Option<&mut Browser>) {
            if self.tab_id == WELCOME_TAB_ID {
                // Compare-clear (ruling 6): only the recorded welcome
                // browser's own close clears the id; a stale close
                // must not evict a newer welcome browser.
                let closing_id = browser
                    .as_ref()
                    .map(|b| b.identifier())
                    .unwrap_or(0);
                let _ = self.state.clear_welcome_browser_id(closing_id);
            }
            let closed_by_shell = lock_state(&self.shared).closed;
            // A popup page that closed itself must stay closed: keep its
            // registered shared state as a tombstone (closed=true below) so
            // a reconcile that runs before the PageClosedTab shell event is
            // processed adopts the dead state instead of creating a fresh
            // browser and resurrecting the popup URL. Normal tabs keep the
            // old behavior (reconcile may recreate a browser CEF closed).
            let self_closed_popup = self.popup && !closed_by_shell;
            if self_closed_popup {
                self.state
                .popups
                .lock_pending()
                .retain(|_, (popup_tab, _)| *popup_tab != self.tab_id);
            } else {
                self.state.popups.cleanup_registration(self.tab_id);
            }
            self.state.popups.cleanup_of_opener(self.tab_id);
            // A dialog pending on a closing tab can never be answered;
            // drop its callback (renderer is going away) and dismiss the
            // shell prompt.
            for (request_id, _) in self.state.js_dialogs.take_for_tab(self.tab_id) {
                self.waker.js_dialog_cancelled(request_id);
            }
            for (request_id, entry) in self.state.permissions.take_for_tab(self.tab_id) {
                if let PermissionCallback::Media(callback) = entry.callback {
                    callback.cancel();
                }
                self.waker.permission_cancelled(request_id);
            }
            for (request_id, _) in self.state.context_menu.take_for_tab(self.tab_id) {
                self.waker.context_menu_cancelled(request_id);
            }
            // Unfinished downloads die with the browser without any
            // terminal update (probed); delete their 0-byte partials
            // only (F11). Completed downloads already removed their
            // entries.
            for (reserved_path, created) in
                self.state.downloads.take_reserved_for_tab(self.tab_id)
            {
                remove_zero_byte_reserved(&reserved_path, created);
            }
            self.state.downloads.retain_tab(self.tab_id);
            let removed = BROWSERS.with(|browsers| browsers.borrow_mut().remove(&self.tab_id));
            if removed.is_some() {
                self.state.lifecycle.open_browsers.fetch_sub(1, Ordering::AcqRel);
            }
            {
                let mut state = lock_state(&self.shared);
                state.created = false;
                state.hwnd = None;
                state.applied_focus = Some(false);
                state.want_focus = false;
                state.page_focus = false;
                state.programmatic_focus = false;
                state.modal.reset();
                state.applied_zoom_level = None;
                state.create_error = None;
                state.dev_tools_open = false;
                if self_closed_popup {
                    state.closed = true;
                    state.create_posted = true;
                } else {
                    state.create_posted = false;
                }
            }
            drop(removed);
            if !closed_by_shell {
                // The page closed itself (popup window.close()): tell the
                // shell to close this tab, or reconcile would recreate its
                // browser and resurrect the page. Shell-initiated closes set
                // `closed=true` first (drop_tab/shutdown), so they skip this.
                self.waker.page_closed_tab(self.tab_id);
            }
            self.waker.engine_wake();
        }
    }
}
