//! Edits to a rope against the same edits to a `String`.
//!
//!     cd crates/fairlightui-buffer/fuzz && cargo +nightly fuzz run edits
//!
//! cargo-fuzz builds with `--cfg fuzzing`, under which chunks hold at most
//! 24 bytes and nodes two to four, so short inputs make deep trees. Text is
//! drawn mostly from an alphabet of what goes wrong at chunk boundaries,
//! and sometimes is whatever the fuzzer says.

#![no_main]

use arbitrary::Arbitrary;
use fairlightui_buffer::{Point, Rope, TextSummary};
use libfuzzer_sys::fuzz_target;

const ALPHABET: &[&str] = &["a", "\n", "\r", "\r\n", "é", "€", "𝄞", "\u{301}", "👍", "\u{200d}", "🏽", "🇺", "bc"];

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
    Insert(u16, Text),
    Delete(u16, u16),
    Replace(u16, u16, Text),
    Slice(u16, u16),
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

fn range(s: &str, a: u16, b: u16) -> std::ops::Range<usize> {
    let (a, b) = (boundary(s, a), boundary(s, b));
    a.min(b)..a.max(b)
}

fn agree(rope: &Rope, s: &str) {
    if let Err(e) = rope.check() {
        panic!("{e}");
    }
    assert_eq!(rope, s);
    assert_eq!(*rope.summary(), TextSummary::of(s));
}

fn agree_everywhere(rope: &Rope, s: &str) {
    agree(rope, s);
    let (mut row, mut line_start) = (0, 0);
    for (i, c) in s.char_indices().chain([(s.len(), '\0')]) {
        let point = Point::new(row, i - line_start);
        assert_eq!(rope.offset_to_point(i), point);
        assert_eq!(rope.point_to_offset(point), i);
        let before = TextSummary::of(&s[..i]);
        assert_eq!(rope.summary_to(i), before);
        assert_eq!(rope.char_to_offset(before.chars()), i);
        assert_eq!(rope.utf16_to_offset(before.utf16()), i);
        if c == '\n' {
            row += 1;
            line_start = i + 1;
        }
    }
}

fuzz_target!(|input: Input| {
    let start = input.start.get();
    let mut rope = Rope::from(start.as_str());
    let mut s = start;
    let mut snapshots = Vec::new();
    for op in input.ops.iter().take(64) {
        match op {
            Op::Insert(a, t) => {
                let (a, t) = (boundary(&s, *a), t.get());
                rope.insert(a, &t);
                s.insert_str(a, &t);
            }
            Op::Delete(a, b) => {
                let r = range(&s, *a, *b);
                rope.delete(r.clone());
                s.replace_range(r, "");
            }
            Op::Replace(a, b, t) => {
                let (r, t) = (range(&s, *a, *b), t.get());
                rope.replace(r.clone(), &t);
                s.replace_range(r, &t);
            }
            Op::Slice(a, b) => {
                let r = range(&s, *a, *b);
                rope = rope.slice(r.clone());
                s = s[r].to_string();
            }
            Op::Snapshot => snapshots.push((rope.clone(), s.clone())),
        }
        agree(&rope, &s);
    }
    agree_everywhere(&rope, &s);
    for (r, s) in &snapshots {
        agree(r, s);
    }
});
