//! Builds a frame's [`Tree`], reusing its allocation between frames.

use crate::node::{Entry, Node, NodeId, Tree};

/// Constructs a scene tree depth-first.
///
/// Hold one of these across frames and call [`Builder::build`] each time. The
/// node arena is cleared but not deallocated, so rebuilding the whole tree
/// every frame costs no allocations once the UI has reached its steady size.
#[derive(Default)]
pub struct Builder {
    tree: Tree,
    stack: Vec<NodeId>,
    /// Given to every node built without a seed of its own; see
    /// [`Builder::set_seed`].
    seed: Option<u32>,
}

impl Builder {
    pub fn new() -> Self {
        Builder::default()
    }

    /// Clear and rebuild the tree, returning it once `f` has run.
    pub fn build(&mut self, root: Node, f: impl FnOnce(&mut Builder)) -> &Tree {
        self.tree.clear();
        self.stack.clear();

        let id = self.alloc(root);
        self.tree.root = Some(id);
        self.stack.push(id);
        f(self);
        self.stack.pop();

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
        let id = self.alloc(node);
        self.attach(id);
        id
    }

    /// Append a node and build its children inside `f`.
    pub fn child(&mut self, node: Node, f: impl FnOnce(&mut Builder)) -> NodeId {
        let id = self.alloc(node);
        self.attach(id);
        self.stack.push(id);
        f(self);
        self.stack.pop();
        id
    }

    /// Append `node` only when `cond` holds, which keeps the conditional
    /// subtrees the ported UIs express with `if` readable at the call site.
    pub fn child_if(&mut self, cond: bool, node: Node, f: impl FnOnce(&mut Builder)) {
        if cond {
            self.child(node, f);
        }
    }

    fn alloc(&mut self, mut node: Node) -> NodeId {
        if node.seed.is_none() {
            node.seed = self.seed;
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

        b.build(n(), |b| {
            b.leaf(n());
        });
        assert_eq!(b.tree().len(), 2);
        // The point of the arena: a smaller frame must not shrink the buffer.
        assert_eq!(b.tree().entries.capacity(), cap);
    }
}
