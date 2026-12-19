//! Wait-free channels between a real-time audio thread and a fairlightui app.
//!
//! An audio thread may not wait on a lock, allocate or free memory, or make
//! a system call in its block, since any of them can take longer than the
//! block has. A `Link` send does two of those, so the audio thread has
//! these instead, each wait-free at its real-time end:
//!
//! - [`snapshot`]: the latest value of something measured, as a meter's
//!   readings. The reader sees the newest whole value and misses those in
//!   between, which a meter wants.
//! - [`events`]: things that happen, in order, through a fixed ring, either
//!   way: a clip from the audio thread, a command to it. A full ring drops
//!   and counts, or hands back to a sender that can wait.
//! - [`resources`]: heap resources handed to the audio thread, with a ring
//!   back for what each replaces, so the audio thread frees nothing.
//!
//! The audio thread never wakes the app. Someone that may block looks
//! instead: the app's build thread, polling the [`Feed`]s it was given
//! when it has a frame to build anyway; or a [`Courier`], a thread a
//! [`Bell`] wakes -- by CLAP's `request_callback`, say -- which takes what
//! the feeds hold and sends it on, with a window open or not.
//!
//! The ends the audio thread holds should be dropped off it, as a plugin
//! drops its processor: the last end dropped frees the channel.
//!
//! See `botdocs/rt.md` for the design, and how the memory orderings are
//! checked: loom, Miri, ThreadSanitizer, and a test that the real-time
//! ends allocate nothing.

use std::any::Any;

mod bell;
mod events;
mod resources;
mod snapshot;
mod sync;

pub use bell::{Bell, Courier};
pub use events::{Inbox, Sender, events};
pub use resources::{Supplier, Taker, resources};
pub use snapshot::{Tap, View, snapshot};

/// What a feed delivers: the same as a fairlightui host's `Message`, so
/// it can be offered to controllers or sent on a `Link` as it is.
pub type Message = Box<dyn Any + Send>;

/// The reading end of a channel from the audio thread, as a host or a
/// [`Courier`] polls it.
pub trait Feed: Send {
    /// Whether [`take`](Self::take) would deliver anything. Cheap, and may
    /// miss what was written an instant ago: for deciding whether to look
    /// now.
    fn fresh(&self) -> bool;

    /// Deliver everything new, oldest first, each as the type it was
    /// written as.
    fn take(&mut self, deliver: &mut dyn FnMut(Message));

    /// How many messages the writer dropped since this was last asked,
    /// because there was no room.
    fn dropped(&mut self) -> u64 {
        0
    }
}
