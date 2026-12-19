//! Waking a thread that may block, from one that may not, at most once for
//! however much it has to look at.
//!
//! The audio thread cannot wake anyone itself: every way to is a system
//! call. A plugin host can, and offers to -- CLAP's `request_callback` asks
//! for `on_main_thread` soon after -- so a [`Bell`] wraps whatever does the
//! waking, and calls it only when nothing has asked already. A
//! [`Courier`] is the thread woken: it answers the bell, then takes what
//! the feeds hold and passes it on, to an app's `Link` say.
//!
//! The order is what makes it safe. A ring is the data published, then the
//! bell swapped on; an answer is the bell swapped off, then the data
//! taken. Both swaps are of one flag, so one comes first. If the ring's
//! does, the answer's acquires it and the courier takes the data; if the
//! answer's does, the ring finds the bell off and rings again. Nothing
//! published is left with the bell off and no one coming.

use crate::sync::{Arc, AtomicBool, Ordering};
use crate::{Feed, Message};

struct Shared {
    rung: AtomicBool,
    wake: Box<dyn Fn() + Send + Sync>,
}

/// A wake, called from the audio thread at most once until answered.
///
/// Cloned, it is the same bell: one rung on any clone is heard on all.
#[derive(Clone)]
pub struct Bell(Arc<Shared>);

impl Bell {
    /// A bell that calls `wake` when rung while not already rung.
    ///
    /// `wake` runs on the audio thread, so it must be as safe there as
    /// everything else that does: CLAP's `request_callback` is meant to
    /// be, and a condition variable's notify is not.
    pub fn new(wake: impl Fn() + Send + Sync + 'static) -> Bell {
        Bell(Arc::new(Shared { rung: AtomicBool::new(false), wake: Box::new(wake) }))
    }

    /// Ask to be answered, after publishing what is to be taken.
    ///
    /// Wait-free, and calls the wake only if the bell was not already rung.
    pub fn ring(&self) {
        // Release, so whoever answers sees what was published before.
        if !self.0.rung.swap(true, Ordering::AcqRel) {
            (self.0.wake)();
        }
    }

    /// Turn the bell off, before taking what it was rung for, and say
    /// whether it had been rung.
    pub fn answer(&self) -> bool {
        // Acquire, so what was published before the ring is seen after.
        self.0.rung.swap(false, Ordering::AcqRel)
    }

    /// Whether the bell has been rung and not answered.
    pub fn rung(&self) -> bool {
        self.0.rung.load(Ordering::Acquire)
    }
}

/// The thread a [`Bell`] wakes: answers it, and takes what the feeds hold.
pub struct Courier {
    bell: Bell,
    feeds: Vec<Box<dyn Feed>>,
    dropped: u64,
}

impl Courier {
    /// A courier answering `bell`, with no feeds yet.
    pub fn new(bell: Bell) -> Courier {
        Courier { bell, feeds: Vec::new(), dropped: 0 }
    }

    /// Take from `feed` too, whose writer rings this courier's bell.
    pub fn carry(mut self, feed: impl Feed + 'static) -> Courier {
        self.feeds.push(Box::new(feed));
        self
    }

    /// Answer the bell, and pass everything the feeds hold to `send`, in
    /// the order of the feeds and each in the order written.
    pub fn deliver(&mut self, mut send: impl FnMut(Message)) {
        self.bell.answer();
        for feed in &mut self.feeds {
            feed.take(&mut send);
            self.dropped += feed.dropped();
        }
    }

    /// How many messages the feeds have dropped since this was last asked,
    /// because they were full.
    pub fn dropped(&mut self) -> u64 {
        std::mem::take(&mut self.dropped)
    }
}

#[cfg(all(test, not(loom)))]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    fn counted() -> (Bell, Arc<AtomicUsize>) {
        let wakes = Arc::new(AtomicUsize::new(0));
        let counting = wakes.clone();
        (Bell::new(move || _ = counting.fetch_add(1, Ordering::Relaxed)), wakes)
    }

    #[test]
    fn a_bell_wakes_once_until_answered() {
        let (bell, wakes) = counted();
        bell.ring();
        bell.ring();
        bell.ring();
        assert_eq!(wakes.load(Ordering::Relaxed), 1);
        assert!(bell.answer());
        assert!(!bell.answer(), "answered already");
        bell.ring();
        assert_eq!(wakes.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn a_courier_answers_and_takes_everything() {
        let (bell, wakes) = counted();
        let (tap, view) = crate::snapshot(0u32);
        let (tx, inbox) = crate::events::<u8>(2);
        let (mut tap, mut tx) = (tap.with_bell(bell.clone()), tx.with_bell(bell.clone()));
        let mut courier = Courier::new(bell.clone()).carry(view).carry(inbox);

        tap.publish(10);
        assert!(tx.send(1));
        assert!(tx.send(2));
        assert!(!tx.send(3), "full");
        assert_eq!(wakes.load(Ordering::Relaxed), 1);

        let mut got = Vec::new();
        courier.deliver(|m| {
            got.push(match m.downcast::<u32>() {
                Ok(v) => *v,
                Err(m) => u32::from(*m.downcast::<u8>().unwrap()),
            })
        });
        assert_eq!(got, [10, 1, 2]);
        assert_eq!(courier.dropped(), 1);
        assert_eq!(courier.dropped(), 0);
        assert!(!bell.rung());
    }
}
