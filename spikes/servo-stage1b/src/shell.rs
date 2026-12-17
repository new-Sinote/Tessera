//! Owns the browser shell: egui chrome, Servo tabs, focus routing, IME, input
//! translation, compositing, and repaint scheduling.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::error::Error;
use std::io;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use egui::{
    Align, Align2, Button, Color32, FontId, Frame, Id, Key, LayerId, Layout, Margin, PaintCallback,
    Panel, Rect as EguiRect, TextEdit,
};
use egui_glow::{CallbackFn, EguiGlow};
use euclid::{Point2D, Rect, Scale, Size2D};
use servo::{
    EventLoopWaker, ImeEvent, InputEvent, LoadStatus, OffscreenRenderingContext, RenderingContext,
    Servo, WebView, WebViewBuilder, WebViewId, WindowRenderingContext,
};
use url::Url;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, Ime, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow};
use winit::keyboard::{KeyCode, ModifiersState, PhysicalKey};
use winit::window::{CursorIcon, Window};

use crate::delegate::{AppDelegate, DelegateEvent, ImeInfo};
use crate::focus::FocusState;
use crate::geometry::{blit_rect, ViewportGeometry};
use crate::repaint::{RepaintAction, RepaintScheduler};
use crate::{address, input, tabs};

const ADDRESS_BAR_SALT: &str = "stage1b-address-bar";
const NEW_TAB_URL: &str = "about:blank";
const TOOLBAR_BG: Color32 = Color32::from_rgb(28, 30, 36);
const STATUS_BG: Color32 = Color32::from_rgb(24, 26, 32);
const PAGE_BG: Color32 = Color32::from_rgb(18, 19, 24);
const TEXT_COLOR: Color32 = Color32::from_rgb(232, 234, 240);

fn address_bar_id() -> Id {
    Id::unique(ADDRESS_BAR_SALT)
}

fn new_tab_url() -> Result<Url, url::ParseError> {
    Url::parse(NEW_TAB_URL)
}

fn display_url(url: &Url) -> String {
    if url.as_str() == NEW_TAB_URL {
        String::new()
    } else {
        url.as_str().to_owned()
    }
}

fn fallback_title(url_text: &str) -> String {
    if url_text.is_empty() {
        return "New Tab".to_owned();
    }
    Url::parse(url_text)
        .ok()
        .and_then(|url| url.host_str().map(str::to_owned))
        .unwrap_or_else(|| url_text.to_owned())
}

fn load_status_label(status: LoadStatus) -> &'static str {
    match status {
        LoadStatus::Started | LoadStatus::HeadParsed => "Loading...",
        LoadStatus::Complete => "Ready",
        LoadStatus::Stopped => "Stopped",
    }
}

#[derive(Clone, Copy, Debug)]
enum Action {
    SelectTab(usize),
    CloseTab(usize),
    CloseActiveTab,
    NewTab,
    Back,
    Forward,
    Reload,
    Navigate,
    FocusAddress,
}

struct Tab {
    webview: WebView,
    offscreen: Rc<OffscreenRenderingContext>,
    /// Last URL text displayed in the address bar for this tab.
    url_text: RefCell<String>,
    ime: Option<ImeInfo>,
    crashed: Option<String>,
}

#[derive(Clone, Debug)]
struct TabMeta {
    title: String,
}

struct ActiveSnapshot {
    id: WebViewId,
    webview: WebView,
    offscreen: Rc<OffscreenRenderingContext>,
    crashed: Option<String>,
    title: String,
    url_text: String,
    can_back: bool,
    can_forward: bool,
    load_status: &'static str,
    status_text: Option<String>,
}

struct Snapshot {
    tabs: Vec<TabMeta>,
    active_index: usize,
    active: Option<ActiveSnapshot>,
    can_back: bool,
    can_forward: bool,
}

pub struct Shell {
    // Field order is drop order: tabs, servo, and egui are torn down before
    // the GL rendering context, and the winit window drops last.
    tabs: RefCell<Vec<Tab>>,
    servo: Servo,
    delegate: Rc<AppDelegate>,
    signals: Arc<RepaintScheduler>,
    egui: RefCell<EguiGlow>,
    rendering_context: Rc<WindowRenderingContext>,
    active: Cell<usize>,
    focus: Cell<FocusState>,
    viewport: Cell<Option<ViewportGeometry>>,
    content_rect: Cell<Option<EguiRect>>,
    active_resize: Cell<Option<(WebViewId, u32, u32)>>,
    address_text: RefCell<String>,
    synced_url_text: RefCell<Option<String>>,
    select_address_all: Cell<bool>,
    notice: RefCell<Option<String>>,
    ime_composing: Cell<bool>,
    ime_allowed_actual: Cell<bool>,
    egui_last_allow_ime: Cell<bool>,
    ime_last_area: Cell<Option<(i32, i32, u32, u32)>>,
    modifiers: Cell<ModifiersState>,
    cursor_px: Cell<Option<(f64, f64)>>,
    cursor_last: Cell<CursorIcon>,
    page_hovered: Cell<bool>,
    captured_button: Cell<Option<MouseButton>>,
    suppressed_keys: RefCell<HashSet<PhysicalKey>>,
    delegate_events: RefCell<Vec<DelegateEvent>>,
    pending_actions: RefCell<Vec<Action>>,
    window_title: RefCell<String>,
    frames: Cell<u64>,
    trace_frames: bool,
    started: Instant,
    shutting_down: Arc<AtomicBool>,
    // Keep the winit window last so GL contexts and webviews drop first.
    window: Window,
}

impl Shell {
    pub fn new(
        window: Window,
        rendering_context: Rc<WindowRenderingContext>,
        egui: EguiGlow,
        servo: Servo,
        initial_url: &Url,
        shutting_down: Arc<AtomicBool>,
    ) -> Result<Rc<Self>, Box<dyn Error>> {
        let signals = Arc::new(RepaintScheduler::new());
        let repaint_signals = Arc::clone(&signals);
        egui.egui_ctx
            .set_request_repaint_callback(move |info| repaint_signals.request(info.delay));

        let shell = Rc::new_cyclic(|weak| {
            let delegate = AppDelegate::new(weak.clone());
            Self {
                tabs: RefCell::new(Vec::new()),
                servo,
                delegate,
                signals,
                egui: RefCell::new(egui),
                rendering_context,
                active: Cell::new(0),
                focus: Cell::new(FocusState::new()),
                viewport: Cell::new(None),
                content_rect: Cell::new(None),
                active_resize: Cell::new(None),
                address_text: RefCell::new(String::new()),
                synced_url_text: RefCell::new(None),
                select_address_all: Cell::new(false),
                notice: RefCell::new(None),
                ime_composing: Cell::new(false),
                ime_allowed_actual: Cell::new(false),
                egui_last_allow_ime: Cell::new(false),
                ime_last_area: Cell::new(None),
                modifiers: Cell::new(ModifiersState::empty()),
                cursor_px: Cell::new(None),
                cursor_last: Cell::new(CursorIcon::Default),
                page_hovered: Cell::new(false),
                captured_button: Cell::new(None),
                suppressed_keys: RefCell::new(HashSet::new()),
                delegate_events: RefCell::new(Vec::new()),
                pending_actions: RefCell::new(Vec::new()),
                window_title: RefCell::new(String::new()),
                frames: Cell::new(0),
                trace_frames: std::env::var_os("STAGE1B_TRACE_FRAMES").is_some(),
                started: Instant::now(),
                shutting_down,
                window,
            }
        });
        shell.create_tab(initial_url.clone())?;
        Ok(shell)
    }

    pub fn window_id(&self) -> winit::window::WindowId {
        self.window.id()
    }

    pub fn request_redraw(&self) {
        self.window.request_redraw();
    }

    pub fn push_delegate_event(&self, event: DelegateEvent) {
        self.delegate_events.borrow_mut().push(event);
    }

    pub fn trace(&self, message: &str) {
        if self.trace_frames {
            eprintln!(
                "stage1b: t={:.3}s {message}",
                self.started.elapsed().as_secs_f64()
            );
        }
    }

    pub fn on_servo_wake(&self) {
        self.servo.spin_event_loop();
        self.window.request_redraw();
    }

    pub fn about_to_wait(&self, event_loop: &ActiveEventLoop) {
        match self.signals.next_action() {
            RepaintAction::Idle => event_loop.set_control_flow(ControlFlow::Wait),
            RepaintAction::Immediate => {
                self.window.request_redraw();
                event_loop.set_control_flow(ControlFlow::Wait);
            }
            RepaintAction::WaitUntil(deadline) => {
                event_loop.set_control_flow(ControlFlow::WaitUntil(deadline));
            }
        }
    }

    fn active_webview(&self) -> Option<WebView> {
        let tabs = self.tabs.borrow();
        tabs.get(self.active.get()).map(|tab| tab.webview.clone())
    }

    fn active_ime(&self) -> Option<ImeInfo> {
        let tabs = self.tabs.borrow();
        tabs.get(self.active.get()).and_then(|tab| tab.ime)
    }

    fn page_ime_active(&self) -> bool {
        self.focus.get().page_has_keyboard() && self.active_ime().is_some()
    }

    fn set_address_from_tab(&self, url_text: &str) {
        *self.address_text.borrow_mut() = url_text.to_owned();
        *self.synced_url_text.borrow_mut() = Some(url_text.to_owned());
    }

    /// Discard unsubmitted address-bar edits and show the active page URL again.
    fn reset_address_to_active(&self) {
        if let Some(webview) = self.active_webview() {
            if let Some(url) = webview.url() {
                self.set_address_from_tab(&display_url(&url));
            }
        }
    }

    fn is_address_bar_focused(&self) -> bool {
        let egui = self.egui.borrow();
        egui.egui_ctx.memory(|memory| memory.focused()) == Some(address_bar_id())
    }

    fn surrender_egui_focus(&self) {
        let egui = self.egui.borrow();
        egui.egui_ctx.memory_mut(|memory| memory.stop_text_input());
    }

    fn focus_address_bar(&self) {
        self.select_address_all.set(true);
        {
            let egui = self.egui.borrow();
            egui.egui_ctx
                .memory_mut(|memory| memory.request_focus(address_bar_id()));
        }
        self.update_focus(|focus| focus.on_address_bar_focus());
        self.window.request_redraw();
    }

    fn update_focus(&self, update: impl FnOnce(&mut FocusState)) {
        let before = self.focus.get();
        let mut after = before;
        update(&mut after);
        if after == before {
            return;
        }
        self.focus.set(after);
        if self.trace_frames {
            eprintln!(
                "stage1b: focus effective={} requested={} window_focused={} egui_focus={}",
                after.effective_owner().label(),
                after.owner().label(),
                after.window_focused(),
                after.egui_has_focus()
            );
        }
        if before.page_has_keyboard() && !after.page_has_keyboard() {
            self.cancel_composition_active();
        }
        self.apply_page_focus();
        self.window.request_redraw();
    }

    fn apply_page_focus(&self) {
        let active_index = self.active.get();
        let page_keyboard = self.focus.get().page_has_keyboard();
        let tabs = self.tabs.borrow();
        for (index, tab) in tabs.iter().enumerate() {
            let desired = index == active_index && page_keyboard;
            if tab.webview.focused() != desired {
                tab.webview.set_focused(desired);
            }
        }
    }

    fn cancel_composition_active(&self) {
        if self.ime_composing.replace(false) {
            if let Some(webview) = self.active_webview() {
                let _ = webview.notify_input_event(InputEvent::Ime(ImeEvent::Dismissed));
            }
        }
    }

    fn sync_focus_from_egui(&self) {
        let has_egui_focus = {
            let egui = self.egui.borrow();
            egui.egui_ctx.memory(|memory| memory.focused()).is_some()
        };
        if self.focus.get().egui_has_focus() != has_egui_focus {
            self.update_focus(|focus| focus.on_egui_focus(has_egui_focus));
        }
    }

    fn create_tab(&self, url: Url) -> Result<(), Box<dyn Error>> {
        let initial_size = match self.viewport.get() {
            Some(viewport) => PhysicalSize::new(viewport.width_px, viewport.height_px),
            None => {
                let size = self.window.inner_size();
                PhysicalSize::new(size.width.max(1), size.height.max(1))
            }
        };

        let had_previous = !self.tabs.borrow().is_empty();
        if had_previous {
            self.cancel_composition_active();
            if let Some(old_webview) = self.active_webview() {
                old_webview.set_focused(false);
                old_webview.hide();
            }
        }

        let offscreen = Rc::new(self.rendering_context.offscreen_context(initial_size));
        let render_context: Rc<dyn RenderingContext> = offscreen.clone();
        let webview = WebViewBuilder::new(&self.servo, render_context)
            .url(url.clone())
            .hidpi_scale_factor(Scale::new(self.window.scale_factor() as f32))
            .delegate(self.delegate.clone())
            .build();
        webview.show();

        let index = {
            let mut tabs = self.tabs.borrow_mut();
            let index = tabs.len();
            tabs.push(Tab {
                webview: webview.clone(),
                offscreen,
                url_text: RefCell::new(display_url(&url)),
                ime: None,
                crashed: None,
            });
            index
        };
        self.active.set(index);
        self.active_resize.set(if self.viewport.get().is_some() {
            Some((webview.id(), initial_size.width, initial_size.height))
        } else {
            None
        });
        self.page_hovered.set(false);
        self.captured_button.set(None);
        self.ime_last_area.set(None);
        self.set_cursor_icon(CursorIcon::Default);

        self.surrender_egui_focus();
        let mut focus = self.focus.get();
        focus.on_tab_switch();
        self.focus.set(focus);
        self.apply_page_focus();
        self.set_address_from_tab(&display_url(&url));
        if self.trace_frames {
            let tabs = self.tabs.borrow().len();
            eprintln!(
                "stage1b: tab-created id={} tabs={tabs} active={index} url={}",
                webview.id(),
                url
            );
        }
        self.window.request_redraw();
        Ok(())
    }

    fn switch_tab(&self, index: usize) {
        let len = self.tabs.borrow().len();
        if index >= len {
            return;
        }
        let previous = self.active.get();
        if index == previous {
            self.surrender_egui_focus();
            let mut focus = self.focus.get();
            focus.on_tab_switch();
            self.focus.set(focus);
            self.apply_page_focus();
            let url_text = self.tabs.borrow()[index].url_text.borrow().clone();
            self.set_address_from_tab(&url_text);
            self.window.request_redraw();
            return;
        }

        self.cancel_composition_active();
        let (old_webview, new_webview, url_text) = {
            let tabs = self.tabs.borrow();
            let old = tabs[previous].webview.clone();
            let new = tabs[index].webview.clone();
            let url_text = tabs[index].url_text.borrow().clone();
            (old, new, url_text)
        };
        old_webview.set_focused(false);
        old_webview.hide();
        new_webview.show();
        self.active.set(index);
        self.active_resize.set(None);
        self.page_hovered.set(false);
        self.captured_button.set(None);
        self.ime_last_area.set(None);
        self.set_cursor_icon(CursorIcon::Default);

        self.surrender_egui_focus();
        let mut focus = self.focus.get();
        focus.on_tab_switch();
        self.focus.set(focus);
        self.apply_page_focus();
        self.set_address_from_tab(&url_text);
        if self.trace_frames {
            let tabs = self.tabs.borrow().len();
            eprintln!("stage1b: tab-switched active={index} of={tabs} url={url_text}");
        }
        self.window.request_redraw();
    }

    fn close_tab(&self, closing: usize) -> Result<(), Box<dyn Error>> {
        let len = self.tabs.borrow().len();
        if closing >= len {
            return Ok(());
        }
        let active = self.active.get();
        let was_active = closing == active;
        if was_active {
            self.cancel_composition_active();
            self.surrender_egui_focus();
            if let Some(webview) = self.active_webview() {
                webview.set_focused(false);
                webview.hide();
            }
            self.active_resize.set(None);
            self.page_hovered.set(false);
            self.captured_button.set(None);
            self.ime_last_area.set(None);
        }

        let removed = {
            let mut tabs = self.tabs.borrow_mut();
            if closing >= tabs.len() {
                return Ok(());
            }
            tabs.remove(closing)
        };
        drop(removed);

        match tabs::close_outcome(active, closing, len) {
            tabs::CloseOutcome::Empty => {
                self.active.set(0);
                self.create_tab(new_tab_url()?)?;
            }
            tabs::CloseOutcome::Active(new_active) => {
                self.active.set(new_active);
                if self.trace_frames {
                    let tabs = self.tabs.borrow().len();
                    eprintln!(
                        "stage1b: tab-closed closing={closing} tabs={tabs} active={new_active}"
                    );
                }
                if was_active {
                    let (new_webview, url_text) = {
                        let tabs = self.tabs.borrow();
                        let tab = &tabs[new_active];
                        let webview = tab.webview.clone();
                        let url_text = tab.url_text.borrow().clone();
                        (webview, url_text)
                    };
                    new_webview.show();
                    self.active_resize.set(None);
                    self.page_hovered.set(false);
                    self.captured_button.set(None);
                    self.ime_last_area.set(None);
                    self.set_cursor_icon(CursorIcon::Default);
                    self.surrender_egui_focus();
                    let mut focus = self.focus.get();
                    focus.on_tab_switch();
                    self.focus.set(focus);
                    self.apply_page_focus();
                    self.set_address_from_tab(&url_text);
                }
                self.window.request_redraw();
            }
        }
        Ok(())
    }

    fn apply_actions(&self, actions: Vec<Action>) -> Result<(), Box<dyn Error>> {
        for action in actions {
            match action {
                Action::SelectTab(index) => self.switch_tab(index),
                Action::CloseTab(index) => self.close_tab(index)?,
                Action::CloseActiveTab => self.close_tab(self.active.get())?,
                Action::NewTab => self.create_tab(new_tab_url()?)?,
                Action::Back => {
                    if let Some(webview) = self.active_webview() {
                        if webview.can_go_back() {
                            let _ = webview.go_back(1);
                            self.window.request_redraw();
                        }
                    }
                }
                Action::Forward => {
                    if let Some(webview) = self.active_webview() {
                        if webview.can_go_forward() {
                            let _ = webview.go_forward(1);
                            self.window.request_redraw();
                        }
                    }
                }
                Action::Reload => {
                    if let Some(webview) = self.active_webview() {
                        webview.reload();
                        self.notice.replace(None);
                        self.window.request_redraw();
                    }
                }
                Action::Navigate => self.submit_address(),
                Action::FocusAddress => self.focus_address_bar(),
            }
        }
        self.apply_page_focus();
        Ok(())
    }

    fn submit_address(&self) {
        let text = self.address_text.borrow().clone();
        match address::parse_address(&text) {
            Ok(url) => {
                self.notice.replace(None);
                self.surrender_egui_focus();
                self.update_focus(|focus| focus.on_address_submitted());
                if let Some(webview) = self.active_webview() {
                    webview.load(url.clone());
                    self.window.request_redraw();
                }
                if self.trace_frames {
                    eprintln!("stage1b: navigating to {url}");
                }
                *self.address_text.borrow_mut() = url.to_string();
            }
            Err(message) => {
                if self.trace_frames {
                    eprintln!("stage1b: address error: {message}");
                }
                self.notice
                    .replace(Some(format!("Address error: {message}")));
                self.focus_address_bar();
            }
        }
    }

    fn queue_action(&self, action: Action) {
        self.pending_actions.borrow_mut().push(action);
        self.window.request_redraw();
    }

    fn shortcut_for(&self, event: &KeyEvent) -> Option<Action> {
        if event.state != ElementState::Pressed {
            return None;
        }
        let PhysicalKey::Code(code) = event.physical_key else {
            return None;
        };
        let modifiers = self.modifiers.get();
        let ctrl = modifiers.control_key();
        let alt = modifiers.alt_key();
        if ctrl && !alt {
            return match code {
                KeyCode::KeyL => Some(Action::FocusAddress),
                KeyCode::KeyT => Some(Action::NewTab),
                KeyCode::KeyW => Some(Action::CloseActiveTab),
                KeyCode::KeyR => Some(Action::Reload),
                _ => None,
            };
        }
        if alt && !ctrl {
            return match code {
                KeyCode::ArrowLeft => Some(Action::Back),
                KeyCode::ArrowRight => Some(Action::Forward),
                _ => None,
            };
        }
        if !ctrl && !alt && code == KeyCode::F5 {
            return Some(Action::Reload);
        }
        None
    }

    fn handle_keyboard(&self, event: &KeyEvent, is_synthetic: bool, raw: &WindowEvent) {
        if is_synthetic {
            return;
        }
        if let Some(action) = self.shortcut_for(event) {
            if event.state == ElementState::Pressed && !event.repeat {
                self.suppressed_keys.borrow_mut().insert(event.physical_key);
                match action {
                    Action::FocusAddress => self.focus_address_bar(),
                    other => self.queue_action(other),
                }
            }
            return;
        }
        if event.state == ElementState::Released
            && self
                .suppressed_keys
                .borrow_mut()
                .remove(&event.physical_key)
        {
            return;
        }

        if self.focus.get().page_has_keyboard() {
            if let Some(webview) = self.active_webview() {
                let modifiers = input::modifiers_from_winit(self.modifiers.get());
                let _ = webview.notify_input_event(input::keyboard_event(event, modifiers));
                self.window.request_redraw();
            }
        } else {
            let _ = self.egui_event(raw);
        }
    }

    fn forward_ime(&self, ime: &Ime) {
        if let Some(webview) = self.active_webview() {
            let composing = self.ime_composing.get();
            let (events, now_composing) = input::composition(composing, ime);
            self.ime_composing.set(now_composing);
            for event in events {
                let _ = webview.notify_input_event(event);
            }
            self.window.request_redraw();
        }
    }

    fn egui_event(&self, event: &WindowEvent) -> bool {
        let response = self.egui.borrow_mut().on_window_event(&self.window, event);
        if response.repaint {
            self.window.request_redraw();
        }
        response.consumed
    }

    pub fn handle_window_event(&self, event: &WindowEvent) {
        match event {
            WindowEvent::KeyboardInput {
                event: key_event,
                is_synthetic,
                ..
            } => {
                self.handle_keyboard(key_event, *is_synthetic, event);
                return;
            }
            WindowEvent::Ime(ime) => {
                if self.focus.get().page_has_keyboard() {
                    self.forward_ime(ime);
                } else {
                    let _ = self.egui_event(event);
                }
                return;
            }
            _ => {}
        }

        let consumed = self.egui_event(event);
        match event {
            WindowEvent::ModifiersChanged(modifiers) => {
                self.modifiers.set(modifiers.state());
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.handle_cursor_moved(*position, consumed);
            }
            WindowEvent::CursorLeft { .. } => {
                self.handle_cursor_left();
            }
            WindowEvent::MouseInput { state, button, .. } => {
                self.handle_mouse_button(*state, *button, consumed);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                self.handle_mouse_wheel(*delta, consumed);
            }
            WindowEvent::Focused(focused) => {
                self.handle_focused(*focused);
            }
            WindowEvent::Resized(size) => {
                self.handle_resized(*size);
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.handle_scale_factor_changed(*scale_factor);
            }
            _ => {}
        }
    }

    fn cursor_in_content(&self) -> bool {
        let Some((x, y)) = self.cursor_px.get() else {
            return false;
        };
        let Some(viewport) = self.viewport.get() else {
            return false;
        };
        let Some(rect) = self.content_rect.get() else {
            return false;
        };
        let scale = f64::from(viewport.scale);
        if scale <= 0.0 {
            return false;
        }
        let position = egui::pos2((x / scale) as f32, (y / scale) as f32);
        rect.contains(position)
    }

    fn forward_active_input(&self, event: InputEvent) {
        if let Some(webview) = self.active_webview() {
            let _ = webview.notify_input_event(event);
        }
    }

    fn handle_cursor_moved(&self, position: PhysicalPosition<f64>, consumed: bool) {
        self.cursor_px.set(Some((position.x, position.y)));
        let Some(viewport) = self.viewport.get() else {
            self.page_hovered.set(false);
            return;
        };
        let captured = self.captured_button.get().is_some();
        let in_content = self.cursor_in_content();
        let page_point = if captured {
            Some(viewport.to_page_point_clamped(position.x, position.y))
        } else if in_content && !consumed {
            viewport.to_page_point(position.x, position.y)
        } else {
            None
        };

        if let Some((x, y)) = page_point {
            self.page_hovered.set(true);
            self.forward_active_input(input::pointer_moved(servo::DevicePoint::new(x, y)));
            self.window.request_redraw();
        } else {
            let was_hovered = self.page_hovered.replace(false);
            if was_hovered && !captured {
                self.forward_active_input(input::pointer_left());
                self.window.request_redraw();
            }
        }
    }

    fn handle_cursor_left(&self) {
        self.cursor_px.set(None);
        let was_hovered = self.page_hovered.replace(false);
        if was_hovered && self.captured_button.get().is_none() {
            self.forward_active_input(input::pointer_left());
            self.window.request_redraw();
        }
    }

    fn handle_mouse_button(&self, state: ElementState, button: MouseButton, consumed: bool) {
        let Some(viewport) = self.viewport.get() else {
            return;
        };
        let captured = self.captured_button.get();
        let in_content = self.cursor_in_content();
        match state {
            ElementState::Pressed => {
                if captured.is_some() {
                    return;
                }
                if !in_content || consumed {
                    return;
                }
                let Some((cursor_x, cursor_y)) = self.cursor_px.get() else {
                    return;
                };
                self.surrender_egui_focus();
                self.update_focus(|focus| focus.on_page_click());
                self.reset_address_to_active();
                let Some((x, y)) = viewport.to_page_point(cursor_x, cursor_y) else {
                    return;
                };
                self.captured_button.set(Some(button));
                self.page_hovered.set(true);
                self.forward_active_input(input::mouse_button(
                    ElementState::Pressed,
                    button,
                    servo::DevicePoint::new(x, y),
                ));
                self.window.request_redraw();
            }
            ElementState::Released => {
                if captured == Some(button) {
                    self.captured_button.set(None);
                    let (x, y) = match self.cursor_px.get() {
                        Some((cursor_x, cursor_y)) => {
                            viewport.to_page_point_clamped(cursor_x, cursor_y)
                        }
                        None => (0.0, 0.0),
                    };
                    self.forward_active_input(input::mouse_button(
                        ElementState::Released,
                        button,
                        servo::DevicePoint::new(x, y),
                    ));
                    self.window.request_redraw();
                } else if in_content && !consumed {
                    if let Some((cursor_x, cursor_y)) = self.cursor_px.get() {
                        if let Some((x, y)) = viewport.to_page_point(cursor_x, cursor_y) {
                            self.forward_active_input(input::mouse_button(
                                ElementState::Released,
                                button,
                                servo::DevicePoint::new(x, y),
                            ));
                            self.window.request_redraw();
                        }
                    }
                }
            }
        }
    }

    fn handle_mouse_wheel(&self, delta: MouseScrollDelta, consumed: bool) {
        if consumed || !self.cursor_in_content() {
            return;
        }
        let Some(viewport) = self.viewport.get() else {
            return;
        };
        let Some((cursor_x, cursor_y)) = self.cursor_px.get() else {
            return;
        };
        let Some((x, y)) = viewport.to_page_point(cursor_x, cursor_y) else {
            return;
        };
        let modifiers = input::modifiers_from_winit(self.modifiers.get());
        self.forward_active_input(input::wheel_event(
            delta,
            servo::DevicePoint::new(x, y),
            modifiers,
        ));
        self.window.request_redraw();
    }

    fn handle_focused(&self, focused: bool) {
        self.update_focus(|focus| focus.on_window_focus(focused));
    }

    fn handle_resized(&self, size: PhysicalSize<u32>) {
        if size.width == 0 || size.height == 0 {
            return;
        }
        self.rendering_context.resize(size);
        self.window.request_redraw();
    }

    fn handle_scale_factor_changed(&self, scale_factor: f64) {
        let scale = Scale::new(scale_factor as f32);
        for tab in self.tabs.borrow().iter() {
            tab.webview.set_hidpi_scale_factor(scale);
        }
        self.active_resize.set(None);
        self.window.request_redraw();
    }

    fn apply_delegate_events(&self) -> Result<(), Box<dyn Error>> {
        let events: Vec<DelegateEvent> = {
            let mut queue = self.delegate_events.borrow_mut();
            queue.drain(..).collect()
        };
        for event in events {
            match event {
                DelegateEvent::ImeControlShown { webview_id, info } => {
                    let mut tabs = self.tabs.borrow_mut();
                    if let Some(tab) = tabs.iter_mut().find(|tab| tab.webview.id() == webview_id) {
                        tab.ime = Some(info);
                    }
                }
                DelegateEvent::ImeControlHidden {
                    webview_id,
                    control_id,
                } => {
                    let mut tabs = self.tabs.borrow_mut();
                    if let Some(tab) = tabs.iter_mut().find(|tab| tab.webview.id() == webview_id) {
                        if tab.ime.is_some_and(|info| info.control_id == control_id) {
                            tab.ime = None;
                            self.ime_last_area.set(None);
                        }
                    }
                }
                DelegateEvent::Closed { webview_id } => {
                    let index = {
                        let tabs = self.tabs.borrow();
                        tabs.iter().position(|tab| tab.webview.id() == webview_id)
                    };
                    if let Some(index) = index {
                        self.close_tab(index)?;
                    }
                }
                DelegateEvent::Crashed {
                    webview_id,
                    reason,
                    backtrace,
                } => {
                    eprintln!("stage1b: webview {webview_id} crashed: {reason}");
                    if let Some(trace) = backtrace {
                        eprintln!("stage1b: backtrace: {trace}");
                    }
                    let mut tabs = self.tabs.borrow_mut();
                    if let Some(tab) = tabs.iter_mut().find(|tab| tab.webview.id() == webview_id) {
                        tab.crashed = Some(reason);
                    }
                }
            }
        }
        Ok(())
    }

    fn snapshot(&self) -> Snapshot {
        let active_index = self.active.get();
        let tabs_ref = self.tabs.borrow();
        let mut metas = Vec::with_capacity(tabs_ref.len());
        for tab in tabs_ref.iter() {
            let url_text = {
                let mut slot = tab.url_text.borrow_mut();
                if let Some(url) = tab.webview.url() {
                    let text = display_url(&url);
                    if *slot != text {
                        *slot = text.clone();
                    }
                }
                slot.clone()
            };
            let title = tab
                .webview
                .page_title()
                .filter(|title| !title.trim().is_empty())
                .unwrap_or_else(|| fallback_title(&url_text));
            metas.push(TabMeta { title });
        }

        let active = tabs_ref.get(active_index).map(|tab| {
            let url_text = tab.url_text.borrow().clone();
            let title = metas
                .get(active_index)
                .map(|meta| meta.title.clone())
                .unwrap_or_else(|| fallback_title(&url_text));
            ActiveSnapshot {
                id: tab.webview.id(),
                webview: tab.webview.clone(),
                offscreen: Rc::clone(&tab.offscreen),
                crashed: tab.crashed.clone(),
                title,
                url_text,
                can_back: tab.webview.can_go_back(),
                can_forward: tab.webview.can_go_forward(),
                load_status: load_status_label(tab.webview.load_status()),
                status_text: tab.webview.status_text(),
            }
        });
        let can_back = active.as_ref().is_some_and(|active| active.can_back);
        let can_forward = active.as_ref().is_some_and(|active| active.can_forward);
        Snapshot {
            tabs: metas,
            active_index,
            active,
            can_back,
            can_forward,
        }
    }

    fn sync_window_metadata(&self, snapshot: &Snapshot) {
        if let Some(active) = &snapshot.active {
            if !self.is_address_bar_focused() {
                let needs_update =
                    self.synced_url_text.borrow().as_deref() != Some(active.url_text.as_str());
                if needs_update {
                    *self.address_text.borrow_mut() = active.url_text.clone();
                    *self.synced_url_text.borrow_mut() = Some(active.url_text.clone());
                }
            }
            let title = format!("{} - Tessera Stage 1b", active.title);
            if *self.window_title.borrow() != title {
                self.window.set_title(&title);
                *self.window_title.borrow_mut() = title;
            }
        }
    }

    fn sync_ime(&self) {
        let egui_allow = {
            let egui = self.egui.borrow();
            egui.egui_winit.allow_ime()
        };
        let previous_egui_allow = self.egui_last_allow_ime.replace(egui_allow);
        if egui_allow != previous_egui_allow {
            self.ime_allowed_actual.set(egui_allow);
        }
        let page_ime_active = self.page_ime_active();
        let desired = egui_allow || page_ime_active;
        if desired != self.ime_allowed_actual.get() {
            self.window.set_ime_allowed(desired);
            self.ime_allowed_actual.set(desired);
        }
        if page_ime_active {
            if let (Some(info), Some(viewport)) = (self.active_ime(), self.viewport.get()) {
                let x = viewport.left_px.round() as i32 + info.position.min.x;
                let y = viewport.top_px.round() as i32 + info.position.min.y;
                let width = info.position.width().max(1) as u32;
                let height = info.position.height().max(1) as u32;
                let area = (x, y, width, height);
                if self.ime_last_area.get() != Some(area) {
                    self.window.set_ime_cursor_area(
                        PhysicalPosition::new(x, y),
                        PhysicalSize::new(width, height),
                    );
                    self.ime_last_area.set(Some(area));
                }
            }
        } else {
            self.ime_last_area.set(None);
        }
    }

    fn set_cursor_icon(&self, icon: CursorIcon) {
        if self.cursor_last.get() != icon {
            self.window.set_cursor(icon);
            self.cursor_last.set(icon);
        }
    }

    fn update_cursor(&self) {
        if self.page_hovered.get() {
            if let Some(webview) = self.active_webview() {
                self.set_cursor_icon(input::cursor_icon(webview.cursor()));
                return;
            }
        }
        self.set_cursor_icon(CursorIcon::Default);
    }

    pub fn paint(self: &Rc<Self>) -> Result<(), Box<dyn Error>> {
        self.rendering_context.make_current().map_err(|error| {
            io::Error::other(format!("cannot make rendering context current: {error:?}"))
        })?;
        self.servo.spin_event_loop();
        self.apply_delegate_events()?;
        self.signals.begin_frame();

        let snapshot = self.snapshot();
        self.sync_window_metadata(&snapshot);
        let notice = self.notice.borrow().clone();
        let mut ui_actions: Vec<Action> = Vec::new();

        {
            let mut egui = self.egui.borrow_mut();
            let mut address = self.address_text.borrow_mut();
            egui.run(&self.window, |ui| {
                Panel::top("chrome")
                    .frame(
                        Frame::NONE
                            .fill(TOOLBAR_BG)
                            .inner_margin(Margin::symmetric(8, 4)),
                    )
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            for (index, tab) in snapshot.tabs.iter().enumerate() {
                                let selected = index == snapshot.active_index;
                                let label = tabs::truncated_label(&tab.title, 22);
                                if ui.selectable_label(selected, label).clicked() {
                                    ui_actions.push(Action::SelectTab(index));
                                }
                                if ui.small_button("x").clicked() {
                                    ui_actions.push(Action::CloseTab(index));
                                }
                                ui.add_space(2.0);
                            }
                            if ui.small_button("+").clicked() {
                                ui_actions.push(Action::NewTab);
                            }
                        });
                        ui.add_space(2.0);
                        ui.horizontal(|ui| {
                            if ui
                                .add_enabled(snapshot.can_back, Button::new("Back"))
                                .clicked()
                            {
                                ui_actions.push(Action::Back);
                            }
                            if ui
                                .add_enabled(snapshot.can_forward, Button::new("Forward"))
                                .clicked()
                            {
                                ui_actions.push(Action::Forward);
                            }
                            if ui
                                .add_enabled(snapshot.active.is_some(), Button::new("Reload"))
                                .clicked()
                            {
                                ui_actions.push(Action::Reload);
                            }
                            let desired_width = (ui.available_width() - 4.0).max(80.0);
                            let response = ui.add(
                                TextEdit::singleline(&mut *address)
                                    .id(address_bar_id())
                                    .hint_text("Enter address")
                                    .desired_width(desired_width),
                            );
                            if response.lost_focus()
                                && ui.input(|input| input.key_pressed(Key::Enter))
                            {
                                ui_actions.push(Action::Navigate);
                            }
                            if self.select_address_all.replace(false) {
                                if let Some(mut state) =
                                    TextEdit::load_state(ui.ctx(), address_bar_id())
                                {
                                    state.cursor.set_char_range(Some(
                                        egui::text::CCursorRange::select_all_str(&address),
                                    ));
                                    TextEdit::store_state(ui.ctx(), address_bar_id(), state);
                                }
                            }
                        });
                    });

                let viewport_label = self
                    .viewport
                    .get()
                    .map(|viewport| {
                        let (width, height) = viewport.size();
                        format!("{width}x{height} px @ {:.2}x", viewport.scale)
                    })
                    .unwrap_or_else(|| "viewport pending".to_owned());
                let focus_state = self.focus.get();
                let focus_label = format!(
                    "{} (requested {})",
                    focus_state.effective_owner().label(),
                    focus_state.owner().label()
                );
                Panel::bottom("status")
                    .frame(
                        Frame::NONE
                            .fill(STATUS_BG)
                            .inner_margin(Margin::symmetric(8, 4)),
                    )
                    .show(ui, |ui| {
                        let status = snapshot
                            .active
                            .as_ref()
                            .and_then(|active| active.status_text.clone())
                            .or_else(|| notice.clone())
                            .unwrap_or_else(|| {
                                if let Some(active) = snapshot.active.as_ref() {
                                    active.load_status.to_owned()
                                } else {
                                    "No page".to_owned()
                                }
                            });
                        ui.horizontal(|ui| {
                            ui.colored_label(TEXT_COLOR, status);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(format!("Focus: {focus_label}"));
                                ui.separator();
                                ui.label(viewport_label);
                            });
                        });
                    });

                let content_rect = ui.available_rect_before_wrap();
                self.content_rect.set(Some(content_rect));
                let pixels_per_point = ui.ctx().pixels_per_point();
                let viewport = ViewportGeometry::from_points(
                    content_rect.min.x,
                    content_rect.min.y,
                    content_rect.width(),
                    content_rect.height(),
                    pixels_per_point,
                );
                self.viewport.set(viewport);

                let painter = ui.ctx().layer_painter(LayerId::background());
                painter.rect_filled(content_rect, 0.0, PAGE_BG);

                if let (Some(viewport), Some(active)) = (viewport, snapshot.active.as_ref()) {
                    let size = PhysicalSize::new(viewport.width_px, viewport.height_px);
                    let key = Some((active.id, viewport.width_px, viewport.height_px));
                    if self.active_resize.get() != key {
                        active.webview.resize(size);
                        self.active_resize.set(key);
                    }
                    active.webview.paint();
                    if let Some(reason) = &active.crashed {
                        painter.text(
                            content_rect.center(),
                            Align2::CENTER_CENTER,
                            format!("Page crashed: {reason}"),
                            FontId::proportional(20.0),
                            Color32::WHITE,
                        );
                    } else if let Some(render_to_parent) =
                        active.offscreen.render_to_parent_callback()
                    {
                        painter.add(PaintCallback {
                            rect: content_rect,
                            callback: Arc::new(CallbackFn::new(move |info, painter| {
                                let clip = info.viewport_in_pixels();
                                let rect = blit_rect(
                                    clip.left_px,
                                    clip.from_bottom_px,
                                    clip.width_px,
                                    clip.height_px,
                                );
                                let rect_in_parent = Rect::new(
                                    Point2D::new(rect.x, rect.y_from_bottom),
                                    Size2D::new(rect.width, rect.height),
                                );
                                render_to_parent(painter.gl(), rect_in_parent);
                            })),
                        });
                    }
                } else {
                    painter.text(
                        content_rect.center(),
                        Align2::CENTER_CENTER,
                        "No page",
                        FontId::proportional(20.0),
                        Color32::from_rgb(180, 184, 196),
                    );
                }
            });
        }

        let mut actions = Vec::new();
        {
            let mut pending = self.pending_actions.borrow_mut();
            actions.append(&mut pending);
        }
        actions.extend(ui_actions);
        self.apply_actions(actions)?;
        self.sync_focus_from_egui();
        self.sync_ime();
        self.update_cursor();

        self.rendering_context.make_current().map_err(|error| {
            io::Error::other(format!("cannot make rendering context current: {error:?}"))
        })?;
        self.rendering_context.prepare_for_rendering();
        self.egui.borrow_mut().paint(&self.window);
        self.rendering_context.present();

        let frame = self.frames.get() + 1;
        self.frames.set(frame);
        if self.trace_frames {
            let viewport = self
                .viewport
                .get()
                .map(|viewport| {
                    format!(
                        "{}x{}@{:.2}",
                        viewport.width_px, viewport.height_px, viewport.scale
                    )
                })
                .unwrap_or_else(|| "none".to_owned());
            let tabs = self.tabs.borrow().len();
            let content = self
                .content_rect
                .get()
                .map(|rect| {
                    format!(
                        "{:.1},{:.1} {:.1}x{:.1}",
                        rect.min.x,
                        rect.min.y,
                        rect.width(),
                        rect.height()
                    )
                })
                .unwrap_or_else(|| "none".to_owned());
            eprintln!(
                "stage1b: frame={frame} t={:.3}s viewport={viewport} content={content} focus={} tabs={tabs}",
                self.started.elapsed().as_secs_f64(),
                self.focus.get().effective_owner().label()
            );
        }
        Ok(())
    }
}

impl Drop for Shell {
    fn drop(&mut self) {
        // Servo worker threads may wake the event loop while the window and
        // webviews tear down, after winit has already stopped accepting events.
        // Mark shutdown first so those expected wake failures are not logged.
        self.shutting_down.store(true, Ordering::Release);
        let _ = self.rendering_context.make_current();
        self.tabs.get_mut().clear();
        if let Ok(mut egui) = self.egui.try_borrow_mut() {
            egui.destroy();
        }
        if self.trace_frames {
            eprintln!(
                "stage1b: exit frames={} elapsed={:.3}s",
                self.frames.get(),
                self.started.elapsed().as_secs_f64()
            );
        }
    }
}

/// Waker handed to Servo; wakes winit on another thread so the event loop can
/// call `spin_event_loop` on the main thread.
#[derive(Clone)]
pub struct Waker {
    proxy: winit::event_loop::EventLoopProxy<crate::UserEvent>,
    shutting_down: Arc<AtomicBool>,
}

impl Waker {
    pub fn new(event_loop: &winit::event_loop::EventLoop<crate::UserEvent>) -> Self {
        Self {
            proxy: event_loop.create_proxy(),
            shutting_down: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn shutdown_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.shutting_down)
    }
}

impl EventLoopWaker for Waker {
    fn clone_box(&self) -> Box<dyn EventLoopWaker> {
        Box::new(self.clone())
    }

    fn wake(&self) {
        if self.proxy.send_event(crate::UserEvent::ServoWake).is_err()
            && !self.shutting_down.load(Ordering::Acquire)
        {
            eprintln!("stage1b: failed to wake event loop");
        }
    }
}
