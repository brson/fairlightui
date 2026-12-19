//! The real-time ends allocate and free nothing.
//!
//! An allocator that counts what the thread marked as the audio thread
//! asks of it, around every call an audio thread makes: publishing,
//! sending into a full ring and an empty one, receiving commands, swapping
//! a resource in, and ringing a bell. A count above zero is an allocation
//! that could block a block.

#![cfg(not(loom))]
#![cfg(not(miri))]

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::atomic::{AtomicUsize, Ordering};

use fairlightui_rt::{Bell, events, resources, snapshot};

struct Counting;

thread_local!(static AUDIO: Cell<bool> = const { Cell::new(false) });

static ON_AUDIO: AtomicUsize = AtomicUsize::new(0);

fn count() {
    // `try_with`, since the allocator is asked during thread teardown too.
    if AUDIO.try_with(Cell::get).unwrap_or(false) {
        ON_AUDIO.fetch_add(1, Ordering::Relaxed);
    }
}

// SAFETY: every call is passed to the system allocator as it came.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count();
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        count();
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        count();
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// Run `f` as the audio thread, and say how often it allocated or freed.
fn on_audio(f: impl FnOnce()) -> usize {
    let before = ON_AUDIO.load(Ordering::Relaxed);
    AUDIO.with(|a| a.set(true));
    f();
    AUDIO.with(|a| a.set(false));
    ON_AUDIO.load(Ordering::Relaxed) - before
}

/// One test, since the count is the process's: tests on other threads
/// are not counted, but one test at a time keeps the reason plain.
#[test]
fn the_audio_thread_allocates_nothing() {
    // Made off the audio thread, as a plugin makes them on activation.
    let woken = std::sync::Arc::new(AtomicUsize::new(0));
    let waking = woken.clone();
    let bell = Bell::new(move || _ = waking.fetch_add(1, Ordering::Relaxed));
    let (tap, mut view) = snapshot([0.0f32; 16]);
    let mut tap = tap.with_bell(bell.clone());
    let (clips, mut clip_inbox) = events::<u32>(4);
    let mut clips = clips.with_bell(bell.clone());
    let (mut commands, mut command_inbox) = events::<(u8, f32)>(4);
    let (mut supply, mut take) = resources::<Vec<f32>>(1);
    let mut table = vec![0.0f32; 4];
    commands.send((1, 0.5));
    supply.send(vec![1.0; 1024]).unwrap();

    let allocations = on_audio(|| {
        for block in 0..64u32 {
            while let Some(command) = command_inbox.recv() {
                std::hint::black_box(command);
            }
            command_inbox.drain(|c| _ = std::hint::black_box(c));
            take.swap_in(&mut table);
            tap.publish([block as f32; 16]);
            tap.publish_changed([block as f32; 16]);
            // Past the ring's capacity, so a full ring is counted too.
            clips.send(block);
            let _ = clips.try_send(block);
            bell.ring();
            std::hint::black_box((tap.abandoned(), clips.abandoned(), command_inbox.abandoned()));
        }
    });
    assert_eq!(allocations, 0, "the audio thread allocated or freed");

    // And the other ends did get it all, off the audio thread.
    assert_eq!(view.latest(), Some([63.0; 16]));
    assert_eq!(table.len(), 1024);
    assert!(clip_inbox.dropped() > 0);
    assert!(woken.load(Ordering::Relaxed) >= 1);

    // The counter does count: an allocation on the audio thread shows.
    assert_eq!(on_audio(|| drop(std::hint::black_box(vec![0u8; 8]))), 2);
}
