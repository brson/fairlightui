//! A persistent B-tree whose nodes keep the sum of what is under them.
//!
//! A [`SumTree`] is a sequence of items. Every item has a [`Summary`], and
//! summaries add; every node of the tree keeps the sum of the summaries
//! under it. So any quantity that can be read from a summary and only grows
//! along the sequence -- a [`Dimension`] -- can be sought in O(log n): the
//! line a byte is on, the byte a line starts at, the row on screen a fold
//! begins at. One tree answers all of them, by whichever dimension a call
//! names.
//!
//! The tree is persistent. Nodes are shared by [`Arc`] and copied when
//! written to, so cloning a tree is O(1) and the clone is a snapshot: what
//! is done to one is not seen by the other, and a snapshot can be read on
//! another thread while the original is edited.
//!
//! Edits are made by splitting and joining: [`SumTree::split`] cuts a tree
//! in two at a place in some dimension, and [`SumTree::append`] joins two
//! trees, each along one path from the root. [`SumTree::splice`] replaces
//! a run of items, in the leaf that holds them when it can, which is an
//! editor's usual edit, and by two splits and two appends when it cannot.
//!
//! The design is Zed's `SumTree` (and the tree inside the `crop` rope),
//! written for fairlightui's editor; see `botdocs/plan-code-editor.md`.

use std::cmp::Ordering;
use std::fmt;
use std::sync::Arc;

/// What an item, or a run of items, adds up to.
///
/// `add` must be associative and `Default` its identity: the tree adds
/// summaries in whatever grouping its shape gives, and the answer must not
/// depend on the shape. It need not be commutative. The laws need hold only
/// on the summaries items have and their sums, which are all the tree ever
/// adds; a summary that keeps more than one count may not have them on
/// values no item could have.
pub trait Summary: Clone + Default + fmt::Debug {
    fn add(&mut self, other: &Self);
}

/// One element of a [`SumTree`].
pub trait Item: Clone {
    type Summary: Summary;

    /// This item's summary. Asked once, when the item goes into a tree, and
    /// kept beside it.
    fn summary(&self) -> Self::Summary;
}

/// A quantity summaries add up to: where a place in the tree is, in some
/// unit, which a [`Cursor`] keeps and a seek compares its target with.
///
/// Starts at `Default` and adds the summary of every item before the
/// place. One sought by must never decrease as the place moves right: that
/// is what makes a seek a walk down one path. A seek adds up only the
/// dimension it is by, so a cheap one, as a count of bytes, makes a cheap
/// seek however much a summary holds.
pub trait Dimension<S>: Clone + Default + fmt::Debug {
    fn add_summary(&mut self, summary: &S);
}

/// What a seek can be to, against a cursor that keeps dimension `D`.
///
/// Every dimension that is `Ord` is a target against itself, and against a
/// pair of dimensions whose first it is: a cursor can keep where it is in
/// bytes and in lines both, and be sought by lines.
pub trait SeekTarget<S, D>: fmt::Debug {
    /// How this target compares with `position`.
    fn cmp_to(&self, position: &D) -> Ordering;
}

impl<S, D: Dimension<S> + Ord> SeekTarget<S, D> for D {
    fn cmp_to(&self, position: &D) -> Ordering {
        self.cmp(position)
    }
}

impl<S, D1: Dimension<S> + Ord, D2: Dimension<S>> SeekTarget<S, (D1, D2)> for D1 {
    fn cmp_to(&self, position: &(D1, D2)) -> Ordering {
        self.cmp(&position.0)
    }
}

impl<S, D1: Dimension<S>, D2: Dimension<S>> Dimension<S> for (D1, D2) {
    fn add_summary(&mut self, summary: &S) {
        self.0.add_summary(summary);
        self.1.add_summary(summary);
    }
}

/// Nothing: what a cursor that need not know where it is keeps.
impl<S> Dimension<S> for () {
    fn add_summary(&mut self, _: &S) {}
}

/// Which item a place on the boundary between two items belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Bias {
    /// The item that ends there.
    Left,
    /// The item that starts there.
    Right,
}

#[cfg(not(any(test, fuzzing, sumtree_small)))]
const MIN: usize = 6;
#[cfg(not(any(test, fuzzing, sumtree_small)))]
const MAX: usize = 2 * MIN;
#[cfg(any(test, fuzzing, sumtree_small))]
const MIN: usize = 2;
#[cfg(any(test, fuzzing, sumtree_small))]
const MAX: usize = 2 * MIN;

/// A sequence of items, as a persistent B-tree of their summaries.
///
/// Every leaf is at the same depth. Every node but the root holds between
/// `MIN` and `MAX` children or items; the root holds at most `MAX`, and an
/// internal root at least two. [`SumTree::check`] says whether that holds.
pub struct SumTree<T: Item>(Arc<Node<T>>);

enum Node<T: Item> {
    Leaf {
        summary: T::Summary,
        items: Vec<T>,
        /// Each item's summary, so that a seek reads no item.
        summaries: Vec<T::Summary>,
    },
    Internal {
        height: u8,
        summary: T::Summary,
        children: Vec<SumTree<T>>,
    },
}

impl<T: Item> Clone for SumTree<T> {
    fn clone(&self) -> Self {
        SumTree(Arc::clone(&self.0))
    }
}

impl<T: Item> Clone for Node<T> {
    fn clone(&self) -> Self {
        match self {
            Node::Leaf { summary, items, summaries } => {
                Node::Leaf { summary: summary.clone(), items: items.clone(), summaries: summaries.clone() }
            }
            Node::Internal { height, summary, children } => {
                Node::Internal { height: *height, summary: summary.clone(), children: children.clone() }
            }
        }
    }
}

impl<T: Item> Default for SumTree<T> {
    fn default() -> Self {
        SumTree::new()
    }
}

impl<T: Item + fmt::Debug> fmt::Debug for SumTree<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

impl<T: Item> FromIterator<T> for SumTree<T> {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        SumTree::from_items(iter.into_iter().collect())
    }
}

/// Whether a run whose end compares with a target as `target.cmp_to(end)`
/// says holds the target, by `bias`.
fn reaches(target_to_end: Ordering, bias: Bias) -> bool {
    match bias {
        Bias::Left => target_to_end != Ordering::Greater,
        Bias::Right => target_to_end == Ordering::Less,
    }
}

/// `summary` as dimension `D`.
fn measure<S, D: Dimension<S>>(summary: &S) -> D {
    let mut d = D::default();
    d.add_summary(summary);
    d
}

/// Sizes for `n` things split as evenly as can be into nodes of at most
/// `MAX`. Each is at least `MIN` when there is more than one.
fn even_sizes(n: usize) -> impl Iterator<Item = usize> {
    let k = n.div_ceil(MAX).max(1);
    (0..k).map(move |i| n / k + usize::from(i < n % k))
}

fn sum<'a, S: Summary + 'a>(parts: impl IntoIterator<Item = &'a S>) -> S {
    let mut s = S::default();
    for p in parts {
        s.add(p);
    }
    s
}

impl<T: Item> SumTree<T> {
    pub fn new() -> Self {
        SumTree(Arc::new(Node::Leaf { summary: T::Summary::default(), items: Vec::new(), summaries: Vec::new() }))
    }

    /// The tree of `items`, built from the leaves up in O(n).
    pub fn from_items(items: Vec<T>) -> Self {
        let summaries = items.iter().map(Item::summary).collect();
        SumTree::from_parts(items, summaries)
    }

    /// [`SumTree::from_items`], with the items' summaries known.
    fn from_parts(items: Vec<T>, summaries: Vec<T::Summary>) -> Self {
        if items.is_empty() {
            return SumTree::new();
        }
        let mut items = items.into_iter();
        let mut summaries = summaries.into_iter();
        let mut level: Vec<SumTree<T>> = even_sizes(items.len())
            .map(|n| SumTree::leaf_of(items.by_ref().take(n).collect(), summaries.by_ref().take(n).collect()))
            .collect();
        while level.len() > 1 {
            let mut nodes = level.into_iter();
            level = even_sizes(nodes.len()).map(|n| SumTree::internal(nodes.by_ref().take(n).collect())).collect();
        }
        level.pop().expect("a nonempty level")
    }

    fn leaf(items: Vec<T>) -> Self {
        let summaries = items.iter().map(Item::summary).collect();
        SumTree::leaf_of(items, summaries)
    }

    /// A leaf of `items` whose summaries are already known: an item's
    /// summary may be dear to work out, as a chunk of text's is.
    fn leaf_of(items: Vec<T>, summaries: Vec<T::Summary>) -> Self {
        SumTree(Arc::new(Node::Leaf { summary: sum(&summaries), items, summaries }))
    }

    /// A node over `children`, all of one height, at least two of them.
    fn internal(children: Vec<SumTree<T>>) -> Self {
        debug_assert!(children.len() >= 2);
        SumTree(Arc::new(Node::Internal {
            height: children[0].height() + 1,
            summary: sum(children.iter().map(SumTree::summary)),
            children,
        }))
    }

    /// The tree of `children`, all of one height, as a root: none is the
    /// empty tree, and one is that child.
    fn from_children(mut children: Vec<SumTree<T>>) -> Self {
        match children.len() {
            0 => SumTree::new(),
            1 => children.pop().expect("one child"),
            _ => SumTree::internal(children),
        }
    }

    pub fn is_empty(&self) -> bool {
        matches!(&*self.0, Node::Leaf { items, .. } if items.is_empty())
    }

    /// The sum of every item.
    pub fn summary(&self) -> &T::Summary {
        match &*self.0 {
            Node::Leaf { summary, .. } | Node::Internal { summary, .. } => summary,
        }
    }

    /// The whole tree's extent in dimension `D`.
    pub fn extent<D: Dimension<T::Summary>>(&self) -> D {
        measure(self.summary())
    }

    /// Levels below the root: a tree of one leaf is 0.
    pub fn height(&self) -> u8 {
        match &*self.0 {
            Node::Leaf { .. } => 0,
            Node::Internal { height, .. } => *height,
        }
    }

    /// Whether the two share their root, which a clone does until either
    /// is changed.
    pub fn ptr_eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    pub fn push(&mut self, item: T) {
        self.append(SumTree::leaf(vec![item]));
    }

    /// Put every item of `other` after this tree's.
    ///
    /// The shorter tree is joined to the taller's edge at its own height,
    /// so this is O(the difference in height), and O(log n) at most.
    pub fn append(&mut self, other: SumTree<T>) {
        if other.is_empty() {
            return;
        }
        if self.is_empty() {
            *self = other;
            return;
        }
        if self.height() >= other.height() {
            if let Some(extra) = Arc::make_mut(&mut self.0).push_tree(other) {
                let left = std::mem::take(self);
                *self = SumTree::internal(vec![left, extra]);
            }
        } else {
            let mut right = other;
            let left = std::mem::take(self);
            *self = match Arc::make_mut(&mut right.0).prepend_tree(left) {
                Some(extra) => SumTree::internal(vec![extra, right]),
                None => right,
            };
        }
    }

    /// Cut the tree in two at `target`: what is before the item a seek to
    /// `target` with `bias` lands on, and that item and what follows it.
    ///
    /// Neither half is a copy of the items: both share every node the cut
    /// does not pass through with `self`.
    pub fn split<D: Dimension<T::Summary> + Ord>(&self, target: &D, bias: Bias) -> (SumTree<T>, SumTree<T>) {
        self.split_from(&mut D::default(), target, bias)
    }

    fn split_from<D: Dimension<T::Summary> + Ord>(
        &self,
        start: &mut D,
        target: &D,
        bias: Bias,
    ) -> (SumTree<T>, SumTree<T>) {
        match &*self.0 {
            Node::Leaf { items, summaries, .. } => {
                let k = Self::landing(start, summaries.iter(), target, bias);
                if k == 0 {
                    return (SumTree::new(), self.clone());
                }
                if k == items.len() {
                    return (self.clone(), SumTree::new());
                }
                (
                    SumTree::leaf_of(items[..k].to_vec(), summaries[..k].to_vec()),
                    SumTree::leaf_of(items[k..].to_vec(), summaries[k..].to_vec()),
                )
            }
            Node::Internal { children, .. } => {
                let k = Self::landing(start, children.iter().map(SumTree::summary), target, bias);
                if k == children.len() {
                    return (self.clone(), SumTree::new());
                }
                let (l, r) = children[k].split_from(start, target, bias);
                let mut left = SumTree::from_children(children[..k].to_vec());
                left.append(l);
                let mut right = r;
                right.append(SumTree::from_children(children[k + 1..].to_vec()));
                (left, right)
            }
        }
    }

    /// The index among `parts` that holds `target`, adding those before it
    /// to `start`; `parts`' length when none does.
    fn landing<'a, D: Dimension<T::Summary>, G: SeekTarget<T::Summary, D> + ?Sized>(
        start: &mut D,
        parts: impl Iterator<Item = &'a T::Summary>,
        target: &G,
        bias: Bias,
    ) -> usize
    where
        T::Summary: 'a,
    {
        let mut k = 0;
        for part in parts {
            let mut end = start.clone();
            end.add_summary(part);
            if reaches(target.cmp_to(&end), bias) {
                return k;
            }
            *start = end;
            k += 1;
        }
        k
    }

    /// Replace the items from the one a seek to `from` lands on up to, and
    /// not including, the one a seek to `to` lands on, both by `bias`, with
    /// `items`.
    ///
    /// When the items replaced are all in one leaf and the leaf stays
    /// within its bounds, which is an editor's usual edit, the leaf is
    /// changed where it is: the path down to it is copied if a snapshot
    /// shares it, and its sums made again on the way back up. Otherwise it
    /// is two splits and two appends.
    pub fn splice<D: Dimension<T::Summary> + Ord>(&mut self, from: &D, to: &D, bias: Bias, items: Vec<T>) {
        let summaries = items.iter().map(Item::summary).collect();
        let mut new = Some((items, summaries));
        if Arc::make_mut(&mut self.0).splice_in_place(D::default(), from, to, bias, &mut new, true, true, true) {
            return;
        }
        let (items, summaries) = new.expect("not spliced, so not taken");
        let (mut left, rest) = self.split(from, bias);
        // Measured from the start of the whole tree. If `to` lands before
        // `from` does, it lands on the first item of `rest`, and nothing is
        // replaced but inserted.
        let (_, right) = rest.split_rest(&left, to, bias);
        left.append(SumTree::from_parts(items, summaries));
        left.append(right);
        *self = left;
    }

    /// [`SumTree::split`] of a tree that follows `before`, by a target
    /// measured from the start of `before`.
    fn split_rest<D: Dimension<T::Summary> + Ord>(&self, before: &SumTree<T>, target: &D, bias: Bias) -> (Self, Self) {
        self.split_from(&mut before.extent(), target, bias)
    }

    /// The sum of the items from the one a seek to `from` lands on up to,
    /// and not including, the one a seek to `to` lands on, both by `bias`.
    ///
    /// O(log n): whole subtrees inside the range are taken by their kept
    /// sums, and only the two paths to its ends are walked. Summaries need
    /// not subtract, so this is not the sum to `to` less the sum to `from`.
    pub fn summary_between<D: Dimension<T::Summary> + Ord>(&self, from: &D, to: &D, bias: Bias) -> T::Summary {
        let mut total = T::Summary::default();
        self.sum_between(&mut D::default(), from, to, bias, &mut total);
        total
    }

    /// Add to `total` this node's part of the range, given the sum of
    /// everything before it as `start`, which is left at the node's end.
    /// Returns false once past the range.
    ///
    /// An item is in the range when its end reaches `from` (so it is at or
    /// after the landing for `from`) and does not reach `to`. A child is
    /// in it whole when the sum before it reaches `from` and its end does
    /// not reach `to`.
    fn sum_between<D: Dimension<T::Summary> + Ord>(
        &self,
        start: &mut D,
        from: &D,
        to: &D,
        bias: Bias,
        total: &mut T::Summary,
    ) -> bool {
        match &*self.0 {
            Node::Leaf { summaries, .. } => {
                for s in summaries {
                    start.add_summary(s);
                    if reaches(to.cmp(start), bias) {
                        return false;
                    }
                    if reaches(from.cmp(start), bias) {
                        total.add(s);
                    }
                }
            }
            Node::Internal { children, .. } => {
                for child in children {
                    if reaches(to.cmp(start), bias) {
                        return false;
                    }
                    let mut end = start.clone();
                    end.add_summary(child.summary());
                    if !reaches(from.cmp(&end), bias) {
                        *start = end;
                        continue;
                    }
                    if reaches(from.cmp(start), bias) && !reaches(to.cmp(&end), bias) {
                        total.add(child.summary());
                        *start = end;
                        continue;
                    }
                    if !child.sum_between(start, from, to, bias, total) {
                        return false;
                    }
                }
            }
        }
        true
    }

    /// A cursor on the first item, keeping where it is in dimension `D`.
    pub fn cursor<D: Dimension<T::Summary>>(&self) -> Cursor<'_, T, D> {
        let mut c = Cursor { tree: self, stack: Vec::new(), start: D::default() };
        c.descend_first(&self.0, D::default());
        c
    }

    pub fn iter(&self) -> Iter<'_, T> {
        Iter { cursor: self.cursor() }
    }

    /// The first item's summary, from the summaries kept beside the items.
    fn first_summary(&self) -> &T::Summary {
        let mut node = &*self.0;
        loop {
            match node {
                Node::Leaf { summaries, .. } => return summaries.first().expect("a nonempty node"),
                Node::Internal { children, .. } => node = &children[0].0,
            }
        }
    }

    pub fn first(&self) -> Option<&T> {
        self.cursor::<()>().item()
    }

    pub fn last(&self) -> Option<&T> {
        let mut node = &*self.0;
        loop {
            match node {
                Node::Leaf { items, .. } => return items.last(),
                Node::Internal { children, .. } => node = &children.last()?.0,
            }
        }
    }

    /// Whether the tree keeps its invariants: leaves all at one depth,
    /// nodes within their bounds, every height right, and every summary the
    /// sum of what is under it. For tests, which call it after every
    /// operation; `Err` says what is wrong and where.
    pub fn check(&self) -> Result<(), String>
    where
        T::Summary: PartialEq,
    {
        self.check_node(true, &mut Vec::new())
    }

    fn check_node(&self, root: bool, path: &mut Vec<usize>) -> Result<(), String>
    where
        T::Summary: PartialEq,
    {
        fn fail(path: &[usize], what: String) -> Result<(), String> {
            Err(format!("at {path:?}: {what}"))
        }
        let len = match &*self.0 {
            Node::Leaf { items, .. } => items.len(),
            Node::Internal { children, .. } => children.len(),
        };
        if len > MAX {
            return fail(path, format!("{len} children, more than {MAX}"));
        }
        if !root && len < MIN {
            return fail(path, format!("{len} children, fewer than {MIN}"));
        }
        match &*self.0 {
            Node::Leaf { summary, items, summaries } => {
                if items.len() != summaries.len() {
                    return fail(path, format!("{} items and {} summaries", items.len(), summaries.len()));
                }
                for (i, (item, s)) in items.iter().zip(summaries).enumerate() {
                    if item.summary() != *s {
                        return fail(path, format!("item {i}'s kept summary {s:?} is not its own, {:?}", item.summary()));
                    }
                }
                if *summary != sum(summaries) {
                    return fail(path, format!("summary {summary:?} is not its items' sum, {:?}", sum::<T::Summary>(summaries)));
                }
            }
            Node::Internal { height, summary, children } => {
                if root && children.len() < 2 {
                    return fail(path, "an internal root with one child".into());
                }
                for (i, child) in children.iter().enumerate() {
                    if child.height() + 1 != *height {
                        return fail(path, format!("child {i} of height {} under height {height}", child.height()));
                    }
                    path.push(i);
                    child.check_node(false, path)?;
                    path.pop();
                }
                let total = sum(children.iter().map(SumTree::summary));
                if *summary != total {
                    return fail(path, format!("summary {summary:?} is not its children's sum, {total:?}"));
                }
            }
        }
        Ok(())
    }
}

impl<T: Item> Node<T> {
    fn height(&self) -> u8 {
        match self {
            Node::Leaf { .. } => 0,
            Node::Internal { height, .. } => *height,
        }
    }

    fn summary_mut(&mut self) -> &mut T::Summary {
        match self {
            Node::Leaf { summary, .. } | Node::Internal { summary, .. } => summary,
        }
    }

    /// Sum the children or items again, after they changed.
    fn resum(&mut self) {
        let total = match self {
            Node::Leaf { summaries, .. } => sum(summaries.iter()),
            Node::Internal { children, .. } => sum(children.iter().map(SumTree::summary)),
        };
        *self.summary_mut() = total;
    }

    /// [`SumTree::splice`] in the one leaf that holds what it replaces, if
    /// there is one and the leaf can take `new` and stay within its bounds;
    /// `new` is taken only then. This node starts at `start`. `root` says
    /// whether it is the tree's root; `right_edge`, whether it is on the
    /// tree's right edge, where a landing past its end is past the tree's
    /// end; and `to_next`, whether a seek to `to` that lands past its end
    /// lands on the item just after it, so that what is replaced may run
    /// to its end.
    #[allow(clippy::too_many_arguments)]
    fn splice_in_place<D: Dimension<T::Summary> + Ord>(
        &mut self,
        start: D,
        from: &D,
        to: &D,
        bias: Bias,
        new: &mut Option<(Vec<T>, Vec<T::Summary>)>,
        root: bool,
        right_edge: bool,
        to_next: bool,
    ) -> bool {
        match self {
            Node::Leaf { items, summaries, .. } => {
                let a = SumTree::<T>::landing(&mut start.clone(), summaries.iter(), from, bias);
                let b = SumTree::<T>::landing(&mut start.clone(), summaries.iter(), to, bias).max(a);
                // A landing past the leaf's end may be further than the
                // next leaf's first item.
                if b == summaries.len() && !to_next {
                    return false;
                }
                let added = new.as_ref().expect("taken only by the leaf that splices").0.len();
                let len = items.len() - (b - a) + added;
                if len > MAX || (len < MIN && !root) {
                    return false;
                }
                let (new_items, new_summaries) = new.take().expect("checked above");
                items.splice(a..b, new_items);
                summaries.splice(a..b, new_summaries);
            }
            Node::Internal { children, .. } => {
                let mut child_start = start.clone();
                let mut k = SumTree::<T>::landing(&mut child_start, children.iter().map(SumTree::summary), from, bias);
                let last = children.len() - 1;
                if k > last {
                    // Past the end: an append, to the last leaf.
                    if !right_edge {
                        return false;
                    }
                    k = last;
                    child_start = start;
                    for c in &children[..last] {
                        child_start.add_summary(c.summary());
                    }
                }
                // Whether `to`, if it lands past child `k`, lands on the
                // first item after it.
                let child_to_next = if k == last {
                    to_next
                } else {
                    let mut end = child_start.clone();
                    end.add_summary(children[k].summary());
                    end.add_summary(children[k + 1].first_summary());
                    reaches(to.cmp(&end), bias)
                };
                let child = Arc::make_mut(&mut children[k].0);
                if !child.splice_in_place(child_start, from, to, bias, new, false, right_edge && k == last, child_to_next) {
                    return false;
                }
            }
        }
        self.resum();
        true
    }

    /// Join `other`, no taller than this node, to its right edge. A node
    /// that overflows splits, and its right half comes back for the level
    /// above to take.
    fn push_tree(&mut self, other: SumTree<T>) -> Option<SumTree<T>> {
        if self.height() == other.height() {
            let other = Arc::unwrap_or_clone(other.0);
            return self.merge(other, false);
        }
        let Node::Internal { children, .. } = self else { unreachable!("a leaf is the shortest node") };
        let last = children.last_mut().expect("an internal node has children");
        let extra = Arc::make_mut(&mut last.0).push_tree(other);
        self.take_extra(extra, false)
    }

    /// [`Node::push_tree`], at the left edge.
    fn prepend_tree(&mut self, other: SumTree<T>) -> Option<SumTree<T>> {
        if self.height() == other.height() {
            let other = Arc::unwrap_or_clone(other.0);
            return self.merge(other, true);
        }
        let Node::Internal { children, .. } = self else { unreachable!("a leaf is the shortest node") };
        let first = children.first_mut().expect("an internal node has children");
        let extra = Arc::make_mut(&mut first.0).prepend_tree(other);
        self.take_extra(extra, true)
    }

    /// Take a child split off one below, on the right or, `before`, the
    /// left; and split if that makes too many.
    fn take_extra(&mut self, extra: Option<SumTree<T>>, before: bool) -> Option<SumTree<T>> {
        let Node::Internal { children, .. } = self else { unreachable!() };
        if let Some(extra) = extra {
            if before {
                children.insert(0, extra);
            } else {
                children.push(extra);
            }
        }
        self.overflow(before)
    }

    /// Put `other`'s children with this node's, after them or, `before`,
    /// ahead of them.
    fn merge(&mut self, other: Node<T>, before: bool) -> Option<SumTree<T>> {
        match (&mut *self, other) {
            (Node::Leaf { items, summaries, .. }, Node::Leaf { items: mut oi, summaries: mut os, .. }) => {
                if before {
                    oi.append(items);
                    os.append(summaries);
                    *items = oi;
                    *summaries = os;
                } else {
                    items.append(&mut oi);
                    summaries.append(&mut os);
                }
            }
            (Node::Internal { children, .. }, Node::Internal { children: mut oc, .. }) => {
                if before {
                    oc.append(children);
                    *children = oc;
                } else {
                    children.append(&mut oc);
                }
            }
            _ => unreachable!("merged nodes are of one height"),
        }
        self.overflow(before)
    }

    /// Split a node holding more than `MAX` into two halves, keep one, and
    /// give the other back: the right half, or, `before`, the left.
    fn overflow(&mut self, before: bool) -> Option<SumTree<T>> {
        let len = match self {
            Node::Leaf { items, .. } => items.len(),
            Node::Internal { children, .. } => children.len(),
        };
        if len <= MAX {
            self.resum();
            return None;
        }
        let mid = len / 2;
        let half = match self {
            Node::Leaf { items, summaries, .. } => {
                let (mut ri, mut rs) = (items.split_off(mid), summaries.split_off(mid));
                if before {
                    std::mem::swap(items, &mut ri);
                    std::mem::swap(summaries, &mut rs);
                }
                Node::Leaf { summary: sum(&rs), items: ri, summaries: rs }
            }
            Node::Internal { height, children, .. } => {
                let mut rc = children.split_off(mid);
                if before {
                    std::mem::swap(children, &mut rc);
                }
                Node::Internal { height: *height, summary: sum(rc.iter().map(SumTree::summary)), children: rc }
            }
        };
        self.resum();
        Some(SumTree(Arc::new(half)))
    }
}

/// A place in a [`SumTree`]: on an item, or past the last.
///
/// Keeps where it is in dimension `D`: the summaries of every item before
/// it added up as `D`, which may be the whole summary, a pair of
/// dimensions, or nothing, `()`.
pub struct Cursor<'a, T: Item, D> {
    tree: &'a SumTree<T>,
    /// From the root down to the leaf the cursor is in: each node, the
    /// index taken in it, and where the node starts. Empty past the end.
    stack: Vec<(&'a Node<T>, usize, D)>,
    /// Where this item starts.
    start: D,
}

impl<'a, T: Item, D: Dimension<T::Summary>> Cursor<'a, T, D> {
    /// The item the cursor is on, or `None` past the end.
    pub fn item(&self) -> Option<&'a T> {
        let &(node, i, _) = self.stack.last()?;
        let Node::Leaf { items, .. } = node else { unreachable!("the stack ends at a leaf") };
        Some(&items[i])
    }

    /// The item's summary, kept beside it.
    pub fn item_summary(&self) -> Option<&'a T::Summary> {
        let &(node, i, _) = self.stack.last()?;
        let Node::Leaf { summaries, .. } = node else { unreachable!("the stack ends at a leaf") };
        Some(&summaries[i])
    }

    /// Where this item starts: the whole tree's extent, past the end.
    pub fn start(&self) -> &D {
        &self.start
    }

    /// Where this item ends.
    pub fn end(&self) -> D {
        let mut end = self.start.clone();
        if let Some(s) = self.item_summary() {
            end.add_summary(s);
        }
        end
    }

    /// Go to the item that holds `target`, by `bias`, or past the end if
    /// none does. O(log n), from the root.
    pub fn seek<G: SeekTarget<T::Summary, D> + ?Sized>(&mut self, target: &G, bias: Bias) {
        self.stack.clear();
        let mut start = D::default();
        let mut node = &*self.tree.0;
        loop {
            let node_start = start.clone();
            match node {
                Node::Leaf { summaries, .. } => {
                    let k = SumTree::<T>::landing(&mut start, summaries.iter(), target, bias);
                    if k == summaries.len() {
                        self.past_end();
                    } else {
                        self.stack.push((node, k, node_start));
                        self.start = start;
                    }
                    return;
                }
                Node::Internal { children, .. } => {
                    let k = SumTree::<T>::landing(&mut start, children.iter().map(SumTree::summary), target, bias);
                    if k == children.len() {
                        self.past_end();
                        return;
                    }
                    self.stack.push((node, k, node_start));
                    node = &children[k].0;
                }
            }
        }
    }

    fn past_end(&mut self) {
        self.stack.clear();
        self.start = self.tree.extent();
    }

    /// Push the path to the first item of `node`, which starts at `start`.
    fn descend_first(&mut self, mut node: &'a Node<T>, start: D) {
        loop {
            match node {
                Node::Leaf { items, .. } => {
                    if items.is_empty() {
                        // Only the empty tree has an empty leaf.
                        self.past_end();
                    } else {
                        self.stack.push((node, 0, start.clone()));
                        self.start = start;
                    }
                    return;
                }
                Node::Internal { children, .. } => {
                    self.stack.push((node, 0, start.clone()));
                    node = &children[0].0;
                }
            }
        }
    }

    /// Push the path to the last item of `node`, which starts at `start`.
    fn descend_last(&mut self, mut node: &'a Node<T>, mut start: D) {
        loop {
            match node {
                Node::Leaf { summaries, .. } => {
                    let Some(k) = summaries.len().checked_sub(1) else {
                        self.past_end();
                        return;
                    };
                    self.stack.push((node, k, start.clone()));
                    for s in &summaries[..k] {
                        start.add_summary(s);
                    }
                    self.start = start;
                    return;
                }
                Node::Internal { children, .. } => {
                    let k = children.len() - 1;
                    self.stack.push((node, k, start.clone()));
                    for c in &children[..k] {
                        start.add_summary(c.summary());
                    }
                    node = &children[k].0;
                }
            }
        }
    }

    /// Go to the next item, or past the end from the last. Does nothing
    /// past the end.
    pub fn next(&mut self) {
        if self.stack.is_empty() {
            return;
        }
        let start = self.end();
        // Climb until a node has a next child, then go down its left edge.
        while let Some((node, i, node_start)) = self.stack.pop() {
            match node {
                Node::Leaf { items, .. } => {
                    if i + 1 < items.len() {
                        self.stack.push((node, i + 1, node_start));
                        self.start = start;
                        return;
                    }
                }
                Node::Internal { children, .. } => {
                    if i + 1 < children.len() {
                        self.stack.push((node, i + 1, node_start));
                        self.descend_first(&children[i + 1].0, start);
                        return;
                    }
                }
            }
        }
        self.past_end();
    }

    /// Go to the item before, from past the end to the last. Returns
    /// whether it moved: on the first item, or in an empty tree, it does
    /// not.
    pub fn prev(&mut self) -> bool {
        if self.stack.is_empty() {
            if self.tree.is_empty() {
                return false;
            }
            self.descend_last(&self.tree.0, D::default());
            return true;
        }
        let depth = self.stack.iter().rposition(|&(_, i, _)| i > 0);
        let Some(depth) = depth else { return false };
        self.stack.truncate(depth + 1);
        let (node, i, node_start) = self.stack.pop().expect("truncated to a frame");
        let mut start = node_start.clone();
        match node {
            Node::Leaf { summaries, .. } => {
                for s in &summaries[..i - 1] {
                    start.add_summary(s);
                }
                self.stack.push((node, i - 1, node_start));
                self.start = start;
            }
            Node::Internal { children, .. } => {
                for c in &children[..i - 1] {
                    start.add_summary(c.summary());
                }
                self.stack.push((node, i - 1, node_start));
                self.descend_last(&children[i - 1].0, start);
            }
        }
        true
    }
}

/// Every item of a tree, in order.
pub struct Iter<'a, T: Item> {
    cursor: Cursor<'a, T, ()>,
}

impl<'a, T: Item> Iterator for Iter<'a, T> {
    type Item = &'a T;

    fn next(&mut self) -> Option<&'a T> {
        let item = self.cursor.item()?;
        self.cursor.next();
        Some(item)
    }
}

#[cfg(test)]
mod tests;
