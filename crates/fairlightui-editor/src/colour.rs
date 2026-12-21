//! Colouring a buffer's text: a language's spans, made on a snapshot off the
//! main thread, and kept as anchors so they stay on their text through the
//! edits made while they were coming.

use std::ops::Range;
use std::sync::mpsc;

use fairlightui_buffer::{Anchor, Rope, Snapshot};
use fairlightui_core::color::Color;

/// What colours a language's text.
///
/// Given the whole text, as a language that is lexed from its start must
/// have it, and asked again after every change, on another thread: the
/// frame never waits for it.
pub trait Colouring: Send + 'static {
    /// The colours of `text`, by byte range, in order and not overlapping.
    /// Text in none of them is drawn in the view's own colour.
    fn colour(&self, text: &Rope) -> Vec<(Range<usize>, Color)>;
}

impl<F: Fn(&Rope) -> Vec<(Range<usize>, Color)> + Send + 'static> Colouring for F {
    fn colour(&self, text: &Rope) -> Vec<(Range<usize>, Color)> {
        self(text)
    }
}

/// A text's colours, as of one version of it, wherever its text has moved
/// to since.
#[derive(Clone, Debug)]
pub struct Colours {
    version: u64,
    /// Each starts after text inserted at its start and ends before text
    /// inserted at its end, so typing beside a word does not take its
    /// colour, and typing inside one does.
    spans: Vec<(Anchor, Anchor, Color)>,
}

impl Colours {
    /// `text` coloured by `colouring`, which may take a while: this is what
    /// a [`Colourer`] runs on its thread.
    pub fn of(colouring: &dyn Colouring, text: &Snapshot) -> Colours {
        let spans = colouring.colour(text.text());
        for pair in spans.windows(2) {
            assert!(pair[0].0.end <= pair[1].0.start, "colours in order and not overlapping: {pair:?}");
        }
        let spans = spans
            .into_iter()
            .filter(|(r, _)| !r.is_empty())
            .map(|(r, c)| (text.anchor_after(r.start), text.anchor_before(r.end), c))
            .collect();
        Colours { version: text.version(), spans }
    }

    /// The version of the text these are the colours of.
    pub fn version(&self) -> u64 {
        self.version
    }

    /// The colours over `range` of `text`, a later version of the text they
    /// were made from, where they are now, cut to the range.
    ///
    /// O(log n) to find the first, as an anchor's order never changes.
    pub fn within(&self, text: &Snapshot, range: Range<usize>) -> Vec<(Range<usize>, Color)> {
        let first = self.spans.partition_point(|(_, end, _)| text.offset_of(end) <= range.start);
        self.spans[first..]
            .iter()
            .map(|(start, end, c)| (text.offset_of(start).max(range.start)..text.offset_of(end).min(range.end), *c))
            .take_while(|(r, _)| r.start < range.end)
            .filter(|(r, _)| !r.is_empty())
            .collect()
    }
}

/// A thread that colours the latest text it was given, and hands each
/// text's colours to whoever made it.
///
/// Asked faster than it colours, it skips to the latest text, so it is
/// never behind by more than the one it is colouring. It stops when it is
/// dropped.
pub struct Colourer {
    texts: mpsc::Sender<Snapshot>,
    asked: Option<u64>,
}

impl Colourer {
    /// A thread colouring by `colouring`, handing what it makes to `done`:
    /// a host's link to its app, say, so the colours come back as a message
    /// and the frame they make is drawn.
    pub fn new(colouring: impl Colouring, done: impl Fn(Colours) + Send + 'static) -> Colourer {
        let (texts, asked) = mpsc::channel::<Snapshot>();
        std::thread::Builder::new()
            .name("colourer".into())
            .spawn(move || {
                while let Ok(mut text) = asked.recv() {
                    while let Ok(later) = asked.try_recv() {
                        text = later;
                    }
                    done(Colours::of(&colouring, &text));
                }
            })
            .expect("a thread to colour on");
        Colourer { texts, asked: None }
    }

    /// Colour `text`, unless it is the version last asked for.
    pub fn ask(&mut self, text: &Snapshot) {
        if self.asked != Some(text.version()) {
            self.asked = Some(text.version());
            self.texts.send(text.clone()).expect("the colourer's thread to be there");
        }
    }
}

#[cfg(test)]
mod tests;
