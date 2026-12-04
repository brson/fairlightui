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
        Value::List(xs) => xs.iter().all(distinct),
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

/// `conforms_of`: a value is of its own type, which is what lets a host
/// write back a slot's value into a slot typed by it.
#[test]
fn a_value_is_of_its_own_type() {
    failures("a value not of its own type", |g, seed| {
        let v = g.value(DEPTH);
        let t = formal::of(&v);
        (distinct(&v) && !check::conforms(&v, &t))
            .then(|| fmt!("seed {seed}: {} is not {}", value_to_json(&v), ty_to_json(&t)))
    });
}

/// `conforms_join_left` and `conforms_join_right`: a join has every value
/// of either side.
#[test]
fn a_join_has_every_value_of_either_side() {
    failures("a join without a value of a side", |g, seed| {
        let a = g.ty(DEPTH);
        let b = if g.rng.random_range(0..2) == 0 { g.near(&a, DEPTH) } else { g.ty(DEPTH) };
        let side = if g.rng.random_range(0..2) == 0 { a.clone() } else { b.clone() };
        let v = g.value_of(&side, DEPTH);
        let j = formal::join(a.clone(), b.clone());
        ((check::conforms(&v, &a) || check::conforms(&v, &b)) && !check::conforms(&v, &j)).then(|| {
            fmt!("seed {seed}: {} is of {} or {} but not of their join {}", value_to_json(&v), ty_to_json(&a), ty_to_json(&b), ty_to_json(&j))
        })
    });
}

/// `conforms_widened`: widening a type keeps its values.
#[test]
fn widening_keeps_every_value() {
    failures("a value lost to widening", |g, seed| {
        let t = g.ty(DEPTH);
        let v = g.value_of(&t, DEPTH);
        let w = formal::widened(&t);
        (check::conforms(&v, &t) && !check::conforms(&v, &w))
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
