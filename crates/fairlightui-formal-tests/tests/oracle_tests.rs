//! The check pass's types and the readers' rules held to the Lean model's
//! oracle.
//!
//! Generates types, values and wants from seeds, and asks the Rust and the
//! oracle the same questions: whether a type satisfies a want, whether the
//! reader accepts a value, whether a value conforms to a type, and what two
//! types join to, a type widens to and a value's type is.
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

use fairlightui_lang::check::{self, Ty};
use fairlightui_lang::diag::Span;
use fairlightui_lang::formal;
use fairlightui_formal_tests::*;

const DEPTH: u32 = 3;
const PER_SEED: usize = 10;

/// A question for both sides: the query the oracle reads, the answer the
/// Rust gave, and what to print if they differ.
struct Case {
    query: Json,
    rust: Json,
    what: String,
}

fn cases(seed: u64) -> Vec<Case> {
    let mut g = Gen::new(seed);
    let wants = wants();
    let mut out = Vec::new();
    for _ in 0..PER_SEED {
        let a = g.ty(DEPTH);
        let b = g.ty(DEPTH);
        let v = g.value_of(&a, DEPTH);
        let x = g.value(DEPTH);
        let (ta, vj, xj) = (ty_to_json(&a), value_to_json(&v), value_to_json(&x));
        for &w in &wants {
            let wj = want_to_json(w);
            out.push(Case {
                query: json!({ "satisfies": [wj, ta] }),
                rust: json!(check::satisfies(&w, &a, "it", Span::default()).is_ok()),
                what: fmt!("seed {seed}: satisfies {wj} {ta}"),
            });
            for (vj, v) in [(&vj, &v), (&xj, &x)] {
                out.push(Case {
                    query: json!({ "accepts": [wj, vj] }),
                    rust: json!(formal::accepts(w, v)),
                    what: fmt!("seed {seed}: accepts {wj} {vj}"),
                });
            }
        }
        for (vj, v) in [(&vj, &v), (&xj, &x)] {
            out.push(Case {
                query: json!({ "conforms": [vj, ta] }),
                rust: json!(check::conforms(v, &a)),
                what: fmt!("seed {seed}: conforms {vj} {ta}"),
            });
            out.push(Case {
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
            out.push(Case {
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
            out.push(Case {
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
            out.push(Case {
                query: json!({ "binary": [op, xj, yj] }),
                rust: json!([ty_to_json(&t), refused]),
                what: fmt!("seed {seed}: binary {op} {xj} {yj}"),
            });
            out.push(Case {
                query: json!({ "eval": [op, vaj, vbj] }),
                rust: formal::binary_values(op, &va, &vb).map_or(Json::Null, |v| value_to_json(&v)),
                what: fmt!("seed {seed}: eval {op} {vaj} {vbj}"),
            });
        }
        out.push(Case {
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
    let cases: Vec<Case> = env_seeds("FORMAL_ORACLE", 0, 200).flat_map(cases).collect();
    let answers = ask_oracle(&cases.iter().map(|c| c.query.clone()).collect::<Vec<_>>());
    let mut failures = Vec::new();
    for (c, model) in cases.iter().zip(&answers) {
        if *model != c.rust {
            failures.push(fmt!("{}\n  rust:  {}\n  model: {}", c.what, c.rust, model));
        }
    }
    println!("{} questions asked", cases.len());
    assert!(failures.is_empty(), "{} of {} disagree:\n{}", failures.len(), cases.len(), failures.iter().take(20).join("\n"));
}
