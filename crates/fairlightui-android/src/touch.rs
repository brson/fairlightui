//! Fingers, in the toolkit's terms.
//!
//! Plain values in and out, so it is tested off Android.

use fairlightui_core::interact::{Button, EventKind};

/// Where a finger is in its gesture, as the window system reports it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Started,
    Moved,
    Ended,
    Cancelled,
}

const LAND: &[EventKind] = &[EventKind::PointerMove, EventKind::PointerDown(Button::Left)];
const MOVE: &[EventKind] = &[EventKind::PointerMove];
const LIFT: &[EventKind] = &[EventKind::PointerUp(Button::Left), EventKind::PointerLeave];
const CANCEL: &[EventKind] = &[EventKind::PointerLeave];

/// What a finger at `phase` does to its pointer, in order.
///
/// Every finger is a pointer of its own, numbered as the window system
/// numbers it, so two fingers drag two controls. A finger arriving is its
/// pointer moving there and pressing, so what it lands on is hovered as it
/// is pressed, as under a mouse. A finger lifting is a release and then the
/// pointer leaving: nothing is under a finger that is not there, and without
/// the leave the last control touched would stay hovered. A cancelled one
/// leaves without a release, which abandons what it was doing.
pub fn events(phase: Phase) -> &'static [EventKind] {
    match phase {
        Phase::Started => LAND,
        Phase::Moved => MOVE,
        Phase::Ended => LIFT,
        Phase::Cancelled => CANCEL,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tap_presses_releases_and_leaves() {
        assert_eq!(events(Phase::Started), LAND);
        assert_eq!(events(Phase::Ended), LIFT);
    }

    #[test]
    fn a_cancelled_gesture_leaves_without_a_release() {
        assert_eq!(events(Phase::Cancelled), CANCEL);
    }
}
