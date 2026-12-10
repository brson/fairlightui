//! Holding a frame until a scene answers what another asked of it.
//!
//! When one app asks another something -- an edit for the viewed app, a
//! selection for a mark, a click for whoever is taking them -- the asker's
//! scene and the answer should be drawn together, not a frame apart. The
//! host takes a [`Fence`] in what was sent to the app that answers, and
//! skips frames, still taking input, until every fence is reached or
//! [`PATIENCE`] runs out. The build thread wakes the host when a fence it
//! is waiting for is reached, so nothing waits on another thread.

use std::time::Duration;

use web_time::Instant;

use crate::{Fence, Front};

/// How long a frame is held for an answer: a frame at 60 Hz. An edit is a
/// write and a reparse, a few milliseconds unoptimised; a scene slower than
/// this is drawn as it was until it comes.
pub const PATIENCE: Duration = Duration::from_millis(16);

/// The fences a frame is held for, each keyed by which scene it is in what
/// was sent to, and until when.
pub struct Hold<K> {
    fences: Vec<(K, Fence)>,
    /// When the frame held now is drawn whatever is answered.
    until: Option<Instant>,
}

impl<K: Copy> Default for Hold<K> {
    fn default() -> Self {
        Hold { fences: Vec::new(), until: None }
    }
}

impl<K: Copy> Hold<K> {
    /// Hold the frame for `fence`, in what was sent to the scene `key` is.
    pub fn fence(&mut self, key: K, fence: Fence) {
        self.fences.push((key, fence));
    }

    /// Hold the frame for whatever another app asked of `front`, the scene
    /// `key` is, since last asked; see [`Front::asked`].
    pub fn asked(&mut self, key: K, front: &mut Front) {
        self.fences.extend(front.asked().map(|fence| (key, fence)));
    }

    /// Until when to hold the frame drawn at `now`, or `None` to draw it,
    /// with `reached` saying whether the scene a key is shows a fence.
    ///
    /// The time is fixed when a hold begins, so what is asked while it is
    /// held cannot keep putting the frame off. Drawn, everything held for is
    /// let go of.
    pub fn until(&mut self, now: Instant, reached: impl Fn(K, Fence) -> bool) -> Option<Instant> {
        self.fences.retain(|&(key, fence)| !reached(key, fence));
        let until = *self.until.get_or_insert(now + PATIENCE);
        if !self.fences.is_empty() && now < until {
            return Some(until);
        }
        self.fences.clear();
        self.until = None;
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fence reached when `reached` says so, by its own index.
    fn fences(hold: &mut Hold<usize>, n: usize) {
        for i in 0..n {
            // Fences are made by fronts; any will do for a key's place.
            hold.fences.push((i, crate::worker::fence_for_test(i as u64)));
        }
    }

    #[test]
    fn a_frame_is_held_until_its_fences_are_reached_or_patience_runs_out() {
        let mut hold = Hold::default();
        let now = Instant::now();
        assert_eq!(hold.until(now, |_, _| false), None, "nothing to hold for");

        fences(&mut hold, 2);
        let until = hold.until(now, |_, _| false).expect("held");
        assert_eq!(until, now + PATIENCE);
        // One answered: still held, and until the same time.
        assert_eq!(hold.until(now + Duration::from_millis(5), |i, _| i == 0), Some(until));
        // Both answered: drawn.
        assert_eq!(hold.until(now + Duration::from_millis(6), |_, _| true), None);

        // Never answered: drawn when patience runs out, and let go of.
        fences(&mut hold, 1);
        let later = now + Duration::from_millis(20);
        assert!(hold.until(later, |_, _| false).is_some());
        assert_eq!(hold.until(later + PATIENCE, |_, _| false), None);
        assert!(hold.fences.is_empty());
    }
}
