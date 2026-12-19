//! Each channel between two real threads, as hard as they can go.
//!
//! Loom checks the snapshot and the bell exhaustively but small; these run
//! everything, rtrb's rings with them, at length, which is what Miri and
//! ThreadSanitizer want to watch: `just test-rt` runs them under both.
//! Miri is slow, so it runs fewer rounds.

#![cfg(not(loom))]

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use fairlightui_rt::{Bell, Courier, events, resources, snapshot};

const ROUNDS: u32 = if cfg!(miri) { 200 } else { 200_000 };

/// Long enough that a test waiting this long on a wake has lost it.
const LOST: Duration = Duration::from_secs(if cfg!(miri) { 600 } else { 10 });

/// A value whose words are written together, so a torn read shows.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Wide([u64; 8]);

impl Wide {
    fn of(n: u32) -> Wide {
        Wide(std::array::from_fn(|i| u64::from(n) * (i as u64 + 1)))
    }

    fn n(&self) -> u32 {
        assert!(self.0.iter().enumerate().all(|(i, w)| *w == self.0[0] * (i as u64 + 1)), "torn: {self:?}");
        self.0[0] as u32
    }
}

#[test]
fn a_snapshot_is_read_whole_and_in_order() {
    let (mut tap, mut view) = snapshot(Wide::of(0));
    let writer = thread::spawn(move || {
        for n in 1..=ROUNDS {
            tap.publish(Wide::of(n));
        }
    });
    let mut seen = 0;
    while seen < ROUNDS {
        if let Some(w) = view.latest() {
            let n = w.n();
            assert!(n > seen, "went back from {seen} to {n}");
            seen = n;
        } else if view.abandoned() {
            assert_eq!(view.latest().map(|w| w.n()), Some(ROUNDS), "the last publish was lost");
            break;
        }
    }
    writer.join().unwrap();
}

#[test]
fn events_arrive_all_and_in_order() {
    let (mut tx, mut rx) = events::<u32>(64);
    let writer = thread::spawn(move || {
        for n in 0..ROUNDS {
            let mut event = n;
            while let Err(back) = tx.try_send(event) {
                event = back;
                thread::yield_now();
            }
        }
    });
    let mut next = 0;
    while next < ROUNDS {
        rx.drain(|n| {
            assert_eq!(n, next);
            next += 1;
        });
    }
    writer.join().unwrap();
    assert_eq!(rx.dropped(), 0);
}

/// Every event is received or counted dropped, never both and never
/// neither.
#[test]
fn a_full_ring_accounts_for_every_event() {
    let (mut tx, mut rx) = events::<u32>(8);
    let writer = thread::spawn(move || {
        let mut sent = 0u64;
        for n in 0..ROUNDS {
            if tx.send(n) {
                sent += 1;
            }
        }
        sent
    });
    let mut received = 0u64;
    let mut last = None;
    loop {
        let done = rx.abandoned();
        rx.drain(|n| {
            assert!(last.is_none_or(|l| n > l), "out of order");
            last = Some(n);
            received += 1;
        });
        if done && rx.is_empty() {
            break;
        }
    }
    let sent = writer.join().unwrap();
    assert_eq!(received, sent);
    assert_eq!(received + rx.dropped(), u64::from(ROUNDS));
}

/// A courier that runs only when its bell's wake calls for it, as a
/// plugin's main thread runs only when the host calls back, sees the last
/// thing published: no wake is lost.
#[test]
fn a_courier_woken_by_its_bell_sees_the_last_publish() {
    let (wake, woken) = mpsc::channel::<()>();
    // A channel's send can allocate and wake a thread: a stand-in for a
    // host's `request_callback`, not something an audio thread may do.
    let wake = std::sync::Mutex::new(wake);
    let bell = Bell::new(move || wake.lock().unwrap().send(()).unwrap());
    let (tap, view) = snapshot(0u32);
    let (tx, inbox) = events::<u32>(16);
    let (mut tap, mut tx) = (tap.with_bell(bell.clone()), tx.with_bell(bell.clone()));
    let writer = thread::spawn(move || {
        for n in 1..=ROUNDS {
            tap.publish(n);
            tx.send(n);
        }
    });
    let mut courier = Courier::new(bell).carry(view).carry(inbox);
    let (mut published, mut event) = (0, 0);
    while published < ROUNDS {
        woken.recv_timeout(LOST).expect("the wake for the last publish was lost");
        courier.deliver(|m| match m.downcast::<u32>() {
            Ok(n) if *n > published => published = *n,
            Ok(n) => {
                assert!(*n > event, "events out of order");
                event = *n;
            }
            Err(_) => unreachable!("only numbers are sent"),
        });
    }
    writer.join().unwrap();
}

/// Resources go one way and come back the other, and every one the audio
/// thread replaces is freed on the supplier's thread.
#[test]
fn resources_are_freed_where_they_were_supplied() {
    static AUDIO: AtomicBool = AtomicBool::new(false);
    thread_local!(static ON_AUDIO: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });

    struct Table(#[allow(dead_code)] Vec<f32>, u32);
    impl Drop for Table {
        fn drop(&mut self) {
            if ON_AUDIO.with(|a| a.get()) {
                AUDIO.store(true, Ordering::Relaxed);
            }
        }
    }

    let rounds = ROUNDS / 10;
    let (mut supply, mut take) = resources::<Table>(2);
    let done = Arc::new(AtomicBool::new(false));
    let finished = done.clone();
    let audio = thread::spawn(move || {
        ON_AUDIO.with(|a| a.set(true));
        let mut slot = Table(Vec::new(), 0);
        while slot.1 < rounds {
            if take.swap_in(&mut slot) {
                assert!(slot.1 > 0);
            }
        }
        // Handed back off the audio thread, as a plugin drops its processor.
        ON_AUDIO.with(|a| a.set(false));
        finished.store(true, Ordering::Release);
        (take, slot)
    });
    let mut n = 1;
    while !done.load(Ordering::Acquire) {
        if n <= rounds {
            if supply.send(Table(vec![0.0; 64], n)).is_ok() {
                n += 1;
            }
        } else {
            supply.collect();
        }
    }
    let (take, slot) = audio.join().unwrap();
    assert_eq!(slot.1, rounds);
    drop((take, slot, supply));
    assert!(!AUDIO.load(Ordering::Relaxed), "a resource was freed on the audio thread");
}
