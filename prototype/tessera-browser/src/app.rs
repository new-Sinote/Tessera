//! Application entry and winit runtime (formerly `main.rs`).
//!
//! The egui shell (custom title bar, tabs, Spaces, omnibox, internal pages)
//! runs on raw winit + egui_glow over a glutin GL context. Web pages are
//! rendered by CEF (Chromium Embedded Framework) as windowed native child
//! HWNDs. See `docs/prototype/ENGINE_COMPARISON.md` and
//! `docs/prototype/DEVELOPMENT_REPORT.md` for verified scope.
//!
//! This module is compiled into the `tessera_browser` library. The thin
//! binary in `main.rs` calls `run_app` directly (sandbox feature off);
//! under the `sandbox` feature CEF's `bootstrap.exe` loads the library
//! and calls the exported `RunWinMain` in `lib.rs`, which forwards here
//! with the bootstrap-provided `sandbox_info`.

use std::error::Error;
use std::io;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use egui_glow::EguiGlow;
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition};
use winit::event::{ElementState, KeyEvent, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::Key;
use winit::window::{Window, WindowId};

use crate::engine::repaint::{RepaintAction, RepaintScheduler};
use crate::engine::{validate_engine_selection, Engine, ShellShortcut, UiWaker};
use crate::ui::TesseraApp;

const WINDOW_TITLE: &str = "Tessera";
const INITIAL_WIDTH: f64 = 1440.0;
const INITIAL_HEIGHT: f64 = 920.0;
const MIN_WIDTH: f64 = 1040.0;
const MIN_HEIGHT: f64 = 680.0;

#[derive(Debug, Clone)]
pub enum UserEvent {
    EngineWake,
    EngineShortcut(ShellShortcut),
    OpenPopupTab {
        tab_id: u64,
        opener_tab_id: u64,
        url: String,
        activate: bool,
        private: bool,
    },
    PageClosedTab(u64),
    JsDialog(crate::engine::JsDialogEvent),
    JsDialogCancelled(u64),
    PermissionPrompt(crate::engine::PermissionPromptEvent),
    PermissionCancelled(u64),
    ContextMenu(crate::engine::ContextMenuEvent),
    ContextMenuCancelled(u64),
    ProtocolConsent(crate::engine::ProtocolConsentEvent),
}

pub fn run_app(sandbox_info: *mut u8) -> Result<(), Box<dyn Error>> {
    // S1: shrink the DLL search path before anything else loads.
    // Runs for helpers too (they are this exe relaunched) — the calls
    // are idempotent and CEF's explicit loads are unaffected.
    crate::platform::dll_hardening::apply();
    crate::engine::cef::set_sandbox_info(sandbox_info);
    // CEF launches helper subprocesses by re-running this executable with
    // `--type=...` and no `--engine` argument. Detect that before engine
    // selection, window or event-loop creation; helper processes exit here.
    if let Some(code) = crate::engine::cef::preflight() {
        std::process::exit(code);
    }

    if let Err(message) = validate_engine_selection() {
        return Err(io::Error::other(message).into());
    }

    // Single-instance gate: helpers already exited via preflight above,
    // so only a real second launch reaches this. A secondary instance
    // activates the existing window and exits before CEF initialization
    // (never a second CEF singleton against the shared profile). The
    // guard binding lives until main returns (process lifetime).
    let _instance_guard = match crate::platform::single_instance::acquire() {
        Ok(crate::platform::single_instance::AcquireOutcome::Primary(guard)) => guard,
        Ok(crate::platform::single_instance::AcquireOutcome::Secondary) => {
            if !crate::platform::single_instance::activate_existing_instance() {
                eprintln!("tessera: another instance is already running");
            }
            return Ok(());
        }
        Err(message) => return Err(io::Error::other(message).into()),
    };

    // S1: report (never block) any unexpected DLL beside the exe.
    // Primary instance only — helpers exited via preflight above.
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            crate::platform::dll_hardening::scan_beside_exe(dir);
        }
    }

    // S3: kill-on-close job — if this process dies by any means
    // (including force-kill), the kernel reaps CEF helpers too.
    // Primary instance only; helpers exited via preflight above.
    // Binding lives until run_app returns (process lifetime).
    let _job_guard = crate::platform::job_object::enter_kill_on_close_job();

    let event_loop = EventLoop::<UserEvent>::with_user_event().build()?;
    let waker = UiWaker::new(event_loop.create_proxy(), Arc::new(AtomicBool::new(false)));
    let mut app = App::Initial { waker };
    event_loop.run_app(&mut app)?;
    Ok(())
}

enum App {
    Initial { waker: UiWaker },
    Running(Box<Runtime>),
}

impl ApplicationHandler<UserEvent> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let waker = match self {
            Self::Initial { waker } => waker.clone(),
            Self::Running(_) => return,
        };
        match Runtime::new(event_loop, &waker) {
            Ok(runtime) => *self = Self::Running(Box::new(runtime)),
            Err(error) => {
                eprintln!("tessera: startup failed: {error}");
                event_loop.exit();
            }
        }
    }

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, event: UserEvent) {
        let Self::Running(runtime) = self else {
            return;
        };
        match event {
            UserEvent::EngineWake => runtime.on_engine_wake(),
            UserEvent::EngineShortcut(shortcut) => runtime.on_engine_shortcut(shortcut),
            UserEvent::OpenPopupTab {
                tab_id,
                opener_tab_id,
                url,
                activate,
                private,
            } => runtime.on_open_popup_tab(tab_id, opener_tab_id, url, activate, private),
            UserEvent::PageClosedTab(tab_id) => runtime.on_page_closed_tab(tab_id),
            UserEvent::JsDialog(event) => runtime.on_js_dialog(event),
            UserEvent::JsDialogCancelled(request_id) => runtime.on_js_dialog_cancelled(request_id),
            UserEvent::PermissionPrompt(event) => runtime.on_permission_prompt(event),
            UserEvent::PermissionCancelled(request_id) => {
                runtime.on_permission_cancelled(request_id)
            }
            UserEvent::ContextMenu(event) => runtime.on_context_menu(event),
            UserEvent::ContextMenuCancelled(request_id) => {
                runtime.on_context_menu_cancelled(request_id)
            }
            UserEvent::ProtocolConsent(event) => runtime.on_protocol_consent(event),
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        match self {
            Self::Running(runtime) => runtime.about_to_wait(event_loop),
            Self::Initial { .. } => event_loop.set_control_flow(ControlFlow::Wait),
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        let Self::Running(runtime) = self else {
            return;
        };
        if window_id != runtime.window_id() {
            return;
        }
        match event {
            WindowEvent::CloseRequested => {
                event_loop.exit();
            }
            WindowEvent::RedrawRequested => {
                if let Err(error) = runtime.paint() {
                    eprintln!("tessera: paint failed: {error}");
                    event_loop.exit();
                } else if runtime.take_close_requested() {
                    event_loop.exit();
                }
            }
            other => runtime.handle_window_event(other),
        }
    }
}

/// Owns the winit window, GL context, egui integration and the browser app.
///
/// Field order is drop order: the app (CEF browser views, tab state) is torn
/// down before egui, then the GL surface/context, and the window drops last.
struct Runtime {
    app: TesseraApp,
    egui: EguiGlow,
    gl: crate::gl_context::WindowGl,
    signals: Arc<RepaintScheduler>,
    shutting_down: Arc<AtomicBool>,
    window: Rc<Window>,
    window_id: WindowId,
    /// G1 spike popup (env-gated `TESSERA_OVERLAY_SPIKE=1`); declared
    /// after `window` so it drops (joins its thread) before the parent
    /// HWND is destroyed.
    overlay_spike: Option<crate::overlay_spike::OverlayPopup>,
    overlay_spike_shown: bool,
    /// G2 codec probe (env-gated `TESSERA_CODEC_PROBE=1`): request id of
    /// the queued eval, once issued.
    codec_probe_request: Option<u64>,
}

impl Runtime {
    fn new(event_loop: &ActiveEventLoop, waker: &UiWaker) -> Result<Self, io::Error> {
        validate_engine_selection().map_err(io::Error::other)?;
        let attributes = Window::default_attributes()
            .with_title(WINDOW_TITLE)
            .with_inner_size(LogicalSize::new(INITIAL_WIDTH, INITIAL_HEIGHT))
            .with_min_inner_size(LogicalSize::new(MIN_WIDTH, MIN_HEIGHT))
            .with_decorations(false)
            .with_resizable(true);
        let gl =
            crate::gl_context::WindowGl::new(event_loop, attributes).map_err(io::Error::other)?;
        let window = gl.window();
        center_on_monitor(&window);

        let engine = Engine::new(Rc::clone(&window), waker).map_err(io::Error::other)?;
        let egui = EguiGlow::new(event_loop, gl.glow(), None, None, false);
        // Lucide icons ship as inline SVG data; register egui's SVG image
        // loader before the first frame rasterises any icon.
        egui_extras::install_image_loaders(&egui.egui_ctx);

        let signals = Arc::new(RepaintScheduler::new());
        let repaint_signals = Arc::clone(&signals);
        egui.egui_ctx
            .set_request_repaint_callback(move |info| repaint_signals.request(info.delay));

        let app = TesseraApp::new(&egui.egui_ctx, engine);
        let window_id = window.id();
        window.request_redraw();

        Ok(Self {
            app,
            egui,
            gl,
            signals,
            shutting_down: waker.shutdown_flag(),
            window,
            window_id,
            overlay_spike: None,
            overlay_spike_shown: false,
            codec_probe_request: None,
        })
    }

    fn window_id(&self) -> WindowId {
        self.window_id
    }

    fn take_close_requested(&mut self) -> bool {
        self.app.take_close_requested()
    }

    fn on_engine_wake(&mut self) {
        self.app.engine_mut().on_engine_wake();
    }

    fn on_engine_shortcut(&mut self, shortcut: ShellShortcut) {
        self.app
            .handle_engine_shortcut(&self.egui.egui_ctx, shortcut);
        self.window.request_redraw();
    }

    fn on_open_popup_tab(
        &mut self,
        tab_id: u64,
        opener_tab_id: u64,
        url: String,
        activate: bool,
        private: bool,
    ) {
        self.app.handle_open_popup_tab(
            &self.egui.egui_ctx,
            tab_id,
            opener_tab_id,
            url,
            activate,
            private,
        );
        self.window.request_redraw();
    }

    fn on_page_closed_tab(&mut self, tab_id: u64) {
        self.app.handle_page_closed_tab(&self.egui.egui_ctx, tab_id);
        self.window.request_redraw();
    }

    fn on_js_dialog(&mut self, event: crate::engine::JsDialogEvent) {
        self.app.handle_js_dialog(&self.egui.egui_ctx, event);
        self.window.request_redraw();
    }

    fn on_js_dialog_cancelled(&mut self, request_id: u64) {
        self.app
            .handle_js_dialog_cancelled(&self.egui.egui_ctx, request_id);
        self.window.request_redraw();
    }

    fn on_permission_prompt(&mut self, event: crate::engine::PermissionPromptEvent) {
        self.app
            .handle_permission_prompt(&self.egui.egui_ctx, event);
        self.window.request_redraw();
    }

    fn on_permission_cancelled(&mut self, request_id: u64) {
        self.app.handle_permission_cancelled(request_id);
        self.window.request_redraw();
    }

    fn on_context_menu(&mut self, event: crate::engine::ContextMenuEvent) {
        self.app.handle_context_menu(&self.egui.egui_ctx, event);
        self.window.request_redraw();
    }

    fn on_context_menu_cancelled(&mut self, request_id: u64) {
        self.app.handle_context_menu_cancelled(request_id);
        self.window.request_redraw();
    }

    fn on_protocol_consent(&mut self, event: crate::engine::ProtocolConsentEvent) {
        self.app.handle_protocol_consent(&self.egui.egui_ctx, event);
        self.window.request_redraw();
    }

    fn handle_window_event(&mut self, event: WindowEvent) {
        if let WindowEvent::Resized(size) = event {
            self.gl.resize(size);
        }
        // G1 spike trigger: Ctrl+K shows the native popup over the live
        // page (env-gated; product wiring waits for the ADR).
        let spike_key = match &event {
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        logical_key: Key::Character(k),
                        state: ElementState::Pressed,
                        ..
                    },
                ..
            } => k.eq_ignore_ascii_case("k"),
            _ => false,
        };
        if spike_key
            && self
                .egui
                .egui_ctx
                .input(|input| input.modifiers.ctrl || input.modifiers.mac_cmd)
            && std::env::var_os("TESSERA_OVERLAY_SPIKE")
                .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        {
            self.show_overlay_spike();
            return;
        }
        let Self { app, egui, .. } = self;
        let page_clicked = app.engine_mut().handle_window_event(&event, egui);
        if page_clicked {
            app.on_page_click();
        }
    }

    fn show_overlay_spike(&mut self) {
        use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
        if self.overlay_spike.is_some() {
            return;
        }
        let Ok(handle) = self.window.window_handle() else {
            return;
        };
        let RawWindowHandle::Win32(win32) = handle.as_raw() else {
            return;
        };
        if let Some(popup) = crate::overlay_spike::OverlayPopup::show(win32.hwnd.get()) {
            self.overlay_spike = Some(popup);
            self.overlay_spike_shown = true;
            eprintln!("tessera(overlay-spike): shown over live page");
        }
    }

    fn poll_overlay_spike(&mut self) {
        let Some(popup) = self.overlay_spike.as_mut() else {
            return;
        };
        if let Some(result) = popup.poll_result() {
            match &result {
                Some(text) => eprintln!("tessera(overlay-spike): submitted={text:?}"),
                None => eprintln!("tessera(overlay-spike): cancelled"),
            }
            self.overlay_spike = None;
        }
    }

    fn poll_codec_probe(&mut self) {
        // G2 probe (env-gated): read results from the URL fragment
        // channel (codec-probe.html does history.replaceState with
        // '#CODEC1 ' + encoded results; address-change sync carries
        // it unconditionally). CDP eval is issued once as a secondary
        // channel but delivery is best-effort in this build.
        const MARKER: &str = "#CODEC1 ";
        if self.codec_probe_request == Some(u64::MAX) {
            return; // already reported (one-shot)
        }
        let enabled = std::env::var_os("TESSERA_CODEC_PROBE")
            .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));
        if !enabled {
            return;
        }
        if self.codec_probe_request.is_none() {
            const SCRIPT: &str = "(()=>{const el=document.getElementById('probe-result');\
                if(el){history.replaceState(null,'','#CODEC1 '+encodeURIComponent(el.textContent));}})()";
            if let Some(id) = self.app.engine_mut().eval_active_js(SCRIPT.to_owned()) {
                eprintln!("tessera(codec-probe): issued request {id}");
                self.codec_probe_request = Some(id);
            }
        }
        if let Some(state) = self.app.engine_mut().sync_active_view() {
            if let Some(url) = state.url.as_deref() {
                if let Some((_, encoded)) = url.split_once(MARKER) {
                    let decoded = percent_decode(encoded);
                    eprintln!("tessera(codec-probe): result={decoded:?}");
                    self.codec_probe_request = Some(u64::MAX);
                    return;
                }
            }
        }
        if let Some(id) = self.codec_probe_request {
            if let Some(text) = self.app.engine_mut().take_js_eval_result(id) {
                eprintln!("tessera(codec-probe): result(cdp)={text:?}");
                self.codec_probe_request = Some(u64::MAX);
            }
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        self.poll_overlay_spike();
        self.poll_codec_probe();
        if self.overlay_spike.is_some()
            || (self.codec_probe_request.is_none()
                && std::env::var_os("TESSERA_CODEC_PROBE").is_some())
        {
            // Wake periodically so the popup result is polled even when
            // the shell is otherwise idle.
            event_loop.set_control_flow(ControlFlow::WaitUntil(
                std::time::Instant::now() + std::time::Duration::from_millis(50),
            ));
            return;
        }
        match self.signals.next_action() {
            // (codec probe polling rides the overlay wake above)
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

    fn paint(&mut self) -> Result<(), io::Error> {
        self.gl.make_current().map_err(io::Error::other)?;
        self.signals.begin_frame();
        self.app.spin_engine();
        // G1 spike: env-gated, show once on the first frame after start.
        if !self.overlay_spike_shown
            && self.overlay_spike.is_none()
            && std::env::var_os("TESSERA_OVERLAY_SPIKE")
                .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        {
            self.show_overlay_spike();
        }
        self.poll_overlay_spike();
        self.poll_codec_probe();

        {
            let Self {
                app, egui, window, ..
            } = self;
            egui.run(window, |ui| app.ui(ui));
        }

        let egui_allow_ime = self.egui.egui_winit.allow_ime();
        let egui_cursor = self.egui.egui_ctx.output(|output| output.cursor_icon);
        {
            let engine = self.app.engine_mut();
            engine.sync_focus_from_egui(&self.egui.egui_ctx);
            engine.sync_ime(egui_allow_ime);
            engine.update_cursor(egui_cursor);
        }

        self.gl.make_current().map_err(io::Error::other)?;
        self.egui.paint(&self.window);
        self.gl.swap_buffers().map_err(io::Error::other)?;
        Ok(())
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        // CEF callbacks may wake the event loop while the window and browser
        // views tear down, after winit has already stopped accepting events.
        // Mark shutdown first so those expected wake failures are not logged
        // as errors.
        self.shutting_down.store(true, Ordering::Release);
        // Persist the session before any teardown (main thread):
        // rotate the previous blob into the rolling backups, save the
        // current one, then clear the crash marker (R4c).
        self.app.save_profile_session_for_exit();
        self.app.mark_clean_exit();
        let _ = self.gl.make_current();
        // Destroy egui's GL painter before engine shutdown destroys the
        // top-level window (and with it the GL surface's HWND).
        self.egui.destroy();
        self.app.engine_mut().shutdown();
    }
}

/// Minimal percent-decoder for the G2 probe title channel (no new deps).
/// Kept for the title-sync fallback path; the CDP path is primary.
#[allow(dead_code)]
fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
            if let Ok(byte) = u8::from_str_radix(hex, 16) {
                out.push(byte);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn center_on_monitor(window: &Window) {
    let Some(monitor) = window.current_monitor() else {
        return;
    };
    let monitor_size = monitor.size();
    let monitor_pos = monitor.position();
    let window_size = window.outer_size();
    if monitor_size.width > window_size.width && monitor_size.height > window_size.height {
        let x = monitor_pos.x + ((monitor_size.width - window_size.width) / 2) as i32;
        let y = monitor_pos.y + ((monitor_size.height - window_size.height) / 2) as i32;
        window.set_outer_position(PhysicalPosition::new(x, y));
    }
}
