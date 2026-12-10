//! Which mouse buttons are down, so a drag outlives the pointer leaving.
//!
//! The window systems keep sending a window its pointer's moves and release
//! for as long as a button pressed in it is held, wherever the pointer goes:
//! Windows by capture, X11 and Wayland by an implicit grab, macOS by
//! delivering the drag to the view it began in. Most of them still say the
//! pointer left, though, and a scene told so abandons what it holds. A host
//! asks this before passing a leave on, and passes it on after the release
//! instead.

use fairlightui_core::interact::Button;

/// The mouse buttons down, and whether the pointer left while one was.
#[derive(Clone, Copy, Debug, Default)]
pub struct Held {
    down: u8,
    outside: bool,
}

impl Held {
    pub fn new() -> Self {
        Held::default()
    }

    /// Whether any button is down.
    pub fn any(&self) -> bool {
        self.down != 0
    }

    pub fn press(&mut self, button: Button) {
        self.down |= bit(button);
    }

    /// A button let go, and whether that freed the pointer outside the
    /// window: if so the leave held back is due, after the release.
    pub fn release(&mut self, button: Button) -> bool {
        self.down &= !bit(button);
        !self.any() && std::mem::take(&mut self.outside)
    }

    /// The pointer left the window, and whether to tell the scene now.
    ///
    /// Not while a button is down: the drag goes on outside, and the leave
    /// waits for the release.
    pub fn leave(&mut self) -> bool {
        if self.any() {
            self.outside = true;
            false
        } else {
            true
        }
    }

    pub fn enter(&mut self) {
        self.outside = false;
    }

    /// The window lost the keyboard, and whether a button was down.
    ///
    /// A drag cannot outlive that: whatever took the focus may have taken the
    /// pointer with it, and the release would never come. A host that is told
    /// a button was down cancels with a leave.
    pub fn blur(&mut self) -> bool {
        let was = self.any();
        *self = Held::default();
        was
    }
}

fn bit(button: Button) -> u8 {
    match button {
        Button::Left => 1,
        Button::Middle => 2,
        Button::Right => 4,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_leave_with_nothing_held_is_told_at_once() {
        let mut h = Held::new();
        assert!(h.leave());
        h.enter();
        h.press(Button::Left);
        assert!(!h.release(Button::Left), "released inside, so there is no leave due");
    }

    #[test]
    fn a_leave_during_a_drag_waits_for_the_release() {
        let mut h = Held::new();
        h.press(Button::Left);
        assert!(!h.leave());
        assert!(h.release(Button::Left), "let go outside, so the leave is due");
        assert!(!h.release(Button::Left), "and due once");
    }

    #[test]
    fn coming_back_before_the_release_owes_no_leave() {
        let mut h = Held::new();
        h.press(Button::Left);
        assert!(!h.leave());
        h.enter();
        assert!(!h.release(Button::Left));
    }

    #[test]
    fn the_leave_waits_for_the_last_button() {
        let mut h = Held::new();
        h.press(Button::Left);
        h.press(Button::Right);
        assert!(!h.leave());
        assert!(!h.release(Button::Right), "the left is still down");
        assert!(h.release(Button::Left));
    }

    #[test]
    fn losing_focus_forgets_what_was_held() {
        let mut h = Held::new();
        assert!(!h.blur());
        h.press(Button::Left);
        assert!(!h.leave());
        assert!(h.blur());
        assert!(!h.any());
        assert!(h.leave(), "nothing is held any more");
    }
}
