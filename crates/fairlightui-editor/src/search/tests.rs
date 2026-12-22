//! Finding a text against the same search of the whole text as one
//! `String`, on ropes long enough that matches go across their chunks.

// A list of one match is a list of one range, which is what is meant.
#![allow(clippy::single_range_in_vec_init)]

use super::*;
use rmx::proptest::prelude::*;

/// What `query` finds of `text` starting in `within`, searching the
/// `String` from `within.start` on.
fn model(query: &Query, text: &str, within: Range<usize>) -> Vec<Range<usize>> {
    query.re.find_iter(&text[within.start..]).map(|m| within.start + m.start()..within.start + m.end()).take_while(|m| m.start < within.end).collect()
}

/// Text of few letters, cased both ways, and chars of two and three bytes,
/// one of them the Kelvin sign, which is a `k` in any case.
fn text() -> impl Strategy<Value = String> {
    prop::collection::vec(prop::sample::select(vec!["a", "b", "A", "B", "é", "É", "\u{212a}", "k", "\n", "ab"]), 0..1500)
        .prop_map(|parts| parts.concat())
}

fn query() -> impl Strategy<Value = String> {
    prop::collection::vec(prop::sample::select(vec!["a", "b", "A", "é", "É", "k", "K"]), 1..5).prop_map(|parts| parts.concat())
}

/// A char boundary of `text` at about `at` of the way through it.
fn boundary(text: &str, at: f64) -> usize {
    let mut i = (text.len() as f64 * at) as usize;
    while !text.is_char_boundary(i) {
        i -= 1;
    }
    i
}

proptest! {
    #[test]
    fn a_search_finds_what_searching_the_whole_string_does(text in text(), q in query(), a in 0.0..1.0f64, b in 0.0..1.0f64) {
        let rope = Rope::from(text.as_str());
        let query = Query::new(&q).expect("not empty");
        let (a, b) = (boundary(&text, a.min(b)), boundary(&text, a.max(b)));
        prop_assert_eq!(query.matches(&rope, 0..text.len()), model(&query, &text, 0..text.len()));
        prop_assert_eq!(query.matches(&rope, a..b), model(&query, &text, a..b));
        let all = model(&query, &text, 0..text.len());
        let after = model(&query, &text, a..text.len()).into_iter().next().or_else(|| all.first().cloned());
        prop_assert_eq!(query.next(&rope, a), after);
        let before = model(&query, &text, 0..a).pop().or_else(|| model(&query, &text, a..text.len()).pop());
        prop_assert_eq!(query.previous(&rope, a), before);
    }
}

#[test]
fn a_query_in_small_letters_finds_any_case_and_one_with_a_capital_its_own() {
    let rope = Rope::from("Stack stack STACK");
    let found = |q: &str| Query::new(q).unwrap().matches(&rope, 0..rope.len());
    assert_eq!(found("stack"), [0..5, 6..11, 12..17]);
    assert_eq!(found("Stack"), [0..5]);
    // Written as it is, not as a pattern.
    assert_eq!(Query::new("a.c").unwrap().matches(&Rope::from("abc a.c"), 0..7), [4..7]);
}

#[test]
fn a_query_is_one_line_and_not_nothing() {
    assert!(Query::new("").is_none());
    assert!(Query::new("\nstack").is_none());
    assert_eq!(Query::new("stack\nrow").unwrap().text(), "stack");
}

#[test]
fn next_and_previous_go_round() {
    let rope = Rope::from("x ab x ab x");
    let q = Query::new("ab").unwrap();
    assert_eq!(q.next(&rope, 0), Some(2..4));
    assert_eq!(q.next(&rope, 3), Some(7..9), "after the start of one");
    assert_eq!(q.next(&rope, 8), Some(2..4), "round to the first");
    assert_eq!(q.previous(&rope, 7), Some(2..4));
    assert_eq!(q.previous(&rope, 2), Some(7..9), "round to the last");
    assert_eq!(Query::new("zz").unwrap().next(&rope, 0), None);
}
