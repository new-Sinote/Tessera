//! Servo delegate bridge.
//!
//! Delegate callbacks only enqueue state changes and ask for a redraw. The
//! browser shell applies those changes on its own thread between frames, so no
//! `Shell` borrow is ever held while Servo is calling back into us.

use std::rc::{Rc, Weak};

use servo::{
    Cursor, DeviceIntRect, EmbedderControl, EmbedderControlId, LoadStatus, TraversalId, WebView,
    WebViewDelegate, WebViewId,
};
use url::Url;

use crate::shell::Shell;

/// Information kept from the latest `InputMethodControl` requested by a page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImeInfo {
    pub control_id: EmbedderControlId,
    pub position: DeviceIntRect,
    pub multiline: bool,
}

#[derive(Clone, Debug)]
pub enum DelegateEvent {
    ImeControlShown {
        webview_id: WebViewId,
        info: ImeInfo,
    },
    ImeControlHidden {
        webview_id: WebViewId,
        control_id: EmbedderControlId,
    },
    Closed {
        webview_id: WebViewId,
    },
    Crashed {
        webview_id: WebViewId,
        reason: String,
        backtrace: Option<String>,
    },
}

pub struct AppDelegate {
    shell: Weak<Shell>,
}

impl AppDelegate {
    pub fn new(shell: Weak<Shell>) -> Rc<Self> {
        Rc::new(Self { shell })
    }

    fn redraw(&self) {
        if let Some(shell) = self.shell.upgrade() {
            shell.request_redraw();
        }
    }

    fn push(&self, event: DelegateEvent) {
        if let Some(shell) = self.shell.upgrade() {
            shell.push_delegate_event(event);
        }
    }

    fn trace(&self, message: &str) {
        if let Some(shell) = self.shell.upgrade() {
            shell.trace(message);
        }
    }
}

impl WebViewDelegate for AppDelegate {
    fn notify_url_changed(&self, _webview: WebView, url: Url) {
        self.trace(&format!("url-changed {url}"));
        self.redraw();
    }

    fn notify_page_title_changed(&self, _webview: WebView, title: Option<String>) {
        self.trace(&format!(
            "page-title {}",
            title.as_deref().unwrap_or("<none>")
        ));
        self.redraw();
    }

    fn notify_status_text_changed(&self, _webview: WebView, status: Option<String>) {
        self.trace(&format!(
            "status-text {}",
            status.as_deref().unwrap_or("<none>")
        ));
        self.redraw();
    }

    fn notify_animating_changed(&self, _webview: WebView, animating: bool) {
        self.trace(&format!("animating {animating}"));
        self.redraw();
    }

    fn notify_load_status_changed(&self, _webview: WebView, status: LoadStatus) {
        self.trace(&format!("load-status {status:?}"));
        self.redraw();
    }

    fn notify_cursor_changed(&self, _webview: WebView, _cursor: Cursor) {
        self.redraw();
    }

    fn notify_history_changed(&self, _webview: WebView, _entries: Vec<Url>, _current: usize) {
        self.redraw();
    }

    fn notify_new_frame_ready(&self, _webview: WebView) {
        self.redraw();
    }

    fn notify_traversal_complete(&self, _webview: WebView, _traversal_id: TraversalId) {
        self.trace("traversal-complete");
        self.redraw();
    }

    fn notify_closed(&self, webview: WebView) {
        self.push(DelegateEvent::Closed {
            webview_id: webview.id(),
        });
        self.redraw();
    }

    fn notify_crashed(&self, webview: WebView, reason: String, backtrace: Option<String>) {
        self.push(DelegateEvent::Crashed {
            webview_id: webview.id(),
            reason,
            backtrace,
        });
        self.redraw();
    }

    fn show_embedder_control(&self, webview: WebView, control: EmbedderControl) {
        // Select/color/file pickers, dialogs, context menus and tooltips are
        // not implemented in Stage 1b. Ignoring them leaves Servo's default
        // behavior in place; this is documented in the Stage 1b report/ADR.
        if let EmbedderControl::InputMethod(input_method) = control {
            let info = ImeInfo {
                control_id: input_method.id(),
                position: input_method.position(),
                multiline: input_method.multiline(),
            };
            self.push(DelegateEvent::ImeControlShown {
                webview_id: webview.id(),
                info,
            });
            self.redraw();
        }
    }

    fn hide_embedder_control(&self, webview: WebView, control_id: EmbedderControlId) {
        self.push(DelegateEvent::ImeControlHidden {
            webview_id: webview.id(),
            control_id,
        });
        self.redraw();
    }
}
