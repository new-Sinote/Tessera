//! Extension action popup (uBO Lite) shell state and GPUI surfaces.
//!
//! The popup itself is a native CEF child owned by the engine (shown at
//! the engine's anchored rect while `ext_popup_open` is true; the
//! engine hides tab children meanwhile per the CEF child occlusion
//! rule). This module owns the shell-side flag, focus return on close,
//! and the transparent full-window click-away layer: because tab
//! children are hidden while the popup is open, every GPUI press outside
//! the native popup reaches this layer and closes the popup.

use gpui_kit::{div, Context, InteractiveElement, IntoElement, MouseButton, Styled, Window};

use super::BrowserShell;

impl BrowserShell {
    /// Shield click: toggle the extension popup. When no extension
    /// popup URL is available (none installed/enabled, or the engine
    /// is not running), say so honestly instead of faking a toggle.
    pub(super) fn toggle_ext_popup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.ext_popup_open {
            self.close_ext_popup(window, cx);
            return;
        }
        let opened = match self.engine.as_mut() {
            Some(engine) => {
                let opened = engine.open_extension_popup();
                if opened {
                    engine.focus_shell();
                }
                opened
            }
            None => {
                self.show_toast("uBO Lite is not available yet".to_owned());
                return;
            }
        };
        if opened {
            self.ext_popup_open = true;
            // The shield press is a chrome interaction: keep ownership
            // with the shell (never a pending page click) and land GPUI
            // focus on the root so Esc reaches the shell while open.
            self.focus.chrome_pressed();
            self.focus_root(window, cx);
            self.sync_engine_focus(true);
            // Hide the active tab child (CEF child occlusion rule) so
            // the native popup is the only CEF child shown.
            self.reconcile_engine();
            cx.notify();
        } else {
            self.show_toast("uBO Lite popup unavailable".to_owned());
        }
    }

    /// Close the extension popup: hide the CEF popup child, return OS
    /// keyboard focus to the shell, and reconcile so the active tab
    /// child is restored while the shell (not the page) keeps the
    /// keyboard.
    pub(super) fn close_ext_popup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.ext_popup_open {
            return;
        }
        self.ext_popup_open = false;
        if let Some(engine) = self.engine.as_mut() {
            engine.close_extension_popup();
            engine.focus_shell();
        }
        self.focus.chrome_pressed();
        self.focus_root(window, cx);
        // Tell the engine chrome owns the keyboard BEFORE reconciling:
        // otherwise a page that owned it before the popup opened would
        // be handed OS focus again during the re-show apply.
        self.sync_engine_focus(true);
        self.reconcile_engine();
        cx.notify();
    }

    /// Transparent full-window click-away layer shown while the popup
    /// is open. The popup is a native child HWND (painted above GPUI),
    /// so clicks inside it never reach GPUI; every click that does
    /// reach GPUI is outside the popup and closes it.
    pub(super) fn render_ext_popup_layer(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        if !self.ext_popup_open {
            return None;
        }
        let layer = div()
            .id("ext-popup-click-away")
            .absolute()
            .inset_0()
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _event, window, cx| {
                    this.close_ext_popup(window, cx);
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _event, window, cx| {
                    this.close_ext_popup(window, cx);
                }),
            );
        Some(layer.into_any_element())
    }
}
