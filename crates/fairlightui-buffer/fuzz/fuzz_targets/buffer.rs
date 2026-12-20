//! Edits, undo and redo of a buffer, with anchors, against a stack of
//! texts.
//!
//!     cd crates/fairlightui-buffer/fuzz && cargo +nightly fuzz run buffer
//!
//! What is checked needs only the buffer's public API: its text after each
//! edit, undo and redo against a `String` and a stack of the texts before
//! and after each transaction; that undoing a transaction puts the anchors
//! there were before it back where they were, and redoing it where they
//! were after; that anchors never pass each other; and the buffer's own
//! invariants. The unit tests check anchors exactly, against a model.

#![no_main]

use arbitrary::Arbitrary;
use fairlightui_buffer::{Anchor, Bias, Buffer};
use libfuzzer_sys::fuzz_target;

const ALPHABET: &[&str] = &["a", "\n", "\r", "\r\n", "é", "€", "𝄞", "\u{301}", "👍", "bc"];

#[derive(Arbitrary, Debug)]
enum Text {
    Picked(Vec<u8>),
    Any(String),
}

impl Text {
    fn get(&self) -> String {
        match self {
            Text::Picked(v) => v.iter().map(|&b| ALPHABET[b as usize % ALPHABET.len()]).collect(),
            Text::Any(s) => s.clone(),
        }
    }
}

#[derive(Arbitrary, Debug)]
enum Op {
    Edit(u16, u16, Text),
    Undo,
    Redo,
    Start,
    End,
    Anchor(u16, bool),
    Snapshot,
}

#[derive(Arbitrary, Debug)]
struct Input {
    start: Text,
    ops: Vec<Op>,
}

fn boundary(s: &str, at: u16) -> usize {
    let mut at = at as usize % (s.len() + 1);
    while !s.is_char_boundary(at) {
        at -= 1;
    }
    at
}

/// The text and the anchors' places, as they were at some point.
#[derive(Clone, Debug, PartialEq)]
struct State {
    text: String,
    at: Vec<usize>,
}

fn state(buffer: &Buffer, anchors: &[Anchor]) -> State {
    State { text: buffer.text().to_string(), at: anchors.iter().map(|a| buffer.offset_of(a)).collect() }
}

/// Whether `now` is `then` for the anchors there were then.
fn same(now: &State, then: &State) -> bool {
    now.text == then.text && now.at[..then.at.len()] == then.at
}

fuzz_target!(|input: Input| {
    let start = input.start.get();
    let mut buffer = Buffer::new(&start);
    let mut text = start;
    let mut anchors: Vec<Anchor> = Vec::new();
    // Pairs of anchors, the first before the second when it was made: so
    // never after it.
    let mut orders: Vec<(usize, usize)> = Vec::new();
    let mut undo: Vec<(State, State)> = Vec::new();
    let mut redo: Vec<(State, State)> = Vec::new();
    let mut open: Option<(usize, State, bool)> = None;
    let mut snapshots = Vec::new();
    for op in input.ops.iter().take(64) {
        match op {
            Op::Edit(a, b, t) => {
                let (a, b) = (boundary(&text, *a), boundary(&text, *b));
                let (r, t) = (a.min(b)..a.max(b), t.get());
                let before = state(&buffer, &anchors);
                buffer.edit(r.clone(), &t);
                text.replace_range(r.clone(), &t);
                if !(r.is_empty() && t.is_empty()) {
                    redo.clear();
                    match &mut open {
                        Some((_, _, edited)) => *edited = true,
                        None => undo.push((before, state(&buffer, &anchors))),
                    }
                }
            }
            Op::Undo | Op::Redo if open.is_some() => {}
            Op::Undo => {
                let undone = buffer.undo().is_some();
                assert_eq!(undone, !undo.is_empty());
                if let Some((before, after)) = undo.pop() {
                    text = before.text.clone();
                    assert!(same(&state(&buffer, &anchors), &before), "undo brings back the state before");
                    redo.push((before, after));
                }
            }
            Op::Redo => {
                let redone = buffer.redo().is_some();
                assert_eq!(redone, !redo.is_empty());
                if let Some((before, after)) = redo.pop() {
                    text = after.text.clone();
                    assert!(same(&state(&buffer, &anchors), &after), "redo brings back the state after");
                    undo.push((before, after));
                }
            }
            Op::Start => {
                buffer.start_transaction();
                match &mut open {
                    Some((depth, _, _)) => *depth += 1,
                    None => open = Some((1, state(&buffer, &anchors), false)),
                }
            }
            Op::End => {
                if let Some((depth, before, edited)) = open.take() {
                    let ended = buffer.end_transaction();
                    if depth > 1 {
                        assert_eq!(ended, None);
                        open = Some((depth - 1, before, edited));
                    } else {
                        assert_eq!(ended.is_some(), edited);
                        if edited {
                            undo.push((before, state(&buffer, &anchors)));
                        }
                    }
                }
            }
            Op::Anchor(at, after) => {
                let at = boundary(&text, *at);
                let anchor = buffer.anchor_at(at, if *after { Bias::Right } else { Bias::Left });
                assert_eq!(buffer.offset_of(&anchor), at);
                let j = anchors.len();
                for (i, a) in anchors.iter().enumerate() {
                    match buffer.offset_of(a).cmp(&at) {
                        std::cmp::Ordering::Less => orders.push((i, j)),
                        std::cmp::Ordering::Greater => orders.push((j, i)),
                        std::cmp::Ordering::Equal => {}
                    }
                }
                anchors.push(anchor);
            }
            Op::Snapshot => snapshots.push((buffer.snapshot(), state(&buffer, &anchors))),
        }
        if let Err(e) = buffer.check() {
            panic!("{e}");
        }
        assert_eq!(buffer.text(), &text.as_str());
        let now = state(&buffer, &anchors).at;
        for &(i, j) in &orders {
            assert!(now[i] <= now[j], "anchors {i} and {j} passed each other");
        }
    }
    for (snapshot, then) in &snapshots {
        let at: Vec<usize> = anchors[..then.at.len()].iter().map(|a| snapshot.offset_of(a)).collect();
        assert_eq!(snapshot.text().to_string(), then.text);
        assert_eq!(at, then.at);
    }
});
