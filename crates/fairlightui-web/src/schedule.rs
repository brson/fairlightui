//! Which frame to ask the browser for.
//!
//! Plain values in and out, so it is tested off the web.

/// What to do about a frame wanted at some time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    /// Nothing: a frame already asked for comes by then.
    Nothing,
    /// An animation frame, replacing any timer.
    Frame,
    /// A timer for that time, replacing any other.
    Timer,
}

/// What a host keeping one request outstanding does about a frame wanted at
/// `at`, as of `now`, with an animation frame already asked for or not, and
/// a timer set for `timer` or not.
///
/// An animation frame is the soonest there is, so while one is coming
/// nothing else is asked for: the frame asks the app again when it is drawn,
/// and the app's editor keeps the earliest frame it asked for until one is
/// built. A timer is kept unless the frame wanted is sooner.
pub fn ask<T: PartialOrd>(at: T, now: T, frame: bool, timer: Option<T>) -> Ask {
    if frame {
        return Ask::Nothing;
    }
    if at <= now {
        return Ask::Frame;
    }
    match timer {
        Some(due) if due <= at => Ask::Nothing,
        _ => Ask::Timer,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_coming_answers_everything() {
        assert_eq!(ask(0, 0, true, None), Ask::Nothing);
        assert_eq!(ask(500, 0, true, Some(900)), Ask::Nothing);
    }

    #[test]
    fn a_frame_wanted_now_is_an_animation_frame_whatever_timer_is_set() {
        assert_eq!(ask(0, 0, false, None), Ask::Frame);
        assert_eq!(ask(0, 10, false, Some(500)), Ask::Frame);
    }

    #[test]
    fn a_sooner_frame_replaces_the_timer_and_a_later_one_does_not() {
        assert_eq!(ask(100, 0, false, None), Ask::Timer);
        assert_eq!(ask(100, 0, false, Some(500)), Ask::Timer);
        assert_eq!(ask(900, 0, false, Some(500)), Ask::Nothing);
        assert_eq!(ask(500, 0, false, Some(500)), Ask::Nothing);
    }
}
