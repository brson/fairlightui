//! What winit reports, in the toolkit's terms, and the viewer's shortcuts.

use fairlightui_core::interact::{Button, KeyName, Modifiers, PIXELS_PER_NOTCH};
use fairlightui_core::semantics::Cursor;
use winit::event::{MouseButton, MouseScrollDelta};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::window::CursorIcon;

use crate::inspector::Command;

/// What a key does in the viewer while no text field has the keyboard.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Shortcut {
    Exit,
    /// Something for the sidebar's state, which only a viewer with a
    /// sidebar answers.
    Inspector(Command),
    /// Open the browser, or fold it away.
    Browser,
    /// Between the lit picture and the elevation field it is lit from, with
    /// or without a sidebar.
    HeightView,
}

/// The shortcut `key` is, if any.
///
/// Letters are the same either case.
pub fn shortcut(key: &Key) -> Option<Shortcut> {
    let c = match key {
        Key::Named(NamedKey::Escape) => return Some(Shortcut::Exit),
        Key::Named(NamedKey::Tab) => return Some(Shortcut::Inspector(Command::NextTab)),
        Key::Character(c) => c.to_ascii_lowercase(),
        _ => return None,
    };
    let command = match c.as_str() {
        "h" => return Some(Shortcut::HeightView),
        "b" => return Some(Shortcut::Browser),
        "-" | "_" => Command::Zoom(false),
        "=" | "+" => Command::Zoom(true),
        "0" => Command::ZoomFit,
        "1" => Command::ZoomOne,
        "n" => Command::Pixels,
        "p" => Command::PrintRig,
        "t" => Command::NextScheme,
        // Hiding the sidebar gives the whole window to the scene, which is
        // what a screenshot of the design wants.
        "s" => Command::Hide,
        "f" => Command::NextMode,
        _ => return None,
    };
    Some(Shortcut::Inspector(command))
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
pub fn modifiers(m: ModifiersState) -> Modifiers {
    Modifiers { shift: m.shift_key(), ctrl: m.control_key(), alt: m.alt_key() }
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
    fn a_shortcut_letter_is_the_same_either_case() {
        for c in ["h", "b", "n", "p", "t", "s", "f"] {
            let upper = c.to_uppercase();
            assert!(shortcut(&char(c)).is_some(), "{c} is no shortcut");
            assert_eq!(shortcut(&char(c)), shortcut(&char(&upper)), "{c} and {upper} differ");
        }
    }

    #[test]
    fn zoom_keys_work_with_or_without_shift() {
        let zoom = |up| Some(Shortcut::Inspector(Command::Zoom(up)));
        assert_eq!(shortcut(&char("-")), zoom(false));
        assert_eq!(shortcut(&char("_")), zoom(false));
        assert_eq!(shortcut(&char("=")), zoom(true));
        assert_eq!(shortcut(&char("+")), zoom(true));
    }

    #[test]
    fn every_shortcut_the_help_lists_is_one() {
        // `usage.txt` lists the keys in a table, two to a line, and then B, F
        // and H on lines of their own.
        let usage = include_str!("../usage.txt");
        for key in ["0", "1", "S", "B", "F", "N", "P", "T", "H"] {
            let listed = usage.lines().any(|l| l.split_whitespace().any(|w| w == key));
            assert!(listed, "{key} is not in the help");
            assert!(shortcut(&char(key)).is_some(), "the help lists {key}, which does nothing");
        }
        assert_eq!(shortcut(&Key::Named(NamedKey::Tab)), Some(Shortcut::Inspector(Command::NextTab)));
        assert_eq!(shortcut(&Key::Named(NamedKey::Escape)), Some(Shortcut::Exit));
    }

    #[test]
    fn other_keys_are_not_shortcuts() {
        assert_eq!(shortcut(&char("q")), None);
        assert_eq!(shortcut(&Key::Named(NamedKey::Enter)), None);
    }

    #[test]
    fn a_typed_character_is_named_in_lower_case() {
        assert_eq!(key_name(&char("A")), Some(KeyName::Char('a')));
        assert_eq!(key_name(&Key::Named(NamedKey::Backspace)), Some(KeyName::Backspace));
        assert_eq!(key_name(&Key::Named(NamedKey::F1)), None);
    }

    #[test]
    fn a_pixel_scroll_is_counted_in_notches() {
        let d = MouseScrollDelta::PixelDelta(winit::dpi::PhysicalPosition::new(0.0, 2.0 * PIXELS_PER_NOTCH as f64));
        assert_eq!(notches(d), (0.0, 2.0));
        assert_eq!(notches(MouseScrollDelta::LineDelta(1.0, -1.0)), (1.0, -1.0));
    }
}
