//! Servo delegate bridge.
//!
//! Delegate callbacks only enqueue state changes and request a redraw. The
//! engine applies those changes on the main thread between frames, so no
//! engine borrow is ever held while Servo is calling back into us.

use std::cell::RefCell;
use std::rc::Rc;

use servo::{
    Cursor, DeviceIntRect, EmbedderControl, EmbedderControlId, LoadStatus, TraversalId, WebView,
    WebViewDelegate, WebViewId,
};
use url::Url;
use winit::window::Window;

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

pub struct DelegateShared {
    events: RefCell<Vec<DelegateEvent>>,
    window: Rc<Window>,
}

impl DelegateShared {
    pub fn new(window: Rc<Window>) -> Rc<Self> {
        Rc::new(Self {
            events: RefCell::new(Vec::new()),
            window,
        })
    }

    fn push(&self, event: DelegateEvent) {
        self.events.borrow_mut().push(event);
        self.window.request_redraw();
    }

    fn redraw(&self) {
        self.window.request_redraw();
    }

    pub fn drain_events(&self) -> Vec<DelegateEvent> {
        let mut events = self.events.borrow_mut();
        events.drain(..).collect()
    }
}

pub struct EngineDelegate {
    shared: Rc<DelegateShared>,
}

impl EngineDelegate {
    pub fn new(shared: Rc<DelegateShared>) -> Rc<Self> {
        Rc::new(Self { shared })
    }
}

impl WebViewDelegate for EngineDelegate {
    fn notify_url_changed(&self, _webview: WebView, _url: Url) {
        self.shared.redraw();
    }

    fn notify_page_title_changed(&self, _webview: WebView, _title: Option<String>) {
        self.shared.redraw();
    }

    fn notify_status_text_changed(&self, _webview: WebView, _status: Option<String>) {
        self.shared.redraw();
    }

    fn notify_animating_changed(&self, _webview: WebView, _animating: bool) {
        self.shared.redraw();
    }

    fn notify_load_status_changed(&self, _webview: WebView, _status: LoadStatus) {
        self.shared.redraw();
    }

    fn notify_cursor_changed(&self, _webview: WebView, _cursor: Cursor) {
        self.shared.redraw();
    }

    fn notify_history_changed(&self, _webview: WebView, _entries: Vec<Url>, _current: usize) {
        self.shared.redraw();
    }

    fn notify_new_frame_ready(&self, _webview: WebView) {
        self.shared.redraw();
    }

    fn notify_traversal_complete(&self, _webview: WebView, _traversal_id: TraversalId) {
        self.shared.redraw();
    }

    fn notify_closed(&self, webview: WebView) {
        self.shared.push(DelegateEvent::Closed {
            webview_id: webview.id(),
        });
    }

    fn notify_crashed(&self, webview: WebView, reason: String, backtrace: Option<String>) {
        self.shared.push(DelegateEvent::Crashed {
            webview_id: webview.id(),
            reason,
            backtrace,
        });
    }

    fn show_embedder_control(&self, webview: WebView, control: EmbedderControl) {
        // Select/color/file pickers, dialogs, context menus and tooltips are
        // not implemented yet. Ignoring them leaves Servo's default behavior
        // in place; this limitation is documented in the integration report.
        if let EmbedderControl::InputMethod(input_method) = control {
            let info = ImeInfo {
                control_id: input_method.id(),
                position: input_method.position(),
                multiline: input_method.multiline(),
            };
            self.shared.push(DelegateEvent::ImeControlShown {
                webview_id: webview.id(),
                info,
            });
        }
    }

    fn hide_embedder_control(&self, webview: WebView, control_id: EmbedderControlId) {
        self.shared.push(DelegateEvent::ImeControlHidden {
            webview_id: webview.id(),
            control_id,
        });
    }
}
