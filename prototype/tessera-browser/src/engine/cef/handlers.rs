use std::sync::{Arc, Mutex};

use cef::rc::Rc;
use cef::{
    wrap_audio_handler, wrap_dialog_handler, wrap_find_handler, wrap_print_handler, AudioHandler,
    AudioParameters, Browser, CefString, CefStringList, DialogHandler, FileDialogCallback,
    FileDialogMode, FindHandler, ImplAudioHandler, ImplDialogHandler, ImplFindHandler,
    ImplPrintHandler, PrintHandler, Rect, WrapAudioHandler, WrapDialogHandler, WrapFindHandler,
    WrapPrintHandler,
};

use super::dialogs::dialog_probe_enabled;
use super::{lock_state, SharedState, UiWaker};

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
