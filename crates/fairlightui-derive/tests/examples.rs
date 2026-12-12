//! Derivations of particular programs: which literals are leaves, and which
//! are not. The laws say no literal that matters is missed; these say the
//! leaves are no more than they should be, which is what an editor shows.

mod common;

use std::collections::BTreeSet;

use fairlightui_derive::expr::build::*;
use fairlightui_derive::*;

/// The literals of `p` that are leaves of its value, by what they are.
fn leaves(p: &Program) -> Vec<Lit> {
    let v = eval(p, &common::inputs(), true).unwrap_or_else(|e| panic!("{e:?}")).value;
    let leaves: BTreeSet<Span> = v.why.expect("traced").leaves();
    p.literals().into_iter().filter(|(s, _)| leaves.contains(s)).map(|(_, l)| l).collect()
}

fn n(v: f32) -> Lit {
    Lit::Num(v, Unit::None)
}

/// The motivating case: `base * 5`, with `base` a palette entry.
#[test]
fn a_product_of_a_palette_colour_has_both_literals() {
    let mut p = Program::of(let_in("base", name("teal"), binary(Binary::Mul, name("base"), num(5.0))));
    p.palette.push(binding("teal", hex(0x11331f)));
    p.palette.push(binding("unused", hex(0xffffff)));
    assert_eq!(leaves(&p.numbered()), [Lit::Hex(0x11331f), n(5.0)]);
}

/// An element read out of a list depends on it and the index, not on its
/// neighbours.
#[test]
fn an_element_does_not_depend_on_its_neighbours() {
    let p = Program::of(index(list(vec![num(1.0), num(2.0)]), int(0))).numbered();
    assert_eq!(leaves(&p), [n(1.0), Lit::Int(0)]);
}

/// But on whatever chose which list it is read from.
#[test]
fn an_element_depends_on_what_chose_its_list() {
    let p = Program::of(index(
        cond(binary(Binary::Gt, num(3.0), num(2.0)), list(vec![num(1.0)]), list(vec![num(7.0), num(8.0)])),
        int(0),
    ))
    .numbered();
    assert_eq!(leaves(&p), [n(3.0), n(2.0), n(1.0), Lit::Int(0)]);
}

/// An `if` depends on its test and the branch taken, not the other.
#[test]
fn the_branch_not_taken_is_no_leaf() {
    let p = Program::of(cond(boolean(true), num(1.0), num(2.0))).numbered();
    assert_eq!(leaves(&p), [Lit::Bool(true), n(1.0)]);
}

/// `and` decided by its left side does not depend on its right.
#[test]
fn a_short_circuit_leaves_out_its_right_side() {
    let p = Program::of(binary(Binary::And, boolean(false), binary(Binary::Lt, num(1.0), num(2.0)))).numbered();
    assert_eq!(leaves(&p), [Lit::Bool(false)]);
}

/// A prop passed is the caller's literal; one not passed is the default.
#[test]
fn a_prop_leads_to_the_argument_or_the_default() {
    let component = Component {
        props: vec![binding("k", num(2.0)), binding("unused", num(9.0))],
        lets: Vec::new(),
        body: binary(Binary::Mul, name("k"), num(10.0)),
    };
    let mut passed = Program::of(use_of(0, vec![("k", num(5.0))]));
    passed.components.push(component.clone());
    assert_eq!(leaves(&passed.numbered()), [n(10.0), n(5.0)]);

    let mut default = Program::of(use_of(0, vec![]));
    default.components.push(component);
    assert_eq!(leaves(&default.numbered()), [n(2.0), n(10.0)]);
}

/// A loop over a written list depends on each element its body read, and
/// not on the list's length, which is syntax.
#[test]
fn a_loop_depends_on_what_its_body_read() {
    let p = Program::of(for_in("x", Some("i"), list(vec![num(1.0), num(2.0)]), binary(Binary::Mul, name("i"), num(3.0)))).numbered();
    assert_eq!(leaves(&p), [n(3.0)], "the body reads the index alone");
    let p = Program::of(for_in("x", None, list(vec![num(1.0), num(2.0)]), name("x"))).numbered();
    assert_eq!(leaves(&p), [n(1.0), n(2.0)]);
}

/// A theme entry leads into the prelude, through the palette.
#[test]
fn a_theme_entry_leads_into_the_palette() {
    let mut p = Program::of(field(name("theme"), "knob"));
    p.palette.push(binding("grey", hex(0x404040)));
    p.theme.push(binding("knob", binary(Binary::Mul, name("grey"), num(1.5))));
    let p = p.numbered();
    let v = eval(&p, &common::inputs(), true).unwrap().value;
    let leaves = v.why.unwrap().leaves();
    assert!(leaves.iter().all(|s| s.file == File::Prelude), "{leaves:?}");
    assert_eq!(leaves.len(), 2);
}

/// The model and the clock are inputs, not literals.
#[test]
fn the_model_and_the_clock_are_no_leaves() {
    let p = Program::of(binary(Binary::Add, field(name("model"), "m"), name("t"))).numbered();
    assert_eq!(leaves(&p), []);
}

/// A replay that would take the other branch of an `if` says so, rather
/// than make what the traced branch makes.
#[test]
fn a_replay_that_turns_an_if_diverges() {
    let p = Program::of(cond(binary(Binary::Gt, num(3.0), num(2.0)), num(1.0), num(2.0))).numbered();
    let d = eval(&p, &common::inputs(), true).unwrap().value.why.unwrap();
    let three = p.literals()[0].0;
    assert_eq!(d.replay(&|s| (s == three).then(|| n(1.0))), Err(Replay::Diverged(p.main.span)));
    assert_eq!(d.replay(&|s| (s == three).then(|| n(9.0))), Ok(Value::plain(Data::Num(1.0, Unit::None))));
}

/// A name is bound by the innermost binding of it.
#[test]
fn the_innermost_binding_is_found() {
    let mut p = Program::of(let_in("x", num(2.0), name("x")));
    p.lets.push(binding("x", num(1.0)));
    p.palette.push(binding("x", num(0.0)));
    let p = p.numbered();
    assert_eq!(leaves(&p), [n(2.0)]);
    let Kind::Let(_, _, body) = &p.main.kind else { unreachable!() };
    assert_eq!(resolve(&p)[&body.span], Binder::Local { at: p.main.span, index: false });
}

/// An element of a model list is an input, as the list is, and a loop over
/// one traces each element.
#[test]
fn a_model_lists_elements_are_inputs() {
    let p = Program::of(binary(Binary::Mul, index(field(name("model"), "ms"), int(1)), num(2.0))).numbered();
    assert_eq!(leaves(&p), [Lit::Int(1), n(2.0)]);
    let p = Program::of(for_in("x", None, field(name("model"), "ms"), binary(Binary::Add, name("x"), num(1.0)))).numbered();
    assert_eq!(leaves(&p), [n(1.0)]);
}

/// Which element an index reads is a decision: a replay whose index names
/// another diverges, as an `if` turned the other way does.
#[test]
fn an_edited_index_diverges() {
    let p = Program::of(index(list(vec![num(1.0), num(2.0)]), int(0))).numbered();
    let d = eval(&p, &common::inputs(), true).unwrap().value.why.unwrap();
    let (zero, _) = p.literals().into_iter().find(|(_, l)| *l == Lit::Int(0)).unwrap();
    assert_eq!(d.replay(&|s| (s == zero).then_some(Lit::Int(1))), Err(Replay::Diverged(p.main.span)));
    assert!(matches!(d.replay(&|s| (s == zero).then_some(Lit::Int(5))), Err(Replay::Diverged(_))));
}
