//! The laws, as a check of one program, and the programs they are checked
//! on.

#![allow(dead_code)]

use std::collections::HashMap;
use std::sync::Arc;

use fairlightui_derive::expr::build::*;
use fairlightui_derive::*;

/// Every other literal a literal could have been, of its kind and not: a
/// word as one that names nothing and as `accent`, the prelude's, which
/// every context can see.
pub fn perturbations(lit: &Lit) -> Vec<Lit> {
    match lit {
        Lit::Num(v, u) => vec![
            Lit::Num(v * 2.0 + 1.0, *u),
            Lit::Num(0.0, *u),
            Lit::Num(*v, if *u == Unit::None { Unit::Px } else { Unit::None }),
            Lit::Int(3),
        ],
        Lit::Int(n) => vec![Lit::Int(n + 1), Lit::Int(0), Lit::Int(-1), Lit::Num(*n as f32 + 0.5, Unit::None)],
        Lit::Bool(b) => vec![Lit::Bool(!b), Lit::Int(1)],
        Lit::Str(_) => vec![Lit::Str(Arc::from("other")), Lit::Str(Arc::from("")), Lit::Int(0)],
        Lit::Hex(h) => vec![Lit::Hex(h ^ 0xffffff), Lit::Hex(0), Lit::Num(1.0, Unit::None)],
        Lit::Word(_) => vec![Lit::Word(Arc::from("other")), Lit::Word(Arc::from("accent")), Lit::Int(0)],
    }
}

/// What the program makes, untraced, of `inputs`.
fn value_of(p: &Program, inputs: &Inputs) -> Result<Value, Error> {
    eval(p, inputs, false).map(|e| e.value)
}

/// How many programs a check ran, and how many of them made a value.
#[derive(Default, Debug)]
pub struct Tally {
    pub programs: usize,
    pub valued: usize,
    pub perturbed: usize,
    /// Words rewritten to a name bound where they are: no literal edit.
    pub bound: usize,
    pub replayed: usize,
}

/// Check every law on `p`, saying which broke and how.
pub fn laws(p: &Program, inputs: &Inputs, tally: &mut Tally) -> Result<(), String> {
    tally.programs += 1;
    let plain = eval(p, inputs, false);
    let traced = eval(p, inputs, true);
    let resolved = resolve(p);

    // Resolution: every name either evaluation looked up is bound where the
    // resolver says.
    for names in [&plain, &traced].into_iter().filter_map(|r| r.as_ref().ok()).map(|e| &e.names) {
        check_names(names, &resolved)?;
    }

    let (plain, traced) = match (plain, traced) {
        (Err(a), Err(b)) if a == b => return Ok(()),
        (Ok(a), Ok(b)) => (a.value, b.value),
        (a, b) => return Err(format!("erasure: untraced {:?}, traced {:?}", a.map(|e| e.value), b.map(|e| e.value))),
    };
    tally.valued += 1;

    // Erasure, and equality ignoring derivations.
    if plain.traced() {
        return Err("erasure: an untraced value has a derivation".into());
    }
    if plain != traced {
        return Err(format!("erasure: untraced {plain:?}, traced {:?}", traced.stripped()));
    }
    if traced.stripped() != traced {
        return Err("equality: a value stripped of its derivation is not equal to it".into());
    }
    let d = traced.why.clone().ok_or("a traced value has no derivation")?;

    // Replay.
    match d.replay(&|_| None) {
        Ok(v) if v == plain => {}
        other => return Err(format!("replay: made {other:?}, evaluated {plain:?}")),
    }

    let leaves = d.leaves();
    let literals = p.literals();
    for l in &leaves {
        if !literals.iter().any(|(s, _)| s == l) {
            return Err(format!("a leaf at {l:?} is no literal of the program"));
        }
    }
    for (span, lit) in &literals {
        for q in perturbations(lit) {
            tally.perturbed += 1;
            let edited = p.with_literal(*span, q.clone());
            // A word written where a binding is in scope reads the binding:
            // the edit is of a name, which none of the laws is about.
            if matches!(q, Lit::Word(_)) && resolve(&edited).get(span) != Some(&Binder::Word) {
                tally.bound += 1;
                continue;
            }
            let now = value_of(&edited, inputs);
            if !leaves.contains(span) {
                // A replay reads nothing but the leaves.
                match d.replay(&|s| (s == *span).then(|| q.clone())) {
                    Ok(v) if v == plain => {}
                    other => return Err(format!("replay read {span:?}, not a leaf, written {q:?}: made {other:?}")),
                }
                // Completeness: what is not a leaf cannot change the value.
                if let Ok(v) = &now
                    && *v != plain
                {
                    return Err(format!(
                        "completeness: {span:?}, not a leaf, written {q:?} makes {v:?} where it made {plain:?}"
                    ));
                }
                continue;
            }
            // Local edits.
            let replayed = d.replay(&|s| (s == *span).then(|| q.clone()));
            match (&replayed, &now) {
                (Ok(a), Ok(b)) if a == b => tally.replayed += 1,
                (Ok(a), Ok(b)) => {
                    return Err(format!("local edits: {span:?} written {q:?} replays to {a:?} and evaluates to {b:?}"));
                }
                (Err(Replay::Failed(_)), Ok(b)) => {
                    return Err(format!("local edits: {span:?} written {q:?} fails to replay and evaluates to {b:?}"));
                }
                _ => {}
            }
        }
    }
    Ok(())
}

fn check_names(names: &[(Span, Binder)], resolved: &HashMap<Span, Binder>) -> Result<(), String> {
    for (at, b) in names {
        match resolved.get(at) {
            Some(r) if r == b => {}
            other => return Err(format!("resolution: {at:?} was bound to {b:?} and resolves to {other:?}")),
        }
    }
    Ok(())
}

/// The inputs every context runs on.
pub fn inputs() -> Inputs {
    let num = |v| Value::plain(Data::Num(v, Unit::None));
    Inputs {
        t: 1.5,
        model: vec![
            (Arc::from("m"), Data::Num(0.5, Unit::None)),
            (Arc::from("ms"), Data::List(vec![num(0.25), num(0.75)].into())),
        ],
    }
}

/// The contexts an expression is checked in, each a program with a hole,
/// and the names the hole can see there.
pub struct Context {
    pub name: &'static str,
    pub names: Vec<Expr>,
    pub fill: fn(Expr) -> Program,
}

/// A prelude with a palette entry made from another and a theme entry made
/// from the palette, and a document with two materials, `let`s, a list and
/// a record, a list and a record whose shapes a literal decides, and a
/// material a literal chooses.
fn document(main: Expr) -> Program {
    Program {
        palette: vec![binding("accent", hex(0x336699)), binding("dim", binary(Binary::Mul, name("accent"), num(0.5)))],
        theme: vec![binding("knob", name("dim"))],
        components: Vec::new(),
        materials: vec![
            binding("plastic", record(vec![("roughness", num(0.5)), ("metallic", int(0))])),
            binding("metal", record(vec![("roughness", num(0.25)), ("metallic", int(1))])),
        ],
        lets: vec![
            binding("x", num(3.0)),
            binding("xs", list(vec![int(1), name("x"), px(2.0)])),
            binding("r", record(vec![("a", name("x")), ("b", hex(0xff0000))])),
            binding("flag", binary(Binary::Gt, name("x"), num(2.0))),
            // A list and a record whose shape a literal decides: which one
            // the `if` takes turns on `x > 2`.
            binding("ys", list(vec![name("x")])),
            binding("pick", cond(name("flag"), name("xs"), name("ys"))),
            binding("rr", cond(name("flag"), name("r"), record(vec![("a", num(7.0)), ("b", name("x"))]))),
            binding("shiny", cond(name("flag"), name("metal"), name("plastic"))),
        ],
        main,
    }
    .numbered()
}

/// A component of the hole as its body, with a prop made from another and
/// a list whose shape the first decides, used as `main` says.
fn with_component(body: Expr, main: Expr) -> Program {
    let mut p = document(main);
    p.components.push(Component {
        props: vec![binding("k", num(2.0)), binding("j", binary(Binary::Mul, name("k"), int(2)))],
        lets: vec![
            binding("w", px(4.0)),
            binding("ks", cond(binary(Binary::Gt, name("k"), num(3.0)), list(vec![name("k")]), list(vec![name("w"), name("k")]))),
        ],
        body,
    });
    p.numbered()
}

/// The hole as a component's body, used once with its prop passed and once
/// with it not, so both a caller's argument and a default reach it.
fn component(body: Expr) -> Program {
    with_component(body, list(vec![use_of(0, vec![("k", num(5.0))]), use_of(0, vec![])]))
}

/// The hole as a component's body, and what an instance makes indexed, so
/// the shape of what it makes is read.
fn indexed(body: Expr) -> Program {
    with_component(body, index(use_of(0, vec![("k", num(5.0))]), int(0)))
}

/// The hole as a loop's body, over a list whose elements are made three
/// ways.
fn looped(body: Expr) -> Program {
    document(for_in("it", Some("i"), list(vec![num(1.0), name("x"), binary(Binary::Add, px(1.0), px(2.0))]), body))
}

/// The hole after a block `let`.
fn let_bound(body: Expr) -> Program {
    document(let_in("y", binary(Binary::Sub, name("x"), num(1.0)), body))
}

pub fn contexts() -> Vec<Context> {
    let common = || vec![name("x"), name("xs"), name("r"), name("accent"), name("t"), field(name("theme"), "knob"), field(name("model"), "m"), field(name("model"), "ms"), name("dome"), name("z"), name("e"), name("pick"), name("rr")];
    vec![
        // A material is the document's, which a component does not see; one
        // context of the document's three is enough to reach it.
        Context { name: "document", names: [common(), vec![name("shiny")]].concat(), fill: document },
        Context {
            name: "component",
            names: [common(), vec![name("k"), name("j"), name("w"), name("ks")]].concat(),
            fill: component,
        },
        Context {
            name: "indexed component",
            names: [common(), vec![name("k"), name("j"), name("w"), name("ks")]].concat(),
            fill: indexed,
        },
        Context { name: "loop", names: [common(), vec![name("it"), name("i")]].concat(), fill: looped },
        Context { name: "let", names: [common(), vec![name("y")]].concat(), fill: let_bound },
    ]
}

/// The literals an expression may be made of.
pub fn literals() -> Vec<Expr> {
    vec![num(2.0), px(4.0), int(1), boolean(true), boolean(false), hex(0x804020), string("a")]
}

/// Every expression of `size` nodes from `atoms`, the names of a context and
/// the literals: `sizes[n]` is those of `n + 1` nodes.
pub fn expressions(atoms: &[Expr], most: usize) -> Vec<Vec<Expr>> {
    let mut sizes: Vec<Vec<Expr>> = vec![atoms.to_vec()];
    for n in 2..=most {
        let mut out = Vec::new();
        let of = |k: usize| &sizes[k - 1];
        // One child of n - 1 nodes.
        for e in of(n - 1) {
            out.push(unary(Unary::Neg, e.clone()));
            out.push(unary(Unary::Not, e.clone()));
            out.push(field(e.clone(), "a"));
            out.push(list(vec![e.clone()]));
            out.push(record(vec![("a", e.clone())]));
            for f in [Builtin::Abs, Builtin::Sqrt, Builtin::Sin] {
                out.push(call(f, vec![e.clone()]));
            }
        }
        // Two children.
        for k in 1..n - 1 {
            for a in of(k) {
                for b in of(n - 1 - k) {
                    for op in Binary::ALL {
                        out.push(binary(op, a.clone(), b.clone()));
                    }
                    out.push(index(a.clone(), b.clone()));
                    out.push(list(vec![a.clone(), b.clone()]));
                    out.push(call(Builtin::Min, vec![a.clone(), b.clone()]));
                    out.push(let_in("z", a.clone(), b.clone()));
                    out.push(for_in("e", None, a.clone(), b.clone()));
                }
            }
        }
        // Three children.
        for k in 1..n - 1 {
            for l in 1..n - 1 - k {
                let m = n - 1 - k - l;
                if m == 0 {
                    continue;
                }
                for a in of(k) {
                    for b in of(l) {
                        for c in of(m) {
                            out.push(cond(a.clone(), b.clone(), c.clone()));
                            out.push(call(Builtin::Lerp, vec![a.clone(), b.clone(), c.clone()]));
                        }
                    }
                }
            }
        }
        sizes.push(out);
    }
    sizes
}
