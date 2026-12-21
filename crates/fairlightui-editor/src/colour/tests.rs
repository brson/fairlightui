//! Colours against a text whose every byte says which colour it is in.

use super::*;
use fairlightui_buffer::Buffer;
use rmx::proptest::prelude::*;
use std::time::Duration;

const RED: Color = Color::hex(0xff0000);

/// Every run of digits, in red.
struct Digits;

impl Colouring for Digits {
    fn colour(&self, text: &Rope) -> Vec<(Range<usize>, Color)> {
        let text = text.to_string();
        let mut out = Vec::new();
        let mut start = None;
        for (i, c) in text.char_indices().chain([(text.len(), ' ')]) {
            match (c.is_ascii_digit(), start) {
                (true, None) => start = Some(i),
                (false, Some(s)) => {
                    out.push((s..i, RED));
                    start = None;
                }
                _ => {}
            }
        }
        out
    }
}

fn ranges(colours: Vec<(Range<usize>, Color)>) -> Vec<Range<usize>> {
    colours.into_iter().map(|(r, _)| r).collect()
}

#[test]
fn colours_stay_on_their_text_and_take_in_what_is_typed_inside_them() {
    let mut b = Buffer::new("ab 123 cd 45");
    let c = Colours::of(&Digits, &b);
    let all = |c: &Colours, b: &Buffer| ranges(c.within(b, 0..b.len()));
    assert_eq!(all(&c, &b), [3..6, 10..12]);
    // Typed before a word, or at either edge of it, is not in its colour.
    b.insert(0, "xx");
    b.insert(5, "y");
    b.insert(9, "z");
    assert_eq!(b.text().to_string(), "xxab y123z cd 45");
    assert_eq!(all(&c, &b), [6..9, 14..16]);
    // Typed inside it is.
    b.insert(7, "q");
    assert_eq!(all(&c, &b), [6..10, 15..17]);
    // Deleted, it is gone.
    b.delete(6..10);
    assert_eq!(all(&c, &b), [11..13]);
    b.undo();
    assert_eq!(all(&c, &b), [6..10, 15..17]);
    // Asked for part of the text, the colours are cut to it.
    assert_eq!(ranges(c.within(&b, 7..16)), [7..10, 15..16]);
    assert_eq!(ranges(c.within(&b, 10..15)), Vec::<Range<usize>>::new());
}

#[test]
fn a_colourer_colours_the_latest_text_on_its_thread() {
    let (tx, rx) = mpsc::channel();
    let mut colourer = Colourer::new(Digits, move |c| tx.send(c).unwrap());
    let mut b = Buffer::new("1 2");
    colourer.ask(&b);
    let c = rx.recv_timeout(Duration::from_secs(10)).expect("colours");
    assert_eq!((c.version(), ranges(c.within(&b, 0..b.len()))), (b.version(), vec![0..1, 2..3]));
    // The same version is not coloured twice.
    colourer.ask(&b);
    b.insert(3, "4");
    colourer.ask(&b);
    let c = rx.recv_timeout(Duration::from_secs(10)).expect("colours");
    assert_eq!((c.version(), ranges(c.within(&b, 0..b.len()))), (b.version(), vec![0..1, 2..4]));
    assert!(rx.recv_timeout(Duration::from_millis(50)).is_err());
}

#[derive(Clone, Debug)]
enum Op {
    Insert(usize, String),
    Delete(usize, usize),
    Undo,
    Redo,
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        (any::<usize>(), "[0-9a ]{1,4}").prop_map(|(at, s)| Op::Insert(at, s)),
        (any::<usize>(), 1..6usize).prop_map(|(at, n)| Op::Delete(at, n)),
        Just(Op::Undo),
        Just(Op::Redo),
    ]
}

/// The runs of bytes in the same colour, by `tags`.
fn runs(tags: &[Option<usize>]) -> Vec<Range<usize>> {
    let mut out: Vec<Range<usize>> = Vec::new();
    for (i, t) in tags.iter().enumerate() {
        match (t, out.last_mut()) {
            (Some(t), Some(r)) if r.end == i && tags[r.start] == Some(*t) => r.end = i + 1,
            (Some(_), _) => out.push(i..i + 1),
            (None, _) => {}
        }
    }
    out
}

/// A byte of the text as the model has it: the colour it is in, by
/// which run of colour it was made in, and whether it has been deleted.
#[derive(Clone, Copy)]
struct Byte {
    id: usize,
    tag: Option<usize>,
    visible: bool,
}

/// Where a byte inserted at `at` goes among `bytes`, deleted ones included:
/// right after the visible byte before it, so ahead of any deleted there,
/// as the buffer puts it.
fn index_of(bytes: &[Byte], at: usize) -> usize {
    if at == 0 {
        return 0;
    }
    bytes.iter().enumerate().filter(|(_, b)| b.visible).nth(at - 1).expect("a byte before").0 + 1
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    /// Each byte of the text carries the colour it was made in, deleted or
    /// not, and a byte typed takes the colour of those on both sides of it
    /// if they share one.
    #[test]
    fn colours_are_where_their_text_went(text in "[0-9a ]{0,40}", ops in prop::collection::vec(op(), 0..30)) {
        let mut b = Buffer::new(&text);
        let colours = Colours::of(&Digits, &b);
        let mut bytes: Vec<Byte> = (0..text.len()).map(|id| Byte { id, tag: None, visible: true }).collect();
        // What each edit to be undone, and to be redone, showed and hid.
        let (mut undo, mut redo): (Vec<(Vec<usize>, Vec<usize>)>, Vec<(Vec<usize>, Vec<usize>)>) = Default::default();
        let flip = |bytes: &mut [Byte], (shown, hidden): &(Vec<usize>, Vec<usize>), back: bool| {
            for b in bytes.iter_mut() {
                if shown.contains(&b.id) {
                    b.visible = !back;
                }
                if hidden.contains(&b.id) {
                    b.visible = back;
                }
            }
        };
        for (k, r) in ranges(Digits.colour(b.text())).into_iter().enumerate() {
            bytes[r].iter_mut().for_each(|b| b.tag = Some(k));
        }
        let tags = |bytes: &[Byte]| bytes.iter().filter(|b| b.visible).map(|b| b.tag).collect::<Vec<_>>();
        for op in ops {
            match op {
                Op::Insert(at, s) => {
                    let at = at % (b.len() + 1);
                    let i = index_of(&bytes, at);
                    let tag = match (i.checked_sub(1).map(|i| bytes[i].tag), bytes.get(i)) {
                        (Some(Some(l)), Some(Byte { tag: Some(r), .. })) if l == *r => Some(l),
                        _ => None,
                    };
                    b.insert(at, &s);
                    let ids: Vec<usize> = (bytes.len()..bytes.len() + s.len()).collect();
                    bytes.splice(i..i, ids.iter().map(|&id| Byte { id, tag, visible: true }));
                    undo.push((ids, Vec::new()));
                    redo.clear();
                }
                Op::Delete(at, n) => {
                    let at = at % (b.len() + 1);
                    let end = (at + n).min(b.len());
                    if at == end {
                        continue;
                    }
                    b.delete(at..end);
                    let gone: Vec<usize> = bytes.iter().filter(|b| b.visible).skip(at).take(end - at).map(|b| b.id).collect();
                    flip(&mut bytes, &(Vec::new(), gone.clone()), false);
                    undo.push((Vec::new(), gone));
                    redo.clear();
                }
                Op::Undo => {
                    prop_assert_eq!(b.undo().is_some(), !undo.is_empty());
                    if let Some(e) = undo.pop() {
                        flip(&mut bytes, &e, true);
                        redo.push(e);
                    }
                }
                Op::Redo => {
                    prop_assert_eq!(b.redo().is_some(), !redo.is_empty());
                    if let Some(e) = redo.pop() {
                        flip(&mut bytes, &e, false);
                        undo.push(e);
                    }
                }
            }
            prop_assert_eq!(ranges(colours.within(&b, 0..b.len())), runs(&tags(&bytes)), "{:?}", b.text().to_string());
        }
        // Any part of the text is the whole cut to it.
        let whole = runs(&tags(&bytes));
        for start in 0..=b.len() {
            for end in start..=b.len() {
                let cut: Vec<_> = whole
                    .iter()
                    .map(|r| r.start.max(start)..r.end.min(end))
                    .filter(|r| !r.is_empty())
                    .collect();
                prop_assert_eq!(ranges(colours.within(&b, start..end)), cut);
            }
        }
    }
}
