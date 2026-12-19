# Real-time channels: the audio thread and the app

How an audio thread and a fairlightui app talk without the audio thread
waiting, allocating or making a system call: `fairlightui-rt`, how a host
reads it, why its memory orderings are what they are, and how they are
checked. Design and how-to; written December 2026, when the crate went in.

## Contents

- [The problem](#the-problem)
- [The shape of the answer](#the-shape-of-the-answer)
- [Using it](#using-it)
- [The other way: to the audio thread](#the-other-way-to-the-audio-thread)
- [Why the orderings are what they are](#why-the-orderings-are-what-they-are)
- [How it is checked](#how-it-is-checked)
- [What is not covered](#what-is-not-covered)
- [synth4](#synth4)

## The problem

An audio thread has a few milliseconds to fill a block, every block, and
a block late is a click. So it may not wait on a lock, allocate or free
memory, or make a system call, since each can take longer than the block
has, however rarely.

A `Link` send does two of these. It boxes the message, and it sends on an
`mpsc` channel, which allocates a block of slots now and then and does a
futex wake when the build thread is parked on it. So an audio thread
cannot send on a `Link`, and before this crate the advice was to leave
readings in atomics and read them from a controller that ticks. That is
what synth4's loudness editor does, with sixteen `AtomicU32`s, and the
editor redraws thirty times a second whatever the readings are doing,
since nothing can tell it they moved.

## The shape of the answer

Moving the data and waking the reader are separate problems. The audio
thread can make data available with nothing but atomics. It cannot wake
anyone without a system call. So it never wakes anyone: it writes, and a
thread that may block decides when to look.

What it writes is one of three kinds, each with its own channel:

| Kind | Channel | Example | Under load |
|---|---|---|---|
| State: the latest wins | [`snapshot`](#snapshots), a triple buffer | a meter's readings | the reader misses values in between, which a meter wants |
| Events: each one matters, missing one is harmless | [`events`](#events), a fixed ring | a clip, a fault; a command the other way | a full ring drops and counts, or hands back to a sender that can wait |
| Heap resources | [`resources`](#the-other-way-to-the-audio-thread), a ring and a ring back | a wavetable for the audio thread | the swap waits until the old one can be handed back |

Anything the reader must not miss is state, not an event: no one reads a
ring while an editor is closed, and it fills. Every type sent is `Copy`
but a resource's, so that writing over a slot drops nothing, since a drop
can free.

Who looks, one of two:

- **The build thread, polling.** A `DocumentApp` given feeds answers
  `next_frame` with `After(FEED_POLL)`, about a refresh, and `wake` with
  whether any feed is fresh: an atomic load each. Finding nothing builds
  nothing. Finding something, the feeds are offered to the controllers as
  messages, exactly as a `Link`'s are, before the frame that draws them.
  This is right for meters, which want frames at the display's rate while
  they move and none while they rest.
- **A courier, woken by a bell.** A `Bell` wraps something that wakes a
  thread and that the audio thread may call: CLAP's `request_callback`,
  which asks the host to call `on_main_thread` soon. Rung after each write,
  it calls that at most once until it is answered. The `Courier` is the
  thread woken: it answers the bell, takes what its feeds hold, and sends
  it on, on an app's `Link`, or anywhere, with no editor open at all.

## Using it

### Snapshots

```rust
use fairlightui_rt::snapshot;

// Made off the audio thread, as a plugin makes them on activation.
let (mut tap, levels) = snapshot(Levels::SILENT);

// The audio thread, once a block: wait-free.
tap.publish_changed(levels_now);

// The app.
let app = DocumentApp::hosting(hosted).listening(levels);
```

The controller hears a `Levels` in `Controller::message`, as from a
`Link`. `publish_changed` publishes only a value unlike the last, so a
meter standing still costs the app nothing; `publish` publishes always.
`T`'s equality decides, and a NaN reading is unlike itself.

`View::latest` takes the newest value if one came since the last,
`View::get` gives the one taken last, and `View::fresh` says, cheaply and
perhaps an instant late, whether `latest` would find one. An app of its
own, not a `DocumentApp`, does what `crates/fairlightui-baseview/examples/meter.rs`
does: `next_frame` is `After(FEED_POLL)`, `wake` is `fresh`, and `scene`
takes `latest`.

### Events

```rust
let (mut clips, inbox) = fairlightui_rt::events::<Clip>(64);
clips.send(Clip { channel: 1 }); // false, and counted, if the ring is full
let app = app.listening(inbox);
```

The controllers hear each event in order. What a full ring dropped is
said once in the app's notices.

### A courier

In a CLAP plugin, with clack, roughly:

```rust
// Activation, on the main thread.
let host = host_handle.clone();
let bell = Bell::new(move || host.request_callback());
let (tap, levels) = snapshot(Readings::NONE);
processor.readings = tap.with_bell(bell.clone());
main_thread.courier = Courier::new(bell).carry(levels);

// on_main_thread.
main_thread.courier.deliver(|message| {
    if let Some(link) = &main_thread.editor_link {
        link.send(message);
    }
});
```

The courier delivers whether or not an editor is open, so it can keep
state the editor is opened onto, or a log. `crates/fairlightui-host/src/document.rs`'s
`a_courier_sends_what_its_bell_was_rung_for` is this, with a thread and a
channel standing in for the host.

## The other way: to the audio thread

- **Commands** are `events` the other way: the app sends, and the audio
  thread receives at the top of each block with `Inbox::recv` or `drain`,
  which are as wait-free as sending. The app may wait, so it sends with
  `try_send` and keeps what a full ring hands back for the next frame.
  Every controller is on the build thread, so a ring's one sender can be
  shared among them (the mixer shares its in an `Rc<RefCell<..>>`, since
  a reload makes its controller again).
- **Resources** go by `resources`: the app's `Supplier::send`, the audio
  thread's `Taker::swap_in(&mut slot)`, which puts the new one in place and
  hands the old one back on a second ring, for the supplier to drop on its
  own thread. A swap is refused while the ring back is full, so the audio
  thread never has to choose between freeing and waiting. This is synth4's
  `resource_channel` with the room reserved by the swap itself.
- **Parameters** do not go this way in a plugin. An edit in an editor has
  to reach the host, as a gesture's begin, values and end, so that it is
  automated and recorded: a ring to the audio thread, which passes them to
  the host's output events, and `request_flush` while it is not processing.
  That is the plugin wrapper's, and not built yet.

`examples/mixer` in `fairlightui-view` is both ways at once: its controls
are sent to its signal thread, which stands in for an audio thread, as a
`Mix` on a ring; the signal publishes `Levels` to a snapshot that the
document listens to. Its signal says nothing until the first frame tells
it the mix, so a picture of that frame (`--png`) is the document's own and
the same every time.

## Why the orderings are what they are

### The triple buffer

Three slots, and one byte, `middle`, holding the middle slot's index and
whether it is fresh. The writer owns a back slot and the reader a front
slot; the three indices are always a permutation of 0, 1, 2.

- `publish` writes the back slot, then swaps `back | FRESH` into `middle`
  and takes the old middle as its new back. **Release**, so the reader that
  takes the slot sees it written. **Acquire**, so the writer's next write
  into the slot it got back comes after the reader's last read of it, the
  reader having released it by its own swap.
- `latest` loads `middle` relaxed, and returns if it is not fresh: this
  only decides whether to swap. If it is, it swaps its front index in,
  clearing `FRESH`, and takes the old middle as its front: **AcqRel**, for
  the same two reasons the other way. Between the load and the swap only the
  writer can change `middle`, and it only ever makes it fresh.

Loom finds a data race on a slot when any of the four halves is weakened,
which is how the "two parties hold one slot" bug would show.

### The bell

A ring is: publish, then `rung.swap(true)`, calling the wake if it was
false. An answer is: `rung.swap(false)`, then take. Both swaps are of the
one flag, so they are ordered. If the ring's is first, the answer's swap
reads its `true` and, being **AcqRel** against the ring's **AcqRel**,
synchronizes with it, so the take sees what was published. If the
answer's is first, the ring reads `false` and calls the wake again. Either
way nothing published is left with the bell off and no wake coming.

Answering after taking, or ringing before publishing, loses a wake: loom
fails both, and fails a relaxed swap on either side.

### Knowing the other end is gone

`Tap::abandoned`, `View::abandoned` and the event ends' are flags each end
sets as it is dropped, with release, and the other reads with acquire. A
reader that sees the writer gone is then certain to find what the writer
published last. The first version read the `Arc`'s strong count instead,
as rtrb's `is_abandoned` does, and Miri found a reader that saw the
writer gone, looked, and did not find its last publish: `Arc::strong_count`
is a relaxed load, which promises nothing about what came before the drop.

## How it is checked

`just test-rt` runs the first three; `just test` runs the rest; CI's `rt`
job runs `just test-rt`.

- **Loom** (`tests/loom.rs`, under `--cfg loom`, which builds the crate on
  loom's atomics and cells through `src/sync.rs`) runs every interleaving
  and every reordering the memory model allows of: the reader seeing whole
  values in order and the last one; `fresh` promising only what is there; a
  courier missing nothing published once or twice, with the host modelled
  as a flag a wake sets and a callback clears; and a reader that sees the
  writer gone finding its last publish. Each was checked to fail on purpose:
  weakening any ordering above, answering after taking, ringing before
  publishing, and reading the gone flag relaxed.
- **Miri** runs the unit tests and the stress tests over eight seeds of its
  scheduler and weak memory, for undefined behaviour in the slots' raw
  pointers and for orderings loom's small models do not reach. This is
  what found the strong count.
- **ThreadSanitizer**, on nightly with `-Zbuild-std` so the standard
  library is instrumented too, runs the unit tests and the stress tests,
  failing at its first report. A relaxed publish is reported as a data
  race.
- **The stress tests** (`tests/stress.rs`) run each channel between two real
  threads, hard: snapshots read whole and in order, events all and in
  order, a full ring accounting for every event, a courier that runs only
  when woken seeing the last publish, and resources freed only on the
  supplier's thread.
- **No allocation** (`tests/no_alloc.rs`): a global allocator that counts
  what a thread marked as the audio thread asks of it, around every call an
  audio thread makes, including a full ring and a swap. It must count zero,
  and counts a deliberate allocation, so it is known to be counting.

## What is not covered

- rtrb's rings are not loom-modelled, since rtrb is built on std's atomics.
  They are run under Miri and ThreadSanitizer through the stress tests, and
  rtrb has its own tests.
- A bell's wake runs on the audio thread, and is the caller's to make safe
  there. CLAP's `request_callback` is meant to be; a condition variable's
  notify is not, and the tests' stand-in channels are not.
- The last end of a channel dropped frees it, so the audio thread's ends
  are dropped off it, as a plugin drops its processor on the main thread.
- A `DocumentApp` with feeds polls every `FEED_POLL` for as long as its
  build thread runs, a hidden window included. It costs an atomic load a
  feed, and builds nothing for nothing new.
- No system call is checked for, only allocation. The real-time ends make
  none but what a bell's wake makes; `strace -f` on the stress tests would
  confirm it.

## synth4

What porting the loudness plugin would take, not yet done:

1. Bump synth4's pin of fairlightui, which is from before `open_with`'s
   maker was given a `Link`.
2. Replace `MeterState` with a snapshot of the device's readings, published
   once a block with `publish_changed`. That also fixes a tear: the editor
   reads the mode and the two bars as three separate atomics, so one frame
   can pair one block's mode with another's values.
3. Make the editor a `DocumentApp` listening to the snapshot, or keep it an
   app of its own with `wake` answered by `fresh`, and drop its thirty
   frames a second.
4. A "restart" button in the editor, sent to the audio thread as a command,
   which is today a parameter toggled from the host's generic panel.
5. A courier on the main thread, through `request_callback`, if something
   should hear the audio thread with the editor closed.
