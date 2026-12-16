//! Hit-testing against a display list's semantics entries.

use crate::display::{Cmd, DisplayList, SemanticEntry};
use crate::geom::{Point, Rect};
use crate::node::Id;
use crate::source::Outline;

/// What was found under a point.
#[derive(Clone, PartialEq, Debug)]
pub struct Hit<'a> {
    pub id: Id,
    pub entry: &'a SemanticEntry,
}

/// The topmost control under `p` that accepts pointer input, unless one
/// turned off is above it: that takes nothing, and keeps the pointer from
/// what is under it, as a button greyed out on a row that is a button does
/// not select the row.
///
/// Entries are emitted back-to-front, so scanning in reverse visits the
/// topmost first. Entries with no id cannot be targeted, since input bindings
/// address controls by id.
pub fn hit_test(list: &DisplayList, p: Point) -> Option<Hit<'_>> {
    control_at(list, p).filter(|h| h.entry.semantics.accepts_pointer())
}

/// The topmost control under `p`, turned off or not: one with actions,
/// which is what the pointer is over, whether or not it takes it.
pub fn control_at(list: &DisplayList, p: Point) -> Option<Hit<'_>> {
    list.semantics.iter().rev().find_map(|e| {
        let id = e.id?;
        if !e.semantics.actions.is_empty() && e.visible_rect().contains(p) {
            Some(Hit { id, entry: e })
        } else {
            None
        }
    })
}

/// Every control under `p`, topmost first.
///
/// Useful for tests and for the audit harness, which wants to know about
/// controls that another control is sitting on top of.
pub fn hit_test_all(list: &DisplayList, p: Point) -> impl Iterator<Item = Hit<'_>> {
    list.semantics.iter().rev().filter_map(move |e| {
        let id = e.id?;
        if e.semantics.accepts_pointer() && e.visible_rect().contains(p) {
            Some(Hit { id, entry: e })
        } else {
            None
        }
    })
}

/// The topmost thing drawn under `p`, control or not, inside every clip
/// around it.
///
/// For an editor picking what to change, which wants the surface that was
/// painted there rather than the control that would take a click. Content
/// in a scrolled region is found where it is at no scroll.
pub fn drawn_at(list: &DisplayList, p: Point) -> Option<&Cmd> {
    let mut clips: Vec<Rect> = Vec::new();
    let mut found = None;
    for cmd in &list.cmds {
        match cmd {
            Cmd::PushClip(r) => {
                let r = clips.last().map_or(*r, |c| c.intersect(r));
                clips.push(r);
            }
            Cmd::PopClip => {
                clips.pop();
            }
            _ => {
                let Some(rect) = cmd.rect() else { continue };
                let visible = clips.last().map_or(rect, |c| c.intersect(&rect));
                if visible.contains(p) && cmd.finishes().any(|f| !f.albedo.is_invisible() || f.emission != crate::color::Color::BLACK) {
                    found = Some(cmd);
                }
            }
        }
    }
    found
}

/// The innermost element written under `p`, by its index in `o`'s
/// elements: the one that painted there, or one inside it that painted
/// nothing there, such as a `row` between its children.
///
/// An element's box is where it was laid out, and one inside what painted
/// at `p` is in front of it. Where nothing painted, it is the innermost
/// box about `p`.
pub fn element_at(o: &Outline, list: &DisplayList, p: Point) -> Option<usize> {
    let painted = drawn_at(list, p).and_then(Cmd::key).and_then(|k| o.of(k));
    let inside = o.written.iter().rposition(|w| w.rect.is_some_and(|r| r.contains(p)));
    match (painted, inside) {
        (Some(a), Some(b)) if o.ancestry(b).any(|i| i == a) => Some(b),
        (Some(a), _) => Some(a),
        (None, b) => b,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::Builder;
    use crate::color::Color;
    use crate::display::flatten;
    use crate::geom::Size;
    use crate::layout::solve;
    use crate::node::{Node, Style};
    use crate::semantics::{Actions, Role, Semantics};
    use crate::text::FixedMetrics;

    const A: Id = Id::new("a");
    const B: Id = Id::new("b");
    const DECOR: Id = Id::new("decor");

    fn button(x: f32, y: f32, w: f32, h: f32, id: Id) -> Node {
        Node::fill(Style::stack().at(x, y).size(w, h), Color::WHITE)
            .id(id)
            .semantics(Semantics::new(Role::Button).actions(Actions::ACTIVATE))
    }

    fn build(f: impl FnOnce(&mut Builder), w: f32, h: f32) -> DisplayList {
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::stack().fill()), f);
        let mut m = FixedMetrics::default();
        let l = solve(tree, Size::new(w, h), &mut m);
        flatten(tree, &l)
    }

    #[test]
    fn a_control_turned_off_keeps_the_pointer_from_what_is_under_it() {
        let dl = build(
            |b| {
                b.leaf(button(0.0, 0.0, 60.0, 60.0, B));
                let off = Semantics::new(Role::Button).actions(Actions::ACTIVATE).disabled(true);
                b.leaf(Node::fill(Style::stack().at(10.0, 10.0).size(20.0, 20.0), Color::WHITE).id(A).semantics(off));
            },
            100.0,
            100.0,
        );
        assert_eq!(hit_test(&dl, Point::new(20.0, 20.0)), None, "over the one turned off");
        assert_eq!(control_at(&dl, Point::new(20.0, 20.0)).unwrap().id, A);
        assert_eq!(hit_test(&dl, Point::new(50.0, 50.0)).unwrap().id, B, "beside it");
    }

    #[test]
    fn finds_the_control_under_the_point() {
        let dl = build(
            |b| {
                b.leaf(button(0.0, 0.0, 20.0, 20.0, A));
                b.leaf(button(40.0, 0.0, 20.0, 20.0, B));
            },
            100.0,
            100.0,
        );
        assert_eq!(hit_test(&dl, Point::new(10.0, 10.0)).unwrap().id, A);
        assert_eq!(hit_test(&dl, Point::new(50.0, 10.0)).unwrap().id, B);
        assert!(hit_test(&dl, Point::new(30.0, 10.0)).is_none());
    }

    #[test]
    fn topmost_wins_when_controls_overlap() {
        let dl = build(
            |b| {
                b.leaf(button(0.0, 0.0, 50.0, 50.0, A));
                b.leaf(button(0.0, 0.0, 50.0, 50.0, B));
            },
            100.0,
            100.0,
        );
        // B is emitted last, so it is on top.
        assert_eq!(hit_test(&dl, Point::new(10.0, 10.0)).unwrap().id, B);
        let all: Vec<Id> = hit_test_all(&dl, Point::new(10.0, 10.0)).map(|h| h.id).collect();
        assert_eq!(all, vec![B, A]);
    }

    #[test]
    fn decorative_nodes_are_not_hit() {
        let dl = build(
            |b| {
                b.leaf(
                    Node::fill(Style::stack().at(0.0, 0.0).size(50.0, 50.0), Color::WHITE)
                        .id(DECOR)
                        .semantics(Semantics::new(Role::Label)),
                );
            },
            100.0,
            100.0,
        );
        assert!(hit_test(&dl, Point::new(10.0, 10.0)).is_none());
    }

    #[test]
    fn clipped_away_parts_are_not_hit() {
        let dl = build(
            |b| {
                b.child(
                    Node::new(Style::stack().at(0.0, 0.0).size(30.0, 30.0).clip()),
                    |b| {
                        // Extends past the clip; only the first 30px are live.
                        b.leaf(button(0.0, 0.0, 100.0, 20.0, A));
                    },
                );
            },
            200.0,
            200.0,
        );
        assert_eq!(hit_test(&dl, Point::new(10.0, 10.0)).unwrap().id, A);
        assert!(hit_test(&dl, Point::new(50.0, 10.0)).is_none());
    }

    #[test]
    fn hidden_controls_are_not_hit() {
        let dl = build(
            |b| {
                let mut n = button(0.0, 0.0, 50.0, 50.0, A);
                n.style = n.style.hidden();
                b.leaf(n);
            },
            100.0,
            100.0,
        );
        assert!(hit_test(&dl, Point::new(10.0, 10.0)).is_none());
    }

    #[test]
    fn far_edges_are_exclusive() {
        let dl = build(
            |b| {
                b.leaf(button(0.0, 0.0, 20.0, 20.0, A));
            },
            100.0,
            100.0,
        );
        assert!(hit_test(&dl, Point::new(19.9, 19.9)).is_some());
        assert!(hit_test(&dl, Point::new(20.0, 10.0)).is_none());
    }
}
