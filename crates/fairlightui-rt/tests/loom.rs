//! Every interleaving, and every reordering the memory model allows, of the
//! snapshot and the bell, by loom.
//!
//!     RUSTFLAGS="--cfg loom" cargo test -p fairlightui-rt --test loom --release
//!
//! `just test-rt` runs this. Loom fails a model on a data race on a slot,
//! which is two parties holding one slot at once, as well as on the
//! assertions here.

#![cfg(loom)]

use fairlightui_rt::{Bell, Courier, snapshot};
use loom::sync::Arc;
use loom::sync::atomic::{AtomicBool, Ordering};
use loom::thread;

/// A value whose halves are written together, so a read of one value
/// half-written over another shows.
type Pair = (u32, u32);

fn pair(n: u32) -> Pair {
    (n, n.wrapping_mul(7))
}

fn whole(p: Pair) -> bool {
    p.1 == p.0.wrapping_mul(7)
}

/// The reader sees whole values, newer each time, and the last published
/// once the writer is done.
#[test]
fn the_reader_sees_whole_values_in_order() {
    loom::model(|| {
        let (mut tap, mut view) = snapshot(pair(0));
        let writer = thread::spawn(move || {
            for n in 1..=3 {
                tap.publish(pair(n));
            }
        });
        let mut seen = 0;
        for _ in 0..3 {
            if let Some(p) = view.latest() {
                assert!(whole(p), "torn: {p:?}");
                assert!(p.0 > seen, "went back from {seen} to {}", p.0);
                seen = p.0;
            }
            assert!(whole(view.get()));
        }
        writer.join().unwrap();
        if seen != 3 {
            assert_eq!(view.latest(), Some(pair(3)), "the last publish was lost");
        }
        assert_eq!(view.get(), pair(3));
    });
}

/// `fresh`, which a host polls before taking, never says there is
/// something when there is not.
#[test]
fn fresh_promises_only_what_is_there() {
    loom::model(|| {
        let (mut tap, mut view) = snapshot(0u32);
        let writer = thread::spawn(move || {
            tap.publish(1);
            tap.publish(2);
        });
        let fresh = view.fresh();
        let took = view.latest();
        if fresh {
            assert!(took.is_some(), "fresh, but nothing to take");
        }
        writer.join().unwrap();
    });
}

/// A courier woken by a bell is never left with something published and
/// no wake coming.
///
/// The host is modelled by `pending`: a wake asks for a callback, and the
/// host's running the courier is that request taken. When the courier is
/// done, it has taken the last value, or a callback is still asked for.
fn courier_misses_nothing(publishes: u32, deliveries: usize) {
    loom::model(move || {
        let pending = Arc::new(AtomicBool::new(false));
        let asking = pending.clone();
        let bell = Bell::new(move || asking.store(true, Ordering::Relaxed));
        let (tap, view) = snapshot(0u32);
        let mut tap = tap.with_bell(bell.clone());
        let mut courier = Courier::new(bell.clone()).carry(view);

        let writer = thread::spawn(move || {
            for n in 1..=publishes {
                tap.publish(n);
            }
        });
        let mut last = 0;
        for _ in 0..deliveries {
            pending.store(false, Ordering::Relaxed);
            courier.deliver(|m| {
                let n = *m.downcast::<u32>().unwrap();
                assert!(n > last, "went back from {last} to {n}");
                last = n;
            });
        }
        writer.join().unwrap();

        if last != publishes {
            assert!(bell.rung(), "published {publishes}, took {last}, and the bell is off");
            assert!(pending.load(Ordering::Relaxed), "published {publishes}, took {last}, and no callback asked for");
        }
    });
}

#[test]
fn a_courier_misses_nothing_published_once() {
    courier_misses_nothing(1, 1);
}

#[test]
fn a_courier_misses_nothing_published_twice() {
    courier_misses_nothing(2, 2);
}

/// Once the reader sees the writer gone, it is certain to see what the
/// writer published last. Miri found this false when `abandoned` read the
/// `Arc`'s count, which is relaxed.
#[test]
fn an_abandoned_snapshot_still_holds_the_last_publish() {
    loom::model(|| {
        let (mut tap, mut view) = snapshot(0u32);
        let writer = thread::spawn(move || {
            tap.publish(1);
            tap.publish(2);
        });
        let mut seen = 0;
        loop {
            let gone = view.abandoned();
            if let Some(n) = view.latest() {
                seen = n;
            }
            if gone {
                break;
            }
            loom::thread::yield_now();
        }
        assert_eq!(seen.max(view.get()), 2, "the writer is gone and its last publish was not seen");
        writer.join().unwrap();
    });
}
