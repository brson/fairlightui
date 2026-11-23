//! The DOM's input, in the toolkit's terms.
//!
//! Plain numbers in and out, so it is tested off the web.

use fairlightui_core::interact::{Button, Modifiers};

/// The button a DOM `MouseEvent.button` names, of those the toolkit has.
pub fn button(dom: i16) -> Option<Button> {
    match dom {
        0 => Some(Button::Left),
        1 => Some(Button::Middle),
        2 => Some(Button::Right),
        _ => None,
    }
}

/// A `WheelEvent`'s deltas in the toolkit's units: notches, positive away from
/// the user, as the native hosts report them.
///
/// The DOM's deltas are the other way up, and come in one of three modes. A
/// pixel delta is scaled by the same 50 as the native hosts', which is two
/// notches for the 100 pixels Chromium reports for one. A page is counted as
/// a line: the toolkit has no pages, and a whole one at once would sweep a
/// control's range.
pub fn wheel(dx: f64, dy: f64, mode: u32) -> (f32, f32) {
    const PIXEL: u32 = 0;
    let scale = match mode {
        PIXEL => 1.0 / 50.0,
        _ => 1.0,
    };
    ((-dx * scale) as f32, (-dy * scale) as f32)
}

/// The modifiers held, from a `MouseEvent`'s flags.
///
/// Command on a Mac is Control, which is what the native hosts make of it.
pub fn modifiers(shift: bool, ctrl: bool, alt: bool, meta: bool) -> Modifiers {
    Modifiers { shift, ctrl: ctrl || meta, alt }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wheel_is_turned_the_right_way_up() {
        // One notch towards the user, as Chromium and Firefox report it.
        assert_eq!(wheel(0.0, 100.0, 0), (-0.0, -2.0));
        assert_eq!(wheel(0.0, 3.0, 1), (-0.0, -3.0));
        // And away, sideways.
        assert_eq!(wheel(-50.0, 0.0, 0), (1.0, -0.0));
        assert_eq!(wheel(0.0, -1.0, 2), (-0.0, 1.0));
    }

    #[test]
    fn only_the_three_buttons() {
        assert_eq!(button(0), Some(Button::Left));
        assert_eq!(button(2), Some(Button::Right));
        assert_eq!(button(3), None);
    }

    #[test]
    fn command_is_control() {
        assert!(modifiers(false, false, false, true).ctrl);
        assert!(!modifiers(true, false, true, false).ctrl);
    }
}
