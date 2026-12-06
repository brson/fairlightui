//! Whole documents, held to what the Lean model's theorems assume of them.
//!
//! Every theorem in `formal/` starts from `Holds tys vals`: each name the
//! check pass typed holds a value as a binding of that type holds it
//! (`holds`, which is `check::conforms`). The model has names and not the
//! walk that binds them, so this is where the Rust is held to it: documents
//! are generated with `let`s, loops, `if`s and a component's props, loaded
//! by the check pass and drawn by the evaluator, and each binding the
//! evaluator makes is matched with the type the check pass gave it.
//!
//! Runs in `just test`, needing no Lean. Seeds come from
//! `FORMAL_DOCS_SEED` and `FORMAL_DOCS_COUNT`.

use rmx::prelude::*;

use fairlightui_core::text::FixedMetrics;
use fairlightui_formal_tests::{Gen, env_seeds};
use fairlightui_lang::{Document, check, formal};

/// The types the generator writes expressions of: a number, which a run
/// may make whole or not, a whole number, a length, text, true or false, a
/// list of numbers, a record of two and a list of those.
#[derive(Clone, Copy, PartialEq)]
enum T {
    Num,
    Int,
    Px,
    Str,
    Bool,
    Nums,
    Rec,
    Recs,
}

impl T {
    /// How a prop of the type is declared, and a default of it.
    fn declared(self) -> (&'static str, &'static str) {
        match self {
            T::Num => ("number", "1"),
            T::Int => ("int", "1"),
            T::Px => ("px", "2px"),
            T::Str => ("str", "\"s\""),
            T::Bool => ("bool", "true"),
            T::Nums => ("[number]", "[1, 2.5]"),
            T::Rec => ("{ a: number, b: number }", "{ a = 1, b = 2.5 }"),
            T::Recs => ("[{ a: number, b: number }]", "[{ a = 1, b = 2 }]"),
        }
    }
}

const ALL: [T; 8] = [T::Num, T::Int, T::Px, T::Str, T::Bool, T::Nums, T::Rec, T::Recs];

/// A document of bindings, written as `.fui`, each expression of a type,
/// over the names bound before it.
struct Doc<'g> {
    g: &'g mut Gen,
}

impl Doc<'_> {
    fn one_in(&mut self, n: u32) -> bool {
        self.g.rng.random_range(0..n) == 0
    }

    /// A name in `names` of type `t`, if there is one.
    fn name(&mut self, t: T, names: &[(String, T)]) -> Option<String> {
        let of: Vec<&String> = names.iter().filter(|(_, u)| *u == t).map(|(n, _)| n).collect();
        match of.is_empty() || self.one_in(3) {
            true => None,
            false => Some(of[self.g.rng.random_range(0..of.len())].clone()),
        }
    }

    fn cond(&mut self, depth: u32, names: &[(String, T)]) -> String {
        self.of(T::Bool, depth.saturating_sub(1), names)
    }

    /// An expression of type `t` over `names`. A number is as often whole
    /// as not, and as often a join of the two, `if c { 1 } else { 2.5 }`,
    /// an element of a list of both or a field of a record of both: where a
    /// binding's type says a bare number and a run makes a whole one.
    fn of(&mut self, t: T, depth: u32, names: &[(String, T)]) -> String {
        if let Some(n) = self.name(t, names) {
            return n;
        }
        let deeper = depth > 0;
        let d = depth.saturating_sub(1);
        if deeper && self.one_in(4) {
            let c = self.cond(depth, names);
            let (a, b) = (self.of(t, d, names), self.of(t, d, names));
            return fmt!("(if {c} {{ {a} }} else {{ {b} }})");
        }
        match t {
            T::Num => match self.g.rng.random_range(0..if deeper { 6 } else { 2 }) {
                0 => self.g.pick(&["1", "2"]).to_string(),
                1 => self.g.pick(&["0.5", "2.5"]).to_string(),
                2 => fmt!("({} + {})", self.of(T::Num, d, names), self.of(T::Num, d, names)),
                3 => fmt!("{}[0]", self.of(T::Nums, d, names)),
                4 => fmt!("{}.{}", self.of(T::Rec, d, names), self.g.pick(&["a", "b"])),
                _ => self.of(T::Int, d, names),
            },
            T::Int => match self.g.rng.random_range(0..if deeper { 2 } else { 1 }) {
                0 => self.g.pick(&["0", "1", "2"]).to_string(),
                _ => fmt!("({} + {})", self.of(T::Int, d, names), self.of(T::Int, d, names)),
            },
            T::Px => match self.g.rng.random_range(0..if deeper { 2 } else { 1 }) {
                0 => self.g.pick(&["3px", "4.5px"]).to_string(),
                _ => fmt!("({} + {})", self.of(T::Px, d, names), self.of(T::Px, d, names)),
            },
            T::Str => match self.g.rng.random_range(0..if deeper { 2 } else { 1 }) {
                0 => "\"s\"".to_string(),
                _ => fmt!("\"x{{{}}}\"", self.of(T::Num, 0, names)),
            },
            T::Bool => match self.g.rng.random_range(0..if deeper { 2 } else { 1 }) {
                0 => self.g.pick(&["true", "false"]).to_string(),
                _ => fmt!("({} == {})", self.of(T::Num, d, names), self.of(T::Num, d, names)),
            },
            T::Nums => match self.g.rng.random_range(0..if deeper { 2 } else { 1 }) {
                0 => {
                    let n = self.g.rng.random_range(1..=3);
                    let xs: Vec<String> = (0..n).map(|_| self.of(T::Num, d, names)).collect();
                    fmt!("[{}]", xs.join(", "))
                }
                _ => fmt!("fill({}, 2)", self.of(T::Num, d, names)),
            },
            T::Rec => fmt!("{{ a = {}, b = {} }}", self.of(T::Num, d, names), self.of(T::Num, d, names)),
            T::Recs => {
                let n = self.g.rng.random_range(1..=2);
                let xs: Vec<String> = (0..n).map(|_| self.of(T::Rec, d, names)).collect();
                fmt!("[{}]", xs.join(", "))
            }
        }
    }

    /// What a loop runs over, and the type of its variable.
    fn seq(&mut self, names: &[(String, T)]) -> (String, T) {
        match self.g.rng.random_range(0..3) {
            0 => (self.of(T::Nums, 2, names), T::Num),
            1 => (self.of(T::Recs, 2, names), T::Rec),
            _ => (self.g.pick(&["(0 .. 3)", "(1 .. 2)"]).to_string(), T::Int),
        }
    }

    fn any(&mut self) -> T {
        self.g.pick(&ALL)
    }

    /// A `let` of a type at random, the name now among `names`.
    fn bind(&mut self, name: &str, names: &mut Vec<(String, T)>) -> String {
        let t = self.any();
        let e = self.of(t, 2, names);
        names.push((name.to_string(), t));
        fmt!("let {name} = {e}")
    }

    fn write(&mut self) -> String {
        let (t0, t1) = (self.any(), self.any());
        let ((ty0, d0), (ty1, d1)) = (t0.declared(), t1.declared());
        let mut inner = vec![("p0".to_string(), t0), ("p1".to_string(), t1)];
        let q = self.bind("q", &mut inner);
        let (inner_seq, x_in) = self.seq(&inner);
        inner.push(("x".to_string(), x_in));
        let r = self.bind("r", &mut inner);

        let mut outer = Vec::new();
        let a = self.bind("a", &mut outer);
        let b = self.bind("b", &mut outer);
        let c = self.bind("c", &mut outer);
        let (outer_seq, x_out) = self.seq(&outer);
        let mut looped = outer.clone();
        looped.push(("i".to_string(), T::Int));
        looped.push(("x".to_string(), x_out));
        let d = self.bind("d", &mut looped);
        let (arg0, arg1) = (self.of(t0, 2, &outer), self.of(t1, 2, &outer));
        let cond = self.of(T::Bool, 2, &outer);
        let e = self.bind("e", &mut outer.clone());
        fmt!(
            "component part {{
  props {{
    p0: {ty0} = {d0}
    p1: {ty1} = {d1}
  }}
  scene {{
    size = (20px, 20px)
    {q}
    for x in {inner_seq} {{
      {r}
      stack {{ w = 1px }}
    }}
    stack {{ w = 1px }}
  }}
}}
{a}
{b}
scene {{
  size = (100px, 100px)
  {c}
  for (i, x) in {outer_seq} {{
    {d}
    stack {{ w = 1px }}
  }}
  part {{ p0 = {arg0}; p1 = {arg1} }}
  if {cond} {{
    {e}
    stack {{ w = 1px }}
  }} else {{
    stack {{ w = 1px }}
  }}
}}
"
        )
    }
}

/// **Every binding holds its value as its type holds it.** Of each
/// document the check pass loads without a word, every name the evaluator
/// binds -- a `let`, a loop variable and its index, a component's prop --
/// is bound to a value `check::conforms` holds of the type the check pass
/// gave it, so no name typed `number` holds a whole number; and the check
/// pass typed every binding the evaluator made.
#[test]
fn every_binding_holds_its_value_as_its_type_does() {
    let mut loaded = 0;
    let mut bindings = 0;
    let mut failures = Vec::new();
    let seeds = env_seeds("FORMAL_DOCS", 0, 2000);
    let count = seeds.end - seeds.start;
    for seed in seeds {
        let mut g = Gen::new(seed);
        let src = Doc { g: &mut g }.write();
        let (drawn, got) = formal::recording(|| {
            let Ok(doc) = Document::parse_strict("t.fui", &src) else { return false };
            let mut m = FixedMetrics::default();
            // A refusal at a frame is a magnitude's, an index past the end,
            // which no type says; what was bound before it still counts.
            let _ = doc.scene(0.0, &mut m);
            true
        });
        if !drawn {
            continue;
        }
        loaded += 1;
        for (site, name, v) in &got.held {
            bindings += 1;
            let types: Vec<&check::Ty> =
                got.typed.iter().filter(|(s, n, _)| s == site && n == name).map(|(_, _, t)| t).collect();
            if types.is_empty() {
                failures.push(fmt!("seed {seed}: `{name}` = {v:?} was bound with no type\n{src}"));
            }
            for t in types {
                if !check::conforms(v, t) {
                    failures.push(fmt!("seed {seed}: `{name}` = {v:?} is not held by its type {t:?}\n{src}"));
                }
            }
        }
    }
    println!("{loaded} of {count} documents loaded, {bindings} bindings");
    // Enough documents load that the test says something.
    assert!(loaded * 4 >= count, "only {loaded} of {count} documents loaded");
    assert!(failures.is_empty(), "{} bindings not held:\n{}", failures.len(), failures.iter().take(5).join("\n"));
}
