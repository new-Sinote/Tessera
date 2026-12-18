//! Web content engine facade: Tessera renders pages with CEF.
//!
//! The egui shell and tab model delegate web-page rendering to the Chromium
//! Embedded Framework (CEF), one windowed native child HWND per web tab (see
//! `cef`). Internal `tessera://` pages are always drawn by egui and never
//! reach the engine. Servo and WebView2 backends were removed on 2026-12-18
//! when CEF became the only engine; `--engine` now accepts only `cef`
//! (or omission), for compatibility with older launch scripts.
//!
//! No `unsafe` code lives in this module; FFI glue is isolated in the CEF
//! backend module with `// SAFETY:` comments.

pub mod cef;
mod focus;
mod geometry;
pub mod repaint;

use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use egui::Ui;
use egui_glow::EguiGlow;
use url::Url;
use winit::event::WindowEvent;
use winit::event_loop::EventLoopProxy;
use winit::window::Window;

use crate::UserEvent;

/// Snapshot of the active web view, synced back into the shell tab model.
pub struct ActiveViewState {
    pub url: Option<String>,
    pub title: Option<String>,
    pub pending: bool,
}

/// Compare two URL strings by parsed value, falling back to exact text.
pub fn same_url(a: &str, b: &str) -> bool {
    match (Url::parse(a), Url::parse(b)) {
        (Ok(left), Ok(right)) => left == right,
        _ => a == b,
    }
}

/// Reject removed-engine selections early. CEF is the only engine now, so an
/// omitted or `cef` selection passes and anything else is a startup error
/// that names the replacement instead of silently substituting an engine.
pub fn validate_engine_selection() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let mut requested: Option<String> = None;
    while let Some(arg) = args.next() {
        if let Some(value) = arg.strip_prefix("--engine=") {
            requested = Some(value.to_owned());
        } else if arg == "--engine" {
            match args.next() {
                Some(value) => requested = Some(value),
                None => return Err("--engine needs a value: cef".to_owned()),
            }
        }
    }
    if requested.is_none() {
        if let Ok(value) = std::env::var("TESSERA_ENGINE") {
            if !value.trim().is_empty() {
                requested = Some(value);
            }
        }
    }
    match requested {
        Some(value) => check_engine_name(&value),
        None => Ok(()),
    }
}

fn check_engine_name(value: &str) -> Result<(), String> {
    match value.trim().to_ascii_lowercase().as_str() {
        "cef" | "chromium" => Ok(()),
        "servo" => Err("Servo was removed from Tessera; the engine is now CEF \
             (omit --engine or pass --engine=cef)"
            .to_owned()),
        "webview2" | "wv2" | "edge" => {
            Err("WebView2 was removed from Tessera; the engine is now CEF \
             (omit --engine or pass --engine=cef)"
                .to_owned())
        }
        _ => Err(format!("unknown engine \"{value}\": expected cef")),
    }
}

/// Waker and shortcut dispatcher handed to the engine.
///
/// The engine calls these from whatever thread receives its callbacks; the
/// winit proxy is thread-safe, so shortcut and wake notifications always land
/// on the winit event loop thread.
#[derive(Clone)]
pub struct UiWaker {
    // `EventLoopProxy` is `Send` but not `Sync`; the mutex allows native
    // engine callbacks to share one waker across their worker threads.
    proxy: Arc<Mutex<EventLoopProxy<UserEvent>>>,
    shutting_down: Arc<AtomicBool>,
}

impl UiWaker {
    pub fn new(proxy: EventLoopProxy<UserEvent>, shutting_down: Arc<AtomicBool>) -> Self {
        Self {
            proxy: Arc::new(Mutex::new(proxy)),
            shutting_down,
        }
    }

    fn send(&self, event: UserEvent) {
        let result = match self.proxy.lock() {
            Ok(proxy) => proxy.send_event(event),
            Err(poisoned) => poisoned.into_inner().send_event(event),
        };
        if result.is_err() && !self.shutting_down.load(Ordering::Acquire) {
            eprintln!("tessera: failed to wake event loop");
        }
    }

    pub fn shutdown_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.shutting_down)
    }

    pub fn engine_wake(&self) {
        self.send(UserEvent::EngineWake);
    }

    pub fn shortcut(&self, shortcut: ShellShortcut) {
        self.send(UserEvent::EngineShortcut(shortcut));
    }

    /// Tell the shell to adopt a CEF-created popup browser as a new tab.
    /// Called from CEF's UI thread inside `on_before_popup`.
    pub fn open_popup_tab(&self, tab_id: u64, opener_tab_id: u64, url: String, activate: bool) {
        self.send(UserEvent::OpenPopupTab {
            tab_id,
            opener_tab_id,
            url,
            activate,
        });
    }

    /// Tell the shell a page closed its own tab (popup `window.close()`).
    /// Called from CEF's UI thread inside `on_before_close` when the shell
    /// did not initiate the close.
    pub fn page_closed_tab(&self, tab_id: u64) {
        self.send(UserEvent::PageClosedTab(tab_id));
    }
}

/// Shell-level keyboard shortcuts forwarded by the native engine while the
/// page itself holds keyboard focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellShortcut {
    NewTab,
    CloseTab,
    FocusOmnibox,
    ToggleSidebar,
    OpenSettings,
    PrevTab,
    NextTab,
    Reload,
    Back,
    Forward,
}

impl ShellShortcut {
    /// Map a shortcut from modifiers and Windows virtual-key / winit key data.
    ///
    /// `ctrl`, `alt` and `shift` are the modifier states; `key` is an
    /// uppercase virtual-key code on Windows or a physical key code.
    pub fn from_virtual_key(ctrl: bool, alt: bool, shift: bool, virtual_key: u32) -> Option<Self> {
        const VK_TAB: u32 = 0x09;
        const VK_F5: u32 = 0x74;
        const VK_LEFT: u32 = 0x25;
        const VK_RIGHT: u32 = 0x27;
        const VK_L: u32 = 0x4C;
        const VK_T: u32 = 0x54;
        const VK_W: u32 = 0x57;
        const VK_R: u32 = 0x52;
        const VK_B: u32 = 0x42;
        const VK_OEM_COMMA: u32 = 0xBC;

        if ctrl && !alt {
            return match virtual_key {
                VK_TAB if shift => Some(Self::PrevTab),
                VK_TAB => Some(Self::NextTab),
                VK_L => Some(Self::FocusOmnibox),
                VK_T => Some(Self::NewTab),
                VK_W => Some(Self::CloseTab),
                VK_R => Some(Self::Reload),
                VK_B => Some(Self::ToggleSidebar),
                VK_OEM_COMMA => Some(Self::OpenSettings),
                _ => None,
            };
        }
        if alt && !ctrl {
            return match virtual_key {
                VK_LEFT => Some(Self::Back),
                VK_RIGHT => Some(Self::Forward),
                _ => None,
            };
        }
        if !ctrl && !alt && !shift && virtual_key == VK_F5 {
            return Some(Self::Reload);
        }
        None
    }
}

/// The embedded web content engine (CEF).
pub struct Engine {
    inner: cef::CefEngine,
}

impl Engine {
    pub fn new(window: Rc<Window>, waker: &UiWaker) -> Result<Self, String> {
        cef::CefEngine::new(window, waker.clone())
            .map(|inner| Self { inner })
            .map_err(|error| format!("CEF could not start: {error}"))
    }

    pub fn display_name(&self) -> &'static str {
        "CEF"
    }

    /// Product release of the embedded engine.
    pub fn display_version(&self) -> String {
        self.inner.display_version()
    }

    /// Short status phrase such as "CEF 158.1.1 attached".
    pub fn status_label(&self) -> String {
        format!("CEF {} attached", self.inner.display_version())
    }

    pub fn web_rendering_available(&self) -> bool {
        self.inner.web_rendering_available()
    }

    /// True for shell-drawn `tessera://` pages, which never reach the engine.
    pub fn is_internal(url: &str) -> bool {
        url.starts_with("tessera://")
    }

    pub fn spin(&mut self) {
        self.inner.spin();
    }

    pub fn on_engine_wake(&mut self) {
        self.inner.on_engine_wake();
    }

    /// Drop every web view and shut down engine-specific runtime state.
    pub fn shutdown(&mut self) {
        self.inner.shutdown();
    }

    pub fn reconcile(&mut self, valid_tabs: &[u64], active: Option<(u64, &str)>) -> bool {
        self.inner.reconcile(valid_tabs, active)
    }

    pub fn sync_active_view(&mut self) -> Option<ActiveViewState> {
        self.inner.sync_active_view()
    }

    pub fn reload_tab(&mut self, tab_id: u64) {
        self.inner.reload_tab(tab_id);
    }

    pub fn paint_active_content(&mut self, ui: &mut Ui, content_rect: egui::Rect) {
        self.inner.paint_active_content(ui, content_rect);
    }

    pub fn on_address_submitted(&mut self) {
        self.inner.on_address_submitted();
    }

    pub fn sync_focus_from_egui(&mut self, ctx: &egui::Context) {
        self.inner.sync_focus_from_egui(ctx);
    }

    /// Route a winit window event; returns true when the page content area
    /// took keyboard focus from egui.
    pub fn handle_window_event(&mut self, event: &WindowEvent, egui: &mut EguiGlow) -> bool {
        self.inner.handle_window_event(event, egui)
    }

    pub fn sync_ime(&mut self, egui_allow_ime: bool) {
        self.inner.sync_ime(egui_allow_ime);
    }

    pub fn update_cursor(&mut self, egui_cursor: egui::CursorIcon) {
        self.inner.update_cursor(egui_cursor);
    }

    pub fn set_window_title(&mut self, title: &str) {
        self.inner.set_window_title(title);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_selection_is_cef_only() {
        assert!(check_engine_name("cef").is_ok());
        assert!(check_engine_name(" CEF ").is_ok());
        assert!(check_engine_name("chromium").is_ok());
        assert!(check_engine_name("servo").is_err());
        assert!(check_engine_name("webview2").is_err());
        assert!(check_engine_name("gecko").is_err());
    }

    #[test]
    fn same_url_compares_parsed_values() {
        assert!(same_url("https://example.com", "https://example.com/"));
        assert!(!same_url("https://example.com/", "https://example.com/a"));
        assert!(same_url("weird", "weird"));
        assert!(!same_url("weird", "other"));
    }

    #[test]
    fn internal_urls_are_tessera_pages() {
        assert!(Engine::is_internal("tessera://newtab"));
        assert!(Engine::is_internal("tessera://settings"));
        assert!(!Engine::is_internal("https://example.com/"));
        assert!(!Engine::is_internal("file:///C:/temp/page.html"));
    }

    #[test]
    fn shell_shortcuts_map_virtual_keys() {
        assert_eq!(
            ShellShortcut::from_virtual_key(true, false, false, 0x4C),
            Some(ShellShortcut::FocusOmnibox)
        );
        assert_eq!(
            ShellShortcut::from_virtual_key(true, false, true, 0x09),
            Some(ShellShortcut::PrevTab)
        );
        assert_eq!(
            ShellShortcut::from_virtual_key(true, false, false, 0x09),
            Some(ShellShortcut::NextTab)
        );
        assert_eq!(
            ShellShortcut::from_virtual_key(false, true, false, 0x25),
            Some(ShellShortcut::Back)
        );
        assert_eq!(
            ShellShortcut::from_virtual_key(false, false, false, 0x74),
            Some(ShellShortcut::Reload)
        );
        assert_eq!(
            ShellShortcut::from_virtual_key(true, true, false, 0x4C),
            None
        );
        assert_eq!(
            ShellShortcut::from_virtual_key(false, false, false, 0x41),
            None
        );
    }
}
