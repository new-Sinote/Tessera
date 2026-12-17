#![forbid(unsafe_code)]

//! Stage 1b browser shell: egui 0.38.1 chrome and Servo 0.9.0 web content in a
//! single winit window. Tabs composite through offscreen GL contexts.

mod address;
mod delegate;
mod focus;
mod geometry;
mod input;
mod repaint;
mod shell;
mod tabs;

use std::env;
use std::error::Error;
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use egui_glow::EguiGlow;
use servo::{RenderingContext, ServoBuilder, WindowRenderingContext};
use url::Url;
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use winit::window::{Window, WindowId};

use crate::shell::{Shell, Waker};

const INITIAL_SIZE: PhysicalSize<u32> = PhysicalSize::new(1200, 800);
const WINDOW_TITLE: &str = "Tessera Stage 1b";

#[derive(Debug)]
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

    let page_url = page_url_from_args()?;
    let event_loop = EventLoop::<UserEvent>::with_user_event().build()?;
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
        if text.starts_with("http://") || text.starts_with("https://") || text.starts_with("about:")
        {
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

enum App {
    Initial { waker: Waker, page_url: Url },
    Running(Rc<Shell>),
}

impl App {
    fn start(
        event_loop: &ActiveEventLoop,
        waker: &Waker,
        page_url: &Url,
    ) -> Result<Rc<Shell>, Box<dyn Error>> {
        let attributes = Window::default_attributes()
            .with_title(WINDOW_TITLE)
            .with_inner_size(INITIAL_SIZE);
        let window = event_loop.create_window(attributes)?;
        let window_handle = window.window_handle()?;
        let display_handle = event_loop.display_handle()?;
        let initial_size = window.inner_size();
        let scale_factor = window.scale_factor();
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

        let shell = Shell::new(
            window,
            rendering_context,
            egui,
            servo,
            page_url,
            waker.shutdown_flag(),
        )?;
        eprintln!(
            "stage1b: pid={} page={} initial_size={}x{} scale_factor={}",
            std::process::id(),
            page_url,
            initial_size.width,
            initial_size.height,
            scale_factor
        );
        shell.request_redraw();
        Ok(shell)
    }
}

impl ApplicationHandler<UserEvent> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let (waker, page_url) = match self {
            Self::Initial { waker, page_url } => (waker.clone(), page_url.clone()),
            Self::Running(_) => return,
        };
        match Self::start(event_loop, &waker, &page_url) {
            Ok(shell) => *self = Self::Running(shell),
            Err(error) => {
                eprintln!("stage1b: startup failed: {error}");
                event_loop.exit();
            }
        }
    }

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, event: UserEvent) {
        let Self::Running(shell) = self else {
            return;
        };
        match event {
            UserEvent::ServoWake => shell.on_servo_wake(),
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if let Self::Running(shell) = self {
            shell.about_to_wait(event_loop);
        } else {
            event_loop.set_control_flow(ControlFlow::Wait);
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        let Self::Running(shell) = self else {
            return;
        };
        if window_id != shell.window_id() {
            return;
        }
        match event {
            WindowEvent::CloseRequested => {
                event_loop.exit();
            }
            WindowEvent::RedrawRequested => {
                if let Err(error) = shell.paint() {
                    eprintln!("stage1b: paint failed: {error}");
                    event_loop.exit();
                }
            }
            other => shell.handle_window_event(&other),
        }
    }
}
