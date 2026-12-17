//! Translation from winit window events to Servo input events.

use servo::{
    Code, CompositionEvent, CompositionState, Cursor, DevicePoint, ImeEvent, InputEvent, Key,
    KeyState, KeyboardEvent, Location, Modifiers, MouseButton as ServoMouseButton,
    MouseButtonAction, MouseButtonEvent, MouseLeftViewportEvent, MouseMoveEvent, NamedKey,
    WheelDelta, WheelEvent, WheelMode,
};
use winit::event::{ElementState, Ime, KeyEvent, MouseButton, MouseScrollDelta};
use winit::keyboard::{
    Key as WinitKey, KeyCode, KeyLocation, ModifiersState, NamedKey as WinitNamedKey, PhysicalKey,
};
use winit::window::CursorIcon;

/// Pixels moved by one line-based mouse-wheel notch.
pub const WHEEL_LINE_PIXELS: f32 = 76.0;

pub fn pointer_moved(point: DevicePoint) -> InputEvent {
    InputEvent::MouseMove(MouseMoveEvent::new(point.into()))
}

pub fn pointer_left() -> InputEvent {
    InputEvent::MouseLeftViewport(MouseLeftViewportEvent::default())
}

pub fn mouse_button(state: ElementState, button: MouseButton, point: DevicePoint) -> InputEvent {
    let action = match state {
        ElementState::Pressed => MouseButtonAction::Down,
        ElementState::Released => MouseButtonAction::Up,
    };
    InputEvent::MouseButton(MouseButtonEvent::new(
        action,
        servo_mouse_button(button),
        point.into(),
    ))
}

pub fn servo_mouse_button(button: MouseButton) -> ServoMouseButton {
    match button {
        MouseButton::Left => ServoMouseButton::Primary,
        MouseButton::Right => ServoMouseButton::Secondary,
        MouseButton::Middle => ServoMouseButton::Auxiliary,
        MouseButton::Back => ServoMouseButton::Back,
        MouseButton::Forward => ServoMouseButton::Forward,
        MouseButton::Other(value) => ServoMouseButton::Other(value),
    }
}

pub fn modifiers_from_winit(modifiers: ModifiersState) -> Modifiers {
    let mut servo_modifiers = Modifiers::empty();
    servo_modifiers.set(Modifiers::CONTROL, modifiers.control_key());
    servo_modifiers.set(Modifiers::SHIFT, modifiers.shift_key());
    servo_modifiers.set(Modifiers::ALT, modifiers.alt_key());
    servo_modifiers.set(Modifiers::META, modifiers.super_key());
    servo_modifiers
}

pub fn servo_key(key: &WinitKey) -> Key {
    match key {
        WinitKey::Character(text) => Key::Character(text.to_string()),
        WinitKey::Named(named) => match named {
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
        WinitKey::Dead(_) | WinitKey::Unidentified(_) => Key::Named(NamedKey::Unidentified),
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
    // winit and keyboard-types use the same UI Events code names.
    format!("{key_code:?}")
        .parse::<Code>()
        .unwrap_or(Code::Unidentified)
}

pub fn keyboard_event(event: &KeyEvent, modifiers: Modifiers) -> InputEvent {
    let state = match event.state {
        ElementState::Pressed => KeyState::Down,
        ElementState::Released => KeyState::Up,
    };
    InputEvent::Keyboard(KeyboardEvent::new_without_event(
        state,
        servo_key(&event.logical_key),
        code_from_winit(event.physical_key),
        location_from_winit(event.location),
        modifiers,
        event.repeat,
        false,
    ))
}

pub fn wheel_event(
    delta: MouseScrollDelta,
    point: DevicePoint,
    modifiers: Modifiers,
) -> InputEvent {
    let (x, y, mode) = match delta {
        MouseScrollDelta::LineDelta(dx, dy) => (
            f64::from(dx) * f64::from(WHEEL_LINE_PIXELS),
            f64::from(dy) * f64::from(WHEEL_LINE_PIXELS),
            WheelMode::DeltaPixel,
        ),
        MouseScrollDelta::PixelDelta(position) => (position.x, position.y, WheelMode::DeltaPixel),
    };
    InputEvent::Wheel(WheelEvent::new(
        WheelDelta { x, y, z: 0.0, mode },
        point.into(),
        modifiers,
    ))
}

/// Translate one winit IME event into Servo composition events.
///
/// Returns the events to forward and the new "composition active" flag.
pub fn composition(composing: bool, ime: &Ime) -> (Vec<InputEvent>, bool) {
    fn event(state: CompositionState, data: &str) -> InputEvent {
        InputEvent::Ime(ImeEvent::Composition(CompositionEvent {
            state,
            data: data.to_owned(),
        }))
    }

    match ime {
        Ime::Enabled => (Vec::new(), composing),
        Ime::Preedit(text, _) if text.is_empty() && !composing => (Vec::new(), false),
        Ime::Preedit(text, _) => {
            let mut events = Vec::new();
            if !composing {
                events.push(event(CompositionState::Start, ""));
            }
            events.push(event(CompositionState::Update, text));
            (events, true)
        }
        Ime::Commit(text) => {
            let mut events = Vec::new();
            if !composing {
                events.push(event(CompositionState::Start, ""));
            }
            events.push(event(CompositionState::End, text));
            (events, false)
        }
        Ime::Disabled if composing => (vec![InputEvent::Ime(ImeEvent::Dismissed)], false),
        Ime::Disabled => (Vec::new(), false),
    }
}

pub fn cursor_icon(cursor: Cursor) -> CursorIcon {
    match cursor {
        Cursor::None | Cursor::Default => CursorIcon::Default,
        Cursor::Pointer => CursorIcon::Pointer,
        Cursor::ContextMenu => CursorIcon::ContextMenu,
        Cursor::Help => CursorIcon::Help,
        Cursor::Progress => CursorIcon::Progress,
        Cursor::Wait => CursorIcon::Wait,
        Cursor::Cell => CursorIcon::Cell,
        Cursor::Crosshair => CursorIcon::Crosshair,
        Cursor::Text => CursorIcon::Text,
        Cursor::VerticalText => CursorIcon::VerticalText,
        Cursor::Alias => CursorIcon::Alias,
        Cursor::Copy => CursorIcon::Copy,
        Cursor::Move => CursorIcon::Move,
        Cursor::NoDrop => CursorIcon::NoDrop,
        Cursor::NotAllowed => CursorIcon::NotAllowed,
        Cursor::Grab => CursorIcon::Grab,
        Cursor::Grabbing => CursorIcon::Grabbing,
        Cursor::EResize => CursorIcon::EResize,
        Cursor::NResize => CursorIcon::NResize,
        Cursor::NeResize => CursorIcon::NeResize,
        Cursor::NwResize => CursorIcon::NwResize,
        Cursor::SResize => CursorIcon::SResize,
        Cursor::SeResize => CursorIcon::SeResize,
        Cursor::SwResize => CursorIcon::SwResize,
        Cursor::WResize => CursorIcon::WResize,
        Cursor::EwResize => CursorIcon::EwResize,
        Cursor::NsResize => CursorIcon::NsResize,
        Cursor::NeswResize => CursorIcon::NeswResize,
        Cursor::NwseResize => CursorIcon::NwseResize,
        Cursor::ColResize => CursorIcon::ColResize,
        Cursor::RowResize => CursorIcon::RowResize,
        Cursor::AllScroll => CursorIcon::AllScroll,
        Cursor::ZoomIn => CursorIcon::ZoomIn,
        Cursor::ZoomOut => CursorIcon::ZoomOut,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winit::keyboard::SmolStr;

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
            servo_key(&WinitKey::Character(SmolStr::new("t"))),
            Key::Character("t".into())
        );
        assert_eq!(
            servo_key(&WinitKey::Named(WinitNamedKey::Space)),
            Key::Character(" ".into())
        );
        assert_eq!(
            servo_key(&WinitKey::Named(WinitNamedKey::Enter)),
            Key::Named(NamedKey::Enter)
        );
        assert_eq!(code_from_key_code(KeyCode::KeyT), Code::KeyT);
        assert_eq!(code_from_key_code(KeyCode::Space), Code::Space);
    }

    #[test]
    fn wheel_line_delta_converts_to_76_pixels_per_line() {
        let event = wheel_event(
            MouseScrollDelta::LineDelta(1.0, -2.0),
            DevicePoint::new(10.0, 20.0),
            Modifiers::empty(),
        );
        let InputEvent::Wheel(wheel) = event else {
            panic!("expected wheel event");
        };
        assert_eq!(wheel.delta.x, 76.0);
        assert_eq!(wheel.delta.y, -152.0);
        assert!(matches!(wheel.delta.mode, WheelMode::DeltaPixel));
    }

    #[test]
    fn wheel_pixel_delta_is_forwarded_unchanged() {
        let event = wheel_event(
            MouseScrollDelta::PixelDelta(winit::dpi::PhysicalPosition::new(12.5, -40.0)),
            DevicePoint::new(10.0, 20.0),
            Modifiers::empty(),
        );
        let InputEvent::Wheel(wheel) = event else {
            panic!("expected wheel event");
        };
        assert_eq!(wheel.delta.x, 12.5);
        assert_eq!(wheel.delta.y, -40.0);
        assert!(matches!(wheel.delta.mode, WheelMode::DeltaPixel));
    }

    fn steps(events: &[InputEvent]) -> Vec<(Option<CompositionState>, String)> {
        events
            .iter()
            .map(|event| match event {
                InputEvent::Ime(ImeEvent::Composition(composition)) => {
                    (Some(composition.state), composition.data.clone())
                }
                InputEvent::Ime(ImeEvent::Dismissed) => (None, String::new()),
                other => panic!("not an IME event: {other:?}"),
            })
            .collect()
    }

    #[test]
    fn preedit_starts_then_updates_and_commit_ends_composition() {
        let (first, active) = composition(false, &Ime::Preedit("に".to_owned(), None));
        assert!(active);
        assert_eq!(
            steps(&first),
            [
                (Some(CompositionState::Start), String::new()),
                (Some(CompositionState::Update), "に".to_owned()),
            ]
        );

        let (second, active) = composition(active, &Ime::Preedit("にほ".to_owned(), None));
        assert!(active);
        assert_eq!(
            steps(&second),
            [(Some(CompositionState::Update), "にほ".to_owned())]
        );

        let (third, active) = composition(active, &Ime::Commit("日本".to_owned()));
        assert!(!active);
        assert_eq!(
            steps(&third),
            [(Some(CompositionState::End), "日本".to_owned())]
        );
    }

    #[test]
    fn commit_without_preedit_still_has_balanced_start_end() {
        let (events, active) = composition(false, &Ime::Commit("é".to_owned()));
        assert!(!active);
        assert_eq!(
            steps(&events),
            [
                (Some(CompositionState::Start), String::new()),
                (Some(CompositionState::End), "é".to_owned()),
            ]
        );
    }

    #[test]
    fn empty_preedit_before_composition_is_ignored_and_disabled_dismisses_active_only() {
        let (events, active) = composition(false, &Ime::Preedit(String::new(), None));
        assert!(events.is_empty());
        assert!(!active);

        assert!(composition(false, &Ime::Disabled).0.is_empty());

        let (dismissed, active) = composition(true, &Ime::Disabled);
        assert!(!active);
        assert_eq!(steps(&dismissed), [(None, String::new())]);
    }
}
