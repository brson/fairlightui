//! Layout, via taffy.
//!
//! The scene tree is translated into a taffy tree, solved, and read back as
//! absolute rectangles indexed by [`NodeId`]. The taffy tree is kept from
//! one solve to the next by a [`Retained`], so a frame lays out again only
//! what changed since the last. Taffy is an implementation
//! detail: nothing outside this module names a taffy type, so replacing it
//! later touches one file.

use taffy::prelude as tf;
use taffy::prelude::TaffyAuto as _;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

use taffy::{AvailableSpace, TaffyTree};

use crate::geom::{Rect, Size};
use crate::node::{Anchor, Dim, Key, Layout as NodeLayout, Node, NodeId, Paint, Position, ScrollAxis, Tree};
use crate::text::{Available, Overflow, TextMeasure, TextSpec};

/// Absolute rectangles for every node in a tree, indexed by [`NodeId`].
#[derive(Clone, Debug, Default)]
pub struct Layout {
    rects: Vec<Rect>,
    viewport: Size,
    extents: HashMap<NodeId, Size>,
}

impl Layout {
    pub fn rect(&self, id: NodeId) -> Rect {
        self.rects[id.0 as usize]
    }

    pub fn viewport(&self) -> Size {
        self.viewport
    }

    /// How big a scrolled node's content is, measured from its box's
    /// origin: as far as any descendant reaches, and its own padding past
    /// that, and never less than the box.
    ///
    /// # Panics
    ///
    /// If `id` does not [scroll](crate::node::Style::scroll).
    pub fn extent(&self, id: NodeId) -> Size {
        *self.extents.get(&id).unwrap_or_else(|| panic!("{id:?} does not scroll"))
    }

    pub fn len(&self) -> usize {
        self.rects.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rects.is_empty()
    }
}

/// Solve `tree` into `viewport`, measuring text with `measure`.
///
/// Once: a host drawing frame after frame keeps a [`Retained`], which this
/// is a fresh one of.
pub fn solve(tree: &Tree, viewport: Size, measure: &mut dyn TextMeasure) -> Layout {
    Retained::new().solve(tree, viewport, measure)
}

/// A solver that keeps its taffy tree from one solve to the next, so what
/// did not change is not laid out again.
///
/// A tree is built afresh each frame, but most of it is what it was: a node
/// is the same node as last frame's of the same [`Key`], and only one whose
/// style, children or text changed is marked dirty, with its ancestors. Taffy
/// then answers the rest from what it kept.
pub struct Retained {
    taffy: TaffyTree<Key>,
    kept: HashMap<Key, Kept, BuildHasherDefault<KeyHash>>,
    /// Each node's children's taffy ids as a solve finds them, a stack the
    /// nodes being synced share, so finding them unchanged allocates nothing.
    scratch: Vec<tf::NodeId>,
    /// Which solve this is, so a node not reached by this one is known to be
    /// gone, and two nodes of one key are caught.
    pass: u64,
    /// The [`TextMeasure::identity`] the kept text was measured by.
    measurer: Option<u64>,
}

/// One node as the taffy tree has it.
struct Kept {
    id: tf::NodeId,
    /// This frame's node of the key, for measuring its text.
    node: NodeId,
    children: Vec<tf::NodeId>,
    /// What its text was measured as, which taffy cannot see change.
    text: Option<TextSpec>,
    pass: u64,
}

impl Default for Retained {
    fn default() -> Self {
        Retained::new()
    }
}

impl Retained {
    pub fn new() -> Self {
        let mut taffy = TaffyTree::new();
        // Slint works in fractional logical pixels and so do we; rounding
        // here would make our geometry disagree with the sources being
        // ported.
        taffy.disable_rounding();
        Retained { taffy, kept: HashMap::default(), scratch: Vec::new(), pass: 0, measurer: None }
    }

    /// Solve `tree` into `viewport`, as [`solve`] does, laying out again only
    /// what changed since the last solve.
    pub fn solve(&mut self, tree: &Tree, viewport: Size, measure: &mut dyn TextMeasure) -> Layout {
        let mut out = Layout { rects: vec![Rect::ZERO; tree.len()], viewport, extents: HashMap::new() };
        let Some(root) = tree.root() else {
            return out;
        };
        // Text another measurer measured is not this one's, and taffy keeps
        // its sizes in every ancestor's cache, so all of it goes.
        if self.measurer != Some(measure.identity()) {
            self.taffy.clear();
            self.kept.clear();
            self.measurer = Some(measure.identity());
        }
        self.pass += 1;
        let mut taffy_ids: Vec<Option<tf::NodeId>> = vec![None; tree.len()];
        let taffy_root = self.sync(tree, root, &mut taffy_ids, None);
        let pass = self.pass;
        let taffy = &mut self.taffy;
        self.kept.retain(|_, k| {
            if k.pass != pass {
                taffy.remove(k.id).expect("a kept node is in the tree");
            }
            k.pass == pass
        });

        let space = tf::Size {
            width: AvailableSpace::Definite(viewport.w),
            height: AvailableSpace::Definite(viewport.h),
        };
        let kept = &self.kept;
        let result = self.taffy.compute_layout_with_measure(taffy_root, space, |inputs, _taffy_id, context, style| {
            let node = context.map(|key| kept[key].node);
            taffy::compute_leaf_layout(inputs, style, |_, _| 0.0, |known, available| {
                measure_node(tree, measure, known, available, node)
            })
        });
        // The only documented failure is an invalid node id, which cannot
        // happen for a tree kept in step with the one being solved.
        debug_assert!(result.is_ok(), "taffy rejected a tree we built: {result:?}");

        read_back(tree, root, &self.taffy, &taffy_ids, Rect::from_size(viewport), &mut out.rects);
        for i in 0..tree.len() as u32 {
            let id = NodeId(i);
            if tree.node(id).style.scroll.is_some() {
                out.extents.insert(id, extent(tree, &out.rects, id));
            }
        }
        out
    }

    /// Bring the taffy node of `id`'s key, and those of its descendants, up
    /// to `id`, marking dirty only what differs.
    fn sync(&mut self, tree: &Tree, id: NodeId, taffy_ids: &mut [Option<tf::NodeId>], parent: Option<NodeLayout>) -> tf::NodeId {
        let node = tree.node(id);
        let key = node.key.expect("a built node is keyed");
        let start = self.scratch.len();
        for c in tree.children(id) {
            let tid = self.sync(tree, c, taffy_ids, Some(node.style.layout));
            self.scratch.push(tid);
        }
        let style = to_taffy(node, parent);
        let text = match &node.paint {
            Paint::Text { spec, .. } => Some(spec),
            _ => None,
        };
        let tid = match self.kept.get_mut(&key) {
            Some(k) => {
                assert!(k.pass != self.pass, "two nodes in one tree are keyed {key:?}");
                k.pass = self.pass;
                k.node = id;
                if self.taffy.style(k.id).expect("kept") != &style {
                    self.taffy.set_style(k.id, style).expect("kept");
                }
                let kids = &self.scratch[start..];
                if k.children != kids {
                    self.taffy.set_children(k.id, kids).expect("kept");
                    k.children = kids.to_vec();
                }
                if k.text.as_ref() != text {
                    self.taffy.mark_dirty(k.id).expect("kept");
                    k.text = text.cloned();
                }
                k.id
            }
            None => {
                let tid = self.taffy.new_leaf_with_context(style, key).expect("taffy leaf");
                let kids = &self.scratch[start..];
                if !kids.is_empty() {
                    self.taffy.set_children(tid, kids).expect("a new node");
                }
                let kept = Kept { id: tid, node: id, children: kids.to_vec(), text: text.cloned(), pass: self.pass };
                self.kept.insert(key, kept);
                tid
            }
        };
        self.scratch.truncate(start);
        taffy_ids[id.0 as usize] = Some(tid);
        tid
    }
}

/// Hashes a [`Key`] as itself: a key is already splitmix64's finaliser over
/// its place, as evenly spread as hashing it again would make it.
#[derive(Default)]
struct KeyHash(u64);

impl Hasher for KeyHash {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, _: &[u8]) {
        unreachable!("only a key is hashed this way, and a key is one u64")
    }

    fn write_u64(&mut self, n: u64) {
        self.0 = n;
    }
}

/// A scrolled node's content's size; see [`Layout::extent`].
fn extent(tree: &Tree, rects: &[Rect], id: NodeId) -> Size {
    fn reach(tree: &Tree, rects: &[Rect], id: NodeId, far: &mut (f32, f32)) {
        for c in tree.children(id) {
            let r = rects[c.0 as usize];
            far.0 = far.0.max(r.max_x());
            far.1 = far.1.max(r.max_y());
            reach(tree, rects, c, far);
        }
    }
    let rect = rects[id.0 as usize];
    let mut far = (rect.x, rect.y);
    reach(tree, rects, id, &mut far);
    let pad = tree.node(id).style.padding;
    Size::new(
        (far.0 + pad.right - rect.x).max(rect.w),
        (far.1 + pad.bottom - rect.y).max(rect.h),
    )
}

fn measure_node(
    tree: &Tree,
    measure: &mut dyn TextMeasure,
    known: tf::Size<Option<f32>>,
    available: tf::Size<AvailableSpace>,
    context: Option<NodeId>,
) -> tf::Size<f32> {
    let Some(id) = context else {
        return tf::Size::ZERO;
    };
    let Paint::Text { spec, .. } = &tree.node(id).paint else {
        // Non-text leaves contribute no intrinsic size of their own.
        return tf::Size::ZERO;
    };

    // Text that does not wrap has one size whatever it is offered, so it is
    // always asked the same question, and the measure cache keeps one entry.
    let offered = match (known.width, available.width) {
        _ if !spec.wrap => Available::MaxContent,
        (Some(w), _) | (None, AvailableSpace::Definite(w)) => Available::Definite(w),
        (None, AvailableSpace::MinContent) => Available::MinContent,
        (None, AvailableSpace::MaxContent) => Available::MaxContent,
    };
    let s = measure.measure(spec, offered);
    tf::Size { width: known.width.unwrap_or(s.w), height: known.height.unwrap_or(s.h) }
}

fn to_taffy(node: &Node, parent: Option<NodeLayout>) -> tf::Style {
    let style = &node.style;
    let parent_is_stack = parent == Some(NodeLayout::Stack);

    // A `Stack` reproduces a bare `Rectangle` in the sources being ported:
    // children are positioned only by their own insets, and a child that asks
    // for nothing fills its parent. Making that rule explicit here keeps it
    // out of every widget.
    let position = match style.position {
        Position::Absolute { .. } => style.position,
        Position::InFlow if parent_is_stack => Position::Absolute {
            left: Some(Dim::Px(0.0)),
            top: Some(Dim::Px(0.0)),
            right: None,
            bottom: None,
        },
        Position::InFlow => Position::InFlow,
    };

    // A text that has said it will elide cannot also demand its full width as
    // a floor; that pairing is a contradiction, and taffy's automatic minimum
    // size would otherwise resolve it in favour of the floor and the text would
    // never elide. CSS has the same trap and makes every author write
    // `min-width: 0` by hand. An explicit minimum still wins.
    let elides = matches!(&node.paint, Paint::Text { spec, .. } if spec.overflow == Overflow::Elide);
    let min_width =
        if elides && style.min_width == Dim::Auto { tf::LengthPercentageAuto::length(0.0) } else { to_lpa(style.min_width) };

    let mut s = tf::Style {
        display: tf::Display::Flex,
        // Every node is the containing block for its absolute children, which
        // is what `read_back` assumes when it offsets a child by its parent.
        // taffy's default is CSS's `static`, which passes them up to the
        // nearest positioned ancestor instead.
        position: tf::Position::Relative,
        flex_direction: match style.layout {
            NodeLayout::Row => tf::FlexDirection::Row,
            // A stack never lays out in-flow children, so its direction is
            // arbitrary; column matches the document order it would imply.
            NodeLayout::Column | NodeLayout::Stack => tf::FlexDirection::Column,
        },
        flex_wrap: if style.wrap { tf::FlexWrap::Wrap } else { tf::FlexWrap::NoWrap },
        aspect_ratio: style.aspect,
        size: tf::Size { width: to_dim(style.width), height: to_dim(style.height) },
        min_size: tf::Size { width: min_width, height: to_lpa(style.min_height) },
        max_size: tf::Size { width: to_lpa(style.max_width), height: to_lpa(style.max_height) },
        // Margins may be negative, which is how a percentage-positioned node
        // is centered on its fraction rather than started at it.
        margin: tf::Rect {
            left: tf::LengthPercentageAuto::length(style.margin.left),
            right: tf::LengthPercentageAuto::length(style.margin.right),
            top: tf::LengthPercentageAuto::length(style.margin.top),
            bottom: tf::LengthPercentageAuto::length(style.margin.bottom),
        },
        padding: tf::Rect {
            left: tf::length(style.padding.left),
            right: tf::length(style.padding.right),
            top: tf::length(style.padding.top),
            bottom: tf::length(style.padding.bottom),
        },
        gap: tf::Size { width: tf::length(style.gap), height: tf::length(style.gap) },
        flex_grow: style.grow,
        flex_shrink: style.shrink,
        flex_basis: basis(style, parent),
        align_items: align_items(style.align),
        align_self: style.align_self.map(align_items),
        // What lets a scrolled node be smaller than its content: its
        // automatic minimum size along that axis is then zero.
        overflow: taffy::Point {
            x: if style.scroll == Some(ScrollAxis::Horizontal) { taffy::Overflow::Scroll } else { taffy::Overflow::Visible },
            y: if style.scroll == Some(ScrollAxis::Vertical) { taffy::Overflow::Scroll } else { taffy::Overflow::Visible },
        },
        justify_content: match style.justify {
            crate::node::Justify::Start => tf::JustifyContent::FLEX_START,
            crate::node::Justify::Center => tf::JustifyContent::CENTER,
            crate::node::Justify::End => tf::JustifyContent::FLEX_END,
            crate::node::Justify::SpaceBetween => tf::JustifyContent::SPACE_BETWEEN,
        },
        ..Default::default()
    };

    if let Position::Absolute { left, top, right, bottom } = position {
        s.position = tf::Position::Absolute;
        s.inset = tf::Rect {
            left: opt_inset(left),
            right: opt_inset(right),
            top: opt_inset(top),
            bottom: opt_inset(bottom),
        };
    }

    s
}

/// The size a node starts from along its line.
///
/// A scrolled node that grows and has no size of its own along the line
/// starts from nothing, as one with `flex: 1` does in CSS: from its
/// content's size it would grow past what it was given, since nothing
/// shrinks unless it says so, and keeping that size is the one thing it is
/// there not to do.
fn basis(style: &crate::node::Style, parent: Option<NodeLayout>) -> tf::Dimension {
    let own = match (parent, style.scroll) {
        (Some(NodeLayout::Column), Some(ScrollAxis::Vertical)) => Some(style.height),
        (Some(NodeLayout::Row), Some(ScrollAxis::Horizontal)) => Some(style.width),
        _ => None,
    };
    if own == Some(Dim::Auto) && style.basis == Dim::Auto && style.grow > 0.0 {
        tf::Dimension::length(0.0)
    } else {
        to_dim(style.basis)
    }
}

fn to_dim(d: Dim) -> tf::Dimension {
    match d {
        Dim::Auto => tf::Dimension::AUTO,
        Dim::Px(v) => tf::Dimension::length(v),
        Dim::Pct(v) => tf::Dimension::percent(v),
    }
}

fn align_items(a: crate::node::Align) -> tf::AlignItems {
    match a {
        crate::node::Align::Stretch => tf::AlignItems::STRETCH,
        crate::node::Align::Start => tf::AlignItems::FLEX_START,
        crate::node::Align::Center => tf::AlignItems::CENTER,
        crate::node::Align::End => tf::AlignItems::FLEX_END,
    }
}

fn to_lpa(d: Dim) -> tf::LengthPercentageAuto {
    opt_inset(Some(d))
}

fn opt_inset(v: Option<Dim>) -> tf::LengthPercentageAuto {
    match v {
        Some(Dim::Px(v)) => tf::LengthPercentageAuto::length(v),
        Some(Dim::Pct(v)) => tf::LengthPercentageAuto::percent(v),
        Some(Dim::Auto) | None => tf::LengthPercentageAuto::AUTO,
    }
}

fn read_back<C>(
    tree: &Tree,
    id: NodeId,
    taffy: &TaffyTree<C>,
    taffy_ids: &[Option<tf::NodeId>],
    parent: Rect,
    out: &mut [Rect],
) {
    let tid = taffy_ids[id.0 as usize].expect("every node was given a taffy id");
    let l = taffy.layout(tid).expect("layout was computed");
    let mut rect = Rect::new(
        parent.x + l.location.x,
        parent.y + l.location.y,
        l.size.width,
        l.size.height,
    );

    // The one thing the solver could not know: where this node goes given how
    // big it turned out to be. Applied here rather than fed back in, because it
    // moves the box and never resizes it.
    let place = tree.node(id).style.place;
    if let Some(a) = place.x {
        rect.x = anchored(a, parent.x, parent.w, rect.w);
    }
    if let Some(a) = place.y {
        rect.y = anchored(a, parent.y, parent.h, rect.h);
    }

    out[id.0 as usize] = rect;

    for child in tree.children(id) {
        read_back(tree, child, taffy, taffy_ids, rect, out);
    }
}

/// Centre `size` on `anchor` within a parent span, optionally clamped inside it.
fn anchored(anchor: Anchor, parent_origin: f32, parent_size: f32, size: f32) -> f32 {
    let v = parent_origin + anchor.fraction * parent_size - size / 2.0;
    if !anchor.clamp {
        return v;
    }
    // A node larger than its parent has no position that is inside it; the
    // leading edge is the one that keeps the visible part meaningful.
    let hi = (parent_origin + parent_size - size).max(parent_origin);
    v.clamp(parent_origin, hi)
}

/// The rectangle a node's own paint occupies, which is its layout box.
pub fn paint_rect(layout: &Layout, _node: &Node, id: NodeId) -> Rect {
    layout.rect(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::Builder;
    use crate::node::{Align, Edges, Justify, Style};
    use crate::text::{FixedMetrics, Font, TextSpec};

    fn solve_with(tree: &Tree, w: f32, h: f32) -> Layout {
        let mut m = FixedMetrics::default();
        solve(tree, Size::new(w, h), &mut m)
    }

    #[test]
    fn a_zero_basis_shares_a_line_evenly_where_auto_would_not() {
        let line = |basis: Dim| {
            let mut b = Builder::new();
            let tree = b
                .build(Node::new(Style::row().fill()), |b| {
                    let mut wide = Style::stack().basis(basis).grow(1.0);
                    wide.width = Dim::Px(60.0);
                    wide.min_width = Dim::Px(0.0);
                    b.leaf(Node::new(wide));
                    b.leaf(Node::new(Style::stack().basis(basis).grow(1.0)));
                });
            let l = solve_with(tree, 100.0, 50.0);
            let kids: Vec<_> = tree.children(tree.root().unwrap()).collect();
            (l.rect(kids[0]).w, l.rect(kids[1]).w)
        };
        assert_eq!(line(Dim::Auto), (80.0, 20.0), "its own width, and half the rest");
        assert_eq!(line(Dim::Px(0.0)), (50.0, 50.0));
    }

    #[test]
    fn align_self_overrides_the_parents_align_for_one_child() {
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::column().align(Align::Stretch).fill()), |b| {
            b.leaf(Node::new(Style { height: Dim::Px(10.0), ..Style::stack() }));
            b.leaf(Node::new(Style::stack().size(20.0, 10.0).align_self(Align::End)));
        });
        let l = solve_with(tree, 100.0, 50.0);
        let kids: Vec<_> = tree.children(tree.root().unwrap()).collect();
        assert_eq!(l.rect(kids[0]).w, 100.0, "stretched, as the parent says");
        assert_eq!(l.rect(kids[1]), Rect::new(80.0, 10.0, 20.0, 10.0));
    }

    #[test]
    fn row_places_children_left_to_right_with_gap() {
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::row().gap(4.0).fill()), |b| {
            b.leaf(Node::new(Style::stack().size(20.0, 10.0)));
            b.leaf(Node::new(Style::stack().size(30.0, 10.0)));
        });
        let l = solve_with(tree, 100.0, 50.0);
        let kids: Vec<_> = tree.children(tree.root().unwrap()).collect();
        assert_eq!(l.rect(kids[0]), Rect::new(0.0, 0.0, 20.0, 10.0));
        assert_eq!(l.rect(kids[1]), Rect::new(24.0, 0.0, 30.0, 10.0));
    }

    #[test]
    fn column_stacks_downward_and_padding_offsets_the_first_child() {
        let mut b = Builder::new();
        let tree = b.build(
            Node::new(Style::column().gap(2.0).padding(Edges::all(5.0)).fill()),
            |b| {
                b.leaf(Node::new(Style::stack().size(10.0, 10.0)));
                b.leaf(Node::new(Style::stack().size(10.0, 10.0)));
            },
        );
        let l = solve_with(tree, 100.0, 100.0);
        let kids: Vec<_> = tree.children(tree.root().unwrap()).collect();
        assert_eq!(l.rect(kids[0]), Rect::new(5.0, 5.0, 10.0, 10.0));
        assert_eq!(l.rect(kids[1]), Rect::new(5.0, 17.0, 10.0, 10.0));
    }

    #[test]
    fn grow_shares_leftover_space() {
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::row().fill()), |b| {
            b.leaf(Node::new(Style::stack().w(20.0).grow(0.0)));
            b.leaf(Node::new(Style::stack().grow(1.0)));
            b.leaf(Node::new(Style::stack().grow(1.0)));
        });
        let l = solve_with(tree, 100.0, 10.0);
        let kids: Vec<_> = tree.children(tree.root().unwrap()).collect();
        assert_eq!(l.rect(kids[0]).w, 20.0);
        assert_eq!(l.rect(kids[1]).w, 40.0);
        assert_eq!(l.rect(kids[2]).w, 40.0);
        assert_eq!(l.rect(kids[2]).x, 60.0);
    }

    #[test]
    fn inset_fill_reproduces_the_nested_rim_idiom() {
        // `Rectangle { x: 3px; y: 3px; width: parent.width - 6px; ... }`
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::stack().fill()), |b| {
            b.leaf(Node::new(Style::inset_fill(3.0)));
        });
        let l = solve_with(tree, 100.0, 60.0);
        let kid = tree.children(tree.root().unwrap()).next().unwrap();
        assert_eq!(l.rect(kid), Rect::new(3.0, 3.0, 94.0, 54.0));
    }

    #[test]
    fn stack_children_fill_the_parent_by_default() {
        // A bare child of a Rectangle fills it in Slint, and must here too.
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::stack().fill()), |b| {
            b.leaf(Node::new(Style::stack().fill()));
        });
        let l = solve_with(tree, 80.0, 40.0);
        let kid = tree.children(tree.root().unwrap()).next().unwrap();
        assert_eq!(l.rect(kid), Rect::new(0.0, 0.0, 80.0, 40.0));
    }

    #[test]
    fn absolute_child_is_placed_at_its_offset() {
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::stack().fill()), |b| {
            b.leaf(Node::new(Style::stack().at(10.0, 20.0).size(15.0, 25.0)));
        });
        let l = solve_with(tree, 100.0, 100.0);
        let kid = tree.children(tree.root().unwrap()).next().unwrap();
        assert_eq!(l.rect(kid), Rect::new(10.0, 20.0, 15.0, 25.0));
    }

    #[test]
    fn absolute_children_do_not_displace_each_other() {
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::stack().fill()), |b| {
            b.leaf(Node::new(Style::stack().at(5.0, 5.0).size(10.0, 10.0)));
            b.leaf(Node::new(Style::stack().at(5.0, 5.0).size(10.0, 10.0)));
        });
        let l = solve_with(tree, 100.0, 100.0);
        let kids: Vec<_> = tree.children(tree.root().unwrap()).collect();
        assert_eq!(l.rect(kids[0]), l.rect(kids[1]));
    }

    /// Every rect of `tree` as laid out by `l`.
    fn rects(tree: &Tree, l: &Layout) -> Vec<Rect> {
        (0..tree.len() as u32).map(|i| l.rect(NodeId(i))).collect()
    }

    /// A tree of one of several shapes, for a retained solver to follow from
    /// one to the next: a row of boxes and texts whose count, sizes, text and
    /// direction each step changes.
    fn shaped(b: &mut Builder, step: usize) -> &Tree {
        let root = if step % 4 == 3 { Style::row() } else { Style::column() };
        b.build(Node::new(root.align(Align::Start).gap(step as f32).fill()), |b| {
            for i in 0..(2 + step % 3) {
                b.child(Node::new(Style::row().gap(2.0)), |b| {
                    b.leaf(Node::new(Style::stack().size(10.0 + (i * step) as f32, 8.0)));
                    let text = if (i + step) % 2 == 0 { "ABCD" } else { "AB" };
                    b.leaf(Node::text(Style::stack(), TextSpec::new(text, Font::new(10.0)), crate::color::Color::WHITE));
                });
            }
        })
    }

    #[test]
    fn a_retained_solve_is_a_fresh_one() {
        let mut retained = Retained::new();
        let mut b = Builder::new();
        // Back and forth, so a node comes back after it was gone.
        for step in [0, 1, 2, 3, 2, 1, 0, 0, 3, 5] {
            let tree = shaped(&mut b, step);
            let mut m = FixedMetrics::default();
            let kept = retained.solve(tree, Size::new(200.0, 100.0), &mut m);
            let fresh = solve_with(tree, 200.0, 100.0);
            assert_eq!(rects(tree, &kept), rects(tree, &fresh), "at step {step}");
        }
    }

    /// Text measured by one measurer is not what another measures it as.
    #[test]
    fn a_retained_solve_measures_again_with_another_measurer() {
        let mut retained = Retained::new();
        let mut b = Builder::new();
        for ratio in [0.5, 1.0, 0.5] {
            let tree = shaped(&mut b, 0);
            let mut m = FixedMetrics { advance_ratio: ratio, ..FixedMetrics::default() };
            let kept = retained.solve(tree, Size::new(200.0, 100.0), &mut m);
            let fresh = solve(tree, Size::new(200.0, 100.0), &mut FixedMetrics { advance_ratio: ratio, ..FixedMetrics::default() });
            assert_eq!(rects(tree, &kept), rects(tree, &fresh), "at {ratio}");
        }
    }

    #[test]
    fn text_takes_its_measured_size() {
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::column().align(Align::Start).fill()), |b| {
            b.leaf(Node::text(
                Style::stack(),
                TextSpec::new("ABCD", Font::new(10.0)),
                crate::color::Color::WHITE,
            ));
        });
        let l = solve_with(tree, 100.0, 100.0);
        let kid = tree.children(tree.root().unwrap()).next().unwrap();
        // FixedMetrics: 4 chars * 10px * 0.5 advance, 10px * 1.2 line height.
        assert_eq!(l.rect(kid).size(), Size::new(20.0, 12.0));
    }

    #[test]
    fn centering_matches_the_knob_layout_idiom() {
        let mut b = Builder::new();
        let tree =
            b.build(Node::new(Style::row().justify(Justify::Center).align(Align::Center).fill()), |b| {
                b.leaf(Node::new(Style::stack().size(20.0, 20.0)));
            });
        let l = solve_with(tree, 100.0, 60.0);
        let kid = tree.children(tree.root().unwrap()).next().unwrap();
        assert_eq!(l.rect(kid), Rect::new(40.0, 20.0, 20.0, 20.0));
    }

    #[test]
    fn nested_absolute_offsets_accumulate() {
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::stack().fill()), |b| {
            b.child(Node::new(Style::stack().at(10.0, 10.0).size(50.0, 50.0)), |b| {
                b.leaf(Node::new(Style::stack().at(5.0, 5.0).size(10.0, 10.0)));
            });
        });
        let l = solve_with(tree, 100.0, 100.0);
        let outer = tree.children(tree.root().unwrap()).next().unwrap();
        let inner = tree.children(outer).next().unwrap();
        assert_eq!(l.rect(inner), Rect::new(15.0, 15.0, 10.0, 10.0));
    }

    #[test]
    fn percentage_inset_with_negative_margin_centers_on_the_fraction() {
        // The travelling-thumb idiom: a box pinned half a thumb in from each
        // edge turns "fraction of the usable travel" into a percentage the
        // engine can resolve without the widget knowing the resolved width.
        let thumb = 16.0;
        for (frac, want_center) in [(0.0, 8.0), (0.5, 50.0), (1.0, 92.0)] {
            let mut b = Builder::new();
            let tree = b.build(Node::new(Style::stack().fill()), |b| {
                b.child(Node::new(Style::stack().pin_x(thumb / 2.0, thumb / 2.0).at_y(0.0)), |b| {
                    let mut st = Style::stack().at_frac_x(frac, 0.0).size(thumb, thumb);
                    st.margin = Edges { left: -thumb / 2.0, ..Edges::ZERO };
                    b.leaf(Node::new(st));
                });
            });
            let l = solve_with(tree, 100.0, 20.0);
            let travel = tree.children(tree.root().unwrap()).next().unwrap();
            let thumb_id = tree.children(travel).next().unwrap();
            let r = l.rect(thumb_id);
            assert!(
                (r.center().x - want_center).abs() < 0.01,
                "frac {frac} put the center at {} not {want_center}",
                r.center().x
            );
        }
    }

    #[test]
    fn an_anchor_centers_a_node_on_a_fraction_of_its_parent() {
        for (frac, want_center) in [(0.0, 0.0), (0.25, 25.0), (1.0, 100.0)] {
            let mut b = Builder::new();
            let tree = b.build(Node::new(Style::stack().fill()), |b| {
                b.leaf(Node::new(Style::stack().size(20.0, 10.0).place_y(Anchor::at(frac))));
            });
            let l = solve_with(tree, 50.0, 100.0);
            let kid = tree.children(tree.root().unwrap()).next().unwrap();
            assert_eq!(l.rect(kid).center().y, want_center, "at fraction {frac}");
        }
    }

    #[test]
    fn a_clamped_anchor_keeps_the_whole_node_inside_the_parent() {
        // The tick-label case: the end marks would otherwise hang half out of
        // the column they label.
        for (frac, want_y) in [(0.0, 0.0), (0.5, 45.0), (1.0, 90.0)] {
            let mut b = Builder::new();
            let tree = b.build(Node::new(Style::stack().fill()), |b| {
                b.leaf(Node::new(
                    Style::stack().size(20.0, 10.0).place_y(Anchor::at(frac).clamped()),
                ));
            });
            let l = solve_with(tree, 50.0, 100.0);
            let kid = tree.children(tree.root().unwrap()).next().unwrap();
            assert_eq!(l.rect(kid).y, want_y, "at fraction {frac}");
        }
    }

    #[test]
    fn an_anchor_resolves_against_the_parent_rather_than_the_viewport() {
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::stack().fill()), |b| {
            b.child(Node::new(Style::stack().at(10.0, 40.0).size(30.0, 20.0)), |b| {
                b.leaf(Node::new(Style::stack().size(4.0, 4.0).place_y(Anchor::at(0.5))));
            });
        });
        let l = solve_with(tree, 200.0, 200.0);
        let outer = tree.children(tree.root().unwrap()).next().unwrap();
        let inner = tree.children(outer).next().unwrap();
        // Half way down a 20-tall box that starts at y=40, less half of 4.
        assert_eq!(l.rect(inner).y, 48.0);
    }

    #[test]
    fn an_anchor_moves_a_nodes_descendants_with_it() {
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::stack().fill()), |b| {
            b.child(Node::new(Style::stack().size(20.0, 20.0).place_y(Anchor::at(0.5))), |b| {
                b.leaf(Node::new(Style::stack().at(2.0, 3.0).size(4.0, 4.0)));
            });
        });
        let l = solve_with(tree, 100.0, 100.0);
        let outer = tree.children(tree.root().unwrap()).next().unwrap();
        let inner = tree.children(outer).next().unwrap();
        assert_eq!(l.rect(outer).y, 40.0);
        assert_eq!(l.rect(inner).y, 43.0, "the child did not follow its parent");
    }

    #[test]
    fn an_anchor_moves_a_node_without_resizing_it() {
        // Placement is a correction, not a constraint: if it ever fed back into
        // the solver, a second pass would be needed and this would drift.
        let build = |anchor: Option<Anchor>| {
            let mut b = Builder::new();
            let tree = b.build(Node::new(Style::stack().fill()), |b| {
                let mut st = Style::stack().size(20.0, 10.0);
                if let Some(a) = anchor {
                    st = st.place_y(a);
                }
                b.leaf(Node::new(st));
            });
            let l = solve_with(tree, 50.0, 100.0);
            l.rect(tree.children(tree.root().unwrap()).next().unwrap()).size()
        };
        assert_eq!(build(None), build(Some(Anchor::at(0.7).clamped())));
    }

    #[test]
    fn a_node_taller_than_its_parent_clamps_to_the_leading_edge() {
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::stack().fill()), |b| {
            b.leaf(Node::new(Style::stack().size(5.0, 80.0).place_y(Anchor::at(1.0).clamped())));
        });
        let l = solve_with(tree, 50.0, 20.0);
        let kid = tree.children(tree.root().unwrap()).next().unwrap();
        assert_eq!(l.rect(kid).y, 0.0);
    }

    #[test]
    fn nothing_shrinks_unless_it_says_so() {
        // A knob squeezed to 40% of its width is a bug, not a layout, so the
        // default differs from CSS.
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::row().fill()), |b| {
            b.leaf(Node::new(Style::stack().w(80.0)));
            b.leaf(Node::new(Style::stack().w(80.0)));
        });
        let l = solve_with(tree, 100.0, 20.0);
        let kids: Vec<_> = tree.children(tree.root().unwrap()).collect();
        assert_eq!(l.rect(kids[0]).w, 80.0);
        assert_eq!(l.rect(kids[1]).w, 80.0);
    }

    #[test]
    fn shrink_gives_back_the_overflow() {
        // The table case: fixed numeric columns hold their width and the name
        // column gives way instead of the row overflowing.
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::row().fill()), |b| {
            b.leaf(Node::new(Style::stack().w(80.0).shrink(1.0)));
            b.leaf(Node::new(Style::stack().w(80.0)));
        });
        let l = solve_with(tree, 100.0, 20.0);
        let kids: Vec<_> = tree.children(tree.root().unwrap()).collect();
        assert_eq!(l.rect(kids[0]).w, 20.0);
        assert_eq!(l.rect(kids[1]).w, 80.0, "a column with no shrink must hold its width");
    }

    #[test]
    fn wrapping_starts_a_new_line() {
        // The add-button sidebar, which is hand-wrapped into rows of three in
        // the Slint source.
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::row().wrap().fill()), |b| {
            for _ in 0..4 {
                b.leaf(Node::new(Style::stack().size(40.0, 10.0)));
            }
        });
        let l = solve_with(tree, 100.0, 100.0);
        let kids: Vec<_> = tree.children(tree.root().unwrap()).collect();
        assert_eq!(l.rect(kids[1]).y, l.rect(kids[0]).y, "two fit on the first line");
        assert!(l.rect(kids[2]).y > l.rect(kids[0]).y, "the third should have wrapped");
        assert_eq!(l.rect(kids[2]).x, l.rect(kids[0]).x);
    }

    #[test]
    fn an_aspect_ratio_derives_the_dimension_that_was_not_given() {
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::column().align(Align::Start).fill()), |b| {
            b.leaf(Node::new(Style::stack().w(48.0).square()));
            b.leaf(Node::new(Style::stack().h(30.0).aspect(2.0)));
        });
        let l = solve_with(tree, 200.0, 200.0);
        let kids: Vec<_> = tree.children(tree.root().unwrap()).collect();
        assert_eq!(l.rect(kids[0]).size(), Size::new(48.0, 48.0));
        assert_eq!(l.rect(kids[1]).size(), Size::new(60.0, 30.0));
    }

    #[test]
    fn text_that_elides_may_be_laid_out_narrower_than_its_content() {
        // Without this, taffy's automatic minimum size makes the run's own
        // width a floor, the box never gets smaller than the text, and nothing
        // ever elides. CSS has the same trap; there the author writes
        // `min-width: 0` at every site.
        let cell = |elide: bool| {
            let mut b = Builder::new();
            let tree = b.build(Node::new(Style::row().fill()), |b| {
                b.leaf(Node::text(
                    Style::stack().grow(1.0).shrink(1.0),
                    TextSpec {
                        text: "a name far too long for the column".into(),
                        font: Font::new(10.0),
                        overflow: if elide { Overflow::Elide } else { Overflow::Clip },
                        ..Default::default()
                    },
                    crate::color::Color::WHITE,
                ));
                b.leaf(Node::new(Style::stack().w(60.0)));
            });
            let l = solve_with(tree, 100.0, 20.0);
            l.rect(tree.children(tree.root().unwrap()).next().unwrap()).w
        };
        assert_eq!(cell(true), 40.0, "an eliding cell should yield the fixed column its width");
        assert!(cell(false) > 40.0, "without elide the text's own width is a floor");
    }

    #[test]
    fn an_explicit_minimum_still_beats_elision() {
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::row().fill()), |b| {
            let mut st = Style::stack().grow(1.0).shrink(1.0);
            st.min_width = Dim::Px(70.0);
            b.leaf(Node::text(
                st,
                TextSpec {
                    text: "a name far too long".into(),
                    font: Font::new(10.0),
                    overflow: Overflow::Elide,
                    ..Default::default()
                },
                crate::color::Color::WHITE,
            ));
            b.leaf(Node::new(Style::stack().w(60.0)));
        });
        let l = solve_with(tree, 100.0, 20.0);
        let kid = tree.children(tree.root().unwrap()).next().unwrap();
        assert_eq!(l.rect(kid).w, 70.0);
    }

    #[test]
    fn empty_tree_solves_to_nothing() {
        let tree = Tree::new();
        let l = solve_with(&tree, 100.0, 100.0);
        assert!(l.is_empty());
    }
}
