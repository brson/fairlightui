//! What winit reports, in the toolkit's terms, and the host's own keys.

use fairlightui_core::interact::{Button, KeyName, Modifiers, PIXELS_PER_NOTCH};
use fairlightui_core::semantics::Cursor;
use winit::event::{MouseButton, MouseScrollDelta};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::window::CursorIcon;


/// What a key does in the host while no text field has the keyboard, before
/// any chrome is asked.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Shortcut {
    Exit,
    /// Between the lit picture and the elevation field it is lit from.
    HeightView,
}

/// The shortcut `key` is, if any.
///
/// Letters are the same either case.
pub fn shortcut(key: &Key) -> Option<Shortcut> {
    match key {
        Key::Named(NamedKey::Escape) => Some(Shortcut::Exit),
        Key::Character(c) if c.eq_ignore_ascii_case("h") => Some(Shortcut::HeightView),
        _ => None,
    }
}

/// The key a text field is told was pressed, if it is one a field answers.
pub fn key_name(key: &Key) -> Option<KeyName> {
    Some(match key {
        Key::Named(NamedKey::Backspace) => KeyName::Backspace,
        Key::Named(NamedKey::Delete) => KeyName::Delete,
        Key::Named(NamedKey::ArrowLeft) => KeyName::Left,
        Key::Named(NamedKey::ArrowRight) => KeyName::Right,
        Key::Named(NamedKey::ArrowUp) => KeyName::Up,
        Key::Named(NamedKey::ArrowDown) => KeyName::Down,
        Key::Named(NamedKey::Home) => KeyName::Home,
        Key::Named(NamedKey::End) => KeyName::End,
        Key::Named(NamedKey::Enter) => KeyName::Enter,
        Key::Named(NamedKey::Escape) => KeyName::Escape,
        Key::Named(NamedKey::Tab) => KeyName::Tab,
        Key::Character(c) => KeyName::Char(c.chars().next()?.to_ascii_lowercase()),
        _ => return None,
    })
}

/// The toolkit's name for a mouse button, every other button the middle.
pub fn button(b: MouseButton) -> Button {
    match b {
        MouseButton::Left => Button::Left,
        MouseButton::Right => Button::Right,
        _ => Button::Middle,
    }
}

/// The toolkit's modifiers, from the window system's.
///
/// Command on a Mac, which winit calls super, is Control, as it is in the web
/// host: it is what copies, pastes and undoes there.
pub fn modifiers(m: ModifiersState) -> Modifiers {
    Modifiers { shift: m.shift_key(), ctrl: m.control_key() || m.super_key(), alt: m.alt_key() }
}

/// A wheel's movement in notches.
///
/// A pixel delta is far finer than a notch, so it is scaled down, or one
/// flick of a touchpad sweeps a control's whole range.
pub fn notches(delta: MouseScrollDelta) -> (f32, f32) {
    match delta {
        MouseScrollDelta::LineDelta(x, y) => (x, y),
        MouseScrollDelta::PixelDelta(p) => (p.x as f32 / PIXELS_PER_NOTCH, p.y as f32 / PIXELS_PER_NOTCH),
    }
}

/// The window system's shape for a control's cursor.
pub fn cursor_icon(c: Cursor) -> CursorIcon {
    match c {
        Cursor::Arrow => CursorIcon::Default,
        Cursor::Pointer => CursorIcon::Pointer,
        Cursor::Text => CursorIcon::Text,
        Cursor::ResizeX => CursorIcon::EwResize,
        Cursor::ResizeY => CursorIcon::NsResize,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn char(c: &str) -> Key {
        Key::Character(c.into())
    }

    #[test]
    fn the_hosts_own_keys_are_escape_and_h_either_case() {
        assert_eq!(shortcut(&Key::Named(NamedKey::Escape)), Some(Shortcut::Exit));
        assert_eq!(shortcut(&char("h")), Some(Shortcut::HeightView));
        assert_eq!(shortcut(&char("H")), Some(Shortcut::HeightView));
        // Everything else is the chrome's to answer, or nobody's.
        assert_eq!(shortcut(&char("b")), None);
        assert_eq!(shortcut(&Key::Named(NamedKey::Tab)), None);
        assert_eq!(shortcut(&Key::Named(NamedKey::Enter)), None);
    }

    #[test]
    fn a_typed_character_is_named_in_lower_case() {
        assert_eq!(key_name(&char("A")), Some(KeyName::Char('a')));
        assert_eq!(key_name(&Key::Named(NamedKey::Backspace)), Some(KeyName::Backspace));
        assert_eq!(key_name(&Key::Named(NamedKey::F1)), None);
    }

    #[test]
    fn command_is_control() {
        assert!(modifiers(ModifiersState::SUPER).ctrl);
        assert!(modifiers(ModifiersState::CONTROL).ctrl);
        let m = modifiers(ModifiersState::SHIFT | ModifiersState::ALT);
        assert_eq!(m, Modifiers { shift: true, ctrl: false, alt: true });
    }

    #[test]
    fn a_pixel_scroll_is_counted_in_notches() {
        let d = MouseScrollDelta::PixelDelta(winit::dpi::PhysicalPosition::new(0.0, 2.0 * PIXELS_PER_NOTCH as f64));
        assert_eq!(notches(d), (0.0, 2.0));
        assert_eq!(notches(MouseScrollDelta::LineDelta(1.0, -1.0)), (1.0, -1.0));
    }
}
