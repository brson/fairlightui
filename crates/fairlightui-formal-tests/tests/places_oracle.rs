//! The places `literal::placed` gives literals held to the Lean model's.
//!
//! The element page edits a whole number as any number with no unit where
//! `placed` makes it a fraction or a factor (`Place::Fraction`,
//! `Place::Number(Unit::None)`). `formal/Fairlight/Proofs/Places.lean`
//! proves that an edit `widens` holds of makes no run refused and no value
//! a property refuses that the expression as written did not. Here
//! documents are generated, each one property over names bound to literals
//! and to lists and records of them, every whole number the Rust would let
//! become bare is made bare in the model's expression and in what each name
//! holds, and the oracle must say `widens` holds of the edit: every place
//! the Rust gives is one the proof covers.
//!
//! What the document reads outside the property is asked the same way, at
//! what reads it: the condition of an `if` around it, the count of a `for`,
//! the fields of a `lighting` block, a `for`'s key at nothing, and the
//! property itself at nothing where the frame did not build it.
//!
//! Needs the oracle built (`just formal-build`), so it runs only when asked:
//!
//! ```text
//! FORMAL_ORACLE_TEST=1 cargo test -p fairlightui-formal-tests --test places_oracle
//! ```
//!
//! Seeds come from `FORMAL_PLACES_SEED` and `FORMAL_PLACES_COUNT`.

use rmx::prelude::*;
use rmx::rand_pcg::Pcg64;
use rmx::serde_json::{Value as Json, json};

use fairlightui_core::text::FixedMetrics;
use fairlightui_formal_tests::*;
use fairlightui_lang::literal::{Place, placed};
use fairlightui_lang::schema::Want;
use fairlightui_lang::unit::Unit;
use fairlightui_lang::{Document, Hosted};

/// What an expression is made to be.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Bare,
    Length,
    Duration,
    Bool,
    Colour,
}

/// An expression of the fragment, as written and as the model reads it.
#[derive(Clone)]
enum G {
    /// A whole number, which an edit may make bare.
    Int(i64),
    /// Text the model reads as `json`, with no whole number in it.
    Atom(&'static str, Json),
    Var(&'static str),
    Unary(&'static str, Box<G>),
    Binary(&'static str, Box<G>, Box<G>),
    Cond(Box<G>, Box<G>, Box<G>),
    Call(&'static str, Vec<G>),
    Tag(&'static str, Vec<G>),
    Record(Vec<(&'static str, G)>),
    List(Vec<G>),
    Index(Box<G>, Box<G>),
    Field(Box<G>, &'static str),
}

/// The names the document binds, in order, and what each is bound to.
fn names() -> Vec<(&'static str, G)> {
    let int = |n| G::Int(n);
    let px = || G::Atom("4px", json!({"num": "px"}));
    vec![
        ("a", int(3)),
        ("c", int(2)),
        ("b", G::Atom("0.5", json!({"num": "none"}))),
        ("l", px()),
        ("f", G::Atom("true", json!("bool"))),
        ("xs", G::List(vec![int(1), int(2), G::Var("a")])),
        ("ls", G::List(vec![px(), G::Var("l")])),
        ("r", G::Record(vec![("p", int(1)), ("q", G::Var("c"))])),
        ("rs", G::List(vec![G::Var("r"), G::Record(vec![("p", int(2)), ("q", int(3))])])),
    ]
}

struct Gen {
    rng: Pcg64,
}

impl Gen {
    fn pick<T: Clone>(&mut self, xs: &[T]) -> T {
        xs[self.rng.random_range(0..xs.len())].clone()
    }

    fn expr(&mut self, kind: Kind, depth: u32) -> G {
        let leaf = depth == 0 || self.rng.random_range(0..3) == 0;
        let b = |g: &mut Gen, k: Kind| Box::new(g.expr(k, depth.saturating_sub(1)));
        match kind {
            Kind::Bare if leaf => match self.rng.random_range(0..5) {
                0 | 1 => G::Int(self.rng.random_range(0..4)),
                2 => G::Atom("0.5", json!({"num": "none"})),
                3 => G::Var(self.pick(&["a", "c"])),
                _ => G::Var("b"),
            },
            Kind::Bare => match self.rng.random_range(0..16) {
                0 => G::Unary("-", b(self, Kind::Bare)),
                1 | 2 => G::Binary(self.pick(&["+", "-"]), b(self, Kind::Bare), b(self, Kind::Bare)),
                3 | 4 => G::Binary("*", b(self, Kind::Bare), b(self, Kind::Bare)),
                5 => G::Binary("/", b(self, Kind::Bare), b(self, Kind::Bare)),
                6 => G::Binary("/", b(self, Kind::Length), b(self, Kind::Length)),
                7 => G::Cond(b(self, Kind::Bool), b(self, Kind::Bare), b(self, Kind::Bare)),
                8 => G::Call(self.pick(&["min", "max"]), vec![self.expr(Kind::Bare, depth - 1), self.expr(Kind::Bare, depth - 1)]),
                9 => G::Call("clamp", (0..3).map(|_| self.expr(Kind::Bare, depth - 1)).collect()),
                10 => G::Call("lerp", (0..3).map(|_| self.expr(Kind::Bare, depth - 1)).collect()),
                11 => G::Call(self.pick(&["floor", "round", "abs"]), vec![self.expr(Kind::Bare, depth - 1)]),
                12 => self.element(Kind::Bare, depth),
                13 => self.field(Kind::Bare, depth),
                _ => self.expr(Kind::Bare, 0),
            },
            Kind::Length if leaf => match self.rng.random_range(0..2) {
                0 => G::Atom("4px", json!({"num": "px"})),
                _ => G::Var("l"),
            },
            Kind::Length => match self.rng.random_range(0..12) {
                0 => G::Unary("-", b(self, Kind::Length)),
                1 => G::Binary(self.pick(&["+", "-"]), b(self, Kind::Length), b(self, Kind::Length)),
                2 | 3 => G::Binary("*", b(self, Kind::Length), b(self, Kind::Bare)),
                4 => G::Binary("*", b(self, Kind::Bare), b(self, Kind::Length)),
                5 => G::Binary("/", b(self, Kind::Length), b(self, Kind::Bare)),
                6 => G::Cond(b(self, Kind::Bool), b(self, Kind::Length), b(self, Kind::Length)),
                7 => G::Call(self.pick(&["min", "max"]), vec![self.expr(Kind::Length, depth - 1), self.expr(Kind::Length, depth - 1)]),
                8 => G::Call(
                    "lerp",
                    vec![self.expr(Kind::Length, depth - 1), self.expr(Kind::Length, depth - 1), self.expr(Kind::Bare, depth - 1)],
                ),
                9 => self.element(Kind::Length, depth),
                10 => self.field(Kind::Length, depth),
                _ => self.expr(Kind::Length, 0),
            },
            Kind::Duration if leaf => G::Atom("150ms", json!({"num": "ms"})),
            Kind::Duration => G::Binary("*", b(self, Kind::Duration), b(self, Kind::Bare)),
            Kind::Colour if leaf => G::Atom("#102030", json!("hex")),
            Kind::Colour => match self.rng.random_range(0..7) {
                0 => G::Call("oklch", vec![self.expr(Kind::Bare, depth - 1), self.expr(Kind::Bare, depth - 1), G::Atom("250deg", json!({"num": "deg"}))]),
                1 => G::Call("mix", vec![self.expr(Kind::Colour, depth - 1), self.expr(Kind::Colour, depth - 1), self.expr(Kind::Bare, depth - 1)]),
                2 => G::Call(self.pick(&["lighten", "darken", "saturate", "desaturate"]), vec![self.expr(Kind::Colour, depth - 1), self.expr(Kind::Bare, depth - 1)]),
                3 => G::Cond(b(self, Kind::Bool), b(self, Kind::Colour), b(self, Kind::Colour)),
                4 => G::Call("linear_rgb", (0..3).map(|_| self.expr(Kind::Bare, depth - 1)).collect()),
                5 => G::Call("metal", vec![self.expr(Kind::Colour, depth - 1)]),
                _ => self.expr(Kind::Colour, 0),
            },
            Kind::Bool if leaf => match self.rng.random_range(0..4) {
                0 => G::Atom("true", json!("bool")),
                1 => G::Var("f"),
                2 => G::Var("pressed"),
                _ => G::Var("enabled"),
            },
            Kind::Bool => match self.rng.random_range(0..4) {
                0 => G::Unary("not", b(self, Kind::Bool)),
                1 => G::Binary(self.pick(&["and", "or"]), b(self, Kind::Bool), b(self, Kind::Bool)),
                2 => G::Binary(self.pick(&["<", ">="]), b(self, Kind::Bare), b(self, Kind::Bare)),
                _ => G::Binary("<", b(self, Kind::Length), b(self, Kind::Length)),
            },
        }
    }
}

impl Gen {
    /// A list a `for` walks: half the time whichever of two an `if` makes,
    /// so that the elements of the one it did not make, which the loop's
    /// binding could be bound to, are held to its uses.
    fn loop_list(&mut self, kind: Kind) -> G {
        let named = match kind {
            Kind::Bare => Some(("xs", 3)),
            Kind::Length => Some(("ls", 2)),
            _ => None,
        };
        let list = |g: &mut Gen| -> G {
            match (g.rng.random_range(0..2), named) {
                (0, Some((name, _))) => G::Var(name),
                _ => G::List((0..g.rng.random_range(1..=3)).map(|_| g.expr(kind, 1)).collect()),
            }
        };
        match self.rng.random_range(0..2) {
            0 => {
                let (a, b) = (list(self), list(self));
                G::Cond(Box::new(self.expr(Kind::Bool, 0)), Box::new(a), Box::new(b))
            }
            _ => list(self),
        }
    }

    /// An element read out of a list written out, or out of whichever of two
    /// an `if` makes, by an index written as a whole number in range: each
    /// element of each list is made for what the read is.
    fn element(&mut self, kind: Kind, depth: u32) -> G {
        let list = |g: &mut Gen, n: usize| G::List((0..n).map(|_| g.expr(kind, depth - 1)).collect());
        // A list bound to a name, of this kind, and how long it is.
        let named = match kind {
            Kind::Bare => Some(("xs", 3)),
            Kind::Length => Some(("ls", 2)),
            _ => None,
        };
        let (n, xs) = match (self.rng.random_range(0..5), named) {
            (0, Some((name, n))) => (n, G::Var(name)),
            (1, Some((name, n))) => {
                let other = list(self, n);
                (n, G::Cond(Box::new(self.expr(Kind::Bool, 0)), Box::new(G::Var(name)), Box::new(other)))
            }
            (2, _) => {
                let n = self.rng.random_range(1..=3);
                let other = list(self, n);
                (n, G::Cond(Box::new(self.expr(Kind::Bool, 0)), Box::new(list(self, n)), Box::new(other)))
            }
            _ => {
                let n = self.rng.random_range(1..=3);
                (n, list(self, n))
            }
        };
        // An index is a whole number, and none of the walk's to make bare.
        G::Index(Box::new(xs), Box::new(G::Atom(["0", "1", "2"][self.rng.random_range(0..n)], json!("int"))))
    }

    /// A field read out of a record written out, or out of whichever of two
    /// an `if` makes: the field read is made for what the read is.
    fn field(&mut self, kind: Kind, depth: u32) -> G {
        let record = |g: &mut Gen| G::Record(vec![("p", g.expr(kind, depth - 1)), ("q", g.expr(kind, depth - 1))]);
        // The records bound to names are of whole numbers.
        let named = kind == Kind::Bare;
        let r = match self.rng.random_range(0..6) {
            0 | 1 => {
                let other = record(self);
                G::Cond(Box::new(self.expr(Kind::Bool, 0)), Box::new(record(self)), Box::new(other))
            }
            2 if named => G::Var("r"),
            3 if named => G::Index(Box::new(G::Var("rs")), Box::new(G::Atom(self.pick(&["0", "1"]), json!("int")))),
            4 if named => {
                let other = record(self);
                G::Cond(Box::new(self.expr(Kind::Bool, 0)), Box::new(G::Var("r")), Box::new(other))
            }
            _ => record(self),
        };
        G::Field(Box::new(r), self.pick(&["p", "q"]))
    }
}

/// `g` written out, the offset of each whole number in the order the
/// model's expression numbers them.
fn write(g: &G, out: &mut String, ints: &mut Vec<usize>) {
    match g {
        G::Int(n) => {
            ints.push(out.len());
            out.push_str(&n.to_string());
        }
        G::Atom(text, _) => out.push_str(text),
        G::Var(n) => out.push_str(n),
        G::Unary(op, x) => {
            out.push_str(if *op == "not" { "not " } else { op });
            out.push('(');
            write(x, out, ints);
            out.push(')');
        }
        G::Binary(op, x, y) => {
            out.push('(');
            write(x, out, ints);
            out.push_str(&fmt!(" {op} "));
            write(y, out, ints);
            out.push(')');
        }
        G::Cond(c, x, y) => {
            out.push_str("(if ");
            write(c, out, ints);
            out.push_str(" { ");
            write(x, out, ints);
            out.push_str(" } else { ");
            write(y, out, ints);
            out.push_str(" })");
        }
        G::Call(f, args) | G::Tag(f, args) => {
            out.push_str(f);
            out.push('(');
            for (i, a) in args.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                write(a, out, ints);
            }
            out.push(')');
        }
        G::List(xs) => {
            out.push('[');
            for (i, x) in xs.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                write(x, out, ints);
            }
            out.push(']');
        }
        G::Index(xs, i) => {
            out.push('(');
            write(xs, out, ints);
            out.push_str(")[");
            write(i, out, ints);
            out.push(']');
        }
        G::Field(r, k) => {
            out.push('(');
            write(r, out, ints);
            out.push_str(&fmt!(").{k}"));
        }
        G::Record(fs) => {
            out.push_str("{ ");
            for (i, (k, v)) in fs.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                out.push_str(&fmt!("{k} = "));
                write(v, out, ints);
            }
            out.push_str(" }");
        }
    }
}

/// `g` as the model reads it, the whole numbers `bare` says made bare, in
/// the order `write` numbers them.
fn encode(g: &G, bare: &[bool], next: &mut usize) -> Json {
    match g {
        G::Int(_) => {
            let i = *next;
            *next += 1;
            if bare[i] { json!({"num": "none"}) } else { json!("int") }
        }
        G::Atom(_, j) => j.clone(),
        G::Var(n) => json!({"var": n}),
        G::Unary(op, x) => json!({"unary": [op, encode(x, bare, next)]}),
        G::Binary(op, x, y) => {
            let x = encode(x, bare, next);
            json!({"binary": [op, x, encode(y, bare, next)]})
        }
        G::Cond(c, x, y) => {
            let c = encode(c, bare, next);
            let x = encode(x, bare, next);
            json!({"cond": [c, x, encode(y, bare, next)]})
        }
        G::Call(f, args) => json!({"call": [f, args.iter().map(|a| encode(a, bare, next)).collect::<Vec<_>>()]}),
        G::Tag(f, args) => json!({"tag": [f, args.iter().map(|a| encode(a, bare, next)).collect::<Vec<_>>()]}),
        G::Record(fs) => json!({"record": fs.iter().map(|(k, v)| json!([k, encode(v, bare, next)])).collect::<Vec<_>>()}),
        G::List(xs) => json!({"list": xs.iter().map(|x| encode(x, bare, next)).collect::<Vec<_>>()}),
        G::Index(xs, i) => {
            let xs = encode(xs, bare, next);
            json!({"index": [xs, encode(i, bare, next)]})
        }
        G::Field(r, k) => json!({"field": [encode(r, bare, next), k]}),
    }
}

/// What a name bound to `g` holds, as the model has it, the whole numbers
/// `bare` says made bare, in the order `write` numbers them, and each name
/// as `held` has it.
fn value(g: &G, bare: &[bool], next: &mut usize, held: &[(&str, Json)]) -> Json {
    match g {
        G::Int(_) => {
            let i = *next;
            *next += 1;
            if bare[i] { json!({"num": "none"}) } else { json!("int") }
        }
        G::Atom(_, j) => j.clone(),
        G::Var(n) => held.iter().find(|(m, _)| m == n).unwrap_or_else(|| panic!("`{n}` is bound before")).1.clone(),
        G::List(xs) => json!({"list": xs.iter().map(|x| value(x, bare, next, held)).collect::<Vec<_>>()}),
        G::Record(fs) => json!({"record": fs.iter().map(|(k, v)| json!([k, value(v, bare, next, held)])).collect::<Vec<_>>()}),
        _ => unreachable!("a name is bound to literals, names, lists and records"),
    }
}

/// Where the offsets into the definitions file `d.fui` start, as this test
/// numbers literals, past every offset into the document.
const DEFS: usize = 1 << 20;

/// Where the offsets into the component file `part.fui` start.
const PART: usize = 2 << 20;

/// Whether the document `text` loads and its first frame says nothing went
/// wrong.
fn loads(dir: &std::path::Path, text: &str) -> bool {
    let path = dir.join("doc.fui");
    std::fs::write(&path, text).X();
    match Document::open(&path) {
        Ok(doc) => {
            let mut hosted = Hosted::new(doc);
            hosted.frame(0.0, &mut FixedMetrics::default());
            hosted.error().is_none()
        }
        Err(_) => false,
    }
}

/// The places the Rust gives each literal of a document, by offset, from
/// [`DEFS`] and [`PART`] in those files, and the lines of the elements the
/// frame built in the document.
fn places(dir: &std::path::Path, text: &str) -> (Vec<(usize, Place)>, Vec<u32>) {
    let path = dir.join("doc.fui");
    std::fs::write(&path, text).X();
    let mut hosted = Hosted::new(Document::open(&path).unwrap_or_else(|e| panic!("{e}\n{text}")));
    hosted.set_sources(true);
    let sources = hosted.frame(0.0, &mut FixedMetrics::default()).sources.expect("asked for");
    // The prelude's rig, which every frame is lit by, is held where the
    // prelude writes it, which the test did not write and does not ask of.
    let base = |file: &str| match () {
        _ if file.ends_with("/d.fui") => Some(DEFS),
        _ if file.ends_with("/part.fui") => Some(PART),
        _ if file.ends_with("/doc.fui") => Some(0),
        _ if file == fairlightui_lang::files::PRELUDE_PATH => None,
        _ => panic!("a literal in {file}, which the test did not write"),
    };
    let given =
        placed(&sources.outline).into_iter().filter_map(|(s, p)| Some((base(&s.file)? + s.start as usize, p))).collect();
    let built = sources.outline.written.iter().filter(|w| w.file.ends_with("/doc.fui")).map(|w| w.line).collect();
    (given, built)
}

/// A value the document reads, what reads it, and the model's expression of
/// it, with the offset of each whole number in the order the model's
/// expression numbers them; and, for a property, the line of its element,
/// which if the frame did not build it is read for nothing.
struct Use {
    want: Json,
    model: G,
    ints: Vec<usize>,
    line: Option<usize>,
}

impl Use {
    /// `g` written at the end of `text`, read as `want`.
    fn new(want: Json, g: &G, text: &mut String, line: Option<usize>) -> Use {
        let mut ints = Vec::new();
        write(g, text, &mut ints);
        Use { want, model: g.clone(), ints, line }
    }
}

fn ratioish(p: Place) -> bool {
    matches!(p, Place::Fraction | Place::Number(Unit::None))
}

#[test]
fn every_place_the_rust_gives_is_one_the_proof_covers() {
    if std::env::var("FORMAL_ORACLE_TEST").is_err() {
        println!("Skipping the oracle tests (set FORMAL_ORACLE_TEST=1 to run)");
        return;
    }
    let dir = rmx::tempfile::tempdir().X();
    let mut made_bare = 0;
    let mut in_containers = 0;
    let mut unbuilt = 0;
    let mut chosen = 0;
    let mut in_parts = 0;
    let mut unread = 0;
    let mut parts_unbuilt = 0;
    let mut documents = 0;
    let of = |seed| {
        let mut asked = Vec::new();
        let mut g = Gen { rng: Pcg64::seed_from_u64(seed) };
        let (want, kind) = g.pick(&[
            (Want::Ratio, Kind::Bare),
            (Want::Int, Kind::Bare),
            (Want::Length, Kind::Length),
            (Want::Motion, Kind::Bare),
            (Want::Colour, Kind::Colour),
        ]);
        let mut text = String::new();
        let lets = names();
        let mut let_ints = Vec::new();
        // A third of the documents bind their names in a definitions file,
        // which the document and a component it instances each name again,
        // so that the component reads the document's literals.
        let in_defs = g.rng.random_range(0..3) == 0;
        let mut defs_text = String::new();
        let mut aliases = String::from("use \"d.fui\" as d\n");
        for (n, g) in &lets {
            let mut ints = Vec::new();
            if in_defs {
                defs_text.push_str(&fmt!("let {n} = "));
                write(g, &mut defs_text, &mut ints);
                defs_text.push('\n');
                ints.iter_mut().for_each(|o| *o += DEFS);
                aliases.push_str(&fmt!("let {n} = d.{n}\n"));
            } else {
                text.push_str(&fmt!("let {n} = "));
                write(g, &mut text, &mut ints);
                text.push('\n');
            }
            let_ints.push(ints);
        }
        if in_defs {
            std::fs::write(dir.path().join("d.fui"), &defs_text).X();
            text.push_str(&fmt!("use \"part.fui\" as part\n{aliases}"));
        }
        text.push('\n');
        let expr = match want {
            Want::Motion => G::Tag("spring", vec![g.expr(Kind::Duration, 2), g.expr(kind, 3)]),
            _ => g.expr(kind, 4),
        };
        // A colour is wanted of a finish's emission, and of no property.
        let (want, expr) = match want {
            Want::Colour => (Want::Finish, G::Record(vec![("albedo", G::Atom("#000000", json!("hex"))), ("emission", expr)])),
            w => (w, expr),
        };
        let mut uses: Vec<Use> = Vec::new();
        if g.rng.random_range(0..3) == 0 {
            let r = g.expr(Kind::Bare, 2);
            let l = g.expr(Kind::Length, 2);
            text.push_str("lighting { key_intensity = ");
            uses.push(Use::new(json!("ratio"), &r, &mut text, None));
            text.push_str("; ao_radius = ");
            uses.push(Use::new(json!("length"), &l, &mut text, None));
            text.push_str(" }\n\n");
        }
        text.push_str("scene {\n  size = (100px, 40px)\n  row {\n");
        let main = |text: &mut String, uses: &mut Vec<Use>, expr: &G, model: Option<(&G, &[usize])>| {
            let line = text.matches('\n').count() + 1;
            text.push_str(match want {
                Want::Ratio => "    stack { size = (10px, 10px); grow = ",
                Want::Int => "    stack { size = (10px, 10px); seed = ",
                Want::Length => "    row { stack { size = (10px, 10px) }; gap = ",
                Want::Finish => "    stack { size = (10px, 10px); finish = ",
                _ => "    stack { size = (10px, 10px); transition = ",
            });
            let mut u = Use::new(want_to_json(want), expr, text, Some(line));
            // Where the property reads the loop's binding, the model reads
            // the element the binding is bound to first.
            if let Some((model, first)) = model {
                u.ints = first.iter().chain(&u.ints).copied().collect();
                u.model = model.clone();
            }
            uses.push(u);
            text.push_str(" }\n");
        };
        let each = matches!(want, Want::Ratio | Want::Int | Want::Length);
        // A loop over a list twice as often as each other wrapping, where
        // the property can read one: it is the one with the most to hold.
        match g.rng.random_range(0..if each { 6 } else { 4 }) {
            0 => {
                let cond = g.expr(Kind::Bool, 1);
                text.push_str("    if ");
                uses.push(Use::new(json!("bool"), &cond, &mut text, None));
                text.push_str(" {\n");
                main(&mut text, &mut uses, &expr, None);
                text.push_str("    } else {\n");
                let alt = g.expr(Kind::Bare, 2);
                let line = text.matches('\n').count() + 1;
                text.push_str("    stack { size = (10px, 10px); seed = ");
                uses.push(Use::new(want_to_json(Want::Int), &alt, &mut text, Some(line)));
                text.push_str(" }\n    }\n");
            }
            1 => {
                let count = g.expr(Kind::Bare, 1);
                text.push_str("    for i in 0 .. ");
                uses.push(Use::new(json!("int"), &count, &mut text, None));
                text.push_str(" {\n");
                main(&mut text, &mut uses, &expr, None);
                text.push_str("    }\n");
            }
            2 | 3 if each => {
                // A list of what the property is, read through the loop's
                // binding, which the model reads as the list's first
                // element: the walk holds every element to each use of the
                // binding, as an index read holds each to the read.
                let list = g.loop_list(kind);
                if matches!(list, G::Cond(..)) {
                    chosen += 1;
                }
                text.push_str("    for x in ");
                let mut first = Vec::new();
                write(&list, &mut text, &mut first);
                let read = G::Index(Box::new(list), Box::new(G::Atom("0", json!("int"))));
                if g.rng.random_range(0..2) == 0 {
                    text.push_str(" key x");
                    uses.push(Use { want: json!("nothing"), model: read.clone(), ints: first.clone(), line: None });
                }
                text.push_str(" {\n");
                let (body, model) = match g.rng.random_range(0..2) {
                    0 => (G::Var("x"), read),
                    _ => {
                        let other = g.expr(kind, 2);
                        (G::Binary("+", Box::new(G::Var("x")), Box::new(other.clone())), G::Binary("+", Box::new(read), Box::new(other)))
                    }
                };
                main(&mut text, &mut uses, &body, Some((&model, &first)));
                text.push_str("    }\n");
            }
            _ => main(&mut text, &mut uses, &expr, None),
        }
        // An instance of the component, built or not as a condition says,
        // whose scene reads one more value made of the names.
        if in_defs {
            let cond = g.expr(Kind::Bool, 1);
            text.push_str("    if ");
            uses.push(Use::new(json!("bool"), &cond, &mut text, None));
            text.push_str(" {\n");
            let line = text.matches('\n').count() + 1;
            text.push_str("    part {}\n    }\n");
            let (prop, want) = g.pick(&[("grow", Want::Ratio), ("seed", Want::Int)]);
            let mut part = fmt!("{aliases}scene {{\n  size = (10px, 10px)\n  stack {{ size = (10px, 10px); {prop} = ");
            let mut u = Use::new(want_to_json(want), &g.expr(Kind::Bare, 3), &mut part, Some(line));
            u.ints.iter_mut().for_each(|o| *o += PART);
            uses.push(u);
            part.push_str(" }\n}\n");
            in_parts += 1;
            std::fs::write(dir.path().join("part.fui"), &part).X();
        }
        text.push_str("  }\n}\n");
        // A third of the documents bind a name nothing reads, which is made
        // all the same, and refuses the document where it refuses: of what
        // a property is made, which may read a list by index, and which the
        // Rust walks as a factor, or only of literals, lists, records and
        // names, which none of the names are bound to anything but, and which
        // the Rust leaves free. Written after
        // the scene, so that leaving out one that will not load moves no
        // offset.
        if g.rng.random_range(0..3) == 0 {
            let kind = g.pick(&[Kind::Bare, Kind::Length, Kind::Colour]);
            let u = g.expr(kind, 3);
            let mut with = text.clone();
            with.push_str("let u = ");
            let u = Use::new(json!("unread"), &u, &mut with, None);
            with.push('\n');
            if loads(dir.path(), &with) {
                text = with;
                uses.push(u);
                unread += 1;
            }
        }
        let (given, _) = places(dir.path(), &text);
        // Which elements the frame built of those an `if` or a `for` holds,
        // asked of the document with each a plain box, so that one built
        // and refused, which owes an edit nothing, is not taken for one the
        // frame did not build.
        let lines: Vec<usize> = uses.iter().filter_map(|u| u.line).collect();
        let probe: String = text
            .lines()
            .enumerate()
            .map(|(i, l)| if lines.contains(&(i + 1)) { "    stack { size = (10px, 10px) }\n".to_string() } else { fmt!("{l}\n") })
            .collect();
        let (_, built) = places(dir.path(), &probe);
        let at = |off: usize| given.iter().find(|(o, _)| *o == off).map(|(_, p)| *p);
        let made = |offsets: &[usize]| -> Vec<bool> { offsets.iter().map(|o| at(*o).is_some_and(ratioish)).collect() };
        // What each name holds as written and as edited, each bound in turn.
        let (mut held, mut held_edited): (Vec<(&str, Json)>, Vec<(&str, Json)>) = (Vec::new(), Vec::new());
        for ((n, g), offsets) in lets.iter().zip(&let_ints) {
            let edited = made(offsets);
            made_bare += edited.iter().filter(|b| **b).count();
            if matches!(g, G::List(_) | G::Record(_)) {
                in_containers += edited.iter().filter(|b| **b).count();
            }
            let v = value(g, &vec![false; offsets.len()], &mut 0, &held);
            let v_edited = value(g, &edited, &mut 0, &held_edited);
            held.push((n, v));
            held_edited.push((n, v_edited));
        }
        let env = |held: &[(&str, Json)]| held.iter().map(|(n, v)| json!([n, v])).collect::<Vec<_>>();
        for u in &uses {
            let bare = made(&u.ints);
            made_bare += bare.iter().filter(|b| **b).count();
            // What the frame did not build is read for nothing.
            let want = match u.line {
                Some(line) if !built.contains(&(line as u32)) => {
                    unbuilt += 1;
                    if text.lines().nth(line - 1) == Some("    part {}") {
                        parts_unbuilt += 1;
                    }
                    json!("nothing")
                }
                _ => u.want.clone(),
            };
            let original = encode(&u.model, &vec![false; u.ints.len()], &mut 0);
            let edited = encode(&u.model, &bare, &mut 0);
            // What a `let` nothing reads may become is asked as such.
            let query = match want == json!("unread") {
                true => json!({"unread": [env(&held), env(&held_edited), original, edited]}),
                false => json!({"widens": [env(&held), env(&held_edited), want, original, edited]}),
            };
            asked.push(Question { what: fmt!("seed {seed}:\n{text}"), query, rust: () });
        }
        documents += 1;
        asked
    };
    let mut wrong = Failures::default();
    let uses = ask_seeds(env_seeds("FORMAL_PLACES", 0, 500), of, |Question { what, query, .. }, covered| {
        if covered != json!(true) {
            wrong.push(fmt!("{what}{query}\n"));
        }
    });
    println!(
        "{documents} documents, {uses} uses, {unbuilt} not built, {chosen} loops over a list an `if` chose, \
         {in_parts} component instances of which {parts_unbuilt} not built, {unread} names nothing reads; \
         {made_bare} whole numbers the Rust would make bare, {in_containers} in containers bound to names"
    );
    assert!(wrong.count == 0, "{} of {uses} uses the proof does not cover:\n{}", wrong.count, wrong.shown());
    assert!(made_bare > documents / 2, "only {made_bare} whole numbers made bare in {documents} documents");
    assert!(in_containers > documents / 40, "only {in_containers} whole numbers made bare in containers bound to names");
    assert!(unbuilt > documents / 40, "only {unbuilt} uses not built in {documents} documents");
    assert!(chosen > documents / 40, "only {chosen} loops over a list an `if` chose in {documents} documents");
    assert!(unread > documents / 40, "only {unread} names nothing reads in {documents} documents");
    assert!(parts_unbuilt > documents / 40, "only {parts_unbuilt} component instances not built in {documents} documents");
}
