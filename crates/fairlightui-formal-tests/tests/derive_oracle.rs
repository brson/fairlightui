//! The derivations of `crates/fairlightui-derive` held to the Lean model's.
//!
//! The model's laws are proved of any operator semantics; the oracle runs it
//! with one, of whole numbers, booleans and lists, that the Rust computes the
//! same (`formal/Fairlight/Derive/Concrete.lean`). Generated programs of that
//! fragment are evaluated both ways, and what each made and the leaves of
//! its derivation must agree, which ties the Rust's derivations to the
//! model's where the laws are proved. The programs have whole numbers,
//! booleans, lists, records, fields, the builtins of whole numbers and a
//! material, which the model has as a `let` of the builtin that makes it
//! of its definition's record.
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
    /// Whether to write only what the model of the checker has too: no
    /// `let` and no loop.
    shared: bool,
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
        match self.rng.random_range(0..15) {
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
            // A record of some of three names, each once.
            11 => self.record(atoms, depth),
            // A field, mostly of a record written out.
            12 | 13 => {
                let base = match self.rng.random_range(0..3) {
                    0 => sub(self),
                    _ => self.record(atoms, depth),
                };
                field(base, self.pick(&["a", "b", "c"]))
            }
            // A builtin of whole numbers, mostly given as many as it takes.
            14 => {
                let f = self.pick(&[Builtin::Clamp, Builtin::Min, Builtin::Max, Builtin::Abs]);
                let n = match self.rng.random_range(0..4) {
                    0 => self.rng.random_range(0..4),
                    _ => f.arity(),
                };
                call(f, (0..n).map(|_| sub(self)).collect())
            }
            // No `let` and no loop where the checker's model is asked too:
            // another of what it has, a comparison of a name.
            8..=10 if self.shared => binary(Binary::Eq, sub(self), self.pick(atoms)),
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

impl Gen {
    fn record(&mut self, atoms: &[Expr], depth: u32) -> Expr {
        let keys: Vec<&str> = ["a", "b", "c"].into_iter().filter(|_| self.rng.random_range(0..3) != 0).collect();
        let fields = keys.into_iter().map(|k| (k, self.expr(atoms, depth.saturating_sub(1)))).collect();
        record(fields)
    }
}

/// A list literal of `es` as the oracle reads it: a chain of `cons`es.
fn chain<'a>(es: impl DoubleEndedIterator<Item = &'a Expr>) -> Json {
    es.rev().fold(json!("nil"), |rest, x| json!({"cons": [encode(x), rest]}))
}

/// `p` as the oracle reads it: its materials as `let`s around its main
/// expression, each the builtin numbered past `Builtin::ALL` by the
/// material's place, of its definition's record.
fn program(p: &Program) -> Json {
    p.materials.iter().enumerate().rev().fold(encode(&p.main), |body, (i, b)| {
        let made = json!({"call": [Builtin::ALL.len() + i, {"cons": [encode(&b.value), "nil"]}]});
        json!({"let": [&*b.name, made, body]})
    })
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
        Kind::List(xs) => chain(xs.iter()),
        Kind::Record(fs) => json!({"record": [fs.iter().map(|(k, _)| &**k).collect::<Vec<_>>(), chain(fs.iter().map(|(_, e)| e))]}),
        Kind::Field(r, k) => json!({"field": [encode(r), &**k]}),
        Kind::Call(f, args) => {
            let f = Builtin::ALL.iter().position(|g| g == f).expect("every builtin is in ALL");
            json!({"call": [f, chain(args.iter())]})
        }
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
        Data::Record(fs) => json!({"record": fs.iter().map(|(k, v)| json!([&**k, value(v)])).collect::<Vec<_>>()}),
        Data::Material(i, fs) => json!({"material": [i, fs.iter().map(|(k, v)| json!([&**k, value(v)])).collect::<Vec<_>>()]}),
        other => unreachable!("not in the fragment: {other:?}"),
    }
}

#[test]
fn the_rusts_derivations_are_the_models() {
    if std::env::var("FORMAL_ORACLE_TEST").is_err() {
        println!("Skipping the oracle tests (set FORMAL_ORACLE_TEST=1 to run)");
        return;
    }
    let atoms = [int(0), int(1), int(2), int(-1), boolean(true), boolean(false), name("paint")];
    let inputs = Inputs { t: 0.0, model: Vec::new() };
    let mut queries = Vec::new();
    let mut rust = Vec::new();
    let mut programs = Vec::new();
    // Ten programs a seed, so that a record's field, which a random program
    // reads without failing one time in a hundred, is read often enough.
    for seed in env_seeds("FORMAL_ORACLE", 0, 2000) {
        let mut g = Gen { rng: Pcg64::seed_from_u64(seed), shared: false };
        for _ in 0..10 {
            let mut p = Program::of(g.expr(&atoms, 5));
            p.materials = vec![binding("paint", record(vec![("roughness", int(1)), ("metallic", int(0))]))];
            let p = p.numbered();
            queries.push(json!({"derive": program(&p)}));
            rust.push(match eval(&p, &inputs, true) {
                Ok(e) => {
                    let leaves: Vec<u32> = e.value.why.as_ref().expect("traced").leaves().iter().map(|s| s.at).collect();
                    json!([value(&e.value), leaves])
                }
                Err(_) => Json::Null,
            });
            programs.push((seed, p));
        }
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

/// The model of the checker and the derivation calculus, each held to its
/// own Rust by the tests above, held to each other on what both have:
/// expressions of whole numbers, booleans, lists and records over names
/// bound to values of each, run both ways by the oracle's `agree`, which
/// says whether what the calculus makes, of its kind, is among the outcomes
/// the checker's evaluator says a run could have, and a failure where it
/// makes nothing. See `formal/Fairlight/Bridge.lean`.
#[test]
fn the_two_models_agree() {
    if std::env::var("FORMAL_ORACLE_TEST").is_err() {
        println!("Skipping the oracle tests (set FORMAL_ORACLE_TEST=1 to run)");
        return;
    }
    let env = json!([
        ["x", {"int": 2}],
        ["y", {"bool": true}],
        ["zs", {"list": [{"int": 1}, {"int": -1}]}],
        ["r", {"record": [["a", {"int": 0}], ["b", {"bool": false}]]}],
    ]);
    let atoms = [int(0), int(1), int(-1), boolean(true), boolean(false), name("x"), name("y"), name("zs"), name("r")];
    let mut queries = Vec::new();
    let mut written = Vec::new();
    for seed in env_seeds("FORMAL_ORACLE", 0, 2000) {
        let mut g = Gen { rng: Pcg64::seed_from_u64(seed), shared: true };
        for _ in 0..10 {
            let e = Program::of(g.expr(&atoms, 3)).numbered().main;
            queries.push(json!({"agree": [env, encode(&e)]}));
            written.push((seed, e));
        }
    }
    let answers = ask_oracle(&queries);
    let (mut valued, mut failures) = (0, Vec::new());
    for (a, (seed, e)) in answers.iter().zip(&written) {
        assert!(!a.is_null(), "seed {seed}: outside what both models have: {e:?}");
        valued += !a[1].is_null() as usize;
        if a[0] != json!(true) {
            failures.push(format!("seed {seed}: {e:?}\n  calculus: {}\n  checker:  {}", a[1], a[2]));
        }
    }
    println!("{} expressions, {valued} of which made a value", written.len());
    assert!(failures.is_empty(), "{} of {} disagree:\n{}", failures.len(), written.len(), failures.iter().take(10).join("\n"));
    assert!(valued * 5 > written.len(), "only {valued} of {} made a value", written.len());
}
