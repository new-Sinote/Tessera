#![forbid(unsafe_code)]

//! Dependency and first-frame gate for Stage 1b: egui 0.38.1 chrome over a
//! Servo 0.9.0 page in one winit window. Intentionally minimal; input routing,
//! focus ownership, tabs, and navigation are built only after this gate passes.

use std::cell::{Cell, RefCell};
use std::env;
use std::error::Error;
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use egui::{LayerId, PaintCallback, Panel};
use egui_glow::{CallbackFn, EguiGlow};
use euclid::{Point2D, Rect, Scale, Size2D};
use servo::{
    EventLoopWaker, OffscreenRenderingContext, RenderingContext, Servo, ServoBuilder, WebView,
    WebViewBuilder, WebViewDelegate, WindowRenderingContext,
};
use url::Url;
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy};
use winit::raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use winit::window::{Window, WindowId};

const INITIAL_SIZE: PhysicalSize<u32> = PhysicalSize::new(1000, 700);
const WINDOW_TITLE: &str = "Tessera Stage 1b Gate";

fn main() -> Result<(), Box<dyn Error>> {
    if rustls::crypto::aws_lc_rs::default_provider()
        .install_default()
        .is_err()
    {
        return Err(io::Error::other("failed to install rustls crypto provider").into());
    }

    let page_url = page_url_from_args()?;
    let event_loop = EventLoop::<WakerEvent>::with_user_event().build()?;
    let mut app = App::Initial {
        waker: Waker::new(&event_loop),
        page_url,
    };
    event_loop.run_app(&mut app)?;
    Ok(())
}

fn page_url_from_args() -> Result<Url, Box<dyn Error>> {
    let Some(raw) = env::args_os().nth(1) else {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("test-page.html");
        return file_url(&path);
    };
    if let Some(text) = raw.to_str() {
        if text.starts_with("http://") || text.starts_with("https://") {
            return Ok(Url::parse(text)?);
        }
    }
    file_url(&PathBuf::from(raw))
}

fn file_url(raw: &Path) -> Result<Url, Box<dyn Error>> {
    let path = raw.canonicalize().map_err(|error| {
        io::Error::new(
            error.kind(),
            format!("cannot resolve local page {}: {error}", raw.display()),
        )
    })?;
    if !path.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("local page is not a file: {}", path.display()),
        )
        .into());
    }
    Url::from_file_path(&path)
        .map_err(|()| io::Error::other("page path cannot be converted to a file URL").into())
}

#[derive(Debug)]
struct WakerEvent;

#[derive(Clone)]
struct Waker(EventLoopProxy<WakerEvent>);

impl Waker {
    fn new(event_loop: &EventLoop<WakerEvent>) -> Self {
        Self(event_loop.create_proxy())
    }
}

impl EventLoopWaker for Waker {
    fn clone_box(&self) -> Box<dyn EventLoopWaker> {
        Box::new(self.clone())
    }

    fn wake(&self) {
        if self.0.send_event(WakerEvent).is_err() {
            eprintln!("stage1b-gate: failed to wake event loop");
        }
    }
}

struct GateState {
    webview: RefCell<Option<WebView>>,
    offscreen: Rc<OffscreenRenderingContext>,
    rendering_context: Rc<WindowRenderingContext>,
    egui: RefCell<EguiGlow>,
    servo: Servo,
    webview_size: Cell<PhysicalSize<u32>>,
    frames: Cell<u64>,
    // Keep the winit window last so the rendering contexts drop first.
    window: Window,
}

impl GateState {
    fn paint(&self) -> Result<(), Box<dyn Error>> {
        self.rendering_context.make_current().map_err(|error| {
            io::Error::other(format!("cannot make rendering context current: {error:?}"))
        })?;
        self.servo.spin_event_loop();

        let window = &self.window;
        let offscreen = Rc::clone(&self.offscreen);
        let webview = self.webview.borrow().clone();
        let webview_size = &self.webview_size;
        let frames = &self.frames;
        let mut egui = self.egui.borrow_mut();
        egui.run(window, |ui| {
            Panel::top("toolbar").show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Tessera Stage 1b gate — egui 0.38.1 + Servo 0.9.0");
                });
            });

            let content_rect = ui.available_rect_before_wrap();
            if content_rect.width() <= 0.0 || content_rect.height() <= 0.0 {
                return;
            }
            let pixels_per_point = ui.ctx().pixels_per_point();
            let size = PhysicalSize::new(
                (content_rect.width() * pixels_per_point).round().max(1.0) as u32,
                (content_rect.height() * pixels_per_point).round().max(1.0) as u32,
            );
            if let Some(webview) = webview.as_ref() {
                if webview_size.get() != size {
                    webview.resize(size);
                    webview_size.set(size);
                }
                webview.paint();
            }

            let painter = ui.ctx().layer_painter(LayerId::background());
            painter.rect_filled(content_rect, 0.0, egui::Color32::from_rgb(18, 18, 22));
            if let Some(render_to_parent) = offscreen.render_to_parent_callback() {
                painter.add(PaintCallback {
                    rect: content_rect,
                    callback: Arc::new(CallbackFn::new(move |info, painter| {
                        let clip = info.viewport_in_pixels();
                        let rect_in_parent = Rect::new(
                            Point2D::new(clip.left_px, clip.from_bottom_px),
                            Size2D::new(clip.width_px, clip.height_px),
                        );
                        render_to_parent(painter.gl(), rect_in_parent);
                    })),
                });
            }
            frames.set(frames.get() + 1);
        });
        drop(egui);

        self.rendering_context.make_current().map_err(|error| {
            io::Error::other(format!("cannot make rendering context current: {error:?}"))
        })?;
        self.rendering_context.prepare_for_rendering();
        self.egui.borrow_mut().paint(&self.window);
        self.rendering_context.present();
        Ok(())
    }
}

impl WebViewDelegate for GateState {
    fn notify_new_frame_ready(&self, _webview: WebView) {
        self.window.request_redraw();
    }
}

enum App {
    Initial { waker: Waker, page_url: Url },
    Running(Rc<GateState>),
}

impl App {
    fn start(
        event_loop: &ActiveEventLoop,
        waker: &Waker,
        page_url: &Url,
    ) -> Result<Rc<GateState>, Box<dyn Error>> {
        let attributes = Window::default_attributes()
            .with_title(WINDOW_TITLE)
            .with_inner_size(INITIAL_SIZE);
        let window = event_loop.create_window(attributes)?;
        let window_handle = window.window_handle()?;
        let display_handle = event_loop.display_handle()?;
        let initial_size = window.inner_size();
        if initial_size.width == 0 || initial_size.height == 0 {
            return Err(io::Error::other("window has a zero-sized inner area").into());
        }
        let rendering_context = Rc::new(
            WindowRenderingContext::new(display_handle, window_handle, initial_size).map_err(
                |error| {
                    io::Error::other(format!("cannot create window rendering context: {error:?}"))
                },
            )?,
        );
        rendering_context.make_current().map_err(|error| {
            io::Error::other(format!("cannot make rendering context current: {error:?}"))
        })?;

        let offscreen = Rc::new(rendering_context.offscreen_context(initial_size));
        let servo = ServoBuilder::default()
            .event_loop_waker(Box::new(waker.clone()))
            .build();
        servo.setup_logging();
        let egui = EguiGlow::new(
            event_loop,
            rendering_context.glow_gl_api(),
            None,
            None,
            false,
        );

        let state = Rc::new(GateState {
            webview: RefCell::new(None),
            offscreen: Rc::clone(&offscreen),
            rendering_context,
            egui: RefCell::new(egui),
            servo,
            webview_size: Cell::new(initial_size),
            frames: Cell::new(0),
            window,
        });
        let webview = WebViewBuilder::new(&state.servo, offscreen)
            .url(page_url.clone())
            .hidpi_scale_factor(Scale::new(state.window.scale_factor() as f32))
            .delegate(state.clone())
            .build();
        *state.webview.borrow_mut() = Some(webview);

        eprintln!(
            "stage1b-gate: pid={} page={} initial_size={}x{} scale_factor={}",
            std::process::id(),
            page_url,
            initial_size.width,
            initial_size.height,
            state.window.scale_factor()
        );
        state.window.request_redraw();
        Ok(state)
    }
}

impl ApplicationHandler<WakerEvent> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let (waker, page_url) = match self {
            Self::Initial { waker, page_url } => (waker.clone(), page_url.clone()),
            Self::Running(_) => return,
        };
        match Self::start(event_loop, &waker, &page_url) {
            Ok(state) => *self = Self::Running(state),
            Err(error) => {
                eprintln!("stage1b-gate: startup failed: {error}");
                event_loop.exit();
            }
        }
    }

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, _event: WakerEvent) {
        if let Self::Running(state) = self {
            state.servo.spin_event_loop();
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        let Self::Running(state) = self else {
            return;
        };
        if matches!(&event, WindowEvent::CloseRequested) {
            event_loop.exit();
            return;
        }
        if matches!(&event, WindowEvent::RedrawRequested) {
            if let Err(error) = state.paint() {
                eprintln!("stage1b-gate: paint failed: {error}");
                event_loop.exit();
            }
            return;
        }

        state.servo.spin_event_loop();
        let _ = state
            .egui
            .borrow_mut()
            .on_window_event(&state.window, &event);

        match event {
            WindowEvent::Resized(size) if size.width > 0 && size.height > 0 => {
                state.rendering_context.resize(size);
                state.window.request_redraw();
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                if let Some(webview) = state.webview.borrow().as_ref() {
                    webview.set_hidpi_scale_factor(Scale::new(scale_factor as f32));
                }
                state.window.request_redraw();
            }
            WindowEvent::Focused(focused) => {
                if let Some(webview) = state.webview.borrow().as_ref() {
                    webview.set_focused(focused);
                }
            }
            _ => {}
        }
    }
}
