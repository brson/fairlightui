//! Text that keeps its history: anchors that move with edits, and undo.
//!
//! The text is a sequence of fragments, each a run of one edit's inserted
//! text, in a [`SumTree`]. A deletion does not remove fragments but hides
//! them, so every byte ever inserted keeps a place in the sequence. That
//! gives both things this module is for:
//!
//! - An [`Anchor`] names a byte by the edit that inserted it and where in
//!   that edit's text it is, which no later edit changes. Finding it again
//!   is two seeks, O(log n), however old it is; an anchor in text since
//!   deleted is where that text was, and is back inside it if an undo
//!   brings the text back.
//! - Undoing an edit hides what it inserted and shows what it deleted, and
//!   redoing it does the reverse. Nothing is copied to make an undo
//!   possible, and nothing is worked out again from the text.
//!
//! Hidden text is kept in a rope of its own, in fragment order, so that
//! the visible text is a [`Rope`] to read as it is, and moving a fragment
//! between the two is a cut from one rope and a paste into the other.
//!
//! Fragments are found by a label, a number that grows along them,
//! through a second tree from each edit's text, in pieces, to the labels
//! of the fragments holding them. This is the design of Zed's text buffer,
//! less what it needs for collaboration: here there is one writer, and
//! history is linear, so an edit is either done or undone. Zed's
//! fragment ids are dense, a new one always made between two others at
//! the cost of growing longer; here labels are numbers, and when two have
//! no room between them their neighbourhood is labelled again, spread
//! out, as order-maintenance structures do.

use std::fmt;
use std::ops::{Deref, Range};

use fairlightui_sumtree::{Bias, Dimension, Item, SumTree, Summary};

use crate::rope::Rope;

/// An edit, by the order it was made in. The text a buffer starts with is
/// edit 0.
type EditId = u32;

/// Labels are below 2^`BITS`.
///
/// Under test, 2^16, so that labelling again happens all the time; which
/// holds about 300 fragments, more than any test makes.
#[cfg(not(any(test, fuzzing)))]
const BITS: u32 = 64;
#[cfg(any(test, fuzzing))]
const BITS: u32 = 16;

/// The most fragments an aligned range of 2^`i` labels may hold after it is
/// labelled again: (2/T)^i, for T = 1.4. A range twice the size may be a
/// little denser, which is what bounds the work: Bender, Cole, Demaine,
/// Farach-Colton and Zito, "Two simplified algorithms for maintaining
/// order in a list" (2002). All 2^64 labels hold 8.6 billion fragments.
fn capacity(i: u32) -> f64 {
    (2.0f64 / 1.4).powi(i as i32)
}

/// A run of one edit's inserted text: where it is in that text, and
/// whether it is shown.
#[derive(Clone, Debug)]
struct Fragment {
    /// Greater than every label before it; never 0.
    label: u64,
    /// The edit that inserted it.
    insertion: EditId,
    /// Where in that edit's text it starts, in bytes.
    offset: usize,
    len: usize,
    visible: bool,
    /// The last edit to delete it. Hidden unless that edit is undone.
    deleted_by: Option<EditId>,
}

impl Fragment {
    /// Whether the edit before `e` made it or hid it.
    fn touched_just_before(&self, e: EditId) -> bool {
        e.checked_sub(1).is_some_and(|d| self.insertion == d || self.deleted_by == Some(d))
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
struct FragmentSummary {
    count: usize,
    visible: usize,
    deleted: usize,
    /// The label of the last fragment, which is the greatest.
    last_label: u64,
}

impl Summary for FragmentSummary {
    fn add(&mut self, other: &Self) {
        self.count += other.count;
        self.visible += other.visible;
        self.deleted += other.deleted;
        if other.count > 0 {
            self.last_label = other.last_label;
        }
    }
}

impl Item for Fragment {
    type Summary = FragmentSummary;

    fn summary(&self) -> FragmentSummary {
        FragmentSummary {
            count: 1,
            visible: if self.visible { self.len } else { 0 },
            deleted: if self.visible { 0 } else { self.len },
            last_label: self.label,
        }
    }
}

/// Bytes of visible text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Visible(usize);

/// Bytes of hidden text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Hidden(usize);

/// Fragments.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Index(usize);

/// The label of the last fragment, or 0 before the first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Label(u64);

impl Dimension<FragmentSummary> for Visible {
    fn add_summary(&mut self, s: &FragmentSummary) {
        self.0 += s.visible;
    }
}

impl Dimension<FragmentSummary> for Hidden {
    fn add_summary(&mut self, s: &FragmentSummary) {
        self.0 += s.deleted;
    }
}

impl Dimension<FragmentSummary> for Index {
    fn add_summary(&mut self, s: &FragmentSummary) {
        self.0 += s.count;
    }
}

impl Dimension<FragmentSummary> for Label {
    fn add_summary(&mut self, s: &FragmentSummary) {
        if s.count > 0 {
            self.0 = s.last_label;
        }
    }
}

/// Where one fragment's text starts in the text of the edit that inserted
/// it, and which fragment that is. One for every fragment, ordered by
/// edit and then by place in its text.
#[derive(Clone, Debug)]
struct Piece {
    insertion: EditId,
    offset: usize,
    /// The fragment's label.
    fragment: u64,
}

/// The key of the last piece: `(edit, offset)`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
struct PieceKey(Option<(EditId, usize)>);

impl Summary for PieceKey {
    fn add(&mut self, other: &Self) {
        if other.0.is_some() {
            *self = *other;
        }
    }
}

impl Dimension<PieceKey> for PieceKey {
    fn add_summary(&mut self, s: &PieceKey) {
        self.add(s);
    }
}

impl Item for Piece {
    type Summary = PieceKey;

    fn summary(&self) -> PieceKey {
        PieceKey(Some((self.insertion, self.offset)))
    }
}

/// A place in a buffer's text that edits move: it stays beside the byte it
/// was made beside.
///
/// Made by [`Snapshot::anchor_before`], which sticks to the byte before the
/// place, so text inserted at it goes after the anchor, or by
/// [`Snapshot::anchor_after`], which sticks to the byte after, so text
/// inserted there goes before it. When its byte is deleted it is where
/// the byte was, and when an undo brings the byte back it is beside it
/// again. An anchor is good in every later snapshot of the buffer it was
/// made in, and in no other buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Anchor(Place);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Place {
    Start,
    End,
    /// Before (`Bias::Left`) or after (`Bias::Right`) byte `offset` of the
    /// text edit `insertion` inserted: stuck to the byte before `offset`,
    /// or to the one at it.
    In { insertion: EditId, offset: usize, bias: Bias },
}

impl Anchor {
    /// The start of the text, whatever is inserted there.
    pub const START: Anchor = Anchor(Place::Start);
    /// The end of the text, whatever is inserted there.
    pub const END: Anchor = Anchor(Place::End);
}

/// A buffer's text and its fragments, at one version. O(1) to clone, and
/// the clone can be read on another thread while the buffer is edited.
#[derive(Clone)]
pub struct Snapshot {
    text: Rope,
    /// The hidden fragments' text, in their order.
    hidden: Rope,
    fragments: SumTree<Fragment>,
    pieces: SumTree<Piece>,
    version: u64,
}

impl Snapshot {
    pub fn text(&self) -> &Rope {
        &self.text
    }

    /// The length of the text in bytes.
    pub fn len(&self) -> usize {
        self.text.len()
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// A count of changes to the text: edits, undos and redos.
    pub fn version(&self) -> u64 {
        self.version
    }

    /// An anchor at `offset` that text inserted there goes after.
    pub fn anchor_before(&self, offset: usize) -> Anchor {
        self.anchor_at(offset, Bias::Left)
    }

    /// An anchor at `offset` that text inserted there goes before.
    pub fn anchor_after(&self, offset: usize) -> Anchor {
        self.anchor_at(offset, Bias::Right)
    }

    /// An anchor at `offset` stuck to the byte before it, `Bias::Left`, or
    /// to the byte after, `Bias::Right`.
    pub fn anchor_at(&self, offset: usize, bias: Bias) -> Anchor {
        assert!(self.text.is_char_boundary(offset), "{offset} is not a char boundary of the text");
        match bias {
            Bias::Left if offset == 0 => return Anchor::START,
            Bias::Right if offset == self.len() => return Anchor::END,
            _ => {}
        }
        // By `Left`, the fragment that ends at or holds `offset`; by
        // `Right`, the one that holds it. Either way a visible one: a
        // hidden fragment is empty in this dimension, so no seek lands on
        // it but one to 0 by `Left`, which is `START`.
        let mut c = self.fragments.cursor::<Visible>();
        c.seek(&Visible(offset), bias);
        let f = c.item().expect("an offset inside the text");
        Anchor(Place::In { insertion: f.insertion, offset: f.offset + offset - c.start().0, bias })
    }

    /// Where `anchor` is now, in bytes.
    pub fn offset_of(&self, anchor: &Anchor) -> usize {
        match anchor.0 {
            Place::Start => 0,
            Place::End => self.len(),
            Place::In { insertion, offset, bias } => {
                let label = self.fragment_holding(insertion, offset, bias);
                let mut c = self.fragments.cursor::<(Label, Visible)>();
                c.seek(&Label(label), Bias::Left);
                let f = c.item().expect("every piece's fragment");
                let Visible(start) = c.start().1;
                if f.visible { start + offset - f.offset } else { start }
            }
        }
    }

    /// The fragment holding the byte of edit `insertion`'s text that an
    /// anchor at `offset` in it sticks to.
    fn fragment_holding(&self, insertion: EditId, offset: usize, bias: Bias) -> u64 {
        // The last piece starting before `offset` (`Left`), or at or
        // before it (`Right`): a seek by the same bias lands just after it.
        let mut c = self.pieces.cursor::<PieceKey>();
        c.seek(&PieceKey(Some((insertion, offset))), bias);
        assert!(c.prev(), "an anchor of this buffer");
        let piece = c.item().expect("the cursor moved back to a piece");
        assert_eq!(piece.insertion, insertion, "an anchor of this buffer");
        piece.fragment
    }

    /// The label of the fragment that starts at `offset` in edit
    /// `insertion`'s text.
    fn label_of(&self, insertion: EditId, offset: usize) -> u64 {
        let mut c = self.pieces.cursor::<PieceKey>();
        c.seek(&PieceKey(Some((insertion, offset))), Bias::Left);
        let piece = c.item().expect("a piece at a fragment's start");
        debug_assert_eq!((piece.insertion, piece.offset), (insertion, offset));
        piece.fragment
    }

    /// The label of the fragment at `index`: 0 before the first, and
    /// 2^`BITS` past the last.
    fn label_at(&self, index: Option<usize>) -> u128 {
        let Some(index) = index else { return 0 };
        let mut c = self.fragments.cursor::<Index>();
        c.seek(&Index(index), Bias::Right);
        c.item().map_or(1 << BITS, |f| f.label.into())
    }

    /// How many fragments have labels below `label`.
    fn count_below(&self, label: u128) -> usize {
        let Ok(label) = u64::try_from(label) else { return self.fragments.summary().count };
        let mut c = self.fragments.cursor::<(Label, Index)>();
        c.seek(&Label(label), Bias::Left);
        c.start().1.0
    }
}

impl fmt::Debug for Snapshot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Snapshot").field("text", &self.text).field("version", &self.version).finish_non_exhaustive()
    }
}

/// A group of edits that undo and redo as one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TransactionId(u32);

#[derive(Debug)]
struct Transaction {
    id: TransactionId,
    edits: Vec<EditId>,
}

#[derive(Debug)]
struct EditRecord {
    /// The bytes it inserted.
    inserted: usize,
    /// The fragments it hid, by where they start in the text of the edit
    /// that inserted them. None of them is cut by a later edit while this
    /// one can still be undone or redone: only visible text is edited, and
    /// once an undo shows them again, the next edit drops the redo.
    deleted: Vec<(EditId, usize)>,
    undone: bool,
}

/// Text to edit, with anchors and undo; see the module's docs.
///
/// Reads go through [`Snapshot`], which a buffer derefs to.
pub struct Buffer {
    snapshot: Snapshot,
    /// Every edit, by [`EditId`].
    edits: Vec<EditRecord>,
    undo: Vec<Transaction>,
    redo: Vec<Transaction>,
    /// The transaction edits go into, and how deeply nested it is.
    open: Option<(usize, Transaction)>,
    next_transaction: u32,
}

impl Deref for Buffer {
    type Target = Snapshot;

    fn deref(&self) -> &Snapshot {
        &self.snapshot
    }
}

impl Buffer {
    pub fn new(text: &str) -> Self {
        let mut fragments = SumTree::new();
        let mut pieces = SumTree::new();
        if !text.is_empty() {
            let label = ((1u128 << BITS) / 2) as u64;
            fragments.push(Fragment { label, insertion: 0, offset: 0, len: text.len(), visible: true, deleted_by: None });
            pieces.push(Piece { insertion: 0, offset: 0, fragment: label });
        }
        Buffer {
            snapshot: Snapshot { text: Rope::from(text), hidden: Rope::new(), fragments, pieces, version: 0 },
            edits: vec![EditRecord { inserted: text.len(), deleted: Vec::new(), undone: false }],
            undo: Vec::new(),
            redo: Vec::new(),
            open: None,
            next_transaction: 0,
        }
    }

    /// This version, to read elsewhere.
    pub fn snapshot(&self) -> Snapshot {
        self.snapshot.clone()
    }

    /// Replace the text in `range` with `text`.
    ///
    /// Goes into the open transaction if there is one, and is a
    /// transaction of its own if not. Drops what could be redone.
    pub fn edit(&mut self, range: Range<usize>, text: &str) {
        let Range { start, end } = range;
        let len = self.len();
        assert!(start <= end && end <= len, "{start}..{end} is not a range of a text of {len} bytes");
        if start == end && text.is_empty() {
            return;
        }
        let e = EditId::try_from(self.edits.len()).expect("fewer than 2^32 edits");
        let removed: String = self.snapshot.text.chunks_in(start..end).collect();
        // Checks that both ends are char boundaries, before anything
        // else is changed.
        self.snapshot.text.replace(start..end, text);

        let s = &mut self.snapshot;
        // The fragments the edit changes: the one holding the byte before
        // `start`, then every one that starts before `end`. Hidden ones
        // among them are kept as they are.
        let mut c = s.fragments.cursor::<(Visible, (Index, Hidden))>();
        if start > 0 {
            c.seek(&Visible(start), Bias::Left);
        }
        let (_, (Index(first), Hidden(hidden_start))) = *c.start();

        // What replaces them. New fragments are labelled 0 until they are
        // given labels below.
        let mut out: Vec<Fragment> = Vec::new();
        let new_text = |out: &mut Vec<Fragment>| {
            if !text.is_empty() {
                out.push(Fragment { label: 0, insertion: e, offset: 0, len: text.len(), visible: true, deleted_by: None });
            }
        };
        if start == 0 {
            new_text(&mut out);
        }
        // The fragment before `start` is changed whatever comes after it.
        let mut holds_start = start > 0;
        while let Some(f) = c.item() {
            let Visible(at) = c.start().0;
            if at >= end && !holds_start {
                break;
            }
            holds_start = false;
            if !f.visible {
                out.push(f.clone());
            } else {
                // Cut where the edit starts and ends, if inside. The first
                // piece keeps the fragment's label, and its piece of text.
                let a = start.saturating_sub(at).min(f.len);
                let b = end.saturating_sub(at).min(f.len);
                let mut label = f.label;
                for (range, visible) in [(0..a, true), (a..b, false), (b..f.len, true)] {
                    if range.is_empty() {
                        continue;
                    }
                    out.push(Fragment {
                        label,
                        insertion: f.insertion,
                        offset: f.offset + range.start,
                        len: range.len(),
                        visible,
                        deleted_by: if visible { f.deleted_by } else { Some(e) },
                    });
                    label = 0;
                    if visible && at + range.end == start {
                        new_text(&mut out);
                    }
                }
            }
            c.next();
        }
        let (_, (Index(past), _)) = *c.start();
        drop(c);

        // The deleted text, into the hidden rope where its fragments are.
        let mut deleted = Vec::new();
        let mut hidden_at = hidden_start;
        let mut removed_at = 0;
        for f in &out {
            if f.visible {
                continue;
            }
            if f.deleted_by == Some(e) {
                deleted.push((f.insertion, f.offset));
                s.hidden.insert(hidden_at, &removed[removed_at..removed_at + f.len]);
                removed_at += f.len;
            }
            hidden_at += f.len;
        }
        debug_assert_eq!(removed_at, removed.len());

        // Labels for the new fragments, between their neighbours' if there
        // is room. If not, the smallest aligned range of labels around them
        // that is sparse enough is labelled again, spread evenly.
        let fresh: Vec<bool> = out.iter().map(|f| f.label == 0).collect();
        let before = s.label_at(first.checked_sub(1));
        let next = {
            let mut c = s.fragments.cursor::<Index>();
            c.seek(&Index(past), Bias::Right);
            c.item().map_or((1 << BITS, false), |f| (f.label.into(), f.touched_just_before(e)))
        };
        let (from, to, window, fresh) = if label_between(&mut out, before, next, e) {
            (first, past, out, fresh)
        } else {
            // Every label the edit keeps is in the range, and the one
            // before it, if any.
            let mut kept = out.iter().zip(&fresh).filter(|(_, fresh)| !**fresh).map(|(f, _)| u128::from(f.label));
            let lowest = if first > 0 { before } else { kept.next().unwrap_or_else(|| s.label_at(Some(past))) };
            let highest = kept.last().unwrap_or(lowest);
            let (from, to, base, size) = (1..=BITS)
                .find_map(|i| {
                    let size = 1u128 << i;
                    let base = lowest & !(size - 1);
                    if highest >= base + size {
                        return None;
                    }
                    let (from, to) = (s.count_below(base), s.count_below(base + size));
                    let n = to - from - (past - first) + out.len();
                    ((n as u128) < size && n as f64 <= capacity(i)).then_some((from, to, base, size))
                })
                .expect("fewer fragments than the labels hold");
            let mut window = Vec::with_capacity(first - from + out.len() + to - past);
            let mut c = s.fragments.cursor::<Index>();
            c.seek(&Index(from), Bias::Right);
            for _ in from..first {
                window.push(c.item().expect("a fragment before the edit").clone());
                c.next();
            }
            window.extend(out);
            c.seek(&Index(past), Bias::Right);
            for _ in past..to {
                window.push(c.item().expect("a fragment after the edit").clone());
                c.next();
            }
            drop(c);
            let fresh: Vec<bool> = (from..first).map(|_| false).chain(fresh).chain((past..to).map(|_| false)).collect();
            let n = window.len() as u128 + 1;
            for (i, (f, &fresh)) in window.iter_mut().zip(&fresh).enumerate() {
                f.label = (base + size * (i as u128 + 1) / n) as u64;
                if !fresh {
                    let key = PieceKey(Some((f.insertion, f.offset)));
                    let after = PieceKey(Some((f.insertion, f.offset + 1)));
                    let piece = Piece { insertion: f.insertion, offset: f.offset, fragment: f.label };
                    s.pieces.splice(&key, &after, Bias::Left, vec![piece]);
                }
            }
            (from, to, window, fresh)
        };
        for (f, _) in window.iter().zip(fresh).filter(|(_, fresh)| *fresh) {
            let key = PieceKey(Some((f.insertion, f.offset)));
            s.pieces.splice(&key, &key, Bias::Left, vec![Piece { insertion: f.insertion, offset: f.offset, fragment: f.label }]);
        }
        s.fragments.splice(&Index(from), &Index(to), Bias::Right, window);
        s.version += 1;

        self.edits.push(EditRecord { inserted: text.len(), deleted, undone: false });
        self.redo.clear();
        match &mut self.open {
            Some((_, t)) => t.edits.push(e),
            None => {
                let id = self.new_transaction_id();
                self.undo.push(Transaction { id, edits: vec![e] });
            }
        }
    }

    pub fn insert(&mut self, at: usize, text: &str) {
        self.edit(at..at, text);
    }

    pub fn delete(&mut self, range: Range<usize>) {
        self.edit(range, "");
    }

    fn new_transaction_id(&mut self) -> TransactionId {
        self.next_transaction += 1;
        TransactionId(self.next_transaction - 1)
    }

    /// Group the edits until the matching [`Buffer::end_transaction`] into
    /// one transaction. Transactions nest: the outermost is the one kept.
    pub fn start_transaction(&mut self) {
        match &mut self.open {
            Some((depth, _)) => *depth += 1,
            None => {
                let id = self.new_transaction_id();
                self.open = Some((1, Transaction { id, edits: Vec::new() }));
            }
        }
    }

    /// Close the innermost open transaction. Closing the outermost returns
    /// its id, unless it made no edits, when there is nothing to undo.
    pub fn end_transaction(&mut self) -> Option<TransactionId> {
        let (depth, _) = self.open.as_mut().expect("an open transaction");
        *depth -= 1;
        if *depth > 0 {
            return None;
        }
        let (_, t) = self.open.take().expect("checked above");
        if t.edits.is_empty() {
            return None;
        }
        let id = t.id;
        self.undo.push(t);
        Some(id)
    }

    /// Undo the last transaction not undone, and say which it was.
    pub fn undo(&mut self) -> Option<TransactionId> {
        assert!(self.open.is_none(), "undo with a transaction open");
        let t = self.undo.pop()?;
        self.set_undone(&t.edits, true);
        let id = t.id;
        self.redo.push(t);
        Some(id)
    }

    /// Redo the last transaction undone since the last edit.
    pub fn redo(&mut self) -> Option<TransactionId> {
        assert!(self.open.is_none(), "redo with a transaction open");
        let t = self.redo.pop()?;
        self.set_undone(&t.edits, false);
        let id = t.id;
        self.undo.push(t);
        Some(id)
    }

    fn visible(&self, f: &Fragment) -> bool {
        !self.edits[f.insertion as usize].undone && f.deleted_by.is_none_or(|d| self.edits[d as usize].undone)
    }

    /// Mark `edits` undone or not, and show or hide every fragment that
    /// changes: those they inserted and those they deleted.
    fn set_undone(&mut self, edits: &[EditId], undone: bool) {
        let mut labels = Vec::new();
        for &e in edits {
            let record = &mut self.edits[e as usize];
            record.undone = undone;
            labels.extend(record.deleted.iter().map(|&(insertion, offset)| self.snapshot.label_of(insertion, offset)));
            let mut c = self.snapshot.pieces.cursor::<PieceKey>();
            c.seek(&PieceKey(Some((e, 0))), Bias::Left);
            while let Some(piece) = c.item().filter(|p| p.insertion == e) {
                labels.push(piece.fragment);
                c.next();
            }
        }
        labels.sort_unstable();
        labels.dedup();
        for label in labels {
            let mut c = self.snapshot.fragments.cursor::<(Label, (Index, (Visible, Hidden)))>();
            c.seek(&Label(label), Bias::Left);
            let f = c.item().expect("a fragment of this buffer");
            let (_, (Index(i), (Visible(at), Hidden(hidden_at)))) = *c.start();
            let visible = self.visible(f);
            if visible == f.visible {
                continue;
            }
            let f = Fragment { visible, ..f.clone() };
            let s = &mut self.snapshot;
            if visible {
                let text: String = s.hidden.chunks_in(hidden_at..hidden_at + f.len).collect();
                s.hidden.delete(hidden_at..hidden_at + f.len);
                s.text.insert(at, &text);
            } else {
                let text: String = s.text.chunks_in(at..at + f.len).collect();
                s.text.delete(at..at + f.len);
                s.hidden.insert(hidden_at, &text);
            }
            s.fragments.splice(&Index(i), &Index(i + 1), Bias::Right, vec![f]);
        }
        self.snapshot.version += 1;
    }

    /// Whether the buffer keeps its invariants, for tests: the trees' and
    /// ropes' own; fragments nonempty, in id order, shown as their edits
    /// say, and as long in all as the two ropes; and a piece for every
    /// fragment, the pieces of every edit covering its text once, in
    /// order.
    pub fn check(&self) -> Result<(), String> {
        let s = &self.snapshot;
        s.text.check()?;
        s.hidden.check()?;
        s.fragments.check()?;
        s.pieces.check()?;
        let fragments: Vec<&Fragment> = s.fragments.iter().collect();
        let (mut visible, mut hidden) = (0, 0);
        for (i, f) in fragments.iter().enumerate() {
            if f.len == 0 {
                return Err(format!("fragment {i} is empty: {f:?}"));
            }
            if f.label == 0 || u128::from(f.label) >= 1 << BITS || i > 0 && fragments[i - 1].label >= f.label {
                return Err(format!("fragment {i}'s label {} is not after the last, or is out of range", f.label));
            }
            if f.visible != self.visible(f) {
                return Err(format!("fragment {i} is shown when it should not be, or not when it should: {f:?}"));
            }
            if f.visible {
                visible += f.len;
            } else {
                hidden += f.len;
            }
        }
        if (visible, hidden) != (s.text.len(), s.hidden.len()) {
            return Err(format!(
                "fragments hold {visible} visible and {hidden} hidden bytes, the ropes {} and {}",
                s.text.len(),
                s.hidden.len()
            ));
        }

        let mut by_key: Vec<(EditId, usize, usize, u64)> =
            fragments.iter().map(|f| (f.insertion, f.offset, f.len, f.label)).collect();
        by_key.sort();
        let pieces: Vec<&Piece> = s.pieces.iter().collect();
        if pieces.len() != by_key.len() {
            return Err(format!("{} pieces for {} fragments", pieces.len(), by_key.len()));
        }
        let mut covered = vec![0; self.edits.len()];
        for (piece, &(insertion, offset, len, label)) in pieces.iter().zip(&by_key) {
            if (piece.insertion, piece.offset, piece.fragment) != (insertion, offset, label) {
                return Err(format!("{piece:?} is not fragment {label} at {offset} in edit {insertion}"));
            }
            if covered[insertion as usize] != offset {
                return Err(format!("edit {insertion}'s text has a gap or an overlap at {offset}"));
            }
            covered[insertion as usize] += len;
        }
        for (e, (record, covered)) in self.edits.iter().zip(covered).enumerate() {
            if record.inserted != covered {
                return Err(format!("edit {e} inserted {} bytes, and its fragments hold {covered}", record.inserted));
            }
        }
        Ok(())
    }
}

/// Label the fragments labelled 0 between the labels of those around them,
/// `low` before all of them and `high` after. False if a run has no room,
/// which may leave some labelled.
///
/// A run's labels are close together, at the end of its room nearest
/// where the next edit is likely to want room again: at the start, after
/// the label before, as typing wants, whose next char goes after this
/// one; or, when the fragment after the run was made or hidden by the
/// edit just before, `e - 1`, at the end, as backspacing wants, whose next
/// deletion goes before this one. So a run of either uses up its room a
/// label at a time, where halving it would use it up in a few dozen.
/// `high` comes with whether the fragment after the last is such a one.
fn label_between(fragments: &mut [Fragment], low: u128, (high, high_recent): (u128, bool), e: EditId) -> bool {
    let mut prev = low;
    let mut i = 0;
    while i < fragments.len() {
        if fragments[i].label != 0 {
            prev = fragments[i].label.into();
            i += 1;
            continue;
        }
        let end = fragments[i..].iter().position(|f| f.label != 0).map_or(fragments.len(), |n| i + n);
        let (next, recent) = fragments.get(end).map_or((high, high_recent), |f| (f.label.into(), f.touched_just_before(e)));
        let m = (end - i) as u128;
        let room = next - prev;
        if room <= m {
            return false;
        }
        let step = (room / (m + 1) >> 12).max(1);
        for (k, f) in fragments[i..end].iter_mut().enumerate() {
            let k = k as u128;
            f.label = if recent { next - step * (m - k) } else { prev + step * (k + 1) } as u64;
        }
        prev = fragments[end - 1].label.into();
        i = end;
    }
    true
}

impl fmt::Debug for Buffer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Buffer")
            .field("text", &self.snapshot.text)
            .field("hidden", &self.snapshot.hidden)
            .field("fragments", &self.snapshot.fragments)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests;
