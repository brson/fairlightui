//! Builds a frame's [`Tree`], reusing its allocation between frames.

use crate::node::{Entry, Key, Node, NodeId, Tree};

/// Constructs a scene tree depth-first.
///
/// Hold one of these across frames and call [`Builder::build`] each time. The
/// node arena is cleared but not deallocated, so rebuilding the whole tree
/// every frame costs no allocations once the UI has reached its steady size.
#[derive(Default)]
pub struct Builder {
    tree: Tree,
    /// The tree the build before built, which [`Builder::splice`] copies
    /// from.
    last: Tree,
    stack: Vec<NodeId>,
    /// How many children each open node on `stack` has so far.
    kids: Vec<u64>,
    /// Given to every node built without a seed of its own; see
    /// [`Builder::set_seed`].
    seed: Option<u32>,
    /// What keys a node built without a key of its own, and how many it has
    /// keyed so far; see [`Builder::keyed`].
    scope: Option<(Key, u64)>,
}

impl Builder {
    pub fn new() -> Self {
        Builder::default()
    }

    /// Clear and rebuild the tree, returning it once `f` has run.
    ///
    /// What the last build allocated is kept, so a builder kept from frame
    /// to frame builds a large tree without growing into it again.
    pub fn build(&mut self, root: Node, f: impl FnOnce(&mut Builder)) -> &Tree {
        std::mem::swap(&mut self.tree, &mut self.last);
        self.tree.clear();
        self.stack.clear();
        self.kids.clear();
        self.scope = None;
        self.seed = None;

        let id = self.alloc(root, Key::ROOT);
        self.tree.root = Some(id);
        self.stack.push(id);
        self.kids.push(0);
        f(self);
        self.stack.pop();
        self.kids.pop();

        debug_assert!(self.stack.is_empty(), "unbalanced Builder::child calls");
        &self.tree
    }

    /// Seed every node built from here on that has none of its own, and
    /// return the seed this replaces so a caller can put it back.
    ///
    /// For a builder that knows something stable about what it is building
    /// that the nodes do not: a document knows where each element is in it.
    pub fn set_seed(&mut self, seed: Option<u32>) -> Option<u32> {
        std::mem::replace(&mut self.seed, seed)
    }

    /// The seed a node built now with none of its own would take.
    pub fn seed(&self) -> Option<u32> {
        self.seed
    }

    /// What keys a node built now with no key of its own, and how many it
    /// has keyed: with [`Builder::seed`], everything a node built here takes
    /// from what was built before it.
    pub fn key_scope(&self) -> Option<(Key, u64)> {
        self.scope
    }

    /// Build inside `f` with every node that has no key of its own keyed from
    /// `base`, in the order they are built, and return what `f` did.
    ///
    /// For a builder that knows where a node comes from better than its
    /// place among its siblings: a document element is where it is written,
    /// and the `if` before it does not move it. Nested, the inner `base` keys
    /// what is built inside it and the outer one carries on afterwards.
    pub fn keyed<R>(&mut self, base: Key, f: impl FnOnce(&mut Builder) -> R) -> R {
        let outer = self.scope.replace((base, 0));
        let r = f(self);
        self.scope = outer;
        r
    }

    /// Say what keys a node built from here on with no key of its own, as
    /// [`Builder::key_scope`] said it, for a caller that put nodes in the
    /// tree another way than building them.
    pub fn set_key_scope(&mut self, scope: Option<(Key, u64)>) {
        self.scope = scope;
    }

    /// Append nodes `from` of the build before's tree under the open parent,
    /// as they were built there, and say how many are at the run's top.
    ///
    /// For a caller that knows what it would build is what it built: `from`
    /// is everything one part of it built then, which, built depth-first, is
    /// a run whose links stay inside it but for its last top node's to the
    /// sibling that followed it. Each node keeps its key and seed, and the
    /// open parent counts the run's top nodes as children, as building them
    /// would have.
    pub fn splice(&mut self, from: std::ops::Range<usize>) -> usize {
        let (start, end) = (from.start as u32, from.end as u32);
        let base = self.tree.entries.len() as u32;
        let shift = |n: Option<NodeId>| n.filter(|n| (start..end).contains(&n.0)).map(|n| NodeId(n.0 - start + base));
        self.tree.entries.extend(self.last.entries[from.clone()].iter().map(|e| Entry {
            node: e.node.clone(),
            first_child: shift(e.first_child),
            last_child: shift(e.last_child),
            next_sibling: shift(e.next_sibling),
        }));
        // The top nodes are the first and its siblings; the last's sibling
        // was outside the run, and is not the parent's here.
        let mut tops = 0;
        let mut at = (from.end > from.start).then_some(NodeId(base));
        while let Some(id) = at {
            at = self.tree.entries[id.0 as usize].next_sibling.take();
            self.attach(id);
            *self.kids.last_mut().expect("Builder::splice called outside build") += 1;
            tops += 1;
        }
        tops
    }

    /// The tree built by the last call to [`Builder::build`].
    pub fn tree(&self) -> &Tree {
        &self.tree
    }

    /// The same tree, for a pass that edits nodes after they are built.
    ///
    /// Depth-first construction cannot see a whole frame, so anything decided
    /// over the finished tree -- which ids turned out to be bound, say -- needs
    /// a second look. Building remains the only way to *add* a node.
    pub fn tree_mut(&mut self) -> &mut Tree {
        &mut self.tree
    }

    /// Append a node with no children.
    pub fn leaf(&mut self, node: Node) -> NodeId {
        let key = self.next_key();
        let id = self.alloc(node, key);
        self.attach(id);
        id
    }

    /// Append a node and build its children inside `f`.
    pub fn child(&mut self, node: Node, f: impl FnOnce(&mut Builder)) -> NodeId {
        let key = self.next_key();
        let id = self.alloc(node, key);
        self.attach(id);
        self.stack.push(id);
        self.kids.push(0);
        f(self);
        self.stack.pop();
        self.kids.pop();
        id
    }

    /// Append `node` only when `cond` holds, which keeps the conditional
    /// subtrees the ported UIs express with `if` readable at the call site.
    pub fn child_if(&mut self, cond: bool, node: Node, f: impl FnOnce(&mut Builder)) {
        if cond {
            self.child(node, f);
        }
    }

    /// The key for the next node attached to the open parent, if it brings
    /// none of its own: the next from the keyed scope, or else the parent's
    /// key stepped by the child's place.
    fn next_key(&mut self) -> Key {
        let n = self.kids.last_mut().expect("Builder::leaf called outside build");
        let place = *n;
        *n += 1;
        match &mut self.scope {
            Some((base, built)) => {
                *built += 1;
                base.then(*built - 1)
            }
            None => {
                let parent = *self.stack.last().expect("Builder::leaf called outside build");
                self.tree.node(parent).key.expect("every built node is keyed").then(place)
            }
        }
    }

    fn alloc(&mut self, mut node: Node, key: Key) -> NodeId {
        if node.seed.is_none() {
            node.seed = self.seed;
        }
        if node.key.is_none() {
            node.key = Some(key);
        }
        let id = NodeId(self.tree.entries.len() as u32);
        self.tree.entries.push(Entry {
            node,
            first_child: None,
            last_child: None,
            next_sibling: None,
        });
        id
    }

    /// Link a freshly allocated node onto the end of the open parent's child list.
    fn attach(&mut self, id: NodeId) {
        let parent = *self.stack.last().expect("Builder::leaf called outside build");
        let p = parent.0 as usize;
        match self.tree.entries[p].last_child {
            Some(last) => self.tree.entries[last.0 as usize].next_sibling = Some(id),
            None => self.tree.entries[p].first_child = Some(id),
        }
        self.tree.entries[p].last_child = Some(id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::node::Style;

    fn n() -> Node {
        Node::new(Style::stack())
    }

    #[test]
    fn a_node_takes_the_builders_seed_unless_it_has_its_own() {
        let mut b = Builder::new();
        let tree = b.build(n(), |b| {
            b.leaf(n());
            b.set_seed(Some(9));
            b.leaf(n());
            b.leaf(n().seed(4));
            b.set_seed(None);
            b.leaf(n().id(crate::node::Id::new("knob")));
        });
        let seeds: Vec<u32> = (1..5).map(|i| tree.node(NodeId(i)).seed_or_id()).collect();
        assert_eq!(seeds[..3], [0, 9, 4]);
        // With neither, the id's.
        assert_ne!(seeds[3], 0);
    }

    /// Every node's key, in the order they were built.
    fn keys(tree: &Tree) -> Vec<Key> {
        (0..tree.len() as u32).map(|i| tree.node(NodeId(i)).key.expect("built")).collect()
    }

    #[test]
    fn a_run_spliced_from_the_last_build_is_what_building_it_again_makes() {
        let middle = |b: &mut Builder| {
            b.child(n().seed(3), |b| {
                b.leaf(n());
                b.child(n(), |b| {
                    b.leaf(n().id(crate::node::Id::new("deep")));
                });
            });
        };
        let whole = |b: &mut Builder, splice: bool| {
            b.child(n(), |b| {
                b.leaf(n());
                if splice {
                    // The middle child's run: nodes 3 to 6.
                    assert_eq!(b.splice(3..7), 1);
                } else {
                    middle(b);
                }
                b.leaf(n());
            });
        };
        let mut b = Builder::new();
        let built = b.build(n(), |b| whole(b, false)).run(0);
        assert_eq!(b.tree().node(NodeId(3)).seed, Some(3), "the run is where the test says");
        let spliced = b.build(n(), |b| whole(b, true)).run(0);
        assert_eq!(spliced, built);
    }

    #[test]
    fn every_node_is_keyed_and_no_two_alike() {
        let mut b = Builder::new();
        let tree = b.build(n(), |b| {
            b.child(n(), |b| {
                b.leaf(n());
                b.leaf(n());
            });
            b.child(n(), |b| {
                b.leaf(n());
            });
        });
        let k = keys(tree);
        let mut unique = k.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), k.len(), "{k:?}");
        assert_eq!(k, keys(b.build(n(), |b| {
            b.child(n(), |b| {
                b.leaf(n());
                b.leaf(n());
            });
            b.child(n(), |b| {
                b.leaf(n());
            });
        })), "the same tree again is keyed the same");
    }

    #[test]
    fn a_keyed_scope_holds_a_node_still_when_a_sibling_comes_and_goes() {
        // Keyed by place among siblings, a node moves when one appears before
        // it; keyed by where it comes from, it does not.
        let build = |b: &mut Builder, extra: bool| {
            let tree = b.build(n(), |b| {
                if extra {
                    b.keyed(Key(7), |b| b.leaf(n()));
                }
                b.keyed(Key(8), |b| {
                    b.child(n(), |b| {
                        b.leaf(n());
                    });
                });
            });
            keys(tree)[1..].to_vec()
        };
        let mut b = Builder::new();
        let without = build(&mut b, false);
        let with = build(&mut b, true);
        assert_eq!(without[..], with[1..]);
        // Inside a scope, nodes step from its base in the order built.
        assert_eq!(without, vec![Key(8).then(0), Key(8).then(1)]);
    }

    #[test]
    fn a_node_keeps_a_key_it_was_given() {
        let mut b = Builder::new();
        let tree = b.build(n(), |b| {
            b.leaf(Node { key: Some(Key(42)), ..n() });
        });
        assert_eq!(keys(tree)[1], Key(42));
    }

    #[test]
    fn children_come_back_in_insertion_order() {
        let mut b = Builder::new();
        let tree = b.build(n(), |b| {
            b.leaf(n());
            b.leaf(n());
            b.leaf(n());
        });
        let root = tree.root().unwrap();
        let kids: Vec<_> = tree.children(root).collect();
        assert_eq!(kids, vec![NodeId(1), NodeId(2), NodeId(3)]);
    }

    #[test]
    fn nesting_attaches_to_the_right_parent() {
        let mut b = Builder::new();
        let tree = b.build(n(), |b| {
            b.child(n(), |b| {
                b.leaf(n());
                b.leaf(n());
            });
            b.leaf(n());
        });
        let root = tree.root().unwrap();
        let top: Vec<_> = tree.children(root).collect();
        assert_eq!(top.len(), 2);
        let inner: Vec<_> = tree.children(top[0]).collect();
        assert_eq!(inner.len(), 2);
        assert_eq!(tree.children(top[1]).count(), 0);
        assert_eq!(tree.len(), 5);
    }

    #[test]
    fn child_if_skips_the_subtree_entirely() {
        let mut b = Builder::new();
        let tree = b.build(n(), |b| {
            b.child_if(false, n(), |b| {
                b.leaf(n());
            });
            b.child_if(true, n(), |b| {
                b.leaf(n());
            });
        });
        assert_eq!(tree.len(), 3);
    }

    #[test]
    fn rebuilding_reuses_the_arena() {
        let mut b = Builder::new();
        b.build(n(), |b| {
            for _ in 0..64 {
                b.leaf(n());
            }
        });
        let cap = b.tree().entries.capacity();
        assert!(cap >= 65);

        // Two trees take turns, the last kept to splice from, so the buffer
        // comes round again every other build.
        for _ in 0..2 {
            b.build(n(), |b| {
                b.leaf(n());
            });
        }
        assert_eq!(b.tree().len(), 2);
        // The point of the arena: a smaller frame must not shrink the buffer.
        assert_eq!(b.tree().entries.capacity(), cap);
    }
}
