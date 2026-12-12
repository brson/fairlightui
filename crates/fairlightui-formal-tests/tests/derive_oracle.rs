//! The derivations of `crates/fairlightui-derive` held to the Lean model's.
//!
//! The model's laws are proved of any operator semantics; the oracle runs it
//! with one, of whole numbers, booleans and lists, that the Rust computes the
//! same (`formal/Fairlight/Derive/Concrete.lean`). Generated programs of that
//! fragment are evaluated both ways, and what each made and the leaves of
//! its derivation must agree, which ties the Rust's derivations to the
//! model's where the laws are proved.
//!
//! Needs the oracle built (`just formal-build`), so it runs only when asked:
//!
//! ```text
//! FORMAL_ORACLE_TEST=1 cargo test -p fairlightui-formal-tests --test derive_oracle
//! ```
//!
//! Seeds come from `FORMAL_ORACLE_SEED` and `FORMAL_ORACLE_COUNT`.

use rmx::prelude::*;
use rmx::rand_pcg::Pcg64;
use rmx::serde_json::{Value as Json, json};

use fairlightui_derive::expr::build::*;
use fairlightui_derive::*;
use fairlightui_formal_tests::*;

struct Gen {
    rng: Pcg64,
}

impl Gen {
    fn pick<T: Clone>(&mut self, xs: &[T]) -> T {
        xs[self.rng.random_range(0..xs.len())].clone()
    }

    /// An expression at most `depth` deep, of `atoms` and the names the
    /// `let`s and loops around it bound.
    fn expr(&mut self, atoms: &[Expr], depth: u32) -> Expr {
        if depth == 0 || self.rng.random_range(0..4) == 0 {
            return self.pick(atoms);
        }
        let sub = |g: &mut Gen| g.expr(atoms, depth - 1);
        match self.rng.random_range(0..11) {
            0 => unary(self.pick(&[Unary::Neg, Unary::Not]), sub(self)),
            1..=3 => {
                let ops: Vec<Binary> = Binary::ALL.into_iter().filter(|op| *op != Binary::Div).collect();
                let op = self.pick(&ops);
                binary(op, sub(self), sub(self))
            }
            4 => cond(sub(self), sub(self), sub(self)),
            5 => index(sub(self), sub(self)),
            6 | 7 => {
                let n = self.rng.random_range(0..4);
                list((0..n).map(|_| sub(self)).collect())
            }
            8 => {
                let value = sub(self);
                let inner: Vec<Expr> = atoms.iter().cloned().chain([name("z")]).collect();
                let_in("z", value, self.expr(&inner, depth - 1))
            }
            _ => {
                let over = sub(self);
                let inner: Vec<Expr> = atoms.iter().cloned().chain([name("e"), name("n")]).collect();
                let index = self.pick(&[Some("n"), None]);
                for_in("e", index, over, self.expr(&inner, depth - 1))
            }
        }
    }
}

/// `e` as the oracle reads it, each literal named by its place.
fn encode(e: &Expr) -> Json {
    let op = |b: Binary| Binary::ALL.iter().position(|o| *o == b).expect("every operator is in ALL");
    match &e.kind {
        Kind::Lit(Lit::Int(n)) => json!({"lit": [e.span.at, {"int": n}]}),
        Kind::Lit(Lit::Bool(b)) => json!({"lit": [e.span.at, {"bool": b}]}),
        Kind::Lit(other) => unreachable!("not in the fragment: {other:?}"),
        Kind::Name(n) => json!({"name": &**n}),
        Kind::Unary(u, a) => json!({"un": [if *u == Unary::Neg { 0 } else { 1 }, encode(a)]}),
        // Decided when the left side is what decides it: false for `and`.
        Kind::Binary(Binary::And, a, b) => json!({"logic": [false, encode(a), encode(b)]}),
        Kind::Binary(Binary::Or, a, b) => json!({"logic": [true, encode(a), encode(b)]}),
        Kind::Binary(b, x, y) => json!({"bin": [op(*b), encode(x), encode(y)]}),
        Kind::Cond(c, a, b) => json!({"cond": [encode(c), encode(a), encode(b)]}),
        Kind::Let(n, v, body) => json!({"let": [&**n, encode(v), encode(body)]}),
        Kind::List(xs) => xs.iter().rev().fold(json!("nil"), |rest, x| json!({"cons": [encode(x), rest]})),
        Kind::Index(l, i) => json!({"index": [encode(l), encode(i)]}),
        Kind::For { item, index, list, body } => {
            json!({"each": [&**item, index.as_deref(), encode(list), encode(body)]})
        }
        other => unreachable!("not in the fragment: {other:?}"),
    }
}

/// A value as the oracle writes it.
fn value(v: &Value) -> Json {
    match &v.data {
        Data::Int(n) => json!({"int": n}),
        Data::Bool(b) => json!({"bool": b}),
        Data::Word(s) => json!({"word": &**s}),
        Data::List(xs) => json!({"list": xs.iter().map(value).collect::<Vec<_>>()}),
        other => unreachable!("not in the fragment: {other:?}"),
    }
}

#[test]
fn the_rusts_derivations_are_the_models() {
    if std::env::var("FORMAL_ORACLE_TEST").is_err() {
        println!("Skipping the oracle tests (set FORMAL_ORACLE_TEST=1 to run)");
        return;
    }
    let atoms = [int(0), int(1), int(2), int(-1), boolean(true), boolean(false)];
    let inputs = Inputs { t: 0.0, model: Vec::new() };
    let mut queries = Vec::new();
    let mut rust = Vec::new();
    let mut programs = Vec::new();
    for seed in env_seeds("FORMAL_ORACLE", 0, 2000) {
        let mut g = Gen { rng: Pcg64::seed_from_u64(seed) };
        let p = Program::of(g.expr(&atoms, 5)).numbered();
        queries.push(json!({"derive": encode(&p.main)}));
        rust.push(match eval(&p, &inputs, true) {
            Ok(e) => {
                let leaves: Vec<u32> = e.value.why.as_ref().expect("traced").leaves().iter().map(|s| s.at).collect();
                json!([value(&e.value), leaves])
            }
            Err(_) => Json::Null,
        });
        programs.push((seed, p));
    }
    let answers = ask_oracle(&queries);
    let mut valued = 0;
    for ((model, rust), (seed, p)) in answers.iter().zip(&rust).zip(&programs) {
        valued += !model.is_null() as usize;
        assert_eq!(model, rust, "seed {seed}: the model and the Rust differ of\n{:?}", p.main);
    }
    println!("{} programs, {valued} of which made a value", programs.len());
    assert!(valued * 5 > programs.len(), "only {valued} of {} made a value", programs.len());
}
