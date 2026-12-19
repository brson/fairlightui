//! The latest value of something the audio thread measures: a triple
//! buffer.
//!
//! Three slots, each held by one party at a time: the writer's back slot,
//! the reader's front slot, and the middle slot between them. The writer
//! fills its back slot and swaps it with the middle; the reader, when the
//! middle holds something it has not seen, swaps its front slot with the
//! middle. Neither waits for the other, whatever the other is doing, and
//! the reader always sees one whole value, never half of two.
//!
//! The middle's index and whether it is fresh are one byte, swapped
//! whole, so a swap both hands a slot over and says whether there is
//! anything in it.

use crate::bell::Bell;
use crate::sync::{Arc, AtomicBool, AtomicU8, Ordering, UnsafeCell};
use crate::{Feed, Message};

/// The bits of the middle byte that are the slot's index.
const INDEX: u8 = 0b011;

/// Set in the middle byte when the slot it names was written after the
/// reader last took one.
const FRESH: u8 = 0b100;

struct Shared<T> {
    slots: [UnsafeCell<T>; 3],
    middle: AtomicU8,
    /// Set as each end is dropped, with release, so an end that reads it
    /// with acquire has seen everything the other did. The `Arc`'s count
    /// would say the same but promise less: it is read relaxed.
    tap_gone: AtomicBool,
    view_gone: AtomicBool,
}

// SAFETY: a slot is accessed only by whoever holds its index, the writer
// its back and the reader its front, and an index changes hands only by a
// swap of `middle`, whose release and acquire order the accesses either
// side of it. `T: Send` because a value written on one thread is read on
// another.
unsafe impl<T: Send> Sync for Shared<T> {}

/// A value the audio thread publishes and the app reads the latest of.
///
/// `initial` is what the reader sees until the first publish, so it is
/// the value meaning that nothing has been measured yet.
///
/// `T: Copy`, so writing over a slot drops nothing: a drop on the audio
/// thread could free memory, which may block.
pub fn snapshot<T: Copy + Send + 'static>(initial: T) -> (Tap<T>, View<T>) {
    let shared = Arc::new(Shared {
        slots: [UnsafeCell::new(initial), UnsafeCell::new(initial), UnsafeCell::new(initial)],
        middle: AtomicU8::new(1),
        tap_gone: AtomicBool::new(false),
        view_gone: AtomicBool::new(false),
    });
    (
        Tap { shared: shared.clone(), back: 0, last: None, bell: None },
        View { shared, front: 2 },
    )
}

/// The writing end of a [`snapshot`], for the audio thread.
///
/// Every method is wait-free, allocates nothing and makes no system call,
/// except as the [`Bell`] it rings does. Drop it off the audio thread: the
/// last end dropped frees the slots.
pub struct Tap<T> {
    shared: Arc<Shared<T>>,
    back: u8,
    /// What was last published, for [`publish_changed`](Self::publish_changed).
    last: Option<T>,
    bell: Option<Bell>,
}

impl<T: Copy> Tap<T> {
    /// Ring `bell` after each publish; see [`Bell`].
    pub fn with_bell(mut self, bell: Bell) -> Tap<T> {
        self.bell = Some(bell);
        self
    }

    /// Make `value` the latest, replacing one the reader has not taken.
    pub fn publish(&mut self, value: T) {
        let back = &self.shared.slots[usize::from(self.back)];
        // SAFETY: the back slot is the writer's alone until the swap below
        // hands it over.
        back.with_mut(|p| unsafe { p.write(value) });
        // Release, so the reader that takes this slot sees it written;
        // acquire, so the write into the slot handed back comes after the
        // reader's last read of it.
        let was = self.shared.middle.swap(self.back | FRESH, Ordering::AcqRel);
        self.back = was & INDEX;
        self.last = Some(value);
        if let Some(bell) = &self.bell {
            bell.ring();
        }
    }

    /// Publish `value` if it differs from what was last published, and say
    /// whether it did, so a reader polling for something new is not woken
    /// by a meter standing still.
    ///
    /// Equality is `T`'s: a reading that is NaN differs from itself, and is
    /// published every time unless `T` compares its bits.
    pub fn publish_changed(&mut self, value: T) -> bool
    where
        T: PartialEq,
    {
        if self.last.as_ref() == Some(&value) {
            return false;
        }
        self.publish(value);
        true
    }

    /// Whether the reader is gone, which is when a thread that only
    /// publishes should stop.
    pub fn abandoned(&self) -> bool {
        self.shared.view_gone.load(Ordering::Acquire)
    }
}

impl<T> Drop for Tap<T> {
    fn drop(&mut self) {
        self.shared.tap_gone.store(true, Ordering::Release);
    }
}

/// The reading end of a [`snapshot`], for the app.
pub struct View<T> {
    shared: Arc<Shared<T>>,
    front: u8,
}

impl<T: Copy> View<T> {
    /// The latest value, if one was published since this last took one.
    pub fn latest(&mut self) -> Option<T> {
        // Relaxed: this only says whether to swap, and the swap acquires.
        // Only the writer can change the middle between the two, and it
        // only ever makes it fresh.
        if self.shared.middle.load(Ordering::Relaxed) & FRESH == 0 {
            return None;
        }
        let was = self.shared.middle.swap(self.front, Ordering::AcqRel);
        debug_assert!(was & FRESH != 0, "only the reader takes freshness away");
        self.front = was & INDEX;
        Some(self.get())
    }

    /// The value last taken, or the initial one.
    pub fn get(&self) -> T {
        let front = &self.shared.slots[usize::from(self.front)];
        // SAFETY: the front slot is the reader's alone, and `&self` rules
        // out `latest` handing it over meanwhile.
        front.with(|p| unsafe { *p })
    }

    /// Whether a value was published since this last took one.
    ///
    /// Relaxed, so a publish an instant ago may be missed: for deciding
    /// whether to look now or at the next poll.
    pub fn fresh(&self) -> bool {
        self.shared.middle.load(Ordering::Relaxed) & FRESH != 0
    }

    /// Whether the writer is gone, and nothing new will come: once it is,
    /// [`latest`](Self::latest) is certain to take what it published last,
    /// if it has not been taken.
    pub fn abandoned(&self) -> bool {
        self.shared.tap_gone.load(Ordering::Acquire)
    }
}

impl<T> Drop for View<T> {
    fn drop(&mut self) {
        self.shared.view_gone.store(true, Ordering::Release);
    }
}

/// Delivers the latest value as a `T`, if there is a new one.
impl<T: Copy + Send + 'static> Feed for View<T> {
    fn fresh(&self) -> bool {
        View::fresh(self)
    }

    fn take(&mut self, deliver: &mut dyn FnMut(Message)) {
        if let Some(value) = self.latest() {
            deliver(Box::new(value));
        }
    }
}

#[cfg(all(test, not(loom)))]
mod tests {
    use super::*;

    #[test]
    fn the_reader_sees_the_initial_value_until_the_first_publish() {
        let (_tap, mut view) = snapshot(f32::NAN);
        assert!(view.get().is_nan());
        assert!(!view.fresh());
        assert_eq!(view.latest(), None);
    }

    #[test]
    fn the_reader_sees_only_the_latest() {
        let (mut tap, mut view) = snapshot(0);
        tap.publish(1);
        tap.publish(2);
        tap.publish(3);
        assert!(view.fresh());
        assert_eq!(view.latest(), Some(3));
        assert!(!view.fresh());
        assert_eq!(view.latest(), None);
        assert_eq!(view.get(), 3, "what was taken is kept");
    }

    /// Every interleaving of a handful of publishes and takes, run
    /// sequentially, keeps the three slots distinct and the newest value
    /// the one read.
    #[test]
    fn publishes_and_takes_in_any_order_read_the_newest() {
        for pattern in 0u32..1 << 12 {
            let (mut tap, mut view) = snapshot(0u32);
            let mut published = 0;
            let mut seen = 0;
            for step in 0..12 {
                if pattern & (1 << step) != 0 {
                    published += 1;
                    tap.publish(published);
                } else if let Some(v) = view.latest() {
                    assert!(v > seen, "went back from {seen} to {v}");
                    assert_eq!(v, published, "not the newest");
                    seen = v;
                }
                let mut held = [tap.back, view.front, tap.shared.middle.load(Ordering::Relaxed) & INDEX];
                held.sort();
                assert_eq!(held, [0, 1, 2], "two parties hold one slot");
            }
        }
    }

    #[test]
    fn an_unchanged_value_is_not_published_again() {
        let (mut tap, mut view) = snapshot(0);
        assert!(tap.publish_changed(1));
        assert_eq!(view.latest(), Some(1));
        assert!(!tap.publish_changed(1));
        assert!(!view.fresh());
        assert!(tap.publish_changed(2));
        assert_eq!(view.latest(), Some(2));
    }

    #[test]
    fn each_end_knows_when_the_other_is_gone() {
        let (tap, view) = snapshot(0);
        assert!(!tap.abandoned());
        drop(view);
        assert!(tap.abandoned());
        let (tap, view) = snapshot(0);
        drop(tap);
        assert!(view.abandoned());
    }

    #[test]
    fn as_a_feed_it_delivers_the_latest_once() {
        let (mut tap, mut view) = snapshot(0u8);
        tap.publish(7);
        let mut got = Vec::new();
        Feed::take(&mut view, &mut |m| got.push(*m.downcast::<u8>().unwrap()));
        Feed::take(&mut view, &mut |m| got.push(*m.downcast::<u8>().unwrap()));
        assert_eq!(got, [7]);
    }
}
