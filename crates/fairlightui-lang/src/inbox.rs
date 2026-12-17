//! What another thread has for a controller to write into the model.
//!
//! A document is not `Send`, and lives on its host's build thread. A
//! plugin's parameter values arrive on the host's thread, and its meters'
//! levels on the audio thread. Those threads hold a [`Post`], and the
//! controller that writes them into the model holds the [`Inbox`] it posts
//! to, and empties it in [`Controller::frame`].
//!
//! The host builds a frame only when something it is built from may have
//! changed, so the controller says that something has arrived by answering
//! [`Controller::ticking`] with [`Inbox::waiting`]. The host asks after each
//! frame, and again when it is woken: a plugin's host thread wakes it after
//! posting, with baseview's `Window::request_poll`, which is
//! `fairlightui_host::Front::poll`. A
//! source that moves at every refresh, as a meter does, answers `true`
//! instead, and needs no waking.
//!
//! A post is a send on a [`std::sync::mpsc`] channel and a store to an
//! atomic, and takes no lock, but the channel allocates a block of slots
//! now and then, so it is not strictly safe for an audio thread.
//!
//! [`Controller::frame`]: crate::Controller::frame
//! [`Controller::ticking`]: crate::Controller::ticking

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::sync::mpsc::{Receiver, Sender, channel};

/// An inbox, and the post to it, which another thread takes.
pub fn inbox<T>() -> (Post<T>, Inbox<T>) {
    let (to, from) = channel();
    let waiting = Arc::new(AtomicBool::new(false));
    (Post { to, waiting: waiting.clone() }, Inbox { from: Arc::new(Mutex::new(from)), waiting })
}

/// Where another thread sends to an [`Inbox`]; cloned for each thread that
/// sends.
pub struct Post<T> {
    to: Sender<T>,
    waiting: Arc<AtomicBool>,
}

impl<T> Clone for Post<T> {
    fn clone(&self) -> Post<T> {
        Post { to: self.to.clone(), waiting: self.waiting.clone() }
    }
}

impl<T> Post<T> {
    /// Send `value`, and say whether the inbox is still there to take it:
    /// `false` once its controller is gone, which is when a thread that
    /// does nothing but post should stop.
    pub fn send(&self, value: T) -> bool {
        let sent = self.to.send(value).is_ok();
        // After the send, so an inbox that sees this sees the value.
        self.waiting.store(true, Ordering::Release);
        sent
    }
}

/// What other threads have sent a controller, held until it takes them.
///
/// Cloned into each controller a factory makes, since a controller is made
/// again when its document is reloaded; the clones are one inbox, and what
/// one takes the others do not see. The lock is only ever taken on the
/// thread the document is on, so it is never waited for.
pub struct Inbox<T> {
    from: Arc<Mutex<Receiver<T>>>,
    waiting: Arc<AtomicBool>,
}

impl<T> Clone for Inbox<T> {
    fn clone(&self) -> Inbox<T> {
        Inbox { from: self.from.clone(), waiting: self.waiting.clone() }
    }
}

impl<T> Inbox<T> {
    /// Whether anything has been sent since the inbox was last emptied.
    pub fn waiting(&self) -> bool {
        self.waiting.load(Ordering::Acquire)
    }

    /// Everything sent since the inbox was last emptied, oldest first.
    pub fn take(&self) -> Vec<T> {
        // Cleared before taking, so a value sent while taking leaves it set
        // rather than unseen. Taking it here anyway costs a frame that
        // changes nothing.
        self.waiting.store(false, Ordering::Release);
        self.from.lock().expect("an inbox taken from on one thread").try_iter().collect()
    }

    /// The last thing sent since the inbox was last emptied, for a source
    /// that sends its whole state each time, as a meter's level.
    pub fn latest(&self) -> Option<T> {
        self.take().pop()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_inbox_waits_from_a_send_until_it_is_emptied() {
        let (post, inbox) = inbox::<i32>();
        assert!(!inbox.waiting());
        let posting = post.clone();
        std::thread::spawn(move || {
            for i in 0..3 {
                assert!(posting.send(i));
            }
        })
        .join()
        .unwrap();
        assert!(inbox.waiting());
        assert_eq!(inbox.take(), [0, 1, 2]);
        assert!(!inbox.waiting());
        assert!(inbox.take().is_empty());

        post.send(7);
        post.send(8);
        assert_eq!(inbox.latest(), Some(8));
        assert_eq!(inbox.latest(), None);
    }

    #[test]
    fn a_post_says_when_its_inbox_is_gone() {
        let (post, inbox) = inbox::<u32>();
        assert!(post.send(1));
        drop(inbox);
        assert!(!post.send(2));
    }
}
