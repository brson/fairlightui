//! Heap resources handed to the audio thread, and what they replace handed
//! back, so the audio thread never frees memory.
//!
//! An impulse response, a wavetable, a sample: something the app builds
//! and the audio thread swaps in between blocks. Dropping the one it
//! replaces there could block for as long as the allocator takes, so the
//! old one goes back on a second ring, to be dropped by the app.
//!
//! A swap takes one resource and returns one, and is refused while the
//! return ring is full, so the audio thread never has to choose between
//! dropping something and waiting. This is synth4's `resource_channel`,
//! with the reservation made by the swap itself rather than asked of its
//! caller.

/// A channel of resources to the audio thread, `pending` of which may be
/// sent and not yet swapped in.
pub fn resources<T: Send + 'static>(pending: usize) -> (Supplier<T>, Taker<T>) {
    let (tx, rx) = rtrb::RingBuffer::new(pending);
    // As many as can be pending, plus the one each holds in place: a
    // supplier that collects before every send never sees a swap refused.
    let (retired_tx, retired_rx) = rtrb::RingBuffer::new(pending + 1);
    (Supplier { tx, retired_rx }, Taker { rx, retired_tx })
}

/// The app's end of [`resources`].
pub struct Supplier<T> {
    tx: rtrb::Producer<T>,
    retired_rx: rtrb::Consumer<T>,
}

impl<T> Supplier<T> {
    /// Send `resource`, having dropped here what the audio thread has
    /// handed back, or hand it back if as many are pending as may be.
    pub fn send(&mut self, resource: T) -> Result<(), T> {
        self.collect();
        self.tx.push(resource).map_err(|rtrb::PushError::Full(resource)| resource)
    }

    /// Drop, here, every resource the audio thread has handed back.
    pub fn collect(&mut self) {
        while self.retired_rx.pop().is_ok() {}
    }

    /// How many handed back are waiting to be dropped.
    pub fn retired(&self) -> usize {
        self.retired_rx.slots()
    }
}

/// The audio thread's end of [`resources`].
///
/// Wait-free, allocating and freeing nothing. Drop it off the audio
/// thread, with whatever it holds.
pub struct Taker<T> {
    rx: rtrb::Consumer<T>,
    retired_tx: rtrb::Producer<T>,
}

impl<T> Taker<T> {
    /// Put the next resource pending into `slot`, and hand back what was
    /// there, saying whether it did.
    ///
    /// Not while nothing is pending, nor while the supplier has yet to
    /// collect what was handed back before; then the resource stays pending
    /// for a later block.
    pub fn swap_in(&mut self, slot: &mut T) -> bool {
        if self.retired_tx.slots() == 0 {
            return false;
        }
        let Ok(mut next) = self.rx.pop() else { return false };
        std::mem::swap(slot, &mut next);
        if self.retired_tx.push(next).is_err() {
            unreachable!("only this end fills the return ring, and it had room");
        }
        true
    }
}

#[cfg(all(test, not(loom)))]
mod tests {
    use super::*;

    #[test]
    fn a_swap_hands_back_what_it_replaces() {
        let (mut supply, mut take) = resources::<Vec<u8>>(1);
        let mut slot = vec![0];
        assert!(!take.swap_in(&mut slot), "nothing pending");
        supply.send(vec![1, 1]).unwrap();
        assert!(take.swap_in(&mut slot));
        assert_eq!(slot, [1, 1]);
        assert_eq!(supply.retired(), 1);
        supply.collect();
        assert_eq!(supply.retired(), 0);
    }

    #[test]
    fn a_swap_waits_for_the_supplier_to_collect() {
        let (mut supply, mut take) = resources::<Vec<u8>>(1);
        let mut slot = vec![0];
        // Sent without collecting, so the return ring fills.
        for n in 1..=2 {
            supply.tx.push(vec![n]).unwrap();
            assert!(take.swap_in(&mut slot));
        }
        supply.tx.push(vec![3]).unwrap();
        assert!(!take.swap_in(&mut slot), "nowhere to put what it would replace");
        assert_eq!(slot, [2]);
        supply.collect();
        assert!(take.swap_in(&mut slot));
        assert_eq!(slot, [3]);
    }

    #[test]
    fn a_full_channel_hands_the_resource_back() {
        let (mut supply, _take) = resources::<Vec<u8>>(1);
        supply.send(vec![1]).unwrap();
        assert_eq!(supply.send(vec![2]), Err(vec![2]));
    }
}
