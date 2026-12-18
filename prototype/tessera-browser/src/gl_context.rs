//! Native OpenGL context for the egui shell, created with glutin.
//!
//! This replaces the rendering context previously borrowed from the removed
//! Servo crate: glutin creates the WGL/EGL context and window surface for the
//! winit window, and `glow` wraps its procedure addresses for egui_glow.
//!
//! # Safety
//!
//! glutin marks context/surface creation and `glow`'s loader-function
//! constructor `unsafe`. Each call below is made with a config/display taken
//! from glutin's own builder for the live winit window held in this struct,
//! before any use of the created objects, and the window outlives the
//! surface and context (it is declared last, so it drops last).

#![allow(unsafe_code)]

use std::ffi::{c_void, CString};
use std::num::NonZeroU32;
use std::rc::Rc;
use std::sync::Arc;

use glutin::context::PossiblyCurrentContext;
use glutin::display::Display;
use glutin::surface::{Surface, WindowSurface};
use winit::dpi::PhysicalSize;
use winit::event_loop::ActiveEventLoop;
use winit::raw_window_handle::HasWindowHandle as _;
use winit::window::{Window, WindowAttributes};

/// A live GL context, its window surface, and the `glow` handle egui draws with.
pub struct WindowGl {
    context: PossiblyCurrentContext,
    surface: Surface<WindowSurface>,
    glow: Arc<glow::Context>,
    // Declared last so the HWND outlives the surface/context GL objects.
    window: Rc<Window>,
}

fn gl_error(context: &str, error: impl std::fmt::Display) -> String {
    format!("{context}: {error}")
}

impl WindowGl {
    /// Create the winit window with `attributes` and a current GL context on it.
    pub fn new(event_loop: &ActiveEventLoop, attributes: WindowAttributes) -> Result<Self, String> {
        use glutin::context::NotCurrentGlContext as _;
        use glutin::display::{GetGlDisplay as _, GlDisplay as _};
        use glutin::prelude::GlSurface as _;

        let config_template = glutin::config::ConfigTemplateBuilder::new()
            .prefer_hardware_accelerated(None)
            .with_depth_size(0)
            .with_stencil_size(0)
            .with_transparency(false);

        let (mut window, gl_config) = glutin_winit::DisplayBuilder::new()
            .with_preference(glutin_winit::ApiPreference::FallbackEgl)
            .with_window_attributes(Some(attributes.clone()))
            .build(event_loop, config_template, |mut configs| {
                // The picker API cannot return an error; the template above
                // (no depth/stencil/transparency) matches every WGL/EGL ICD.
                configs
                    .next()
                    .expect("no glutin config matches the shell template")
            })
            .map_err(|error| gl_error("cannot find GL configuration", error))?;
        let gl_display: Display = gl_config.display();

        let window = match window.take() {
            Some(window) => window,
            None => glutin_winit::finalize_window(event_loop, attributes, &gl_config)
                .map_err(|error| gl_error("cannot finalize GL window", error))?,
        };
        let window = Rc::new(window);

        let raw_handle = window
            .window_handle()
            .map_err(|error| gl_error("window handle unavailable", error))?
            .as_raw();
        let context_attributes =
            glutin::context::ContextAttributesBuilder::new().build(Some(raw_handle));
        let fallback_attributes = glutin::context::ContextAttributesBuilder::new()
            .with_context_api(glutin::context::ContextApi::Gles(None))
            .build(Some(raw_handle));
        // SAFETY: `gl_config`/`gl_display` come from glutin's builder for this
        // live window, and the fallback only retries with GLES attributes on
        // the same config/display if core context creation fails.
        let not_current = unsafe {
            match gl_display.create_context(&gl_config, &context_attributes) {
                Ok(context) => context,
                Err(_) => gl_display
                    .create_context(&gl_config, &fallback_attributes)
                    .map_err(|error| gl_error("cannot create GL context", error))?,
            }
        };

        let size = window.inner_size();
        let surface_attributes = glutin::surface::SurfaceAttributesBuilder::<WindowSurface>::new()
            .build(
                raw_handle,
                NonZeroU32::new(size.width).unwrap_or(NonZeroU32::MIN),
                NonZeroU32::new(size.height).unwrap_or(NonZeroU32::MIN),
            );
        // SAFETY: the surface is built for the live window above, which this
        // struct keeps alive longer than the surface itself.
        let surface = unsafe {
            gl_display
                .create_window_surface(&gl_config, &surface_attributes)
                .map_err(|error| gl_error("cannot create GL surface", error))?
        };
        let context = not_current
            .make_current(&surface)
            .map_err(|error| gl_error("cannot make GL context current", error))?;
        surface
            .set_swap_interval(
                &context,
                glutin::surface::SwapInterval::Wait(NonZeroU32::MIN),
            )
            .map_err(|error| gl_error("cannot set GL swap interval", error))?;

        // SAFETY: proc addresses are resolved through glutin's display for
        // this context; a name with an interior NUL yields null instead of
        // aborting, and glow only calls the loader for its own symbol names.
        let glow = Arc::new(unsafe {
            glow::Context::from_loader_function(|name| {
                CString::new(name).map_or(std::ptr::null::<c_void>(), |name| {
                    gl_display.get_proc_address(&name)
                })
            })
        });

        Ok(Self {
            context,
            surface,
            glow,
            window,
        })
    }

    pub fn window(&self) -> Rc<Window> {
        Rc::clone(&self.window)
    }

    pub fn glow(&self) -> Arc<glow::Context> {
        Arc::clone(&self.glow)
    }

    pub fn make_current(&self) -> Result<(), String> {
        use glutin::context::PossiblyCurrentGlContext as _;
        self.context
            .make_current(&self.surface)
            .map_err(|error| gl_error("cannot make GL context current", error))
    }

    pub fn resize(&self, size: PhysicalSize<u32>) {
        use glutin::prelude::GlSurface as _;
        self.surface.resize(
            &self.context,
            NonZeroU32::new(size.width).unwrap_or(NonZeroU32::MIN),
            NonZeroU32::new(size.height).unwrap_or(NonZeroU32::MIN),
        );
    }

    pub fn swap_buffers(&self) -> Result<(), String> {
        use glutin::prelude::GlSurface as _;
        self.surface
            .swap_buffers(&self.context)
            .map_err(|error| gl_error("cannot swap GL buffers", error))
    }
}
