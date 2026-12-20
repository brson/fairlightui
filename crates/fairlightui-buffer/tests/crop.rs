//! The rope against crop's, edit for edit.
//!
//! crop is the rope this one was nearly taken instead of, and has thousands
//! of users' worth of edits behind it. Both are given the same edits, and
//! asked the same questions at every char boundary: the text, its length,
//! the line a byte is on and the byte a line starts at, and the turning of
//! bytes into UTF-16 code units and back.
//!
//! These run at the sizes a build uses, 256-byte chunks and nodes of six
//! to twelve; `just test-buffer` runs them again at the small sizes the
//! unit tests use.

use fairlightui_buffer::{Point, Rope};
use rmx::proptest::prelude::*;

const ALPHABET: &[&str] = &["a", "b", " ", "\n", "\r", "\r\n", "é", "€", "𝄞", "\u{301}", "\t", "ab", "fn main() {\n"];

fn text(max: usize) -> impl Strategy<Value = String> {
    prop::collection::vec(prop::sample::select(ALPHABET), 0..max).prop_map(|v| v.concat())
}

fn boundary(s: &str, at: usize) -> usize {
    let mut at = at % (s.len() + 1);
    while !s.is_char_boundary(at) {
        at -= 1;
    }
    at
}

fn cases() -> u32 {
    std::env::var("PROPTEST_CASES").ok().and_then(|n| n.parse().ok()).unwrap_or(if cfg!(miri) { 2 } else { 64 })
}

#[derive(Clone, Debug)]
enum Op {
    Insert(usize, String),
    Delete(usize, usize),
    Replace(usize, usize, String),
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        (any::<usize>(), text(20)).prop_map(|(a, t)| Op::Insert(a, t)),
        (any::<usize>(), any::<usize>()).prop_map(|(a, b)| Op::Delete(a, b)),
        (any::<usize>(), any::<usize>(), text(600)).prop_map(|(a, b, t)| Op::Replace(a, b, t)),
    ]
}

fn agree(ours: &Rope, theirs: &crop::Rope) {
    let s = theirs.to_string();
    assert_eq!(ours.to_string(), s);
    assert_eq!(ours.len(), theirs.byte_len());
    assert_eq!(ours.summary().utf16(), theirs.utf16_len());
    if let Err(e) = ours.check() {
        panic!("{e}");
    }
    // Every boundary in short texts, and a few hundred spread over long
    // ones.
    let step = (s.len() / 300).max(1);
    for i in (0..=s.len()).step_by(step).filter(|&i| s.is_char_boundary(i)) {
        assert_eq!(ours.offset_to_point(i).row, theirs.line_of_byte(i), "line of byte {i}");
        let units = theirs.utf16_code_unit_of_byte(i);
        assert_eq!(ours.offset_to_utf16(i), units, "UTF-16 of byte {i}");
        assert_eq!(ours.utf16_to_offset(units), theirs.byte_of_utf16_code_unit(units), "byte of {units} UTF-16 units");
    }
    // crop does not count the line after a final `\n`, which has no text;
    // this rope does, as an editor shows it. Both put a line's start where
    // the other does on the lines both have.
    for row in 0..=theirs.line_len().min(ours.max_point().row) {
        assert_eq!(ours.point_to_offset(Point::new(row, 0)), theirs.byte_of_line(row), "start of line {row}");
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: cases(), ..ProptestConfig::default() })]

    #[test]
    fn edits_agree_with_crop(start in text(2000), ops in prop::collection::vec(op(), 1..60)) {
        let mut ours = Rope::from(start.as_str());
        let mut theirs = crop::Rope::from(start.as_str());
        agree(&ours, &theirs);
        for op in ops {
            let s = theirs.to_string();
            match op {
                Op::Insert(a, t) => {
                    let a = boundary(&s, a);
                    ours.insert(a, &t);
                    theirs.insert(a, &t);
                }
                Op::Delete(a, b) => {
                    let (a, b) = (boundary(&s, a), boundary(&s, b));
                    ours.delete(a.min(b)..a.max(b));
                    theirs.delete(a.min(b)..a.max(b));
                }
                Op::Replace(a, b, t) => {
                    let (a, b) = (boundary(&s, a), boundary(&s, b));
                    ours.replace(a.min(b)..a.max(b), &t);
                    theirs.replace(a.min(b)..a.max(b), &t);
                }
            }
            agree(&ours, &theirs);
        }
    }

    #[test]
    fn a_snapshot_agrees_with_crop_after_its_original_moves_on(start in text(2000), ops in prop::collection::vec(op(), 1..20)) {
        // A clone of each, kept, while the originals are edited.
        let mut ours = Rope::from(start.as_str());
        let mut theirs = crop::Rope::from(start.as_str());
        let (our_snapshot, their_snapshot) = (ours.clone(), theirs.clone());
        for op in ops {
            let s = theirs.to_string();
            if let Op::Replace(a, b, t) = op {
                let (a, b) = (boundary(&s, a), boundary(&s, b));
                ours.replace(a.min(b)..a.max(b), &t);
                theirs.replace(a.min(b)..a.max(b), &t);
            }
        }
        agree(&our_snapshot, &their_snapshot);
        agree(&ours, &theirs);
    }
}
