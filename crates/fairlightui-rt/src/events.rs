//! Things that happen, each of which matters, sent one way between two
//! threads: a fixed ring.
//!
//! Either way round. From the audio thread, a clip or a fault, which the
//! app may miss if it is not looking: a full ring drops what is sent and
//! counts it, rather than wait. To the audio thread, a command, which it
//! takes at the top of a block; there the sender is the app, which can
//! wait, and keeps what a full ring would not take to send again.
//!
//! What the reader must not miss is not an event but state, for a
//! [`snapshot`](crate::snapshot): no one reads a ring while the editor is
//! closed, and it fills.

use crate::bell::Bell;
use crate::sync::{Arc, AtomicBool, AtomicU64, Ordering};
use crate::{Feed, Message};

/// A ring of `capacity` events of `T` from one thread to one other.
///
/// `T: Copy`, so neither end drops anything that could free memory.
pub fn events<T: Copy + Send + 'static>(capacity: usize) -> (Sender<T>, Inbox<T>) {
    let (tx, rx) = rtrb::RingBuffer::new(capacity);
    let ends = Arc::new(Ends { dropped: AtomicU64::new(0), sender_gone: AtomicBool::new(false), inbox_gone: AtomicBool::new(false) });
    (Sender { tx, ends: ends.clone(), bell: None }, Inbox { rx, ends })
}

/// What the two ends share beside the ring.
struct Ends {
    /// How many sends the ring had no room for, since the inbox last asked.
    dropped: AtomicU64,
    /// Set as each end is dropped, with release, so an end that reads it
    /// with acquire has seen everything the other sent. rtrb's own
    /// `is_abandoned` reads the `Arc`'s count relaxed, which promises less.
    sender_gone: AtomicBool,
    inbox_gone: AtomicBool,
}

/// The sending end of [`events`].
///
/// Wait-free, allocating nothing and making no system call, except as the
/// [`Bell`] it rings does. Drop it off the audio thread: the last end
/// dropped frees the ring.
pub struct Sender<T> {
    tx: rtrb::Producer<T>,
    ends: Arc<Ends>,
    bell: Option<Bell>,
}

impl<T> Sender<T> {
    /// Ring `bell` after each event sent; see [`Bell`].
    pub fn with_bell(mut self, bell: Bell) -> Sender<T> {
        self.bell = Some(bell);
        self
    }

    /// Send `event`, or drop it and count it if the ring is full, and say
    /// which.
    pub fn send(&mut self, event: T) -> bool {
        match self.try_send(event) {
            Ok(()) => true,
            Err(_) => {
                self.ends.dropped.fetch_add(1, Ordering::Relaxed);
                false
            }
        }
    }

    /// Send `event`, or hand it back if the ring is full, for a sender that
    /// will send it again rather than lose it.
    pub fn try_send(&mut self, event: T) -> Result<(), T> {
        let sent = self.tx.push(event).map_err(|rtrb::PushError::Full(event)| event);
        if sent.is_ok()
            && let Some(bell) = &self.bell
        {
            bell.ring();
        }
        sent
    }

    /// Whether the reader is gone.
    pub fn abandoned(&self) -> bool {
        self.ends.inbox_gone.load(Ordering::Acquire)
    }
}

impl<T> Drop for Sender<T> {
    fn drop(&mut self) {
        self.ends.sender_gone.store(true, Ordering::Release);
    }
}

/// The receiving end of [`events`].
///
/// As wait-free as the [`Sender`], so the audio thread may receive on one.
pub struct Inbox<T> {
    rx: rtrb::Consumer<T>,
    ends: Arc<Ends>,
}

impl<T> Inbox<T> {
    /// The oldest event not yet received.
    pub fn recv(&mut self) -> Option<T> {
        self.rx.pop().ok()
    }

    /// Receive every event waiting, oldest first.
    ///
    /// Only those there when it starts, so a sender faster than `f` cannot
    /// keep it going.
    pub fn drain(&mut self, mut f: impl FnMut(T)) {
        for _ in 0..self.rx.slots() {
            match self.rx.pop() {
                Ok(event) => f(event),
                Err(rtrb::PopError::Empty) => unreachable!("only this end takes from the ring"),
            }
        }
    }

    /// Whether no event is waiting.
    pub fn is_empty(&self) -> bool {
        self.rx.is_empty()
    }

    /// How many events the sender has dropped since this was last asked,
    /// because the ring was full.
    pub fn dropped(&mut self) -> u64 {
        self.ends.dropped.swap(0, Ordering::Relaxed)
    }

    /// Whether the sender is gone: once it is, what is waiting is all
    /// there will be.
    pub fn abandoned(&self) -> bool {
        self.ends.sender_gone.load(Ordering::Acquire)
    }
}

impl<T> Drop for Inbox<T> {
    fn drop(&mut self) {
        self.ends.inbox_gone.store(true, Ordering::Release);
    }
}

/// Delivers each event waiting as a `T`.
impl<T: Copy + Send + 'static> Feed for Inbox<T> {
    fn fresh(&self) -> bool {
        !self.is_empty()
    }

    fn take(&mut self, deliver: &mut dyn FnMut(Message)) {
        self.drain(|event| deliver(Box::new(event)));
    }

    fn dropped(&mut self) -> u64 {
        Inbox::dropped(self)
    }
}

#[cfg(all(test, not(loom)))]
mod tests {
    use super::*;

    #[test]
    fn events_arrive_in_order_and_a_full_ring_counts_what_it_drops() {
        let (mut tx, mut rx) = events::<u32>(3);
        for n in 0..5 {
            tx.send(n);
        }
        assert_eq!(rx.dropped(), 2);
        assert_eq!(rx.dropped(), 0, "counted once");
        let mut got = Vec::new();
        rx.drain(|n| got.push(n));
        assert_eq!(got, [0, 1, 2]);
        assert!(rx.is_empty());
    }

    #[test]
    fn a_sender_that_waits_gets_back_what_did_not_fit() {
        let (mut tx, mut rx) = events::<u32>(1);
        assert_eq!(tx.try_send(1), Ok(()));
        assert_eq!(tx.try_send(2), Err(2));
        assert_eq!(rx.dropped(), 0, "handed back, not dropped");
        assert_eq!(rx.recv(), Some(1));
        assert_eq!(tx.try_send(2), Ok(()));
        assert_eq!(rx.recv(), Some(2));
    }

    #[test]
    fn each_end_knows_when_the_other_is_gone() {
        let (tx, rx) = events::<u8>(1);
        drop(rx);
        assert!(tx.abandoned());
        let (tx, rx) = events::<u8>(1);
        drop(tx);
        assert!(rx.abandoned());
    }
}
