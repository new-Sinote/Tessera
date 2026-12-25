use std::sync::{Arc, Mutex};

use cef::{
    browser_host_create_browser, currently_on, post_task, BrowserSettings, CefString, ImplBrowser,
    ImplBrowserHost, Rect, RuntimeStyle, ThreadId, WindowInfo,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    IsWindowVisible, SetWindowPos, ShowWindow, SWP_NOACTIVATE, SWP_NOOWNERZORDER, SWP_NOZORDER,
    SW_HIDE, SW_SHOWNOACTIVATE,
};

use super::handlers::CefClient;
use super::tasks::ApplyWindowTask;
use super::{lock_state, SharedState, UiWaker, BROWSERS};
use crate::engine::cef_state::CefState;

pub(super) fn create_browser(
    state: &Arc<CefState>,
    tab_id: u64,
    shared: &Arc<Mutex<SharedState>>,
    parent_hwnd: isize,
    url: &str,
    waker: &UiWaker,
) {
    let (is_private, space_key, is_welcome, welcome_dark) = {
        let state = lock_state(shared);
        // Load errors must not block (re)creation of a not-yet-created
        // browser; creation failures live in create_error instead.
        if state.closed || state.created || state.hwnd.is_some() {
            return;
        }
        (
            state.private,
            state.space_key.clone(),
            state.welcome,
            state.welcome_dark,
        )
    };

    let runtime = RuntimeStyle::ALLOY;
    let window_info = WindowInfo {
        runtime_style: runtime,
        ..Default::default()
    };
    let parent = cef::sys::HWND(parent_hwnd as *mut cef::sys::HWND__);
    let placeholder = Rect {
        x: 0,
        y: 0,
        width: 1,
        height: 1,
    };
    let mut window_info = window_info.set_as_child(parent, &placeholder);
    // Keep the child hidden until `apply_tab_window` has its real bounds.
    window_info.style &= !windows_sys::Win32::UI::WindowsAndMessaging::WS_VISIBLE;

    let mut client = CefClient::new(
        tab_id,
        Arc::clone(shared),
        waker.clone(),
        url.to_owned(),
        parent_hwnd,
        false,
        Arc::clone(state),
    );
    let url_string = CefString::from(url);
    // Welcome browser: opaque card ground for the shell's current
    // appearance (shared scheme helper; the scheme test pins it
    // against both HTML --card values) so the first frame matches
    // the page card instead of flashing. Verified field in pinned
    // cef 158.1.1: `BrowserSettings.background_color: u32`.
    let browser_settings = if is_welcome {
        BrowserSettings {
            background_color: super::scheme::welcome_background_color(welcome_dark),
            ..Default::default()
        }
    } else {
        BrowserSettings::default()
    };
    // F1/R4d context choice: private overrides everything (ephemeral);
    // a non-legacy Space gets its persistent per-Space context keyed by
    // stable Space id; the legacy Space (id 0 sentinel / unknown) uses
    // the global context (None). Both non-global paths fail closed.
    let space_context_name = if is_private {
        None
    } else {
        space_key
            .as_deref()
            .filter(|key| !key.is_empty() && *key != "id:0")
    };
    let mut private_context = if is_private {
        match state.contexts.private_context() {
            Some(context) => Some(context),
            None => {
                // Fail closed: never fall back to the persistent global
                // context for a private tab.
                let mut state = lock_state(shared);
                if !state.created {
                    state.create_error = Some("private browsing context unavailable".to_owned());
                    state.create_posted = false;
                }
                drop(state);
                waker.engine_wake();
                return;
            }
        }
    } else if let Some(space_name) = space_context_name {
        match state.contexts.space_context(space_name) {
            Some(context) => Some(context),
            None => {
                let mut state = lock_state(shared);
                if !state.created {
                    state.create_error = Some("space browsing context unavailable".to_owned());
                    state.create_posted = false;
                }
                drop(state);
                waker.engine_wake();
                return;
            }
        }
    } else {
        None
    };
    let result = browser_host_create_browser(
        Some(&window_info),
        Some(&mut client),
        Some(&url_string),
        Some(&browser_settings),
        None,
        private_context.as_mut(),
    );
    if result == 0 {
        let mut state = lock_state(shared);
        // Defensive: if a callback ever raced ahead of this return and a
        // browser was created, do not stamp a creation error over it.
        if state.created {
            return;
        }
        state.create_error = Some("CEF could not create the browser view".to_owned());
        // No browser will ever arrive to clear the in-flight marker;
        // reset it (the create_error gate still prevents an automatic
        // retry loop until a user action clears the error).
        state.create_posted = false;
        drop(state);
        waker.engine_wake();
    }
}

pub(super) fn apply_needed(state: &SharedState) -> bool {
    let Some(bounds) = state.bounds else {
        return false;
    };
    if state.applied_bounds != Some(bounds)
        || state.applied_visible != Some(state.visible)
        || state.applied_focus != Some(state.want_focus)
        || (!state.want_focus && state.page_focus)
    {
        return true;
    }
    // R4b: CEF re-hides a secondary split pane's child window shortly
    // after creation (its internal hidden state starts true because
    // WindowInfo is created without WS_VISIBLE), even though our
    // apply already showed it — applied_visible reads true while
    // IsWindowVisible is false, leaving a black pane. Re-applying
    // re-shows it; a manual ShowWindow sticks, so this converges.
    state.visible
        && state.hwnd.is_some_and(|hwnd| {
            hwnd != 0
                    // SAFETY: `hwnd` is this tab's live CEF child handle
                    // (stored at creation, cleared on close); visibility
                    // queries only read window metadata.
                    && unsafe { IsWindowVisible(hwnd as *mut core::ffi::c_void) } == 0
        })
}

pub(super) fn post_apply_task(tab_id: u64, shared: &Arc<Mutex<SharedState>>) {
    let mut task = ApplyWindowTask::new(tab_id, Arc::clone(shared));
    let _ = post_task(ThreadId::UI, Some(&mut task));
}

/// Apply the tab's desired bounds, visibility and focus on CEF's UI thread.
pub(super) fn apply_tab_window(tab_id: u64, shared: &Arc<Mutex<SharedState>>) {
    if currently_on(ThreadId::UI) == 0 {
        post_apply_task(tab_id, shared);
        return;
    }
    let (bounds, visible, want_focus, applied_bounds, applied_visible, applied_focus) = {
        let state = lock_state(shared);
        if state.closed || !state.created {
            return;
        }
        let Some(bounds) = state.bounds else {
            return;
        };
        (
            bounds,
            state.visible,
            state.want_focus,
            state.applied_bounds,
            state.applied_visible,
            state.applied_focus,
        )
    };
    let browser = BROWSERS.with(|browsers| browsers.borrow().get(&tab_id).cloned());
    let Some(browser) = browser else {
        return;
    };
    let Some(host) = browser.host() else {
        return;
    };
    let hwnd = host.window_handle().0 as isize;
    if hwnd == 0 {
        return;
    }
    let (x, y, width, height) = bounds;
    let mut moved = false;
    if applied_bounds != Some(bounds) {
        // SAFETY: `hwnd` is this live CEF child window's handle. `SetWindowPos`
        // repositions/resizes only that child inside its parent; the flags
        // keep z-order and activation unchanged.
        unsafe {
            SetWindowPos(
                hwnd as *mut core::ffi::c_void,
                std::ptr::null_mut(),
                x,
                y,
                width,
                height,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            );
        }
        let mut state = lock_state(shared);
        state.applied_bounds = Some(bounds);
        moved = true;
    }
    // R4b: also re-show when CEF hid the child behind our back
    // (applied_visible already reads desired, but the OS window is
    // hidden) — see `apply_needed`.
    // SAFETY: `hwnd` is the live CEF child handle obtained above.
    let os_hidden = visible && unsafe { IsWindowVisible(hwnd as *mut core::ffi::c_void) } == 0;
    if applied_visible != Some(visible) || os_hidden {
        // SAFETY: `hwnd` is the live CEF child window handle obtained above.
        // `SW_SHOWNOACTIVATE` displays it without taking focus from the shell.
        unsafe {
            ShowWindow(
                hwnd as *mut core::ffi::c_void,
                if visible { SW_SHOWNOACTIVATE } else { SW_HIDE },
            );
        }
        let mut state = lock_state(shared);
        state.applied_visible = Some(visible);
    }
    if visible && moved {
        host.was_resized();
        host.notify_screen_info_changed();
    }
    let want_focus_now = want_focus;
    if !want_focus_now {
        let (need_blur, applied_already) = {
            let state = lock_state(shared);
            (state.page_focus, state.applied_focus)
        };
        if need_blur || applied_already == Some(true) {
            // R4b: don't blur a *visible* secondary split pane through
            // CEF — together with the re-show guard in `apply_needed`
            // this keeps secondary panes painted (a CEF blur after our
            // ShowWindow can re-hide the child). OS keyboard routing
            // still follows the window with real OS focus (the focused
            // pane), so skipping the CEF blur here is safe; the
            // bookkeeping below still runs.
            if !visible {
                host.set_focus(0);
            }
            let mut state = lock_state(shared);
            state.applied_focus = Some(false);
            state.page_focus = false;
            state.programmatic_focus = false;
        } else if applied_already != Some(false) {
            let mut state = lock_state(shared);
            state.applied_focus = Some(false);
        }
    } else {
        let already_page_focus = lock_state(shared).page_focus;
        if !already_page_focus {
            let mut state = lock_state(shared);
            state.programmatic_focus = true;
            drop(state);
            host.set_focus(1);
        }
        let mut state = lock_state(shared);
        state.applied_focus = Some(true);
    }
    let _ = applied_focus;
}

/// Return OS keyboard focus from a CEF/WebView2 child to the parent window
/// (and therefore the shell chrome). Called on the shell thread.
pub(super) fn focus_parent_window(parent_hwnd: isize) {
    if parent_hwnd == 0 {
        return;
    }
    // SAFETY: the parent HWND belongs to this winit window on the calling
    // thread; `SetFocus` only changes keyboard focus within this thread's
    // message queue.
    unsafe {
        SetFocus(parent_hwnd as *mut core::ffi::c_void);
    }
}
