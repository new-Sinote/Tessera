//! Tessera browser prototype (Phase 2) with embedded Servo 0.9.0 web content.
//!
//! The egui shell (custom title bar, tabs, Spaces, omnibox, internal pages)
//! runs on raw winit + egui_glow. Web pages are rendered by an embedded
//! Servo WebView into offscreen GL contexts and composited into the content
//! area. See `docs/prototype/DEVELOPMENT_REPORT.md` for verified scope.

#![forbid(unsafe_code)]
// Release builds are windowed desktop apps: no console window is spawned.
// Debug builds keep the console so development diagnostics stay visible.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod core;
mod engine;
mod platform;
mod theme;
mod ui;

use std::error::Error;
use std::io;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use egui_glow::EguiGlow;
use servo::{EventLoopWaker, RenderingContext, WindowRenderingContext};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition};
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use winit::window::{Window, WindowId};

use crate::engine::repaint::{RepaintAction, RepaintScheduler};
use crate::engine::{io_error, Engine};
use crate::ui::TesseraApp;

const WINDOW_TITLE: &str = "Tessera";
const INITIAL_WIDTH: f64 = 1440.0;
const INITIAL_HEIGHT: f64 = 920.0;
const MIN_WIDTH: f64 = 1040.0;
const MIN_HEIGHT: f64 = 680.0;

#[derive(Debug, Clone, Copy)]
pub enum UserEvent {
    ServoWake,
}

fn main() -> Result<(), Box<dyn Error>> {
    if rustls::crypto::aws_lc_rs::default_provider()
        .install_default()
        .is_err()
    {
        return Err(io::Error::other("failed to install rustls crypto provider").into());
    }

    let event_loop = EventLoop::<UserEvent>::with_user_event().build()?;
    let waker = Waker::new(&event_loop);
    let mut app = App::Initial { waker };
    event_loop.run_app(&mut app)?;
    Ok(())
}

enum App {
    Initial { waker: Waker },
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
            UserEvent::ServoWake => runtime.on_servo_wake(),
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
/// Field order is drop order: the app (Servo views, Servo, tab state) is torn
/// down before egui, then the rendering context, and the window drops last.
struct Runtime {
    app: TesseraApp,
    egui: EguiGlow,
    rendering_context: Rc<WindowRenderingContext>,
    signals: Arc<RepaintScheduler>,
    shutting_down: Arc<AtomicBool>,
    window: Rc<Window>,
    window_id: WindowId,
}

impl Runtime {
    fn new(event_loop: &ActiveEventLoop, waker: &Waker) -> Result<Self, io::Error> {
        let attributes = Window::default_attributes()
            .with_title(WINDOW_TITLE)
            .with_inner_size(LogicalSize::new(INITIAL_WIDTH, INITIAL_HEIGHT))
            .with_min_inner_size(LogicalSize::new(MIN_WIDTH, MIN_HEIGHT))
            .with_decorations(false)
            .with_resizable(true);
        let window = Rc::new(
            event_loop
                .create_window(attributes)
                .map_err(|error| io_error("cannot create window", error))?,
        );
        center_on_monitor(&window);

        let initial_size = window.inner_size();
        if initial_size.width == 0 || initial_size.height == 0 {
            return Err(io::Error::other(
                "window has a zero-sized inner area (cannot start rendering)",
            ));
        }
        let window_handle = window
            .window_handle()
            .map_err(|error| io_error("window handle unavailable", error))?;
        let display_handle = event_loop
            .display_handle()
            .map_err(|error| io_error("display handle unavailable", error))?;
        let rendering_context = Rc::new(
            WindowRenderingContext::new(display_handle, window_handle, initial_size)
                .map_err(|error| io_error("cannot create window rendering context", error))?,
        );
        rendering_context
            .make_current()
            .map_err(|error| io_error("cannot make rendering context current", error))?;

        let engine = Engine::new(
            Rc::clone(&window),
            Rc::clone(&rendering_context),
            Box::new(waker.clone()),
        );
        let egui = EguiGlow::new(
            event_loop,
            rendering_context.glow_gl_api(),
            None,
            None,
            false,
        );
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
            rendering_context,
            signals,
            shutting_down: waker.shutdown_flag(),
            window,
            window_id,
        })
    }

    fn window_id(&self) -> WindowId {
        self.window_id
    }

    fn take_close_requested(&mut self) -> bool {
        self.app.take_close_requested()
    }

    fn on_servo_wake(&mut self) {
        self.app.engine_mut().on_servo_wake();
    }

    fn handle_window_event(&mut self, event: WindowEvent) {
        let Self { app, egui, .. } = self;
        let page_clicked = app.engine_mut().handle_window_event(&event, egui);
        if page_clicked {
            app.on_page_click();
        }
    }

    fn about_to_wait(&self, event_loop: &ActiveEventLoop) {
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

    fn paint(&mut self) -> Result<(), io::Error> {
        self.rendering_context
            .make_current()
            .map_err(|error| io_error("cannot make rendering context current", error))?;
        self.signals.begin_frame();
        self.app.spin_engine();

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

        self.rendering_context
            .make_current()
            .map_err(|error| io_error("cannot make rendering context current", error))?;
        self.rendering_context.prepare_for_rendering();
        self.egui.paint(&self.window);
        self.rendering_context.present();
        Ok(())
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        // Servo worker threads may wake the event loop while the window and
        // webviews tear down, after winit has already stopped accepting
        // events. Mark shutdown first so those expected wake failures are not
        // logged as errors.
        self.shutting_down.store(true, Ordering::Release);
        let _ = self.rendering_context.make_current();
        self.app.engine_mut().shutdown();
        self.egui.destroy();
    }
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

/// Waker handed to Servo; wakes winit from Servo worker threads so the event
/// loop can call `spin_event_loop` on the main thread.
#[derive(Clone)]
struct Waker {
    proxy: EventLoopProxy<UserEvent>,
    shutting_down: Arc<AtomicBool>,
}

impl Waker {
    fn new(event_loop: &EventLoop<UserEvent>) -> Self {
        Self {
            proxy: event_loop.create_proxy(),
            shutting_down: Arc::new(AtomicBool::new(false)),
        }
    }

    fn shutdown_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.shutting_down)
    }
}

impl EventLoopWaker for Waker {
    fn clone_box(&self) -> Box<dyn EventLoopWaker> {
        Box::new(self.clone())
    }

    fn wake(&self) {
        if self.proxy.send_event(UserEvent::ServoWake).is_err()
            && !self.shutting_down.load(Ordering::Acquire)
        {
            eprintln!("tessera: failed to wake event loop");
        }
    }
}
