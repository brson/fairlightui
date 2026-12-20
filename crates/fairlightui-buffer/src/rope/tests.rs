//! The rope against a `String`, under chunks of at most 24 bytes and
//! nodes of two to four.
//!
//! Text is drawn from an alphabet heavy in what goes wrong at a chunk
//! boundary: `\r` and `\n`, chars of two, three and four bytes, combining
//! marks, and the pieces of emoji sequences, which are single graphemes
//! made of several chars.

use super::*;
use rmx::proptest::prelude::*;
use rmx::unicode_segmentation::UnicodeSegmentation;

const ALPHABET: &[&str] = &[
    "a", "b", " ", "\n", "\n", "\r", "\r\n", "é", "€", "𝄞", "\u{301}", "👍", "\u{200d}", "🏽", "🇺", "🇸", "\t", "ab",
];

fn text(max: usize) -> impl Strategy<Value = String> {
    prop::collection::vec(prop::sample::select(ALPHABET), 0..max).prop_map(|v| v.concat())
}

/// A char boundary of `s`, from a number anywhere in range.
fn boundary(s: &str, at: usize) -> usize {
    let mut at = at % (s.len() + 1);
    while !s.is_char_boundary(at) {
        at -= 1;
    }
    at
}

fn point_of(s: &str, offset: usize) -> Point {
    let before = &s[..offset];
    let row = before.matches('\n').count();
    let column = before.len() - before.rfind('\n').map_or(0, |i| i + 1);
    Point::new(row, column)
}

/// Everything the rope says, against what the string says.
fn agree(rope: &Rope, s: &str) {
    if let Err(e) = rope.check() {
        panic!("{e}\n{rope:?}");
    }
    assert_eq!(rope, s);
    assert_eq!(rope.to_string(), s);
    assert_eq!(*rope.summary(), TextSummary::of(s));
    assert_eq!(rope.line_count(), s.matches('\n').count() + 1);
    assert_eq!(rope.chars().collect::<String>(), s);
}

/// Every conversion at every place, against the string.
fn agree_everywhere(rope: &Rope, s: &str) {
    agree(rope, s);
    for i in 0..=s.len() {
        assert_eq!(rope.is_char_boundary(i), s.is_char_boundary(i), "char boundary at {i}");
        if i < s.len() {
            assert_eq!(rope.byte(i), s.as_bytes()[i]);
        }
        if !s.is_char_boundary(i) {
            continue;
        }
        let before = TextSummary::of(&s[..i]);
        assert_eq!(rope.summary_to(i), before, "summary to {i}");
        let point = point_of(s, i);
        assert_eq!(rope.offset_to_point(i), point);
        assert_eq!(rope.point_to_offset(point), i, "{point:?}");
        assert_eq!(rope.offset_to_char(i), before.chars);
        assert_eq!(rope.char_to_offset(before.chars), i);
        assert_eq!(rope.offset_to_utf16(i), before.utf16);
        assert_eq!(rope.utf16_to_offset(before.utf16), i);
        assert_eq!(rope.chunks_in(i..s.len()).collect::<String>(), &s[i..]);
        assert_eq!(rope.chunks_in(0..i).collect::<String>(), &s[..i]);
        let back: Vec<&str> = rope.reversed_chunks_in(0..i).collect();
        assert_eq!(back.into_iter().rev().collect::<String>(), &s[..i]);
        let back: Vec<&str> = rope.reversed_chunks_in(i..s.len()).collect();
        assert_eq!(back.into_iter().rev().collect::<String>(), &s[i..]);
    }

    let mut start = 0;
    for (row, line) in s.split('\n').enumerate() {
        let want = start..start + line.strip_suffix('\r').filter(|_| start + line.len() < s.len()).unwrap_or(line).len();
        assert_eq!(rope.line_range(row), want, "line {row}");
        start += line.len() + 1;
    }

    let boundaries: Vec<usize> = s.grapheme_indices(true).map(|(i, _)| i).chain([s.len()]).collect();
    for i in (0..=s.len()).filter(|&i| s.is_char_boundary(i)) {
        assert_eq!(rope.is_grapheme_boundary(i), boundaries.contains(&i), "grapheme boundary at {i}");
        let next = boundaries.iter().copied().find(|&b| b > i);
        assert_eq!(rope.next_grapheme_boundary(i), next, "next grapheme boundary from {i}");
        let prev = boundaries.iter().copied().rev().find(|&b| b < i);
        assert_eq!(rope.prev_grapheme_boundary(i), prev, "previous grapheme boundary from {i}");
    }
}

/// `summary_in` for every range with ends on char boundaries, which is
/// O(n²) of them, so on short texts.
fn agree_in_ranges(rope: &Rope, s: &str) {
    let points: Vec<usize> = (0..=s.len()).filter(|&i| s.is_char_boundary(i)).collect();
    for &a in &points {
        for &b in points.iter().filter(|&&b| b >= a) {
            assert_eq!(rope.summary_in(a..b), TextSummary::of(&s[a..b]), "summary in {a}..{b}");
        }
    }
}

/// What [`TextSummary::of`] counts, a char at a time: the definition the
/// Lean model transcribes (`formal/Fairlight/Text.lean`), which `of`, by
/// bytes and with a path for ASCII, must agree with.
fn summary_by_chars(text: &str) -> TextSummary {
    let mut s = TextSummary::default();
    let mut line = 0;
    for c in text.chars() {
        s.chars += 1;
        s.utf16 += c.len_utf16();
        if c == '\n' {
            if s.lines.row == 0 {
                s.first_line_chars = line;
            }
            s.longest_line_chars = s.longest_line_chars.max(line);
            s.lines.row += 1;
            s.lines.column = 0;
            line = 0;
        } else {
            s.lines.column += c.len_utf8();
            line += 1;
        }
    }
    s.bytes = text.len();
    if s.lines.row == 0 {
        s.first_line_chars = line;
    }
    s.last_line_chars = line;
    s.longest_line_chars = s.longest_line_chars.max(line);
    s
}

#[derive(Clone, Debug)]
enum Op {
    Insert(usize, String),
    Delete(usize, usize),
    Replace(usize, usize, String),
    Slice(usize, usize),
    Rebuild,
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        4 => (any::<usize>(), text(12)).prop_map(|(a, t)| Op::Insert(a, t)),
        3 => (any::<usize>(), any::<usize>()).prop_map(|(a, b)| Op::Delete(a, b)),
        3 => (any::<usize>(), any::<usize>(), text(40)).prop_map(|(a, b, t)| Op::Replace(a, b, t)),
        1 => (any::<usize>(), any::<usize>()).prop_map(|(a, b)| Op::Slice(a, b)),
        1 => Just(Op::Rebuild),
    ]
}

fn range(s: &str, a: usize, b: usize) -> Range<usize> {
    let (a, b) = (boundary(s, a), boundary(s, b));
    a.min(b)..a.max(b)
}

fn apply(rope: &mut Rope, s: &mut String, op: Op) {
    match op {
        Op::Insert(a, t) => {
            let a = boundary(s, a);
            rope.insert(a, &t);
            s.insert_str(a, &t);
        }
        Op::Delete(a, b) => {
            let r = range(s, a, b);
            rope.delete(r.clone());
            s.replace_range(r, "");
        }
        Op::Replace(a, b, t) => {
            let r = range(s, a, b);
            rope.replace(r.clone(), &t);
            s.replace_range(r, &t);
        }
        Op::Slice(a, b) => {
            let r = range(s, a, b);
            *rope = rope.slice(r.clone());
            *s = s[r].to_string();
        }
        Op::Rebuild => *rope = Rope::from(s.as_str()),
    }
}

fn cases(n: u32) -> u32 {
    if cfg!(miri) { 2 } else { n }
}

/// `n`, or a tenth of it under Miri, which runs some thousand times slower.
fn small(n: usize) -> usize {
    if cfg!(miri) { (n / 10).max(1) } else { n }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: cases(256), ..ProptestConfig::default() })]

    #[test]
    fn a_rope_is_its_text(s in text(small(300))) {
        agree_everywhere(&Rope::from(s.as_str()), &s);
    }

    #[test]
    fn edits_agree_with_a_string(start in text(small(200)), ops in prop::collection::vec(op(), 1..small(30))) {
        let mut rope = Rope::from(start.as_str());
        let mut s = start;
        let mut kept = Vec::new();
        for op in ops {
            kept.push((rope.clone(), s.clone()));
            apply(&mut rope, &mut s, op);
            agree(&rope, &s);
        }
        agree_everywhere(&rope, &s);
        for (r, s) in &kept {
            agree(r, s);
        }
    }

    #[test]
    fn a_range_sums_to_its_text(start in text(small(60)), ops in prop::collection::vec(op(), 0..6)) {
        let mut rope = Rope::from(start.as_str());
        let mut s = start;
        for op in ops {
            apply(&mut rope, &mut s, op);
        }
        agree_in_ranges(&rope, &s);
    }

    #[test]
    fn typing_one_char_at_a_time_agrees(chars in prop::collection::vec(prop::sample::select(ALPHABET), 0..small(200)), at in any::<usize>()) {
        // The editor's commonest edit: one insertion after another, each
        // just after the last.
        let mut rope = Rope::new();
        let mut s = String::new();
        let mut at = boundary(&s, at);
        for c in chars {
            rope.insert(at, c);
            s.insert_str(at, c);
            at += c.len();
            agree(&rope, &s);
        }
        agree_everywhere(&rope, &s);
    }

    #[test]
    fn a_summary_counts_what_a_char_at_a_time_does(s in text(small(200))) {
        prop_assert_eq!(TextSummary::of(&s), summary_by_chars(&s));
    }

    #[test]
    fn summing_text_is_summing_its_parts(a in text(60), b in text(60), c in text(60)) {
        let (sa, sb, sc) = (TextSummary::of(&a), TextSummary::of(&b), TextSummary::of(&c));
        let mut ab = sa;
        ab.add(&sb);
        prop_assert_eq!(ab, TextSummary::of(&(a.clone() + &b)));
        let mut ab_c = ab;
        ab_c.add(&sc);
        let mut bc = sb;
        bc.add(&sc);
        let mut a_bc = sa;
        a_bc.add(&bc);
        prop_assert_eq!(ab_c, a_bc);
        let mut id = TextSummary::default();
        id.add(&sa);
        prop_assert_eq!(id, sa);
        let mut id = sa;
        id.add(&TextSummary::default());
        prop_assert_eq!(id, sa);
    }
}

#[test]
fn an_empty_rope_has_one_empty_line() {
    let r = Rope::new();
    agree_everywhere(&r, "");
    assert_eq!(r.line_range(0), 0..0);
    assert_eq!(r.next_grapheme_boundary(0), None);
    assert_eq!(r.prev_grapheme_boundary(0), None);
    assert_eq!(r.slice(0..0), "");
}

#[test]
fn a_crlf_is_never_split_between_chunks() {
    // Every place a cut could fall, for a `\r\n` at every offset of text
    // a few chunks long.
    for at in (0..80).step_by(80 / small(80)) {
        let s = format!("{}\r\n{}", "x".repeat(at), "y".repeat(80 - at));
        agree_everywhere(&Rope::from(s.as_str()), &s);
        // And brought together by an edit: a `\r` at the end of what is
        // kept on the left and a `\n` at the start of the right.
        let s = format!("{}\r-\n{}", "x".repeat(at), "y".repeat(80 - at));
        let mut r = Rope::from(s.as_str());
        r.delete(at + 1..at + 2);
        agree_everywhere(&r, &format!("{}\r\n{}", "x".repeat(at), "y".repeat(80 - at)));
    }
}

#[test]
fn a_long_text_keeps_its_invariants() {
    let s: String = (0..small(4000)).map(|i| ALPHABET[i * 7 % ALPHABET.len()]).collect();
    let mut r = Rope::from(s.as_str());
    agree(&r, &s);
    // Cut it down a chunk at a time from the middle.
    let mut s = s;
    while !s.is_empty() {
        let mid = boundary(&s, s.len() / 2);
        let end = boundary(&s, (mid + 30).min(s.len()));
        let range = if mid == end { 0..s.len() } else { mid..end };
        r.delete(range.clone());
        s.replace_range(range, "");
        agree(&r, &s);
    }
}

#[test]
#[should_panic(expected = "not on a char boundary")]
fn an_edit_inside_a_char_panics() {
    Rope::from("é").insert(1, "x");
}

#[test]
#[should_panic(expected = "past the end of its line")]
fn a_column_past_its_line_panics() {
    Rope::from("ab\ncd").point_to_offset(Point::new(0, 3));
}

#[test]
#[should_panic(expected = "inside a char")]
fn half_a_surrogate_pair_panics() {
    Rope::from("𝄞").utf16_to_offset(1);
}
