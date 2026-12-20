//! The buffer against a model that keeps every char ever inserted, in
//! order, with the edit that inserted it and the edit that last deleted
//! it: what the buffer's fragments are, a char at a time and in O(n).
//!
//! Undo is checked twice over: the model's text after an undo must be the
//! text before the transaction undone, and the buffer's must be the
//! model's. Anchors are checked by what they are and where they resolve,
//! after every operation, and in snapshots taken along the way.

use super::*;
use rmx::proptest::prelude::*;

const ALPHABET: &[&str] = &["a", "b", "\n", "\r", "\r\n", "é", "€", "𝄞", "\u{301}", "👍"];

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

#[derive(Clone, Debug)]
struct Char {
    insertion: EditId,
    offset: usize,
    ch: char,
    deleted_by: Option<EditId>,
}

#[derive(Clone, Debug)]
struct ModelTransaction {
    edits: Vec<EditId>,
    before: String,
    after: String,
}

#[derive(Clone, Debug, Default)]
struct Model {
    chars: Vec<Char>,
    undone: Vec<bool>,
    undo: Vec<ModelTransaction>,
    redo: Vec<ModelTransaction>,
    open: Option<(usize, ModelTransaction)>,
}

impl Model {
    fn new(text: &str) -> Self {
        let chars = text.char_indices().map(|(offset, ch)| Char { insertion: 0, offset, ch, deleted_by: None }).collect();
        Model { chars, undone: vec![false], ..Model::default() }
    }

    fn visible(&self, c: &Char) -> bool {
        !self.undone[c.insertion as usize] && c.deleted_by.is_none_or(|d| self.undone[d as usize])
    }

    fn text(&self) -> String {
        self.chars.iter().filter(|c| self.visible(c)).map(|c| c.ch).collect()
    }

    fn hidden(&self) -> String {
        self.chars.iter().filter(|c| !self.visible(c)).map(|c| c.ch).collect()
    }

    /// Each char with the visible bytes before it.
    fn placed(&self) -> Vec<(usize, &Char)> {
        let mut at = 0;
        self.chars
            .iter()
            .map(|c| {
                let here = at;
                if self.visible(c) {
                    at += c.ch.len_utf8();
                }
                (here, c)
            })
            .collect()
    }

    fn edit(&mut self, range: Range<usize>, text: &str) {
        if range.is_empty() && text.is_empty() {
            return;
        }
        let e = self.undone.len() as EditId;
        let before = self.text();
        // New text goes just after the visible char before the range, or
        // first of all.
        let mut at = 0;
        for (i, (start, c)) in self.placed().into_iter().enumerate() {
            if self.visible(c) && start + c.ch.len_utf8() == range.start {
                at = i + 1;
            }
        }
        let deleting: Vec<usize> = self
            .placed()
            .into_iter()
            .enumerate()
            .filter(|(_, (start, c))| self.visible(c) && range.contains(start))
            .map(|(i, _)| i)
            .collect();
        for i in deleting {
            self.chars[i].deleted_by = Some(e);
        }
        let new = text.char_indices().map(|(offset, ch)| Char { insertion: e, offset, ch, deleted_by: None });
        self.chars.splice(at..at, new);
        self.undone.push(false);
        self.redo.clear();
        let after = self.text();
        match &mut self.open {
            Some((_, t)) => {
                t.edits.push(e);
                t.after = after;
            }
            None => self.undo.push(ModelTransaction { edits: vec![e], before, after }),
        }
    }

    fn start_transaction(&mut self) {
        match &mut self.open {
            Some((depth, _)) => *depth += 1,
            None => {
                let text = self.text();
                self.open = Some((1, ModelTransaction { edits: Vec::new(), before: text.clone(), after: text }));
            }
        }
    }

    fn end_transaction(&mut self) -> bool {
        let (depth, _) = self.open.as_mut().unwrap();
        *depth -= 1;
        if *depth > 0 {
            return false;
        }
        let (_, t) = self.open.take().unwrap();
        if t.edits.is_empty() {
            return false;
        }
        self.undo.push(t);
        true
    }

    fn undo(&mut self) -> bool {
        let Some(t) = self.undo.pop() else { return false };
        assert_eq!(self.text(), t.after, "the text undone from is the text the transaction left");
        for &e in &t.edits {
            self.undone[e as usize] = true;
        }
        assert_eq!(self.text(), t.before, "undo brings back the text before the transaction");
        self.redo.push(t);
        true
    }

    fn redo(&mut self) -> bool {
        let Some(t) = self.redo.pop() else { return false };
        assert_eq!(self.text(), t.before);
        for &e in &t.edits {
            self.undone[e as usize] = false;
        }
        assert_eq!(self.text(), t.after, "redo brings back the text after the transaction");
        self.undo.push(t);
        true
    }

    fn anchor_at(&self, offset: usize, bias: Bias) -> Anchor {
        let placed = self.placed();
        let len = self.text().len();
        match bias {
            Bias::Left if offset == 0 => Anchor::START,
            Bias::Right if offset == len => Anchor::END,
            Bias::Left => {
                let (_, c) = placed
                    .iter()
                    .find(|(start, c)| self.visible(c) && start + c.ch.len_utf8() == offset)
                    .expect("a char before");
                Anchor(Place::In { insertion: c.insertion, offset: c.offset + c.ch.len_utf8(), bias })
            }
            Bias::Right => {
                let (_, c) = placed.iter().find(|(start, c)| self.visible(c) && *start == offset).expect("a char after");
                Anchor(Place::In { insertion: c.insertion, offset: c.offset, bias })
            }
        }
    }

    fn offset_of(&self, anchor: &Anchor) -> usize {
        match anchor.0 {
            Place::Start => 0,
            Place::End => self.text().len(),
            Place::In { insertion, offset, bias } => {
                let placed = self.placed();
                let (start, c) = placed
                    .iter()
                    .find(|(_, c)| {
                        c.insertion == insertion
                            && match bias {
                                Bias::Left => c.offset + c.ch.len_utf8() == offset,
                                Bias::Right => c.offset == offset,
                            }
                    })
                    .expect("the anchor's char");
                match bias {
                    Bias::Left if self.visible(c) => start + c.ch.len_utf8(),
                    _ => *start,
                }
            }
        }
    }
}

#[derive(Clone, Debug)]
enum Op {
    Edit(usize, usize, String),
    Undo,
    Redo,
    Start,
    End,
    Anchor(usize, Bias),
    Snapshot,
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        6 => (any::<usize>(), 0..12usize, text(8)).prop_map(|(a, n, t)| Op::Edit(a, n, t)),
        2 => (any::<usize>(), 0..40usize).prop_map(|(a, n)| Op::Edit(a, n, String::new())),
        2 => Just(Op::Undo),
        1 => Just(Op::Redo),
        1 => Just(Op::Start),
        1 => Just(Op::End),
        3 => (any::<usize>(), prop_oneof![Just(Bias::Left), Just(Bias::Right)]).prop_map(|(a, b)| Op::Anchor(a, b)),
        1 => Just(Op::Snapshot),
    ]
}

fn agree(buffer: &Buffer, model: &Model, anchors: &[Anchor]) {
    if let Err(e) = buffer.check() {
        panic!("{e}\n{buffer:?}");
    }
    assert_eq!(buffer.text().to_string(), model.text());
    assert_eq!(buffer.snapshot.hidden.to_string(), model.hidden());
    for a in anchors {
        assert_eq!(buffer.offset_of(a), model.offset_of(a), "{a:?}");
    }
}

/// Run `ops` against the buffer and the model, checking after each.
fn run(start: &str, ops: &[Op]) {
    let mut buffer = Buffer::new(start);
    let mut model = Model::new(start);
    let mut anchors = Vec::new();
    let mut snapshots = Vec::new();
    let mut version = buffer.version();
    for op in ops {
        let s = model.text();
        match op {
            Op::Edit(a, n, t) => {
                let a = boundary(&s, *a);
                let b = boundary(&s, (a + n).min(s.len()));
                buffer.edit(a..b, t);
                model.edit(a..b, t);
                assert!(buffer.version() > version || a == b && t.is_empty());
            }
            Op::Undo if model.open.is_none() => {
                assert_eq!(buffer.undo().is_some(), model.undo());
            }
            Op::Redo if model.open.is_none() => {
                assert_eq!(buffer.redo().is_some(), model.redo());
            }
            Op::Undo | Op::Redo => {}
            Op::Start => {
                buffer.start_transaction();
                model.start_transaction();
            }
            Op::End if model.open.is_some() => {
                assert_eq!(buffer.end_transaction().is_some(), model.end_transaction());
            }
            Op::End => {}
            Op::Anchor(a, bias) => {
                let a = boundary(&s, *a);
                let anchor = buffer.anchor_at(a, *bias);
                assert_eq!(anchor, model.anchor_at(a, *bias), "at {a} by {bias:?}");
                assert_eq!(buffer.offset_of(&anchor), a);
                anchors.push(anchor);
            }
            Op::Snapshot => {
                let at: Vec<usize> = anchors.iter().map(|a| buffer.offset_of(a)).collect();
                snapshots.push((buffer.snapshot(), s.clone(), anchors.clone(), at));
            }
        }
        assert!(buffer.version() >= version);
        version = buffer.version();
        agree(&buffer, &model, &anchors);
    }
    for (snapshot, text, anchors, at) in &snapshots {
        assert_eq!(snapshot.text().to_string(), *text);
        let now: Vec<usize> = anchors.iter().map(|a| snapshot.offset_of(a)).collect();
        assert_eq!(now, *at, "anchors in a snapshot stay where they were");
    }
}

/// `PROPTEST_CASES` if set, for long runs; else fewer, shorter cases
/// under Miri, which runs a case in seconds.
fn cases() -> u32 {
    std::env::var("PROPTEST_CASES").ok().and_then(|n| n.parse().ok()).unwrap_or(if cfg!(miri) { 4 } else { 256 })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(cases()))]

    #[test]
    fn a_buffer_is_its_model(start in text(40), ops in prop::collection::vec(op(), 0..if cfg!(miri) { 12 } else { 80 })) {
        run(&start, &ops);
    }

    /// Undoing everything gets back the text the buffer began with, and
    /// redoing everything the text it reached; anchors made at the start
    /// are where they began.
    #[test]
    fn undo_all_and_redo_all(start in text(40), edits in prop::collection::vec((any::<usize>(), 0..12usize, text(8)), 1..30)) {
        let mut buffer = Buffer::new(&start);
        let anchors: Vec<Anchor> = (0..=start.len())
            .filter(|&i| start.is_char_boundary(i))
            .flat_map(|i| [buffer.anchor_before(i), buffer.anchor_after(i)])
            .collect();
        let at: Vec<usize> = anchors.iter().map(|a| buffer.offset_of(a)).collect();
        for (a, n, t) in &edits {
            let s = buffer.text().to_string();
            let a = boundary(&s, *a);
            buffer.edit(a..boundary(&s, (a + n).min(s.len())), t);
        }
        let end = buffer.text().to_string();
        while buffer.undo().is_some() {}
        prop_assert_eq!(buffer.text().to_string(), start);
        let back: Vec<usize> = anchors.iter().map(|a| buffer.offset_of(a)).collect();
        prop_assert_eq!(back, at);
        while buffer.redo().is_some() {}
        prop_assert_eq!(buffer.text().to_string(), end);
        buffer.check().unwrap();
    }
}

#[test]
fn anchors_move_with_edits() {
    let mut b = Buffer::new("hello world");
    let before = b.anchor_before(5);
    let after = b.anchor_after(5);
    b.insert(5, ",");
    assert_eq!(b.text(), &"hello, world");
    assert_eq!((b.offset_of(&before), b.offset_of(&after)), (5, 6));
    b.insert(0, ">> ");
    assert_eq!((b.offset_of(&before), b.offset_of(&after)), (8, 9));
    b.delete(0..9);
    assert_eq!(b.text(), &" world");
    assert_eq!((b.offset_of(&before), b.offset_of(&after)), (0, 0));
    b.undo();
    assert_eq!((b.offset_of(&before), b.offset_of(&after)), (8, 9));
}

#[test]
fn transactions_undo_as_one() {
    let mut b = Buffer::new("abc");
    b.start_transaction();
    b.insert(3, "d");
    b.start_transaction();
    b.insert(4, "e");
    assert_eq!(b.end_transaction(), None);
    b.delete(0..1);
    let t = b.end_transaction().expect("a transaction with edits");
    b.insert(0, "x");
    assert_eq!(b.text(), &"xbcde");
    assert_ne!(b.undo(), Some(t));
    assert_eq!(b.undo(), Some(t));
    assert_eq!(b.text(), &"abc");
    assert_eq!(b.redo(), Some(t));
    assert_eq!(b.text(), &"bcde");
    b.insert(0, "y");
    assert_eq!(b.redo(), None, "an edit drops the redo");
    b.check().unwrap();
}

#[test]
fn empty_transactions_are_not_kept() {
    let mut b = Buffer::new("abc");
    b.start_transaction();
    b.edit(1..1, "");
    assert_eq!(b.end_transaction(), None);
    assert_eq!(b.undo(), None);
}

#[test]
#[should_panic(expected = "not a char boundary")]
fn anchors_inside_a_char_panic() {
    Buffer::new("é").anchor_before(1);
}

#[test]
#[should_panic(expected = "an anchor of this buffer")]
fn anchors_of_another_buffer_panic() {
    let mut a = Buffer::new("");
    a.insert(0, "abc");
    let anchor = a.anchor_after(1);
    Buffer::new("abc").offset_of(&anchor);
}
