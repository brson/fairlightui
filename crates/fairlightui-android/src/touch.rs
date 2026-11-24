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

/// The finger that drives the pointer.
///
/// The toolkit has one pointer, so the first finger down is it until it
/// lifts, and any other finger is ignored. A finger arriving is a pointer
/// moving there and pressing, so what it lands on is hovered as it is
/// pressed, as under a mouse. A finger lifting is a release and then the
/// pointer leaving: nothing is under a finger that is not there, and without
/// the leave the last control touched would stay hovered.
#[derive(Default, Debug)]
pub struct Touches {
    primary: Option<u64>,
}

const LAND: &[EventKind] = &[EventKind::PointerMove, EventKind::PointerDown(Button::Left)];
const MOVE: &[EventKind] = &[EventKind::PointerMove];
const LIFT: &[EventKind] = &[EventKind::PointerUp(Button::Left), EventKind::PointerLeave];
const CANCEL: &[EventKind] = &[EventKind::PointerLeave];

impl Touches {
    /// What finger `id`, at `phase`, does to the pointer, in order.
    pub fn touch(&mut self, phase: Phase, id: u64) -> &'static [EventKind] {
        match (phase, self.primary) {
            (Phase::Started, None) => {
                self.primary = Some(id);
                LAND
            }
            (Phase::Moved, Some(p)) if p == id => MOVE,
            (Phase::Ended, Some(p)) if p == id => {
                self.primary = None;
                LIFT
            }
            (Phase::Cancelled, Some(p)) if p == id => {
                self.primary = None;
                CANCEL
            }
            _ => &[],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tap_presses_releases_and_leaves() {
        let mut t = Touches::default();
        assert_eq!(t.touch(Phase::Started, 7), LAND);
        assert_eq!(t.touch(Phase::Ended, 7), LIFT);
        assert_eq!(t.touch(Phase::Moved, 7), &[], "a lifted finger still moved the pointer");
    }

    #[test]
    fn a_second_finger_is_ignored_until_the_first_lifts() {
        let mut t = Touches::default();
        t.touch(Phase::Started, 1);
        assert_eq!(t.touch(Phase::Started, 2), &[]);
        assert_eq!(t.touch(Phase::Moved, 2), &[]);
        assert_eq!(t.touch(Phase::Moved, 1), MOVE);
        assert_eq!(t.touch(Phase::Ended, 2), &[]);
        assert_eq!(t.touch(Phase::Ended, 1), LIFT);
        assert_eq!(t.touch(Phase::Started, 2), LAND, "the next finger down is not the pointer");
    }

    #[test]
    fn a_cancelled_gesture_leaves_without_a_release() {
        let mut t = Touches::default();
        t.touch(Phase::Started, 3);
        assert_eq!(t.touch(Phase::Cancelled, 3), CANCEL);
        assert_eq!(t.touch(Phase::Started, 4), LAND);
    }
}
