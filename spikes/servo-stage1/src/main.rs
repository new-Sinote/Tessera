#![forbid(unsafe_code)]

use std::cell::{Cell, RefCell};
use std::env;
use std::error::Error;
use std::io;
use std::path::PathBuf;
use std::rc::Rc;

use euclid::Scale;
use servo::{
    Code, DevicePoint, EventLoopWaker, ImeEvent, InputEvent, Key, KeyState, KeyboardEvent,
    Location, Modifiers, MouseButton as ServoMouseButton, MouseButtonAction, MouseButtonEvent,
    MouseLeftViewportEvent, MouseMoveEvent, NamedKey, RenderingContext, Servo, ServoBuilder,
    WebView, WebViewBuilder, WebViewDelegate, WheelDelta, WheelEvent, WheelMode,
    WindowRenderingContext,
};
use url::Url;
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::{ElementState, Ime, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy};
use winit::keyboard::{
    Key as LogicalKey, KeyCode, KeyLocation, ModifiersState, NamedKey as WinitNamedKey, PhysicalKey,
};
use winit::raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use winit::window::{Window, WindowId};

const LINE_HEIGHT: f32 = 76.0;
const INITIAL_SIZE: PhysicalSize<u32> = PhysicalSize::new(1000, 700);

fn main() -> Result<(), Box<dyn Error>> {
    if rustls::crypto::aws_lc_rs::default_provider()
        .install_default()
        .is_err()
    {
        return Err(io::Error::other("failed to install rustls crypto provider").into());
    }

    let page_path = page_path_from_args()?;
    let page_url = Url::from_file_path(&page_path)
        .map_err(|_| io::Error::other("page path cannot be converted to a file URL"))?;

    let event_loop = EventLoop::<WakerEvent>::with_user_event().build()?;
    let mut app = App::new(&event_loop, page_url);
    event_loop.run_app(&mut app)?;
    Ok(())
}

fn page_path_from_args() -> Result<PathBuf, Box<dyn Error>> {
    let raw = env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("test-page.html"));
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
    Ok(path)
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
            eprintln!("stage1: failed to wake event loop");
        }
    }
}

struct AppState {
    window: Window,
    servo: Servo,
    rendering_context: Rc<WindowRenderingContext>,
    webview: RefCell<Option<WebView>>,
    cursor: Cell<DevicePoint>,
    modifiers: Cell<Modifiers>,
    last_title: RefCell<String>,
}

impl AppState {
    fn with_webview(&self, f: impl FnOnce(&WebView)) {
        if let Some(webview) = self.webview.borrow().as_ref() {
            f(webview);
        }
    }

    fn sync_title(&self) {
        let Some(title) = self.webview.borrow().as_ref().and_then(WebView::page_title) else {
            return;
        };
        let mut last_title = self.last_title.borrow_mut();
        if *last_title != title {
            self.window.set_title(&title);
            eprintln!("stage1: title = {title}");
            *last_title = title;
        }
    }

    fn paint(&self) {
        self.with_webview(|webview| {
            webview.paint();
            self.rendering_context.present();
        });
    }
}

impl WebViewDelegate for AppState {
    fn notify_new_frame_ready(&self, _webview: WebView) {
        self.window.request_redraw();
    }
}

enum App {
    Initial { waker: Waker, page_url: Url },
    Running(Rc<AppState>),
}

impl App {
    fn new(event_loop: &EventLoop<WakerEvent>, page_url: Url) -> Self {
        Self::Initial {
            waker: Waker::new(event_loop),
            page_url,
        }
    }

    fn start(
        &self,
        event_loop: &ActiveEventLoop,
        waker: &Waker,
        page_url: &Url,
    ) -> Result<Rc<AppState>, Box<dyn Error>> {
        let attributes = Window::default_attributes()
            .with_title("Tessera Stage 1 Servo Spike")
            .with_inner_size(INITIAL_SIZE);
        let window = event_loop.create_window(attributes)?;
        let window_handle = window.window_handle()?;
        let display_handle = event_loop.display_handle()?;
        let rendering_context = Rc::new(
            WindowRenderingContext::new(display_handle, window_handle, window.inner_size())
                .map_err(|error| {
                    io::Error::other(format!("cannot create window rendering context: {error:?}"))
                })?,
        );
        rendering_context.make_current().map_err(|error| {
            io::Error::other(format!("cannot make rendering context current: {error:?}"))
        })?;

        let servo = ServoBuilder::default()
            .event_loop_waker(Box::new(waker.clone()))
            .build();
        servo.setup_logging();

        let state = Rc::new(AppState {
            window,
            servo,
            rendering_context,
            webview: RefCell::new(None),
            cursor: Cell::new(DevicePoint::new(0.0, 0.0)),
            modifiers: Cell::new(Modifiers::empty()),
            last_title: RefCell::new(String::from("Tessera Stage 1 Servo Spike")),
        });

        let webview = WebViewBuilder::new(&state.servo, state.rendering_context.clone())
            .url(page_url.clone())
            .hidpi_scale_factor(Scale::new(state.window.scale_factor() as f32))
            .delegate(state.clone())
            .build();
        *state.webview.borrow_mut() = Some(webview);

        eprintln!(
            "stage1: pid={} page={} initial_size={}x{}",
            std::process::id(),
            page_url,
            INITIAL_SIZE.width,
            INITIAL_SIZE.height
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
        match self.start(event_loop, &waker, &page_url) {
            Ok(state) => *self = Self::Running(state),
            Err(error) => {
                eprintln!("stage1: startup failed: {error}");
                event_loop.exit();
            }
        }
    }

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, _event: WakerEvent) {
        if let Self::Running(state) = self {
            state.servo.spin_event_loop();
            state.sync_title();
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
        state.servo.spin_event_loop();

        match event {
            WindowEvent::CloseRequested => {
                event_loop.exit();
                return;
            }
            WindowEvent::RedrawRequested => {
                state.paint();
            }
            WindowEvent::Resized(new_size) => {
                state.with_webview(|webview| webview.resize(new_size));
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                state.with_webview(|webview| {
                    webview.set_hidpi_scale_factor(Scale::new(scale_factor as f32));
                });
                state.window.request_redraw();
            }
            WindowEvent::Focused(focused) => {
                state.with_webview(|webview| webview.set_focused(focused));
            }
            WindowEvent::CursorMoved { position, .. } => {
                let point = DevicePoint::new(position.x as f32, position.y as f32);
                state.cursor.set(point);
                state.with_webview(|webview| {
                    webview.notify_input_event(InputEvent::MouseMove(MouseMoveEvent::new(
                        point.into(),
                    )));
                });
            }
            WindowEvent::CursorLeft { .. } => {
                state.with_webview(|webview| {
                    webview.notify_input_event(InputEvent::MouseLeftViewport(
                        MouseLeftViewportEvent::default(),
                    ));
                });
            }
            WindowEvent::MouseInput {
                state: button_state,
                button,
                ..
            } => {
                let action = match button_state {
                    ElementState::Pressed => MouseButtonAction::Down,
                    ElementState::Released => MouseButtonAction::Up,
                };
                let button = servo_mouse_button(button);
                let point = state.cursor.get();
                state.with_webview(|webview| {
                    webview.notify_input_event(InputEvent::MouseButton(MouseButtonEvent::new(
                        action,
                        button,
                        point.into(),
                    )));
                });
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let event = wheel_event(delta, state.cursor.get(), state.modifiers.get());
                state.with_webview(|webview| {
                    webview.notify_input_event(InputEvent::Wheel(event));
                });
            }
            WindowEvent::ModifiersChanged(modifiers) => {
                state.modifiers.set(modifiers_from_winit(modifiers.state()));
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let keyboard_event = servo_keyboard_event(&event, state.modifiers.get());
                state.with_webview(|webview| {
                    webview.notify_input_event(InputEvent::Keyboard(keyboard_event));
                });
            }
            WindowEvent::Ime(ime) => {
                let event = match ime {
                    Ime::Preedit(text, _) => Some(InputEvent::Ime(ImeEvent::Composition(
                        servo::CompositionEvent {
                            state: servo::CompositionState::Update,
                            data: text,
                        },
                    ))),
                    Ime::Commit(text) => Some(InputEvent::Ime(ImeEvent::Commit(text))),
                    Ime::Enabled | Ime::Disabled => None,
                };
                if let Some(event) = event {
                    state.with_webview(|webview| {
                        webview.notify_input_event(event);
                    });
                }
            }
            _ => {}
        }

        state.servo.spin_event_loop();
        state.sync_title();
    }
}

fn servo_mouse_button(button: MouseButton) -> ServoMouseButton {
    match button {
        MouseButton::Left => ServoMouseButton::Primary,
        MouseButton::Right => ServoMouseButton::Secondary,
        MouseButton::Middle => ServoMouseButton::Auxiliary,
        MouseButton::Back => ServoMouseButton::Back,
        MouseButton::Forward => ServoMouseButton::Forward,
        MouseButton::Other(value) => ServoMouseButton::Other(value),
    }
}

fn modifiers_from_winit(modifiers: ModifiersState) -> Modifiers {
    let mut servo_modifiers = Modifiers::empty();
    servo_modifiers.set(Modifiers::CONTROL, modifiers.control_key());
    servo_modifiers.set(Modifiers::SHIFT, modifiers.shift_key());
    servo_modifiers.set(Modifiers::ALT, modifiers.alt_key());
    servo_modifiers.set(Modifiers::META, modifiers.super_key());
    servo_modifiers
}

fn servo_key(key: &LogicalKey) -> Key {
    match key {
        LogicalKey::Character(text) => Key::Character(text.to_string()),
        LogicalKey::Named(named) => match named {
            WinitNamedKey::Space => Key::Character(String::from(" ")),
            WinitNamedKey::Backspace => Key::Named(NamedKey::Backspace),
            WinitNamedKey::Enter => Key::Named(NamedKey::Enter),
            WinitNamedKey::Tab => Key::Named(NamedKey::Tab),
            WinitNamedKey::Escape => Key::Named(NamedKey::Escape),
            WinitNamedKey::Delete => Key::Named(NamedKey::Delete),
            WinitNamedKey::ArrowLeft => Key::Named(NamedKey::ArrowLeft),
            WinitNamedKey::ArrowRight => Key::Named(NamedKey::ArrowRight),
            WinitNamedKey::ArrowUp => Key::Named(NamedKey::ArrowUp),
            WinitNamedKey::ArrowDown => Key::Named(NamedKey::ArrowDown),
            WinitNamedKey::Home => Key::Named(NamedKey::Home),
            WinitNamedKey::End => Key::Named(NamedKey::End),
            WinitNamedKey::PageUp => Key::Named(NamedKey::PageUp),
            WinitNamedKey::PageDown => Key::Named(NamedKey::PageDown),
            WinitNamedKey::Shift => Key::Named(NamedKey::Shift),
            WinitNamedKey::Control => Key::Named(NamedKey::Control),
            WinitNamedKey::Alt => Key::Named(NamedKey::Alt),
            WinitNamedKey::Meta | WinitNamedKey::Super => Key::Named(NamedKey::Meta),
            _ => Key::Named(NamedKey::Unidentified),
        },
        LogicalKey::Dead(_) | LogicalKey::Unidentified(_) => Key::Named(NamedKey::Unidentified),
    }
}

fn location_from_winit(location: KeyLocation) -> Location {
    match location {
        KeyLocation::Standard => Location::Standard,
        KeyLocation::Left => Location::Left,
        KeyLocation::Right => Location::Right,
        KeyLocation::Numpad => Location::Numpad,
    }
}

fn code_from_winit(physical_key: PhysicalKey) -> Code {
    match physical_key {
        PhysicalKey::Code(key_code) => code_from_key_code(key_code),
        PhysicalKey::Unidentified(_) => Code::Unidentified,
    }
}

fn code_from_key_code(key_code: KeyCode) -> Code {
    // winit and keyboard-types share UI Events code names for the keys used here.
    format!("{key_code:?}")
        .parse::<Code>()
        .unwrap_or(Code::Unidentified)
}

fn servo_keyboard_event(event: &KeyEvent, modifiers: Modifiers) -> KeyboardEvent {
    KeyboardEvent::new_without_event(
        match event.state {
            ElementState::Pressed => KeyState::Down,
            ElementState::Released => KeyState::Up,
        },
        servo_key(&event.logical_key),
        code_from_winit(event.physical_key),
        location_from_winit(event.location),
        modifiers,
        event.repeat,
        false,
    )
}

fn wheel_event(delta: MouseScrollDelta, point: DevicePoint, modifiers: Modifiers) -> WheelEvent {
    let (x, y, mode) = match delta {
        MouseScrollDelta::LineDelta(dx, dy) => (
            (dx * LINE_HEIGHT) as f64,
            (dy * LINE_HEIGHT) as f64,
            WheelMode::DeltaPixel,
        ),
        MouseScrollDelta::PixelDelta(position) => (position.x, position.y, WheelMode::DeltaPixel),
    };
    WheelEvent::new(WheelDelta { x, y, z: 0.0, mode }, point.into(), modifiers)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mouse_buttons_map_to_servo_buttons() {
        assert_eq!(
            servo_mouse_button(MouseButton::Left),
            ServoMouseButton::Primary
        );
        assert_eq!(
            servo_mouse_button(MouseButton::Right),
            ServoMouseButton::Secondary
        );
        assert_eq!(
            servo_mouse_button(MouseButton::Middle),
            ServoMouseButton::Auxiliary
        );
        assert_eq!(
            servo_mouse_button(MouseButton::Back),
            ServoMouseButton::Back
        );
        assert_eq!(
            servo_mouse_button(MouseButton::Forward),
            ServoMouseButton::Forward
        );
        assert_eq!(
            servo_mouse_button(MouseButton::Other(9)),
            ServoMouseButton::Other(9)
        );
    }

    #[test]
    fn modifiers_map_to_servo_modifiers() {
        let state = ModifiersState::CONTROL
            | ModifiersState::SHIFT
            | ModifiersState::ALT
            | ModifiersState::SUPER;
        let mapped = modifiers_from_winit(state);
        assert!(mapped.contains(Modifiers::CONTROL));
        assert!(mapped.contains(Modifiers::SHIFT));
        assert!(mapped.contains(Modifiers::ALT));
        assert!(mapped.contains(Modifiers::META));
        assert!(modifiers_from_winit(ModifiersState::empty()).is_empty());
    }

    #[test]
    fn keys_and_codes_map_from_winit() {
        assert_eq!(
            servo_key(&LogicalKey::Character("t".into())),
            Key::Character("t".into())
        );
        assert_eq!(
            servo_key(&LogicalKey::Named(WinitNamedKey::Space)),
            Key::Character(" ".into())
        );
        assert_eq!(
            servo_key(&LogicalKey::Named(WinitNamedKey::Enter)),
            Key::Named(NamedKey::Enter)
        );
        assert_eq!(code_from_key_code(KeyCode::KeyT), Code::KeyT);
        assert_eq!(code_from_key_code(KeyCode::Space), Code::Space);
    }

    #[test]
    fn wheel_line_delta_converts_to_pixels() {
        let event = wheel_event(
            MouseScrollDelta::LineDelta(1.0, -2.0),
            DevicePoint::new(10.0, 20.0),
            Modifiers::empty(),
        );
        assert_eq!(event.delta.x, 76.0);
        assert_eq!(event.delta.y, -152.0);
        assert!(matches!(event.delta.mode, WheelMode::DeltaPixel));
    }

    #[test]
    fn wheel_pixel_delta_is_forwarded_unchanged() {
        let event = wheel_event(
            MouseScrollDelta::PixelDelta(winit::dpi::PhysicalPosition::new(12.5, -40.0)),
            DevicePoint::new(10.0, 20.0),
            Modifiers::empty(),
        );
        assert_eq!(event.delta.x, 12.5);
        assert_eq!(event.delta.y, -40.0);
        assert!(matches!(event.delta.mode, WheelMode::DeltaPixel));
    }
}
