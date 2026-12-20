use std::sync::{Arc, Mutex};

use cef::rc::Rc;
use cef::{
    wrap_audio_handler, wrap_dialog_handler, wrap_display_handler, wrap_find_handler,
    wrap_focus_handler, wrap_keyboard_handler, wrap_load_handler, wrap_print_handler, AudioHandler,
    AudioParameters, Browser, CefString, CefStringList, DialogHandler, DisplayHandler, Errorcode,
    FileDialogCallback, FileDialogMode, FindHandler, FocusHandler, Frame, ImplAudioHandler,
    ImplDialogHandler, ImplDisplayHandler, ImplFindHandler, ImplFocusHandler, ImplFrame,
    ImplKeyboardHandler, ImplLoadHandler, ImplMediaAccessCallback, ImplPrintHandler, KeyEvent,
    KeyEventType, KeyboardHandler, LoadHandler, PrintHandler, Rect, TransitionType,
    WrapAudioHandler, WrapDialogHandler, WrapDisplayHandler, WrapFindHandler, WrapFocusHandler,
    WrapKeyboardHandler, WrapLoadHandler, WrapPrintHandler,
};

use crate::engine::ShellShortcut;

use super::context_menu::take_context_menus_for_tab;
use super::dialogs::dialog_probe_enabled;
use super::network::{block_fingerprinting_enabled, FINGERPRINT_REDUCTION_SCRIPT};
use super::permission::{refresh_tab_suspension, take_permissions_for_tab, PermissionCallback};
use super::request::tab_url_matches;
use super::{classify_load_error, lock_state, SharedState, UiWaker};

// File chooser policy (probed): CEF's default implementation shows the
// native Windows picker, selection and cancel both behaved correctly in
// live testing, and a custom egui picker would be strictly worse. The
// handler therefore explicitly returns 0 (use default) — an accepted
// default, logged behind `TESSERA_DIALOG_PROBE`, not an unwired gap.
wrap_dialog_handler! {
    pub(super) struct CefDialogHandler {
        tab_id: u64,
    }

    impl DialogHandler {
        fn on_file_dialog(
            &self,
            _browser: Option<&mut Browser>,
            mode: FileDialogMode,
            title: Option<&CefString>,
            default_file_path: Option<&CefString>,
            accept_filters: Option<&mut CefStringList>,
            _accept_extensions: Option<&mut CefStringList>,
            _accept_descriptions: Option<&mut CefStringList>,
            _callback: Option<&mut FileDialogCallback>,
        ) -> ::std::os::raw::c_int {
            if dialog_probe_enabled() {
                eprintln!(
                    "DIALOG_PROBE file_dialog tab={} mode={:?} title={} default_path={} filters_present={}",
                    self.tab_id,
                    mode,
                    title.map(CefString::to_string).unwrap_or_default(),
                    default_file_path
                        .map(CefString::to_string)
                        .unwrap_or_default(),
                    accept_filters.is_some(),
                );
            }
            0
        }
    }
}

wrap_find_handler! {
    pub(super) struct CefFindHandler {
        shared: Arc<Mutex<SharedState>>,
        waker: UiWaker,
    }

    impl FindHandler {
        fn on_find_result(
            &self,
            _browser: Option<&mut Browser>,
            _identifier: ::std::os::raw::c_int,
            count: ::std::os::raw::c_int,
            _selection_rect: Option<&Rect>,
            active_match_ordinal: ::std::os::raw::c_int,
            _final_update: ::std::os::raw::c_int,
        ) {
            {
                let mut state = lock_state(&self.shared);
                state.find_count = count;
                state.find_active_ordinal = active_match_ordinal;
            }
            self.waker.engine_wake();
        }
    }
}

wrap_print_handler! {
    pub(super) struct CefPrintHandler {
    }

    impl PrintHandler {
        // All defaults. The pinned header scopes this handler to
        // Linux; on Windows Alloy the print dialog/job flow bypasses
        // it entirely (live-verified: native dialog appears). Kept
        // minimal so no custom dialog behavior can interfere.
    }
}

wrap_audio_handler! {
    pub(super) struct CefAudioHandler {
        tab_id: u64,
        shared: Arc<Mutex<SharedState>>,
        waker: UiWaker,
    }

    impl AudioHandler {
        fn on_audio_stream_started(
            &self,
            _browser: Option<&mut Browser>,
            _audio_parameters: Option<&AudioParameters>,
            _channels: ::std::os::raw::c_int,
        ) {
            let mut state = lock_state(&self.shared);
            if !state.audible {
                state.audible = true;
                drop(state);
                self.waker.engine_wake();
            }
        }

        fn on_audio_stream_stopped(&self, _browser: Option<&mut Browser>) {
            let mut state = lock_state(&self.shared);
            if state.audible {
                state.audible = false;
                drop(state);
                self.waker.engine_wake();
            }
        }
    }
}

wrap_display_handler! {
    pub(super) struct CefDisplayHandler {
        shared: Arc<Mutex<SharedState>>,
        waker: UiWaker,
    }

    impl DisplayHandler {
        fn on_address_change(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            url: Option<&CefString>,
        ) {
            let Some(frame) = frame else {
                return;
            };
            if frame.is_main() == 0 {
                return;
            }
            let Some(url) = url else {
                return;
            };
            let text = url.to_string();
            let mut state = lock_state(&self.shared);
            // Ignore the initial blank document if a real navigation is
            // already expected.
            if text == "about:blank"
                && state
                    .expected_url
                    .as_deref()
                    .is_some_and(|expected| expected != "about:blank")
            {
                return;
            }
            if state.current_url.as_deref() != Some(text.as_str()) {
                state.current_url = Some(text);
                drop(state);
                self.waker.engine_wake();
            }
        }

        fn on_media_access_change(
            &self,
            _browser: Option<&mut Browser>,
            has_video_access: ::std::os::raw::c_int,
            has_audio_access: ::std::os::raw::c_int,
        ) {
            // F15 in-use chips: mirror CEF's capture state into
            // SharedState and wake the shell (toolbar indicators).
            let video = has_video_access != 0;
            let audio = has_audio_access != 0;
            let mut state = lock_state(&self.shared);
            if state.media_video != video || state.media_audio != audio {
                state.media_video = video;
                state.media_audio = audio;
                drop(state);
                self.waker.engine_wake();
            }
        }

        fn on_title_change(&self, _browser: Option<&mut Browser>, title: Option<&CefString>) {
            let title = title
                .map(CefString::to_string)
                .filter(|title| !title.trim().is_empty());
            let mut state = lock_state(&self.shared);
            if state.title != title {
                state.title = title;
                drop(state);
                self.waker.engine_wake();
            }
        }
    }
}

wrap_load_handler! {
    pub(super) struct CefLoadHandler {
        tab_id: u64,
        shared: Arc<Mutex<SharedState>>,
        waker: UiWaker,
    }

    impl LoadHandler {
        fn on_load_start(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            _transition_type: TransitionType,
        ) {
            let is_main = frame.as_ref().is_some_and(|frame| frame.is_main() != 0);
            if !is_main {
                return;
            }
            // A main-frame navigation dismisses pending permission
            // prompts. General prompts get CEF's own dismiss callback,
            // but media prompts have none — without this cleanup their
            // registry entry, shell prompt, and child suspension would
            // orphan on the dead document.
            for (request_id, entry) in take_permissions_for_tab(self.tab_id) {
                if let PermissionCallback::Media(callback) = entry.callback {
                    callback.cancel();
                }
                self.waker.permission_cancelled(request_id);
            }
            for (request_id, _) in take_context_menus_for_tab(self.tab_id) {
                self.waker.context_menu_cancelled(request_id);
            }
            refresh_tab_suspension(self.tab_id, &self.shared);
        }
        fn on_load_end(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            _http_status_code: i32,
        ) {
            // R6 fingerprinting reduction (best-effort, main frame):
            // narrow the most abused signals pages read without consent.
            // Canvas/WebGL *content* is left alone (breaking it breaks
            // legitimate graphics); we reduce identifying surface.
            if block_fingerprinting_enabled()
                && frame.as_ref().is_some_and(|frame| frame.is_main() != 0)
            {
                if let Some(frame) = &frame {
                    frame.execute_java_script(
                        Some(&CefString::from(FINGERPRINT_REDUCTION_SCRIPT)),
                        None,
                        0,
                    );
                }
            }
            let reset = {
                let mut state = lock_state(&self.shared);
                let is_main = frame.as_ref().is_some_and(|frame| frame.is_main() != 0);
                if state.reset_scroll_on_load && is_main {
                    state.reset_scroll_on_load = false;
                    true
                } else {
                    false
                }
            };
            if reset {
                if let Some(frame) = frame {
                    // CEF/Chromium preserves the scroll offset across a
                    // reload; reset it once the new document has loaded so a
                    // reload returns the page to the top.
                    frame.execute_java_script(
                        Some(&CefString::from(
                            "window.scrollTo(0, 0);\
                             document.documentElement.scrollTop = 0;\
                             document.body.scrollTop = 0;",
                        )),
                        None,
                        0,
                    );
                }
            }
        }

        fn on_loading_state_change(
            &self,
            _browser: Option<&mut Browser>,
            is_loading: i32,
            _can_go_back: i32,
            _can_go_forward: i32,
        ) {
            let mut state = lock_state(&self.shared);
            let loading = is_loading != 0;
            if loading && state.error.is_some() {
                state.error = None;
                state.failure = None;
                state.error_suspended = false;
                drop(state);
                self.waker.engine_wake();
            }
        }

        fn on_load_error(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            error_code: Errorcode,
            error_text: Option<&CefString>,
            failed_url: Option<&CefString>,
        ) {
            if frame.is_some_and(|frame| frame.is_main() == 0) {
                return;
            }
            let code = cef::sys::cef_errorcode_t::from(error_code);
            if code == cef::sys::cef_errorcode_t::ERR_ABORTED {
                return;
            }
            let message = error_text
                .map(CefString::to_string)
                .filter(|text| !text.trim().is_empty())
                .unwrap_or_else(|| format!("Load failed ({})", code as i32));
            let failed_url_text = failed_url.map(CefString::to_string);
            let mut state = lock_state(&self.shared);
            // Same guard as set_tab_error: never stamp a load error onto a
            // shell-closed tab or a different navigation's page.
            let applies = !state.closed
                && failed_url_text
                    .as_deref()
                    .filter(|url| !url.is_empty())
                    .map(|url| tab_url_matches(&state, url))
                    .unwrap_or(true);
            if applies && state.error.as_deref() != Some(message.as_str()) {
                state.failure = Some(classify_load_error(
                    code as i32,
                    failed_url_text.clone().unwrap_or_default(),
                    message.clone(),
                ));
                state.error_suspended = true;
                state.error = Some(message);
                drop(state);
                self.waker.engine_wake();
            }
        }
    }
}

wrap_keyboard_handler! {
    pub(super) struct CefKeyboardHandler {
        shared: Arc<Mutex<SharedState>>,
        waker: UiWaker,
    }

    impl KeyboardHandler {
        fn on_pre_key_event(
            &self,
            _browser: Option<&mut Browser>,
            event: Option<&KeyEvent>,
            _os_event: Option<&mut cef::sys::MSG>,
            is_keyboard_shortcut: Option<&mut i32>,
        ) -> i32 {
            let Some(event) = event else {
                return 0;
            };
            // CEF's RAWKEYDOWN corresponds to a Windows WM_KEYDOWN; handling
            // it here forwards shell shortcuts before the page consumes them.
            if event.type_ != KeyEventType::RAWKEYDOWN {
                return 0;
            }
            let ctrl = event.modifiers & 4 != 0; // EVENTFLAG_CONTROL_DOWN
            let alt = event.modifiers & 8 != 0; // EVENTFLAG_ALT_DOWN
            let shift = event.modifiers & 2 != 0; // EVENTFLAG_SHIFT_DOWN
            let key = event.windows_key_code as u32;
            // Esc closes the find bar (only while it is open on this
            // tab); otherwise Esc belongs to the page.
            const VK_ESCAPE: u32 = 0x1B;
            if key == VK_ESCAPE
                && !ctrl
                && !alt
                && !shift
                && lock_state(&self.shared).find_bar_open
            {
                self.waker.shortcut(ShellShortcut::CloseFind);
                if let Some(flag) = is_keyboard_shortcut {
                    *flag = 1;
                }
                return 1;
            }
            let Some(shortcut) = ShellShortcut::from_virtual_key(ctrl, alt, shift, key) else {
                return 0;
            };
            self.waker.shortcut(shortcut);
            if let Some(flag) = is_keyboard_shortcut {
                *flag = 1;
            }
            1
        }
    }
}

wrap_focus_handler! {
    pub(super) struct CefFocusHandler {
        shared: Arc<Mutex<SharedState>>,
        waker: UiWaker,
    }

    impl FocusHandler {
        fn on_got_focus(&self, _browser: Option<&mut Browser>) {
            let mut state = lock_state(&self.shared);
            state.page_focus = true;
            if state.programmatic_focus {
                state.programmatic_focus = false;
            } else {
                state.focus_epoch = state.focus_epoch.wrapping_add(1);
            }
            drop(state);
            self.waker.engine_wake();
        }
    }
}
