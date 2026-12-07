//! Laws of the check pass's types, held to the Rust directly.
//!
//! These are what the Lean model in `formal/` proves of its transcription
//! (`formal/Fairlight/Proofs/Laws.lean`): a law that fails here is one the
//! model cannot prove, and the test finds it faster than a failed proof says
//! why. They need no oracle, so they run with the rest of the suite. Seeds
//! come from `FORMAL_LAWS_SEED` and `FORMAL_LAWS_COUNT`.

use rmx::prelude::*;

use fairlightui_lang::check::{self, Ty};
use fairlightui_lang::diag::Span;
use fairlightui_lang::formal;
use fairlightui_lang::value::Value;
use fairlightui_formal_tests::*;

const DEPTH: u32 = 3;
const PER_SEED: usize = 20;

/// Whether each record in a value names each of its fields once, which
/// `conforms_of` assumes.
fn distinct(v: &Value) -> bool {
    match v {
        Value::List(xs) | Value::Tuple(xs) | Value::Call(_, xs) => xs.iter().all(distinct),
        Value::Record(fs) => {
            fs.iter().enumerate().all(|(i, (k, _))| fs[..i].iter().all(|(j, _)| j != k)) && fs.iter().all(|(_, x)| distinct(x))
        }
        _ => true,
    }
}

fn failures(what: &str, mut law: impl FnMut(&mut Gen, u64) -> Option<String>) {
    let mut failed = Vec::new();
    for seed in env_seeds("FORMAL_LAWS", 0, 200) {
        let mut g = Gen::new(seed);
        for _ in 0..PER_SEED {
            if let Some(f) = law(&mut g, seed) {
                failed.push(f);
            }
        }
    }
    assert!(failed.is_empty(), "{what}: {} failures\n{}", failed.len(), failed.iter().take(10).join("\n"));
}

/// Whether a binding of type `t` holds `v`, as it holds it: `check::held_as`,
/// then `check::conforms`. Each law says a binding takes a value, so each
/// asks this.
fn takes(v: &Value, t: &Ty) -> bool {
    check::conforms(&check::held_as(v.clone(), t), t)
}

/// `conforms_of` and `heldAs_holds`: a value is of its own type, which is
/// what lets a host write back a slot's value into a slot typed by it.
#[test]
fn a_value_is_of_its_own_type() {
    failures("a value not of its own type", |g, seed| {
        let v = g.value(DEPTH);
        let t = formal::of(&v);
        (distinct(&v) && !takes(&v, &t))
            .then(|| fmt!("seed {seed}: {} is not {}", value_to_json(&v), ty_to_json(&t)))
    });
}

/// `conforms_join_left` and `conforms_join_right`: a join has every value
/// of either side, as a binding of it holds them.
#[test]
fn a_join_has_every_value_of_either_side() {
    failures("a join without a value of a side", |g, seed| {
        let a = g.ty(DEPTH);
        let b = if g.rng.random_range(0..2) == 0 { g.near(&a, DEPTH) } else { g.ty(DEPTH) };
        let side = if g.rng.random_range(0..2) == 0 { a.clone() } else { b.clone() };
        let v = g.value_of(&side, DEPTH);
        let j = formal::join(a.clone(), b.clone());
        ((check::conforms(&v, &a) || check::conforms(&v, &b)) && !takes(&v, &j)).then(|| {
            fmt!("seed {seed}: {} is of {} or {} but not of their join {}", value_to_json(&v), ty_to_json(&a), ty_to_json(&b), ty_to_json(&j))
        })
    });
}

/// Whether a type is definite: no unknown in it, and no number of unknown
/// unit, which is where `fits_sound` holds.
fn definite(t: &Ty) -> bool {
    use fairlightui_lang::check::UnitOf;
    match t {
        Ty::Unknown | Ty::Num(UnitOf::Unknown) => false,
        Ty::List(t) => definite(t),
        Ty::Record(fs) => fs.iter().all(|(_, t)| definite(t)),
        Ty::Either(ts) | Ty::Tagged(_, ts) | Ty::Tuple(ts) => ts.iter().all(definite),
        _ => true,
    }
}

/// `fits_sound`: a value of a definite type that fits a declared one is of
/// the declared one, as the parameter holds it, which is what a component's
/// argument checked by `fits` promises its parameter.
#[test]
fn what_fits_is_of_the_declared_type() {
    failures("a fitting type with a value not of the declared one", |g, seed| {
        let a = g.ty(DEPTH);
        let b = match g.rng.random_range(0..3) {
            0 => g.near(&a, DEPTH),
            1 => a.clone(),
            _ => g.ty(DEPTH),
        };
        let v = g.value_of(&a, DEPTH);
        (definite(&a) && formal::fits(&a, &b) && check::conforms(&v, &a) && !takes(&v, &b)).then(|| {
            fmt!("seed {seed}: {} is of {}, which fits {}, but not of it", value_to_json(&v), ty_to_json(&a), ty_to_json(&b))
        })
    });
}

/// `conforms_widened`: widening a type keeps its values, as a list's
/// elements' type holds each of them.
#[test]
fn widening_keeps_every_value() {
    failures("a value lost to widening", |g, seed| {
        let t = g.ty(DEPTH);
        let v = g.value_of(&t, DEPTH);
        let w = formal::widened(&t);
        (check::conforms(&v, &t) && !takes(&v, &w))
            .then(|| fmt!("seed {seed}: {} is of {} but not of {}", value_to_json(&v), ty_to_json(&t), ty_to_json(&w)))
    });
}

/// `satisfies_unknown`: what the check pass cannot work out, it says nothing
/// of.
#[test]
fn an_unknown_is_silence() {
    for w in wants() {
        assert!(check::satisfies(&w, &Ty::Unknown, "it", Span::default()).is_ok(), "{w:?}");
    }
}

/// `expr_sound`: what an expression the check pass says nothing of makes is
/// of the type it gives it, as a binding of the type holds it, so that an
/// expression means the same written in place as bound to a name.
#[test]
fn what_an_expression_makes_is_of_its_type() {
    failures("a value not of its expression's type", |g, seed| {
        let names: Vec<String> = (0..3).map(|i| fmt!("v{i}")).collect();
        let ty = |g: &mut Gen| match g.rng.random_range(0..4) {
            0 => Ty::Bool,
            1 => g.ty(2),
            _ => g.operand(1),
        };
        // A value of each type, as its binding holds it: `value_of` makes
        // one of another type now and then, for the readers' refusals.
        let of = |g: &mut Gen, t: &Ty| {
            (0..20).map(|_| check::held_as(g.value_of(t, 1), t)).find(|v| check::conforms(v, t))
        };
        let types: Vec<Ty> = names.iter().map(|_| ty(g)).collect();
        let values: Vec<Value> = types.iter().map(|t| of(g, t)).collect::<Option<_>>()?;
        let mut globals = formal::Globals::default();
        for &k in &SLOTS[..2] {
            let t = ty(g);
            let v = of(g, &t)?;
            globals.slots.push((k.to_string(), t, v));
        }
        globals.theme.push((THEME[0].to_string(), g.finish()));
        // Half of them joins, where a run makes one side and the type says
        // their join.
        let src = match g.rng.random_range(0..2) {
            0 => g.expr(DEPTH, &names).0,
            _ => g.joined(1, &names).0,
        };
        let vars: Vec<(String, Ty)> = names.iter().cloned().zip(types.iter().cloned()).collect();
        let vals: Vec<(String, Value)> = names.iter().cloned().zip(values.iter().cloned()).collect();
        match formal::expr(&src, &vars, &vals, &globals) {
            (t, false, Some(v)) if distinct(&v) && !check::conforms(&v, &t) => {
                Some(fmt!("seed {seed}: `{src}` with {vals:?} makes {}, not of {}", value_to_json(&v), ty_to_json(&t)))
            }
            _ => None,
        }
    });
}
