//! The check pass's types and the readers' rules held to the Lean model's
//! oracle.
//!
//! Generates types, values and wants from seeds, and asks the Rust and the
//! oracle the same questions: whether a type satisfies a want, whether the
//! reader accepts a value, whether a value is of a type and whether it names
//! a `for`'s repetition, and what two types join to, a type widens to and a
//! value's type is.
//!
//! Needs the oracle built (`just formal-build`), so it runs only when asked:
//!
//! ```text
//! FORMAL_ORACLE_TEST=1 cargo test -p fairlightui-formal-tests --test oracle_tests
//! ```
//!
//! `just test-formal` builds and runs it. Seeds come from
//! `FORMAL_ORACLE_SEED` and `FORMAL_ORACLE_COUNT`.

use rmx::prelude::*;
use rmx::serde_json::{Value as Json, json};

use fairlightui_lang::check::{self, Ty, UnitOf};
use fairlightui_lang::diag::Span;
use fairlightui_lang::formal;
use fairlightui_lang::schema::Want;
use fairlightui_lang::unit::Unit;
use fairlightui_lang::value::Value;
use fairlightui_formal_tests::*;

const DEPTH: u32 = 3;
const PER_SEED: usize = 10;

fn cases(seed: u64) -> Vec<Question<Json>> {
    let mut g = Gen::new(seed);
    let wants = wants();
    let mut out = Vec::new();
    for _ in 0..PER_SEED {
        let a = g.ty(DEPTH);
        let b = g.ty(DEPTH);
        let v = g.value_of(&a, DEPTH);
        let x = g.value(DEPTH);
        // A value written as one of the forms a motion, a profile or a
        // finish has, which values at random seldom are, and its type.
        let f = g.form();
        let tf = formal::of(&f);
        let (ta, vj, xj, fj, tfj) = (ty_to_json(&a), value_to_json(&v), value_to_json(&x), value_to_json(&f), ty_to_json(&tf));
        for &w in &wants {
            let wj = want_to_json(w);
            for (tj, t) in [(&ta, &a), (&tfj, &tf)] {
                out.push(Question {
                    query: json!({ "satisfies": [wj, tj] }),
                    rust: json!(check::satisfies(&w, t, "it", Span::default()).is_ok()),
                    what: fmt!("seed {seed}: satisfies {wj} {tj}"),
                });
            }
            for (vj, v) in [(&vj, &v), (&xj, &x), (&fj, &f)] {
                out.push(Question {
                    query: json!({ "accepts": [wj, vj] }),
                    rust: json!(formal::accepts(w, v)),
                    what: fmt!("seed {seed}: accepts {wj} {vj}"),
                });
            }
        }
        for (vj, v) in [(&vj, &v), (&xj, &x)] {
            out.push(Question {
                query: json!({ "conforms": [vj, ta] }),
                rust: json!(check::conforms(v, &a)),
                what: fmt!("seed {seed}: conforms {vj} {ta}"),
            });
            out.push(Question {
                query: json!({ "isKey": vj }),
                rust: json!(formal::is_key(v)),
                what: fmt!("seed {seed}: isKey {vj}"),
            });
            out.push(Question {
                query: json!({ "of": vj }),
                rust: ty_to_json(&formal::of(v)),
                what: fmt!("seed {seed}: of {vj}"),
            });
        }
        // Joins of a type with itself and of two alike are where the rules
        // have cases of their own; two at random mostly make a union.
        let near = g.near(&a, DEPTH);
        for (p, q) in [(&a, &b), (&a, &a), (&a, &near), (&b, &Ty::List(Box::new(a.clone())))] {
            let (pj, qj) = (ty_to_json(p), ty_to_json(q));
            out.push(Question {
                query: json!({ "join": [pj, qj] }),
                rust: ty_to_json(&formal::join(p.clone(), q.clone())),
                what: fmt!("seed {seed}: join {pj} {qj}"),
            });
        }
        // Whether one fits another, at the pairs `join` is asked of and
        // the other way round, where a near type is what an argument
        // usually is of its parameter's.
        for (p, q) in [(&a, &b), (&a, &a), (&a, &near), (&near, &a), (&Ty::List(Box::new(a.clone())), &b)] {
            let (pj, qj) = (ty_to_json(p), ty_to_json(q));
            out.push(Question {
                query: json!({ "fits": [pj, qj] }),
                rust: json!(formal::fits(p, q)),
                what: fmt!("seed {seed}: fits {pj} {qj}"),
            });
        }
        // Each operator over two operands, and over values of them.
        let (x, y) = (g.operand(DEPTH), g.operand(DEPTH));
        let (va, vb) = (g.value_of(&x, DEPTH), g.value_of(&y, DEPTH));
        let (xj, yj, vaj, vbj) = (ty_to_json(&x), ty_to_json(&y), value_to_json(&va), value_to_json(&vb));
        for &op in OPS {
            let (t, refused) = formal::binary_ty(op, &x, &y);
            out.push(Question {
                query: json!({ "binary": [op, xj, yj] }),
                rust: json!([ty_to_json(&t), refused]),
                what: fmt!("seed {seed}: binary {op} {xj} {yj}"),
            });
            out.push(Question {
                query: json!({ "eval": [op, vaj, vbj] }),
                rust: formal::binary_values(op, &va, &vb).map_or(Json::Null, |v| value_to_json(&v)),
                what: fmt!("seed {seed}: eval {op} {vaj} {vbj}"),
            });
        }
        out.push(Question {
            query: json!({ "widened": ta }),
            rust: ty_to_json(&formal::widened(&a)),
            what: fmt!("seed {seed}: widened {ta}"),
        });
    }
    out
}

#[test]
fn oracle_agrees() {
    if std::env::var("FORMAL_ORACLE_TEST").is_err() {
        println!("Skipping the oracle tests (set FORMAL_ORACLE_TEST=1 to run)");
        return;
    }
    let mut failures = Failures::default();
    let asked = ask_seeds(env_seeds("FORMAL_ORACLE", 0, 200), cases, |Question { what, rust, .. }, model| {
        if model != rust {
            failures.push(fmt!("{what}\n  rust:  {rust}\n  model: {model}"));
        }
    });
    println!("{asked} questions asked");
    assert!(failures.count == 0, "{} of {asked} disagree:\n{}", failures.count, failures.shown());
}

/// What the Rust made of an expression, and whether its text is one the
/// model does not know.
type Evaluated = ((Ty, bool, Option<Value>), bool);

/// Expressions at random, and the reads they seldom reach.
fn random_expressions(seed: u64) -> Vec<Question<Evaluated>> {
    let mut asked = Vec::new();
    let mut g = Gen::new(seed);
    for _ in 0..PER_SEED {
        let names: Vec<String> = (0..3).map(|i| fmt!("v{i}")).collect();
        let ty = |g: &mut Gen| match g.rng.random_range(0..4) {
            0 => Ty::Bool,
            1 => g.ty(2),
            _ => g.operand(1),
        };
        let types: Vec<Ty> = names.iter().map(|_| ty(&mut g)).collect();
        let values: Vec<Value> = types.iter().map(|t| g.value_of(t, 1)).collect();
        let mut globals = formal::Globals::default();
        for &k in &SLOTS[..2] {
            let t = ty(&mut g);
            let v = g.value_of(&t, 1);
            globals.slots.push((k.to_string(), t, v));
        }
        globals.theme.push((THEME[0].to_string(), g.finish()));
        let textual = g.rng.random_range(0..10) == 0;
        let (src, ast) = match (textual, g.rng.random_range(0..4)) {
            (true, _) => g.text_call(2, &names),
            (false, 0) => g.joined(1, &names),
            (false, _) => g.expr(3, &names),
        };
        let vars: Vec<(String, Ty)> = names.iter().cloned().zip(types.iter().cloned()).collect();
        let vals: Vec<(String, Value)> = names.iter().cloned().zip(values.iter().cloned()).collect();
        let mut env: Vec<Json> = names.iter().zip(&types).zip(&values).map(|((n, t), v)| json!([n, ty_to_json(t), value_to_json(v)])).collect();
        // The model has the slots and the theme's entries among the
        // names, by names no binding can have.
        for (k, t, v) in &globals.slots {
            env.push(json!([fmt!("model.{k}"), ty_to_json(t), value_to_json(v)]));
        }
        for (k, v) in &globals.theme {
            env.push(json!([fmt!("theme.{k}"), ty_to_json(&Ty::Finish), value_to_json(v)]));
        }
        let rust = formal::expr(&src, &vars, &vals, &globals);
        // The model's text of a number written out, or of a string with
        // holes, is any text, the empty.
        let textual = textual || mentions(&ast, "text");
        asked.push(Question { what: fmt!("seed {seed}: `{src}` with {}", Json::Array(env.clone())), query: json!({ "expr": [env, ast] }), rust: (rust, textual) });
    }
    // A finish's fields, which random expressions seldom reach: its
    // albedo is a colour or a gradient, and the model has both.
    let f = g.finish();
    let vars = vec![("f".to_string(), Ty::Finish)];
    let vals = vec![("f".to_string(), f.clone())];
    let env = vec![json!(["f", ty_to_json(&Ty::Finish), value_to_json(&f)])];
    for k in ["albedo", "emission", "material"] {
        let src = fmt!("f.{k}");
        let rust = formal::expr(&src, &vars, &vals, &formal::Globals::default());
        let ast = json!({ "field": [{ "var": "f" }, k] });
        asked.push(Question { what: fmt!("seed {seed}: `{src}` with {}", Json::Array(env.clone())), query: json!({ "expr": [env, ast] }), rust: (rust, false) });
    }
    // An index that is a bare number, which random expressions seldom
    // reach: one that could be whole, which only a complete check
    // refuses, held whole or not, and written either way.
    let n = g.pick(&[Value::Int(1), Value::Num(1.0, Unit::None)]);
    let bare = Ty::Num(UnitOf::Known(Unit::None));
    let vars = vec![("n".to_string(), bare.clone())];
    let vals = vec![("n".to_string(), n.clone())];
    let env = vec![json!(["n", ty_to_json(&bare), value_to_json(&n)])];
    for (i, ia) in [
        ("n", json!({ "var": "n" })),
        ("2.0", json!({ "num": "none" })),
        ("(if true { 1 } else { 2.0 })", json!({ "cond": ["bool", "int", { "num": "none" }] })),
    ] {
        let src = fmt!("[1, 2][{i}]");
        let rust = formal::expr(&src, &vars, &vals, &formal::Globals::default());
        let ast = json!({ "index": [{ "list": ["int", "int"] }, ia] });
        asked.push(Question { what: fmt!("seed {seed}: `{src}` with {}", Json::Array(env.clone())), query: json!({ "expr": [env, ast] }), rust: (rust, false) });
    }
    asked
}

/// Colour functions whose arguments are mostly what each wants, which
/// random expressions seldom write: a colour, a fraction in range, an
/// angle, or now and then a number of some unit or one of the names.
fn colour_calls(seed: u64) -> Vec<Question<Evaluated>> {
    let mut asked = Vec::new();
    let mut g = Gen::new(seed);
    let names: Vec<String> = (0..3).map(|i| fmt!("v{i}")).collect();
    let types: Vec<Ty> = names.iter().map(|_| g.operand(1)).collect();
    let values: Vec<Value> = types.iter().map(|t| g.value_of(t, 1)).collect();
    let vars: Vec<(String, Ty)> = names.iter().cloned().zip(types.iter().cloned()).collect();
    let vals: Vec<(String, Value)> = names.iter().cloned().zip(values.iter().cloned()).collect();
    let env: Vec<Json> = names.iter().zip(&types).zip(&values).map(|((n, t), v)| json!([n, ty_to_json(t), value_to_json(v)])).collect();
    for _ in 0..8 {
        let (f, wants): (&str, &[&str]) = g.pick(&[
            ("oklch", &["ratio", "ratio", "angle"][..]),
            ("linear_rgb", &["ratio", "ratio", "ratio"][..]),
            ("mix", &["colour", "colour", "ratio"][..]),
            ("lighten", &["colour", "ratio"][..]),
            ("darken", &["colour", "ratio"][..]),
            ("saturate", &["colour", "ratio"][..]),
            ("desaturate", &["colour", "ratio"][..]),
            ("metal", &["colour"][..]),
        ]);
        let (srcs, asts): (Vec<String>, Vec<Json>) = wants
            .iter()
            .map(|w| match (g.rng.random_range(0..5), *w) {
                (0, _) => g.number(),
                (1, _) => {
                    let n = g.pick(&names);
                    (n.clone(), json!({ "var": n }))
                }
                (_, "colour") => ("#102030".to_string(), json!("hex")),
                (_, "ratio") => g.pick(&[("0.5".to_string(), json!({ "num": "none" })), ("1".to_string(), json!("int"))]),
                _ => ("250deg".to_string(), json!({ "num": "deg" })),
            })
            .unzip();
        let src = fmt!("{f}({})", srcs.join(", "));
        let rust = formal::expr(&src, &vars, &vals, &formal::Globals::default());
        let ast = json!({ "call": [f, asts] });
        asked.push(Question { what: fmt!("seed {seed}: `{src}` with {}", Json::Array(env.clone())), query: json!({ "expr": [env.clone(), ast] }), rust: (rust, false) });
    }
    asked
}

/// Expressions over names of generated types holding values of them: the
/// check pass's type and whether it says anything, against the model's
/// `synth`, and the evaluator's outcome among the model's `evalAll`, which
/// has every outcome some run could have, a boolean's truth being nothing
/// the model knows.
#[test]
fn expressions_agree() {
    if std::env::var("FORMAL_ORACLE_TEST").is_err() {
        println!("Skipping the oracle tests (set FORMAL_ORACLE_TEST=1 to run)");
        return;
    }
    let (mut valued, mut refusals, mut failures) = (0, 0, Failures::default());
    let of = |seed| random_expressions(seed).into_iter().chain(colour_calls(seed)).collect();
    let asked = ask_seeds(env_seeds("FORMAL_ORACLE", 0, 200), of, |Question { what, rust, .. }, model| {
        let ((t, refused, outcome), textual) = rust;
        let text = |j: Json| if textual { blank_text(j) } else { j };
        let outcome = text(outcome.as_ref().map_or(Json::Null, value_to_json));
        valued += !outcome.is_null() as usize;
        refusals += refused as usize;
        let typed = json!([ty_to_json(&t), refused]);
        let outcomes: Vec<Json> = model[2].as_array().expect("outcomes").iter().cloned().map(text).collect();
        if json!([model[0], model[1]]) != typed || !outcomes.contains(&outcome) {
            failures.push(fmt!("{what}\n  rust:  {typed} {outcome}\n  model: {model}"));
        }
    });
    println!("{asked} expressions asked, {valued} of which made a value, {refusals} refused");
    assert!(failures.count == 0, "{} of {asked} disagree:\n{}", failures.count, failures.shown());
    // A generator that wrote only what fails to run, or only what the check
    // pass refuses, or nothing it does, would agree and hold little to the
    // model. Over a thousand seeds in five runs about 52% made a value and
    // 40% were refused, and of a few seeds no fewer than 42% and 40%.
    assert!(valued * 10 > asked * 3, "only {valued} of {asked} made a value");
    assert!(refusals * 4 > asked, "only {refusals} of {asked} refused");
    assert!((asked - refusals) * 4 > asked, "only {} of {asked} not refused", asked - refusals);
}

/// Whether the expression's JSON has a node of kind `k` anywhere in it.
fn mentions(j: &Json, k: &str) -> bool {
    match j {
        Json::Object(o) => o.contains_key(k) || o.values().any(|v| mentions(v, k)),
        Json::Array(xs) => xs.iter().any(|v| mentions(v, k)),
        _ => false,
    }
}

/// A value's JSON with every string's text left out, as the model leaves
/// out what a number written out or a string with holes says.
fn blank_text(j: Json) -> Json {
    match j {
        Json::Object(o) if o.contains_key("str") && o.len() == 1 => json!({ "str": "" }),
        Json::Object(o) => Json::Object(o.into_iter().map(|(k, v)| (k, blank_text(v))).collect()),
        Json::Array(xs) => Json::Array(xs.into_iter().map(blank_text).collect()),
        j => j,
    }
}

/// An expression written as a want's forms are, over names of generated
/// types: its source, its AST as the oracle reads it, the names typed, and
/// them as the oracle reads them.
struct Written {
    src: String,
    ast: Json,
    vars: Vec<(String, Ty)>,
    env: Vec<Json>,
}

fn written(g: &mut Gen) -> Written {
    let names: Vec<String> = (0..3).map(|i| fmt!("v{i}")).collect();
    let types: Vec<Ty> = names.iter().map(|_| match g.rng.random_range(0..5) {
        0 => Ty::Bool,
        // Some word, which a form's argument and a setting take only some
        // of: a prop typed by a default that is one.
        4 => Ty::Word,
        1 => g.ty(2),
        // A finish written out and held, which names its material in one of
        // the ways the check pass tells apart.
        2 => {
            let material = g.pick(&[Ty::Material, Ty::Str, Ty::Word, Ty::Ident("a".into()), Ty::Colour]);
            Ty::Record(vec![("albedo".into(), Ty::Colour), ("material".into(), material)])
        }
        _ => formal::of(&g.form()),
    }).collect();
    let (src, ast) = g.written(3, &names);
    let vars: Vec<(String, Ty)> = names.iter().cloned().zip(types.iter().cloned()).collect();
    let env: Vec<Json> = vars.iter().map(|(n, t)| json!([n, ty_to_json(t)])).collect();
    Written { src, ast, vars, env }
}

/// Expressions written as a want's forms are, over names of generated
/// types, each checked where each want is: whether the check pass says
/// anything, against the model's `checkAt`.
#[test]
fn checks_agree() {
    if std::env::var("FORMAL_ORACLE_TEST").is_err() {
        println!("Skipping the oracle tests (set FORMAL_ORACLE_TEST=1 to run)");
        return;
    }
    let wants = wants();
    let of = |seed| {
        let mut asked = Vec::new();
        let mut g = Gen::new(seed);
        for _ in 0..PER_SEED {
            let Written { src, ast, vars, env } = written(&mut g);
            for &w in &wants {
                let wj = want_to_json(w);
                let rust = formal::check(&src, &vars, &formal::Globals::default(), w, false);
                asked.push(Question { what: fmt!("seed {seed}: `{src}` at {wj} with {}", Json::Array(env.clone())), query: json!({ "check": [env, wj, ast.clone()] }), rust });
            }
            // A `for`'s end, which is checked as a whole number is.
            let rust = formal::count_end(&src, &vars, &formal::Globals::default(), false);
            let wj = want_to_json(Want::Int);
            asked.push(Question { what: fmt!("seed {seed}: `{src}` as a `for`'s end with {}", Json::Array(env.clone())), query: json!({ "check": [env, wj, ast.clone()] }), rust });
            // A `for`'s key, which is checked as naming a repetition.
            let rust = formal::key(&src, &vars, &formal::Globals::default(), false);
            asked.push(Question { what: fmt!("seed {seed}: `{src}` as a `for`'s key with {}", Json::Array(env.clone())), query: json!({ "key": [env, ast] }), rust });
        }
        asked
    };
    let (mut said, mut failures) = (0, Failures::default());
    let asked = ask_seeds(env_seeds("FORMAL_ORACLE", 0, 200), of, |Question { what, rust, .. }, model| {
        said += rust as usize;
        if model != json!(rust) {
            failures.push(fmt!("{what}\n  rust:  {rust}\n  model: {model}"));
        }
    });
    println!("{asked} checks asked, {said} of which said something");
    assert!(failures.count == 0, "{} of {asked} disagree:\n{}", failures.count, failures.shown());
    // Most expressions are asked at wants they are not of, so most checks
    // say something; those that say nothing, about 4% over a thousand seeds
    // and no fewer than 2.9% of a single seed's, are where the check pass
    // takes what the model may not, and a generator that wrote none of
    // them would agree vacuously.
    assert!((asked - said) * 100 > asked, "only {} of {asked} checks said nothing", asked - said);
}

/// Whether a type has an unknown or a number of unknown unit in it, which a
/// complete check says where it is made: of a binding where it is bound, so
/// that no name a complete load takes is of one.
fn undecided(t: &Ty) -> bool {
    match t {
        Ty::Unknown | Ty::Num(UnitOf::Unknown) => true,
        Ty::List(e) => undecided(e),
        Ty::Tuple(ts) | Ty::Either(ts) | Ty::Tagged(_, ts) => ts.iter().any(undecided),
        Ty::Record(fs) => fs.iter().any(|(_, t)| undecided(t)),
        _ => false,
    }
}

/// The same expressions checked completely, over names of types a complete
/// load gives a name: where the model's theorems are of them, the plain
/// ones, a complete check says something just where the model's check does
/// or is not sure of a type it holds to the want. One that says nothing
/// where the model is not sure is a hole in what a complete load promises;
/// one that says something where the model is sure and says nothing refuses
/// what every run reads.
#[test]
fn complete_checks_agree() {
    if std::env::var("FORMAL_ORACLE_TEST").is_err() {
        println!("Skipping the oracle tests (set FORMAL_ORACLE_TEST=1 to run)");
        return;
    }
    let wants = wants();
    let (mut writings, mut kept) = (0, 0);
    let of = |seed| {
        let mut asked = Vec::new();
        let mut g = Gen::new(seed);
        for _ in 0..PER_SEED {
            let Written { src, ast, vars, env } = written(&mut g);
            writings += 1;
            if vars.iter().any(|(_, t)| undecided(t)) {
                continue;
            }
            kept += 1;
            let with = Json::Array(env.clone());
            for &w in &wants {
                let wj = want_to_json(w);
                let rust = formal::check(&src, &vars, &formal::Globals::default(), w, true);
                asked.push(Question { what: fmt!("seed {seed}: `{src}` at {wj} with {with}"), query: json!({ "complete": [env, wj, ast.clone()] }), rust });
            }
            let rust = formal::count_end(&src, &vars, &formal::Globals::default(), true);
            let wj = want_to_json(Want::Int);
            asked.push(Question { what: fmt!("seed {seed}: `{src}` as a `for`'s end with {with}"), query: json!({ "complete": [env, wj, ast.clone()] }), rust });
            let rust = formal::key(&src, &vars, &formal::Globals::default(), true);
            asked.push(Question { what: fmt!("seed {seed}: `{src}` as a `for`'s key with {with}"), query: json!({ "completeKey": [env, ast] }), rust });
        }
        asked
    };
    let (mut plain, mut said, mut holes, mut alarms) = (0, 0, Failures::default(), Failures::default());
    let asked = ask_seeds(env_seeds("FORMAL_ORACLE", 0, 200), of, |Question { what, rust, .. }, model| {
        let [is_plain, says] = [&model[0], &model[1]].map(|j| j.as_bool().expect("the oracle answers two booleans"));
        if !is_plain {
            return;
        }
        plain += 1;
        said += rust as usize;
        match (rust, says) {
            (false, true) => holes.push(fmt!("{what}\n  rust says nothing, and the model is not sure or says something")),
            (true, false) => alarms.push(fmt!("{what}\n  rust says something, and the model is sure and says nothing")),
            _ => {}
        }
    });
    println!("{kept} of {writings} expressions of names a complete load gives, {asked} complete checks asked of them, {plain} of plain expressions, {said} of which said something");
    assert!(
        holes.count == 0 && alarms.count == 0,
        "{} holes and {} alarms of {plain}:\n{}\n{}",
        holes.count,
        alarms.count,
        holes.shown(),
        alarms.shown()
    );
    // What is not of names a complete load gives, or not plain, is asked
    // and not held to anything, so a generator that drifted toward either
    // would pass having checked little. Over a thousand seeds in five runs
    // about 88% of what was written was of such names, 77% of the checks
    // asked of it were plain and 4% of those said nothing; of a few
    // seeds, no fewer than 87%, 67% and 2.2%.
    assert!(kept * 2 > writings, "only {kept} of {writings} expressions were of names a complete load gives");
    assert!(plain * 2 > asked, "only {plain} of {asked} complete checks were of plain expressions");
    assert!((plain - said) * 100 > plain, "only {} of {plain} plain complete checks said nothing", plain - said);
}
