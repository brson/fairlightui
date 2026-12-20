//! The tree against a `Vec`, under nodes of two to four.
//!
//! Every operation is followed by [`SumTree::check`], and by comparing the
//! items, the summary and every seek with what the `Vec` says. Values are
//! small and often zero, so that sums tie and items of no extent in
//! [`Total`] are common: that is where `Bias` decides anything.

use super::*;
use rmx::proptest::prelude::*;

#[derive(Clone, Default, Debug, PartialEq)]
pub struct Stats {
    count: usize,
    total: u64,
    /// Not a dimension, since it is not a sum; here to show a summary need
    /// not be one, only associative.
    max: u32,
}

impl Summary for Stats {
    fn add(&mut self, other: &Self) {
        self.count += other.count;
        self.total += other.total;
        self.max = self.max.max(other.max);
    }
}

impl Item for u32 {
    type Summary = Stats;
    fn summary(&self) -> Stats {
        Stats { count: 1, total: u64::from(*self), max: *self }
    }
}

/// A cursor that keeps the whole summary.
impl Dimension<Stats> for Stats {
    fn add_summary(&mut self, s: &Stats) {
        self.add(s);
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Count(usize);

impl Dimension<Stats> for Count {
    fn add_summary(&mut self, s: &Stats) {
        self.0 += s.count;
    }
}

impl SeekTarget<Stats, Stats> for Count {
    fn cmp_to(&self, s: &Stats) -> Ordering {
        self.0.cmp(&s.count)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Total(u64);

impl Dimension<Stats> for Total {
    fn add_summary(&mut self, s: &Stats) {
        self.0 += s.total;
    }
}

impl SeekTarget<Stats, Stats> for Total {
    fn cmp_to(&self, s: &Stats) -> Ordering {
        self.0.cmp(&s.total)
    }
}

fn stats(items: &[u32]) -> Stats {
    sum(items.iter().map(Item::summary).collect::<Vec<_>>().iter())
}

/// The sum of each prefix of `model`, the empty one first.
fn prefixes(model: &[u32]) -> Vec<Stats> {
    let mut acc = Stats::default();
    let mut out = vec![acc.clone()];
    for v in model {
        acc.add(&v.summary());
        out.push(acc.clone());
    }
    out
}

/// Where a seek to `target` lands, by the definition: the first item
/// whose end reaches it. `prefixes` is [`prefixes`] of the model.
fn landing_in<D: SeekTarget<Stats, Stats>>(prefixes: &[Stats], target: &D, bias: Bias) -> usize {
    (1..prefixes.len()).find(|&i| reaches(target.cmp_to(&prefixes[i]), bias)).map_or(prefixes.len() - 1, |i| i - 1)
}

fn landing<D: SeekTarget<Stats, Stats>>(model: &[u32], target: &D, bias: Bias) -> usize {
    landing_in(&prefixes(model), target, bias)
}

fn agree(tree: &SumTree<u32>, model: &[u32]) {
    if let Err(e) = tree.check() {
        panic!("{e}\n{tree:?}");
    }
    assert_eq!(tree.iter().copied().collect::<Vec<_>>(), model);
    assert_eq!(*tree.summary(), stats(model));
    assert_eq!(tree.is_empty(), model.is_empty());
    assert_eq!(tree.first(), model.first());
    assert_eq!(tree.last(), model.last());
}

/// Every seek, forwards and back, against the model.
fn agree_cursor(tree: &SumTree<u32>, model: &[u32]) {
    let pre = prefixes(model);
    let mut c = tree.cursor::<Stats>();
    for (i, item) in model.iter().enumerate() {
        assert_eq!(c.item(), Some(item));
        assert_eq!(*c.start(), pre[i]);
        assert_eq!(c.end(), pre[i + 1]);
        c.next();
    }
    assert_eq!(c.item(), None);
    assert_eq!(*c.start(), stats(model));
    c.next();
    assert_eq!(c.item(), None);

    for i in (0..model.len()).rev() {
        assert!(c.prev());
        assert_eq!(c.item(), Some(&model[i]));
        assert_eq!(*c.start(), pre[i]);
    }
    assert!(!c.prev());
    assert_eq!(c.item(), model.first());

    let total = stats(model).total;
    for bias in [Bias::Left, Bias::Right] {
        for n in 0..=model.len() + 1 {
            c.seek(&Count(n), bias);
            let k = landing_in(&pre, &Count(n), bias);
            assert_eq!(c.item(), model.get(k), "seek to count {n} {bias:?}");
            assert_eq!(*c.start(), pre[k]);
        }
        for t in 0..=total + 1 {
            c.seek(&Total(t), bias);
            let k = landing_in(&pre, &Total(t), bias);
            assert_eq!(c.item(), model.get(k), "seek to total {t} {bias:?}");
            assert_eq!(*c.start(), pre[k]);
            // A cursor keeping two dimensions, sought by the first.
            let mut pair = tree.cursor::<(Total, Count)>();
            pair.seek(&Total(t), bias);
            assert_eq!(pair.item(), model.get(k));
            assert_eq!(*pair.start(), (Total(pre[k].total), Count(pre[k].count)));
        }
        // Ranges between some two dozen places in each dimension: every
        // pair would be cubic in the tree's size.
        let totals = spread(total + 1);
        for &from in &totals {
            for &to in &totals {
                let (a, b) = (landing_in(&pre, &Total(from), bias), landing_in(&pre, &Total(to), bias));
                let want = stats(&model[a..b.max(a)]);
                assert_eq!(tree.summary_between(&Total(from), &Total(to), bias), want, "between totals {from} and {to} {bias:?}");
            }
        }
        let counts = spread(model.len() as u64 + 1);
        for &from in &counts {
            for &to in &counts {
                let (from, to) = (from as usize, to as usize);
                let (a, b) = (landing_in(&pre, &Count(from), bias), landing_in(&pre, &Count(to), bias));
                let want = stats(&model[a..b.max(a)]);
                assert_eq!(tree.summary_between(&Count(from), &Count(to), bias), want, "between counts {from} and {to} {bias:?}");
            }
        }
    }
}

/// Up to two dozen places from 0 to `last`, both ends among them.
fn spread(last: u64) -> Vec<u64> {
    let step = (last / 24).max(1);
    (0..=last).step_by(step as usize).chain([last]).collect()
}

#[derive(Clone, Debug)]
enum Op {
    Push(u32),
    Append(Vec<u32>),
    Prepend(Vec<u32>),
    /// Split by count, then keep the left, the right, or both rejoined.
    SplitCount(usize, Bias, Keep),
    SplitTotal(u64, Bias, Keep),
    /// Replace a range of items, as an editor does: two splits and two
    /// appends.
    Splice(usize, usize, Vec<u32>),
    /// The same, by [`SumTree::splice`], by either dimension.
    SpliceCount(usize, usize, Bias, Vec<u32>),
    SpliceTotal(u64, u64, Bias, Vec<u32>),
    Rebuild,
}

#[derive(Clone, Copy, Debug)]
enum Keep {
    Left,
    Right,
    Both,
}

/// `n`, or a tenth of it under Miri, which runs some thousand times slower.
fn small(n: usize) -> usize {
    if cfg!(miri) { (n / 10).max(1) } else { n }
}

fn values() -> impl Strategy<Value = Vec<u32>> {
    prop::collection::vec(0u32..4, 0..small(40))
}

/// Few enough that a splice often fits in its leaf, and is done there.
fn short_values() -> impl Strategy<Value = Vec<u32>> {
    prop::collection::vec(0u32..4, 0..4)
}

fn bias() -> impl Strategy<Value = Bias> {
    prop_oneof![Just(Bias::Left), Just(Bias::Right)]
}

fn keep() -> impl Strategy<Value = Keep> {
    prop_oneof![Just(Keep::Left), Just(Keep::Right), Just(Keep::Both)]
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        (0u32..4).prop_map(Op::Push),
        values().prop_map(Op::Append),
        values().prop_map(Op::Prepend),
        (0usize..120, bias(), keep()).prop_map(|(n, b, k)| Op::SplitCount(n, b, k)),
        (0u64..200, bias(), keep()).prop_map(|(n, b, k)| Op::SplitTotal(n, b, k)),
        (0usize..120, 0usize..120, values()).prop_map(|(a, b, v)| Op::Splice(a, b, v)),
        (0usize..120, 0usize..120, bias(), short_values()).prop_map(|(a, b, bias, v)| Op::SpliceCount(a, b, bias, v)),
        (0u64..200, 0u64..200, bias(), short_values()).prop_map(|(a, b, bias, v)| Op::SpliceTotal(a, b, bias, v)),
        Just(Op::Rebuild),
    ]
}

fn keep_split(tree: &mut SumTree<u32>, model: &mut Vec<u32>, (l, r): (SumTree<u32>, SumTree<u32>), k: usize, keep: Keep) {
    let right = model.split_off(k);
    agree(&l, model);
    agree(&r, &right);
    match keep {
        Keep::Left => *tree = l,
        Keep::Right => {
            *tree = r;
            *model = right;
        }
        Keep::Both => {
            let mut l = l;
            l.append(r);
            *tree = l;
            model.extend(right);
        }
    }
}

fn apply(tree: &mut SumTree<u32>, model: &mut Vec<u32>, op: Op) {
    match op {
        Op::Push(v) => {
            tree.push(v);
            model.push(v);
        }
        Op::Append(vs) => {
            tree.append(vs.iter().copied().collect());
            model.extend(vs);
        }
        Op::Prepend(vs) => {
            let mut t: SumTree<u32> = vs.iter().copied().collect();
            t.append(tree.clone());
            *tree = t;
            model.splice(0..0, vs);
        }
        Op::SplitCount(n, bias, keep) => {
            let halves = tree.split(&Count(n), bias);
            keep_split(tree, model, halves, landing(model, &Count(n), bias), keep);
        }
        Op::SplitTotal(t, bias, keep) => {
            let halves = tree.split(&Total(t), bias);
            keep_split(tree, model, halves, landing(model, &Total(t), bias), keep);
        }
        Op::Splice(a, b, vs) => {
            let (a, b) = (a.min(model.len()), b.min(model.len()));
            let (a, b) = (a.min(b), a.max(b));
            let (mut left, rest) = tree.split(&Count(a), Bias::Right);
            let (_, right) = rest.split(&Count(b - a), Bias::Right);
            left.append(vs.iter().copied().collect());
            left.append(right);
            *tree = left;
            model.splice(a..b, vs);
        }
        Op::SpliceCount(a, b, bias, vs) => {
            let (ka, kb) = (landing(model, &Count(a), bias), landing(model, &Count(b), bias));
            tree.splice(&Count(a), &Count(b), bias, vs.clone());
            model.splice(ka..kb.max(ka), vs);
        }
        Op::SpliceTotal(a, b, bias, vs) => {
            let (ka, kb) = (landing(model, &Total(a), bias), landing(model, &Total(b), bias));
            tree.splice(&Total(a), &Total(b), bias, vs.clone());
            model.splice(ka..kb.max(ka), vs);
        }
        Op::Rebuild => *tree = SumTree::from_items(model.clone()),
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: if cfg!(miri) { 4 } else { 512 }, ..ProptestConfig::default() })]

    #[test]
    fn a_tree_is_its_items(items in prop::collection::vec(0u32..4, 0..small(300))) {
        let tree = SumTree::from_items(items.clone());
        agree(&tree, &items);
        agree_cursor(&tree, &items);
        let pushed = items.iter().fold(SumTree::new(), |mut t, &v| { t.push(v); t });
        agree(&pushed, &items);
    }

    #[test]
    fn edits_agree_with_a_vec(start in values(), ops in prop::collection::vec(op(), 1..small(40))) {
        let mut tree = SumTree::from_items(start.clone());
        let mut model = start;
        // Every tree the edits pass through, kept, to show that later edits
        // do not reach back into them.
        let mut kept = Vec::new();
        for op in ops {
            kept.push((tree.clone(), model.clone()));
            apply(&mut tree, &mut model, op);
            agree(&tree, &model);
        }
        agree_cursor(&tree, &model);
        for (t, m) in &kept {
            agree(t, m);
        }
    }

    #[test]
    fn appending_any_two_trees_keeps_the_invariants(a in prop::collection::vec(0u32..4, 0..small(200)), b in prop::collection::vec(0u32..4, 0..small(200))) {
        // Trees of every pair of heights, both ways round.
        let mut t: SumTree<u32> = a.iter().copied().collect();
        t.append(b.iter().copied().collect());
        let mut model = a.clone();
        model.extend(&b);
        agree(&t, &model);
    }
}

#[test]
fn an_empty_tree_has_nothing_to_seek() {
    let t: SumTree<u32> = SumTree::new();
    agree(&t, &[]);
    let mut c = t.cursor::<Count>();
    assert_eq!(c.item(), None);
    assert!(!c.prev());
    c.seek(&Count(0), Bias::Left);
    assert_eq!(c.item(), None);
    let (l, r) = t.split(&Count(0), Bias::Right);
    assert!(l.is_empty() && r.is_empty());
}

#[test]
fn a_clone_is_shared_until_written() {
    let a: SumTree<u32> = (0..100).collect();
    let mut b = a.clone();
    assert!(a.ptr_eq(&b));
    b.push(7);
    assert!(!a.ptr_eq(&b));
    agree(&a, &(0..100).collect::<Vec<_>>());
}

#[test]
fn trees_grow_as_deep_as_they_must() {
    // At four to a node, 4^5 items take at least five levels.
    let t: SumTree<u32> = (0..1024).map(|v| v % 4).collect();
    assert!(t.height() >= 4, "height {}", t.height());
    agree(&t, &(0..1024).map(|v| v % 4).collect::<Vec<_>>());
}
