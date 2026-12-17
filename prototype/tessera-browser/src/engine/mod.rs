//! Servo 0.9.0 embedding for the Tessera prototype.
//!
//! The shell keeps its own tab/Space model; this module reconciles the active
//! tab with a Servo [`WebView`] rendered into an offscreen GL context and
//! composited into the egui content area through a paint callback. Internal
//! `tessera://` pages stay as egui views and have no webview attached.
//!
//! No other engine is present in this crate or its dependency tree. No
//! `unsafe` code is written here.

mod delegate;
mod focus;
mod geometry;
mod input;
pub mod repaint;

use std::collections::{HashMap, HashSet};
use std::io;
use std::rc::Rc;
use std::sync::Arc;

use egui::{Align2, Color32, CornerRadius, FontId, PaintCallback, Rect as EguiRect, Ui};
use egui_glow::{CallbackFn, EguiGlow};
use euclid::{Point2D, Rect, Scale, Size2D};
use servo::{
    ImeEvent, InputEvent, OffscreenRenderingContext, RenderingContext, Servo, ServoBuilder,
    WebView, WebViewBuilder, WindowRenderingContext,
};
use url::Url;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, Ime, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent};
use winit::keyboard::{KeyCode, ModifiersState, PhysicalKey};
use winit::window::{CursorIcon, Window};

use delegate::{DelegateEvent, DelegateShared, EngineDelegate, ImeInfo};
use focus::FocusState;
use geometry::{blit_rect, ViewportGeometry};

/// Servo release pinned by this build.
pub const TARGET_SERVO_VERSION: &str = "0.9.0";

/// Compare two URL strings by parsed value, falling back to exact text.
pub fn same_url(a: &str, b: &str) -> bool {
    match (Url::parse(a), Url::parse(b)) {
        (Ok(left), Ok(right)) => left == right,
        _ => a == b,
    }
}

fn is_web_url(url: &str) -> bool {
    !url.starts_with("tessera://")
}

fn display_url(url: &Url) -> String {
    url.as_str().to_owned()
}

pub struct ActiveViewState {
    pub url: Option<String>,
    pub title: Option<String>,
    pub pending: bool,
}

struct TabView {
    webview: WebView,
    offscreen: Rc<OffscreenRenderingContext>,
    /// URL most recently requested by the shell for this view, until Servo
    /// reports it (or a redirect) has arrived.
    expected_url: Option<String>,
    last_seen_url: Option<String>,
    last_size: Option<(u32, u32)>,
    ime: Option<ImeInfo>,
    crashed: Option<String>,
    visible: bool,
}

pub struct Engine {
    views: HashMap<u64, TabView>,
    active_tab: Option<u64>,
    servo: Servo,
    rendering_context: Rc<WindowRenderingContext>,
    window: Rc<Window>,
    delegate: Rc<EngineDelegate>,
    shared: Rc<DelegateShared>,
    focus: FocusState,
    content_rect: Option<EguiRect>,
    viewport: Option<ViewportGeometry>,
    modifiers: ModifiersState,
    cursor_px: Option<(f64, f64)>,
    page_hovered: bool,
    captured_button: Option<MouseButton>,
    suppressed_keys: HashSet<PhysicalKey>,
    ime_composing: bool,
    ime_allowed_actual: bool,
    egui_last_allow_ime: bool,
    ime_last_area: Option<(i32, i32, u32, u32)>,
    cursor_last: Option<CursorIcon>,
    window_title: String,
}

impl Engine {
    pub fn new(
        window: Rc<Window>,
        rendering_context: Rc<WindowRenderingContext>,
        waker: Box<dyn servo::EventLoopWaker>,
    ) -> Self {
        let shared = DelegateShared::new(Rc::clone(&window));
        let delegate = EngineDelegate::new(Rc::clone(&shared));
        let servo = ServoBuilder::default().event_loop_waker(waker).build();
        servo.setup_logging();
        Self {
            views: HashMap::new(),
            active_tab: None,
            servo,
            rendering_context,
            window,
            delegate,
            shared,
            focus: FocusState::new(),
            content_rect: None,
            viewport: None,
            modifiers: ModifiersState::empty(),
            cursor_px: None,
            page_hovered: false,
            captured_button: None,
            suppressed_keys: HashSet::new(),
            ime_composing: false,
            ime_allowed_actual: false,
            egui_last_allow_ime: false,
            ime_last_area: None,
            cursor_last: None,
            window_title: "Tessera".to_owned(),
        }
    }

    /// Update the OS window title only when it actually changes.
    pub fn set_window_title(&mut self, title: &str) {
        if self.window_title != title {
            self.window.set_title(title);
            self.window_title.clear();
            self.window_title.push_str(title);
        }
    }

    pub fn display_name(&self) -> &'static str {
        "Servo"
    }

    pub fn web_rendering_available(&self) -> bool {
        true
    }

    /// Run the Servo event loop and apply delegate callbacks on the main thread.
    pub fn spin(&mut self) {
        self.servo.spin_event_loop();
        self.apply_delegate_events();
    }

    pub fn on_servo_wake(&mut self) {
        self.spin();
        self.window.request_redraw();
    }

    /// Drop every webview and release offscreen GL contexts.
    pub fn shutdown(&mut self) {
        self.active_tab = None;
        self.ime_composing = false;
        self.suppressed_keys.clear();
        self.captured_button = None;
        self.page_hovered = false;
        self.content_rect = None;
        self.viewport = None;
        self.views.clear();
    }

    fn apply_delegate_events(&mut self) {
        let events = self.shared.drain_events();
        for event in events {
            match event {
                DelegateEvent::ImeControlShown { webview_id, info } => {
                    if let Some(view) = self
                        .views
                        .values_mut()
                        .find(|view| view.webview.id() == webview_id)
                    {
                        view.ime = Some(info);
                    }
                }
                DelegateEvent::ImeControlHidden {
                    webview_id,
                    control_id,
                } => {
                    if let Some(view) = self
                        .views
                        .values_mut()
                        .find(|view| view.webview.id() == webview_id)
                    {
                        if view.ime.is_some_and(|info| info.control_id == control_id) {
                            view.ime = None;
                            self.ime_last_area = None;
                        }
                    }
                }
                DelegateEvent::Closed { webview_id } => {
                    // A page called window.close(). The shell owns the tab
                    // row, so the tab stays open and can be navigated elsewhere.
                    eprintln!("tessera: webview {webview_id} closed by the page");
                    if let Some(view) = self
                        .views
                        .values_mut()
                        .find(|view| view.webview.id() == webview_id)
                    {
                        view.ime = None;
                        self.ime_last_area = None;
                    }
                    self.window.request_redraw();
                }
                DelegateEvent::Crashed {
                    webview_id,
                    reason,
                    backtrace,
                } => {
                    eprintln!("tessera: webview {webview_id} crashed: {reason}");
                    if let Some(trace) = backtrace {
                        eprintln!("tessera: backtrace: {trace}");
                    }
                    if let Some(view) = self
                        .views
                        .values_mut()
                        .find(|view| view.webview.id() == webview_id)
                    {
                        view.crashed = Some(reason);
                    }
                }
            }
        }
    }

    /// Reconcile the shell's tabs with Servo views. Returns true when a view
    /// was created, hidden, shown, dropped, or asked to load a new URL.
    ///
    /// `valid_tabs` are all tab ids across every Space; `active` is the
    /// active tab id and its shell URL.
    pub fn reconcile(&mut self, valid_tabs: &[u64], active: Option<(u64, &str)>) -> bool {
        let is_web = active.is_some_and(|(_, url)| is_web_url(url));
        let active_id = active.map(|(id, _)| id);
        let mut changed = false;

        let before = self.views.len();
        self.views.retain(|id, _| valid_tabs.contains(id));
        if self.views.len() != before {
            changed = true;
        }

        if self.active_tab != active_id {
            self.cancel_composition_active();
            self.suppressed_keys.clear();
            self.page_hovered = false;
            self.captured_button = None;
            self.ime_last_area = None;
            self.cursor_last = None;
            let mut focus = self.focus;
            focus.on_tab_switch();
            self.focus = focus;
            self.active_tab = active_id;
            changed = true;
        }

        if !is_web {
            self.content_rect = None;
            self.viewport = None;
            self.page_hovered = false;
            self.captured_button = None;
            if let Some(id) = active_id {
                if self.views.remove(&id).is_some() {
                    self.cancel_composition_active();
                    self.ime_last_area = None;
                    changed = true;
                }
            }
        } else if let Some((tab_id, url)) = active {
            let needs_create = !self.views.contains_key(&tab_id);
            if needs_create {
                if let Ok(parsed) = Url::parse(url) {
                    let initial_size = self.viewport.map_or_else(
                        || {
                            let size = self.window.inner_size();
                            PhysicalSize::new(size.width.max(1), size.height.max(1))
                        },
                        |viewport| PhysicalSize::new(viewport.width_px, viewport.height_px),
                    );
                    let offscreen = Rc::new(self.rendering_context.offscreen_context(initial_size));
                    let render_context: Rc<dyn RenderingContext> = offscreen.clone();
                    let delegate: Rc<dyn servo::WebViewDelegate> = self.delegate.clone();
                    let webview = WebViewBuilder::new(&self.servo, render_context)
                        .url(parsed.clone())
                        .hidpi_scale_factor(Scale::new(self.window.scale_factor() as f32))
                        .delegate(delegate)
                        .build();
                    webview.show();
                    self.views.insert(
                        tab_id,
                        TabView {
                            webview,
                            offscreen,
                            expected_url: Some(display_url(&parsed)),
                            last_seen_url: None,
                            last_size: None,
                            ime: None,
                            crashed: None,
                            visible: true,
                        },
                    );
                    changed = true;
                }
            } else if let Some(view) = self.views.get_mut(&tab_id) {
                let current = view.webview.url().map(|url| url.to_string());
                let pending_same = view
                    .expected_url
                    .as_deref()
                    .is_some_and(|expected| same_url(expected, url));
                if !pending_same && !current.as_deref().is_some_and(|wv| same_url(wv, url)) {
                    if let Ok(parsed) = Url::parse(url) {
                        view.webview.load(parsed);
                        view.expected_url = Some(url.to_owned());
                        view.last_seen_url = current;
                        view.crashed = None;
                        changed = true;
                    }
                }
            }
        }

        for (id, view) in &mut self.views {
            let desired = is_web && Some(*id) == active_id;
            if view.visible != desired {
                if desired {
                    view.webview.show();
                } else {
                    view.webview.hide();
                }
                view.visible = desired;
                changed = true;
            }
        }

        self.apply_page_focus();
        if changed {
            self.window.request_redraw();
        }
        changed
    }

    /// Report the active webview's committed URL and title, updating internal
    /// pending-navigation bookkeeping. Returns `None` when the active tab has
    /// no visible webview.
    pub fn sync_active_view(&mut self) -> Option<ActiveViewState> {
        let id = self.active_tab?;
        let view = self.views.get_mut(&id)?;
        if !view.visible {
            return None;
        }
        let wv_url = view.webview.url().map(|url| url.to_string());
        let mut pending = false;
        if let Some(expected) = view.expected_url.clone() {
            match &wv_url {
                Some(url) if same_url(url, &expected) => {
                    view.expected_url = None;
                }
                Some(url)
                    if view
                        .last_seen_url
                        .as_deref()
                        .is_some_and(|seen| same_url(url, seen)) =>
                {
                    pending = true;
                }
                Some(_) => {
                    view.expected_url = None;
                }
                None => {
                    pending = true;
                }
            }
        }
        view.last_seen_url = wv_url.clone();
        let title = if pending {
            None
        } else {
            view.webview
                .page_title()
                .filter(|title| !title.trim().is_empty())
        };
        Some(ActiveViewState {
            url: wv_url,
            title,
            pending,
        })
    }

    pub fn reload_tab(&mut self, tab_id: u64) {
        if let Some(view) = self.views.get_mut(&tab_id) {
            view.crashed = None;
            view.webview.reload();
            self.window.request_redraw();
        }
    }

    /// Paint the active webview into `content_rect` (egui points) and add the
    /// compositing callback. Resizes and paints the Servo view as needed.
    pub fn paint_active_content(&mut self, ui: &mut Ui, content_rect: EguiRect) {
        let painter = ui.painter().clone();
        painter.rect_filled(content_rect, CornerRadius::ZERO, Color32::BLACK);
        let ppp = ui.ctx().pixels_per_point();
        self.content_rect = Some(content_rect);
        let viewport = ViewportGeometry::from_points(
            content_rect.min.x,
            content_rect.min.y,
            content_rect.width(),
            content_rect.height(),
            ppp,
        );
        self.viewport = viewport;
        let Some(viewport) = viewport else {
            return;
        };
        let Some(tab_id) = self.active_tab else {
            painter.text(
                content_rect.center(),
                Align2::CENTER_CENTER,
                "No page",
                FontId::proportional(20.0),
                Color32::from_rgb(140, 140, 140),
            );
            return;
        };
        let Some(view) = self.views.get_mut(&tab_id) else {
            painter.text(
                content_rect.center(),
                Align2::CENTER_CENTER,
                "Could not open this address",
                FontId::proportional(18.0),
                Color32::from_rgb(140, 140, 140),
            );
            return;
        };

        let size = PhysicalSize::new(viewport.width_px, viewport.height_px);
        if view.last_size != Some((viewport.width_px, viewport.height_px)) {
            view.webview.resize(size);
            view.last_size = Some((viewport.width_px, viewport.height_px));
        }
        view.webview.paint();
        if let Some(reason) = &view.crashed {
            painter.text(
                content_rect.center(),
                Align2::CENTER_CENTER,
                format!("Page crashed: {reason}"),
                FontId::proportional(20.0),
                Color32::WHITE,
            );
        } else if let Some(render_to_parent) = view.offscreen.render_to_parent_callback() {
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
    }

    // ------------------------------------------------------------------
    // Focus and input routing
    // ------------------------------------------------------------------

    fn active_view(&self) -> Option<&TabView> {
        let id = self.active_tab?;
        self.views.get(&id).filter(|view| view.visible)
    }

    fn active_webview(&self) -> Option<WebView> {
        self.active_view().map(|view| view.webview.clone())
    }

    pub fn page_keyboard_active(&self) -> bool {
        self.focus.page_has_keyboard() && self.active_view().is_some()
    }

    fn active_ime_info(&self) -> Option<ImeInfo> {
        self.active_view().and_then(|view| view.ime)
    }

    pub fn on_address_submitted(&mut self) {
        self.update_focus(|focus| focus.on_address_submitted());
    }

    fn update_focus(&mut self, update: impl FnOnce(&mut FocusState)) {
        let before = self.focus;
        let mut after = before;
        update(&mut after);
        if after == before {
            return;
        }
        self.focus = after;
        if before.page_has_keyboard() && !after.page_has_keyboard() {
            self.cancel_composition_active();
        }
        self.apply_page_focus();
        self.window.request_redraw();
    }

    fn apply_page_focus(&mut self) {
        let active_id = self.active_tab;
        let page_keyboard = self.focus.page_has_keyboard();
        for (id, view) in &self.views {
            let desired = Some(*id) == active_id && view.visible && page_keyboard;
            if view.webview.focused() != desired {
                view.webview.set_focused(desired);
            }
        }
    }

    pub fn sync_focus_from_egui(&mut self, ctx: &egui::Context) {
        let has_egui_focus = ctx.memory(|memory| memory.focused()).is_some();
        if self.focus.egui_has_focus() != has_egui_focus {
            self.update_focus(|focus| focus.on_egui_focus(has_egui_focus));
        }
    }

    fn cancel_composition_active(&mut self) {
        if std::mem::replace(&mut self.ime_composing, false) {
            if let Some(webview) = self.active_webview() {
                let _ = webview.notify_input_event(InputEvent::Ime(ImeEvent::Dismissed));
            }
        }
    }

    fn submit_egui_focus(ctx: &egui::Context) {
        ctx.memory_mut(|memory| memory.stop_text_input());
    }

    fn egui_event(&self, event: &WindowEvent, egui: &mut EguiGlow) -> bool {
        let response = egui.on_window_event(&self.window, event);
        if response.repaint {
            self.window.request_redraw();
        }
        response.consumed
    }

    /// Route one winit window event. Returns true when a press inside the page
    /// content area moved keyboard focus from egui to the page, so the shell
    /// can reset its omnibox state.
    pub fn handle_window_event(&mut self, event: &WindowEvent, egui: &mut EguiGlow) -> bool {
        match event {
            WindowEvent::KeyboardInput {
                event: key_event,
                is_synthetic,
                ..
            } => {
                self.handle_keyboard(key_event, *is_synthetic, event, egui);
                return false;
            }
            WindowEvent::Ime(ime) => {
                if self.page_keyboard_active() {
                    self.forward_ime(ime);
                } else {
                    let _ = self.egui_event(event, egui);
                }
                return false;
            }
            _ => {}
        }

        let consumed = self.egui_event(event, egui);
        match event {
            WindowEvent::ModifiersChanged(modifiers) => {
                self.modifiers = modifiers.state();
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.handle_cursor_moved(*position, consumed);
            }
            WindowEvent::CursorLeft { .. } => {
                self.handle_cursor_left();
            }
            WindowEvent::MouseInput { state, button, .. } => {
                return self.handle_mouse_button(*state, *button, consumed, egui);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                self.handle_mouse_wheel(*delta, consumed);
            }
            WindowEvent::Focused(focused) => {
                self.update_focus(|focus| focus.on_window_focus(*focused));
            }
            WindowEvent::Resized(size) => {
                self.handle_resized(*size);
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.handle_scale_factor_changed(*scale_factor);
            }
            _ => {}
        }
        false
    }

    fn is_shell_shortcut(&self, event: &KeyEvent) -> bool {
        let PhysicalKey::Code(code) = event.physical_key else {
            return false;
        };
        let modifiers = self.modifiers;
        let ctrl = modifiers.control_key();
        let alt = modifiers.alt_key();
        if ctrl && !alt {
            return matches!(
                code,
                KeyCode::KeyL
                    | KeyCode::KeyT
                    | KeyCode::KeyW
                    | KeyCode::KeyR
                    | KeyCode::KeyB
                    | KeyCode::Comma
                    | KeyCode::Tab
            );
        }
        if alt && !ctrl {
            return matches!(code, KeyCode::ArrowLeft | KeyCode::ArrowRight);
        }
        !ctrl && !alt && code == KeyCode::F5
    }

    fn handle_keyboard(
        &mut self,
        event: &KeyEvent,
        is_synthetic: bool,
        raw: &WindowEvent,
        egui: &mut EguiGlow,
    ) {
        if is_synthetic {
            return;
        }
        if !self.page_keyboard_active() {
            let _ = self.egui_event(raw, egui);
            return;
        }
        if self.is_shell_shortcut(event) {
            match event.state {
                ElementState::Pressed => {
                    if !event.repeat {
                        self.suppressed_keys.insert(event.physical_key);
                    }
                }
                ElementState::Released => {
                    self.suppressed_keys.remove(&event.physical_key);
                }
            }
            let _ = self.egui_event(raw, egui);
            return;
        }
        if event.state == ElementState::Released && self.suppressed_keys.remove(&event.physical_key)
        {
            let _ = self.egui_event(raw, egui);
            return;
        }
        if let Some(webview) = self.active_webview() {
            let modifiers = input::modifiers_from_winit(self.modifiers);
            let _ = webview.notify_input_event(input::keyboard_event(event, modifiers));
            self.window.request_redraw();
        }
    }

    fn forward_ime(&mut self, ime: &Ime) {
        if let Some(webview) = self.active_webview() {
            let (events, composing) = input::composition(self.ime_composing, ime);
            self.ime_composing = composing;
            for event in events {
                let _ = webview.notify_input_event(event);
            }
            self.window.request_redraw();
        }
    }

    fn cursor_in_content(&self) -> bool {
        if self.active_view().is_none() {
            return false;
        }
        let Some((x, y)) = self.cursor_px else {
            return false;
        };
        let Some(viewport) = self.viewport else {
            return false;
        };
        let Some(rect) = self.content_rect else {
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

    fn handle_cursor_moved(&mut self, position: PhysicalPosition<f64>, consumed: bool) {
        self.cursor_px = Some((position.x, position.y));
        let Some(viewport) = self.viewport else {
            self.page_hovered = false;
            return;
        };
        if self.active_view().is_none() {
            let was_hovered = std::mem::replace(&mut self.page_hovered, false);
            if was_hovered && self.captured_button.is_none() {
                self.forward_active_input(input::pointer_left());
                self.window.request_redraw();
            }
            return;
        }
        let captured = self.captured_button.is_some();
        let in_content = self.cursor_in_content();
        let page_point = if captured {
            Some(viewport.to_page_point_clamped(position.x, position.y))
        } else if in_content && !consumed {
            viewport.to_page_point(position.x, position.y)
        } else {
            None
        };
        if let Some((x, y)) = page_point {
            self.page_hovered = true;
            self.forward_active_input(input::pointer_moved(servo::DevicePoint::new(x, y)));
            self.window.request_redraw();
        } else {
            let was_hovered = std::mem::replace(&mut self.page_hovered, false);
            if was_hovered && !captured {
                self.forward_active_input(input::pointer_left());
                self.window.request_redraw();
            }
        }
    }

    fn handle_cursor_left(&mut self) {
        self.cursor_px = None;
        let was_hovered = std::mem::replace(&mut self.page_hovered, false);
        if was_hovered && self.captured_button.is_none() {
            self.forward_active_input(input::pointer_left());
            self.window.request_redraw();
        }
    }

    fn handle_mouse_button(
        &mut self,
        state: ElementState,
        button: MouseButton,
        consumed: bool,
        egui: &mut EguiGlow,
    ) -> bool {
        let Some(viewport) = self.viewport else {
            return false;
        };
        let captured = self.captured_button;
        let in_content = self.cursor_in_content();
        let mut page_clicked = false;
        match state {
            ElementState::Pressed => {
                if captured.is_some() || !in_content || consumed {
                    return false;
                }
                let Some((cursor_x, cursor_y)) = self.cursor_px else {
                    return false;
                };
                Self::submit_egui_focus(&egui.egui_ctx);
                self.update_focus(|focus| focus.on_page_click());
                page_clicked = true;
                let Some((x, y)) = viewport.to_page_point(cursor_x, cursor_y) else {
                    return page_clicked;
                };
                self.captured_button = Some(button);
                self.page_hovered = true;
                self.forward_active_input(input::mouse_button(
                    ElementState::Pressed,
                    button,
                    servo::DevicePoint::new(x, y),
                ));
                self.window.request_redraw();
            }
            ElementState::Released => {
                if captured == Some(button) {
                    self.captured_button = None;
                    let (x, y) = match self.cursor_px {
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
                    if let Some((cursor_x, cursor_y)) = self.cursor_px {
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
        page_clicked
    }

    fn handle_mouse_wheel(&mut self, delta: MouseScrollDelta, consumed: bool) {
        if consumed || !self.cursor_in_content() {
            return;
        }
        let Some(viewport) = self.viewport else {
            return;
        };
        let Some((cursor_x, cursor_y)) = self.cursor_px else {
            return;
        };
        let Some((x, y)) = viewport.to_page_point(cursor_x, cursor_y) else {
            return;
        };
        let modifiers = input::modifiers_from_winit(self.modifiers);
        self.forward_active_input(input::wheel_event(
            delta,
            servo::DevicePoint::new(x, y),
            modifiers,
        ));
        self.window.request_redraw();
    }

    fn handle_resized(&mut self, size: PhysicalSize<u32>) {
        if size.width == 0 || size.height == 0 {
            return;
        }
        self.rendering_context.resize(size);
        self.window.request_redraw();
    }

    fn handle_scale_factor_changed(&mut self, scale_factor: f64) {
        let scale = Scale::new(scale_factor as f32);
        for view in self.views.values_mut() {
            view.webview.set_hidpi_scale_factor(scale);
            view.last_size = None;
        }
        self.window.request_redraw();
    }

    // ------------------------------------------------------------------
    // Per-frame platform sync
    // ------------------------------------------------------------------

    pub fn sync_ime(&mut self, egui_allow_ime: bool) {
        if egui_allow_ime != self.egui_last_allow_ime {
            self.egui_last_allow_ime = egui_allow_ime;
            self.ime_allowed_actual = egui_allow_ime;
        }
        let page_ime_active = self.page_keyboard_active() && self.active_ime_info().is_some();
        let desired = egui_allow_ime || page_ime_active;
        if desired != self.ime_allowed_actual {
            self.window.set_ime_allowed(desired);
            self.ime_allowed_actual = desired;
        }
        if page_ime_active {
            if let (Some(info), Some(viewport)) = (self.active_ime_info(), self.viewport) {
                let x = viewport.left_px.round() as i32 + info.position.min.x;
                let y = viewport.top_px.round() as i32 + info.position.min.y;
                let width = info.position.width().max(1) as u32;
                let height = info.position.height().max(1) as u32;
                let area = (x, y, width, height);
                if self.ime_last_area != Some(area) {
                    self.window.set_ime_cursor_area(
                        PhysicalPosition::new(x, y),
                        PhysicalSize::new(width, height),
                    );
                    self.ime_last_area = Some(area);
                }
            }
        } else {
            self.ime_last_area = None;
        }
    }

    /// Apply the cursor icon after egui has applied its own platform output.
    pub fn update_cursor(&mut self, egui_cursor: egui::CursorIcon) {
        if self.page_hovered {
            if let Some(webview) = self.active_webview() {
                let desired = input::cursor_icon(webview.cursor());
                if self.cursor_last != Some(desired) {
                    self.window.set_cursor(desired);
                    self.cursor_last = Some(desired);
                }
                return;
            }
        }
        // Returning from a hovered page: restore the chrome cursor even if
        // egui-winit's own cache thinks the icon has not changed.
        if self.cursor_last.is_some() {
            self.cursor_last = None;
            match translate_egui_cursor(egui_cursor) {
                Some(icon) => {
                    self.window.set_cursor_visible(true);
                    self.window.set_cursor(icon);
                }
                None => self.window.set_cursor_visible(false),
            }
        }
    }

    /// Helper for the UI layer: true when the active tab is a web page URL.
    pub fn is_internal(url: &str) -> bool {
        !is_web_url(url)
    }
}

fn translate_egui_cursor(icon: egui::CursorIcon) -> Option<CursorIcon> {
    Some(match icon {
        egui::CursorIcon::None => return None,
        egui::CursorIcon::Default => CursorIcon::Default,
        egui::CursorIcon::ContextMenu => CursorIcon::ContextMenu,
        egui::CursorIcon::Help => CursorIcon::Help,
        egui::CursorIcon::PointingHand => CursorIcon::Pointer,
        egui::CursorIcon::Progress => CursorIcon::Progress,
        egui::CursorIcon::Wait => CursorIcon::Wait,
        egui::CursorIcon::Cell => CursorIcon::Cell,
        egui::CursorIcon::Crosshair => CursorIcon::Crosshair,
        egui::CursorIcon::Text => CursorIcon::Text,
        egui::CursorIcon::VerticalText => CursorIcon::VerticalText,
        egui::CursorIcon::Alias => CursorIcon::Alias,
        egui::CursorIcon::Copy => CursorIcon::Copy,
        egui::CursorIcon::Move => CursorIcon::Move,
        egui::CursorIcon::NoDrop => CursorIcon::NoDrop,
        egui::CursorIcon::NotAllowed => CursorIcon::NotAllowed,
        egui::CursorIcon::Grab => CursorIcon::Grab,
        egui::CursorIcon::Grabbing => CursorIcon::Grabbing,
        egui::CursorIcon::AllScroll => CursorIcon::AllScroll,
        egui::CursorIcon::ResizeHorizontal => CursorIcon::EwResize,
        egui::CursorIcon::ResizeNeSw => CursorIcon::NeswResize,
        egui::CursorIcon::ResizeNwSe => CursorIcon::NwseResize,
        egui::CursorIcon::ResizeVertical => CursorIcon::NsResize,
        egui::CursorIcon::ResizeEast => CursorIcon::EResize,
        egui::CursorIcon::ResizeSouthEast => CursorIcon::SeResize,
        egui::CursorIcon::ResizeSouth => CursorIcon::SResize,
        egui::CursorIcon::ResizeSouthWest => CursorIcon::SwResize,
        egui::CursorIcon::ResizeWest => CursorIcon::WResize,
        egui::CursorIcon::ResizeNorthWest => CursorIcon::NwResize,
        egui::CursorIcon::ResizeNorth => CursorIcon::NResize,
        egui::CursorIcon::ResizeNorthEast => CursorIcon::NeResize,
        egui::CursorIcon::ResizeColumn => CursorIcon::ColResize,
        egui::CursorIcon::ResizeRow => CursorIcon::RowResize,
        egui::CursorIcon::ZoomIn => CursorIcon::ZoomIn,
        egui::CursorIcon::ZoomOut => CursorIcon::ZoomOut,
    })
}

/// Convert a Servo error to an `io::Error` with context (used by main).
pub fn io_error(context: &str, error: impl std::fmt::Debug) -> io::Error {
    io::Error::other(format!("{context}: {error:?}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_url_compares_parsed_values() {
        assert!(same_url("https://servo.org", "https://servo.org/"));
        assert!(!same_url("https://servo.org/", "https://servo.org/a"));
        assert!(same_url("weird", "weird"));
    }

    #[test]
    fn internal_pages_are_not_web_urls() {
        assert!(Engine::is_internal("tessera://newtab"));
        assert!(Engine::is_internal("tessera://settings"));
        assert!(!Engine::is_internal("https://servo.org/"));
        assert!(!Engine::is_internal("file:///C:/temp/page.html"));
    }
}
