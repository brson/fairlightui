//! The calculus against the language: programs of the fragment both have,
//! written out as documents, have the same leaves either way.
//!
//! The language's derivations are made beside its evaluator, by
//! `crates/fairlightui-lang/src/doc/explain.rs`, and are tested there for
//! completeness alone: a literal that is no leaf does not change the value.
//! Here they are held to the calculus, whose laws are proved, in both
//! directions, so a literal the language calls a leaf that the calculus
//! does not -- one an editor would show and that does nothing -- is caught
//! too.
//!
//! The fragment is a document's materials, its top-level `let`s, and
//! expressions without the calculus's `let`, `for` and components, which
//! the language writes as blocks rather than expressions. `DERIVE_SEED` and `DERIVE_COUNT`
//! choose the programs.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rmx::prelude::*;
use rmx::rand_pcg::Pcg64;

use fairlightui_core::source::{Derived, How, Site};
use fairlightui_core::text::FixedMetrics;
use fairlightui_derive::expr::build::*;
use fairlightui_derive::*;
use fairlightui_lang::{Document, replay};

/// The `let`s every program has, before the one checked.
fn lets() -> Vec<Binding> {
    vec![
        binding("a", num(2.0)),
        binding("c", hex(0x336699)),
        binding("xs", list(vec![int(1), num(2.5), int(3)])),
        binding("r", record(vec![("a", num(1.5)), ("b", hex(0x102030))])),
        binding("f", boolean(false)),
        binding("k", binary(Binary::Mul, name("a"), num(0.5))),
    ]
}

/// The document's material, as its `materials` block writes it.
fn materials() -> Vec<Binding> {
    vec![binding("paint", record(vec![("roughness", num(0.5)), ("metallic", int(0))]))]
}

fn atoms() -> Vec<Expr> {
    // `dome` is bound to nothing: a word.
    let names = ["a", "c", "xs", "r", "f", "k", "paint", "dome"].map(name);
    let literals = [num(1.5), num(0.0), int(0), int(1), int(2), boolean(true), boolean(false), hex(0x804020), px(4.0), string("s")];
    names.into_iter().chain(literals).collect()
}

struct Gen {
    rng: Pcg64,
    /// Whether to write more `if`s whose tests are true or false, and
    /// indexes of lists they name an element of, so that more literals
    /// decide something.
    decisive: bool,
}

impl Gen {
    fn pick<T: Clone>(&mut self, xs: &[T]) -> T {
        xs[self.rng.random_range(0..xs.len())].clone()
    }

    fn expr(&mut self, atoms: &[Expr], depth: u32) -> Expr {
        if depth == 0 || self.rng.random_range(0..4) == 0 {
            return self.pick(atoms);
        }
        let sub = |g: &mut Gen| g.expr(atoms, depth - 1);
        match self.rng.random_range(0..11) {
            0 => unary(self.pick(&[Unary::Neg, Unary::Not]), sub(self)),
            1..=4 => {
                let op = self.pick(&Binary::ALL);
                binary(op, sub(self), sub(self))
            }
            5 if self.decisive => {
                let test = match self.rng.random_range(0..3) {
                    0 => self.pick(&[boolean(true), boolean(false), name("f")]),
                    _ => binary(self.pick(&[Binary::Lt, Binary::Gt]), self.pick(&[num(1.5), num(0.0), name("a"), name("k")]), sub(self)),
                };
                cond(test, sub(self), sub(self))
            }
            5 => cond(sub(self), sub(self), sub(self)),
            6 if self.decisive => index(list((0..3).map(|_| sub(self)).collect()), self.pick(&[int(0), int(1), int(2)])),
            6 => index(sub(self), self.pick(&[int(0), int(1), int(2)])),
            7 => field(sub(self), self.pick(&["a", "b"])),
            8 => {
                let n = self.rng.random_range(1..4);
                list((0..n).map(|_| sub(self)).collect())
            }
            9 => {
                let n = self.rng.random_range(1..3);
                let keys = ["a", "b"];
                record((0..n).map(|i| (keys[i], sub(self))).collect())
            }
            _ => {
                let f = self.pick(&Builtin::ALL);
                call(f, (0..f.arity()).map(|_| sub(self)).collect())
            }
        }
    }
}

/// A program written as a document: its text, and where each literal is
/// in it, by its span.
struct Written {
    text: String,
    at: Vec<(Span, usize)>,
}

impl Written {
    fn lit(&mut self, span: Span, l: &Lit) {
        self.at.push((span, self.text.len()));
        let s = match l {
            Lit::Num(v, u) => {
                assert!(*v >= 0.0, "a negative literal is a negation in the language");
                let unit = match u {
                    Unit::None => "",
                    Unit::Px => "px",
                    Unit::Deg => "deg",
                };
                format!("{v:?}{unit}")
            }
            Lit::Int(n) => n.to_string(),
            Lit::Bool(b) => b.to_string(),
            Lit::Str(s) => format!("\"{s}\""),
            Lit::Hex(h) => format!("#{h:06x}"),
            Lit::Word(w) => w.to_string(),
        };
        self.text.push_str(&s);
    }

    /// `e`, every compound part in parentheses, so the language parses it
    /// as the calculus built it.
    fn expr(&mut self, e: &Expr) {
        let paren = |w: &mut Written, e: &Expr| {
            w.text.push('(');
            w.expr(e);
            w.text.push(')');
        };
        match &e.kind {
            Kind::Lit(l) => self.lit(e.span, l),
            // A name is where it is written, for if it is a word.
            Kind::Name(n) => {
                self.at.push((e.span, self.text.len()));
                self.text.push_str(n);
            }
            Kind::Field(x, k) => {
                paren(self, x);
                self.text.push_str(&format!(".{k}"));
            }
            Kind::Index(x, i) => {
                paren(self, x);
                self.text.push('[');
                self.expr(i);
                self.text.push(']');
            }
            Kind::List(xs) => {
                self.text.push('[');
                for (i, x) in xs.iter().enumerate() {
                    if i > 0 {
                        self.text.push_str(", ");
                    }
                    self.expr(x);
                }
                self.text.push(']');
            }
            Kind::Record(fs) => {
                self.text.push_str("{ ");
                for (i, (k, x)) in fs.iter().enumerate() {
                    if i > 0 {
                        self.text.push_str(", ");
                    }
                    self.text.push_str(&format!("{k} = "));
                    self.expr(x);
                }
                self.text.push_str(" }");
            }
            Kind::Unary(op, x) => {
                self.text.push_str(match op {
                    Unary::Neg => "-",
                    Unary::Not => "not ",
                });
                paren(self, x);
            }
            Kind::Binary(op, l, r) => {
                paren(self, l);
                self.text.push_str(&format!(" {} ", op.text()));
                paren(self, r);
            }
            Kind::Cond(c, a, b) => {
                self.text.push_str("if ");
                paren(self, c);
                self.text.push_str(" { ");
                self.expr(a);
                self.text.push_str(" } else { ");
                self.expr(b);
                self.text.push_str(" }");
            }
            Kind::Call(f, args) => {
                self.text.push_str(f.name());
                self.text.push('(');
                for (i, x) in args.iter().enumerate() {
                    if i > 0 {
                        self.text.push_str(", ");
                    }
                    self.expr(x);
                }
                self.text.push(')');
            }
            Kind::Let(..) | Kind::For { .. } | Kind::Use { .. } => unreachable!("not in the fragment"),
        }
    }

    /// `p`'s materials, its `let`s, then its main expression as `let out`,
    /// and a scene.
    fn of(p: &Program) -> Written {
        let mut w = Written { text: String::new(), at: Vec::new() };
        w.text.push_str("materials {\n");
        for b in &p.materials {
            w.text.push_str(&format!("  {} = ", b.name));
            w.expr(&b.value);
            w.text.push('\n');
        }
        w.text.push_str("}\n\n");
        for b in &p.lets {
            w.text.push_str(&format!("let {} = ", b.name));
            w.expr(&b.value);
            w.text.push('\n');
        }
        w.text.push_str("let out = ");
        w.expr(&p.main);
        w.text.push_str("\n\nscene {\n  size = (10px, 10px)\n}\n");
        w
    }
}

fn binding(n: &str, value: Expr) -> Binding {
    Binding { name: n.into(), value }
}

/// Where each literal the language says `out` was made of starts, or why
/// it made nothing.
fn language(dir: &Path, text: &str) -> Result<BTreeSet<usize>, String> {
    let d = out(dir, text)?;
    Ok(leaves(&d).iter().map(|s| s.start as usize).collect())
}

/// How the language says `out` was made, or why it made nothing.
fn out(dir: &Path, text: &str) -> Result<Arc<Derived>, String> {
    let path = dir.join("doc.fui");
    std::fs::write(&path, text).unwrap();
    let mut doc = Document::open(&path)?;
    doc.set_sources(true);
    let scene = doc.scene(0.0, &mut FixedMetrics::default())?;
    // A warning is not a failure: the language's checker reads the side of
    // an `and` or an `if` that is not taken, as evaluation does not, and
    // says so of one that would not read.
    doc.take_warnings();
    let sources = scene.sources.expect("asked for");
    let scene_w = sources.outline.written.iter().find(|w| &*w.name == "scene").expect("the scene");
    let out = scene_w.lets.iter().find(|f| &*f.name == "out").expect("`out`");
    let d = out.derived.as_ref().ok_or("`out` was not explained")?;
    if d.value.starts_with("will not read") {
        return Err(d.value.to_string());
    }
    Ok(d.clone())
}

/// The seeds `DERIVE_SEED` and `DERIVE_COUNT` choose, `count` by default.
fn seeds(count: u64) -> std::ops::Range<u64> {
    let read = |name: &str, default: u64| match std::env::var(name) {
        Ok(s) => s.parse().unwrap_or_else(|_| panic!("{name} is a number, not `{s}`")),
        Err(_) => default,
    };
    let seed = read("DERIVE_SEED", 0);
    seed..seed + read("DERIVE_COUNT", count)
}

/// A directory of its own for test `name` to write its documents to.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fairlightui-derive-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The program `seed` makes, written as a document.
fn program(atoms: &[Expr], seed: u64, decisive: bool) -> (Program, Written) {
    let mut g = Gen { rng: Pcg64::seed_from_u64(seed), decisive };
    let mut p = Program::of(g.expr(atoms, 4));
    p.materials = materials();
    p.lets = lets();
    let p = p.numbered();
    let w = Written::of(&p);
    (p, w)
}

#[test]
fn the_language_has_the_leaves_the_calculus_has() {
    let seeds = seeds(1000);
    let count = seeds.end - seeds.start;
    let dir = scratch("language");
    let atoms = atoms();
    let inputs = Inputs { t: 0.0, model: Vec::new() };
    let (mut both, mut neither, mut differ) = (0, 0, Vec::new());
    for seed in seeds {
        let (p, w) = program(&atoms, seed, false);
        let calculus = eval(&p, &inputs, true);
        match (calculus, language(&dir, &w.text)) {
            (Ok(e), Ok(lang)) => {
                both += 1;
                let leaves = e.value.why.expect("traced").leaves();
                let calc: BTreeSet<usize> =
                    w.at.iter().filter(|(s, _)| leaves.contains(s)).map(|(_, at)| *at).collect();
                if calc != lang {
                    let show = |set: &BTreeSet<usize>| -> Vec<String> {
                        set.iter().map(|at| w.text[*at..].split(|c: char| ",)] }\n".contains(c)).next().unwrap().to_string() + &format!("@{at}")).collect()
                    };
                    panic!(
                        "seed {seed}: the calculus's leaves {:?}, the language's {:?}, of\n{}",
                        show(&calc),
                        show(&lang),
                        w.text
                    );
                }
            }
            (Err(_), Err(_)) => neither += 1,
            (c, l) => differ.push(format!("seed {seed}: calculus {:?}, language {:?}\n{}", c.map(|e| e.value.stripped()), l, w.text)),
        }
    }
    eprintln!("{both} made a value both ways, {neither} neither, {} one way", differ.len());
    assert!(differ.is_empty(), "{} programs made a value one way and not the other:
{}", differ.len(), differ.join("
"));
    assert!(both * 5 > count as usize, "only {both} of {count} made a value");
}

/// Every literal and word `d` was made of, each once: the language's
/// leaves, as the calculus's are its literals, a bare word among them.
fn leaves(d: &Derived) -> Vec<&Site> {
    let mut out: Vec<&Site> = Vec::new();
    let mut stack = vec![d];
    while let Some(d) = stack.pop() {
        if let How::Literal(site) | How::Word { at: site, .. } = &d.how
            && !out.contains(&site)
        {
            out.push(site);
        }
        stack.extend(d.parts.iter().map(|p| &**p));
    }
    out
}

/// Every literal and word `d` was made of, and every one an element or a
/// field it read did not take was: what a replay makes again, or makes sure
/// is made still.
fn touched(d: &Derived) -> Vec<&Site> {
    let mut out: Vec<&Site> = Vec::new();
    let mut stack = vec![d];
    while let Some(d) = stack.pop() {
        if let How::Literal(site) | How::Word { at: site, .. } = &d.how
            && !out.contains(&site)
        {
            out.push(site);
        }
        stack.extend(d.parts.iter().chain(&d.untaken).map(|p| &**p));
    }
    out
}

/// Other literals of the kind `text` is, to write in its place: a word as
/// others that are bound to nothing.
fn others(text: &str) -> Vec<String> {
    match text {
        "true" => vec!["false".into()],
        "false" => vec!["true".into()],
        _ if text.starts_with(|c: char| c.is_ascii_alphabetic()) => {
            ["flat", "other"].into_iter().filter(|w| *w != text).map(String::from).collect()
        }
        _ if text.starts_with('#') => vec!["#a0b0c0".into()],
        _ if text.starts_with('"') => vec!["\"t\"".into()],
        _ => {
            let digits = text.trim_end_matches(|c: char| c.is_ascii_alphabetic());
            let unit = &text[digits.len()..];
            match digits.contains('.') {
                true => {
                    let v: f32 = digits.parse().unwrap();
                    [v * 2.0 + 0.25, v / 2.0, 0.0].iter().filter(|x| **x != v).map(|x| format!("{x:?}{unit}")).collect()
                }
                false => {
                    let n: i64 = digits.parse().unwrap();
                    let mut xs: Vec<i64> = [n + 1, 0, 2].into_iter().filter(|x| *x != n).collect();
                    xs.sort();
                    xs.dedup();
                    xs.iter().map(|x| format!("{x}{unit}")).collect()
                }
            }
        }
    }
}

/// The language's replay held to the language: every leaf of a program the
/// language makes a value of, and every literal of an element or a field
/// it read and did not take, written otherwise, replays to what the
/// document written so makes, wherever the replay makes something.
///
/// The Lean model proves this of the calculus (`local_edits`); the replay
/// an editor drags with is the language's own, over its own derivations,
/// and this is what holds it to the evaluator. A replay that makes nothing
/// where the document makes something is not a failure, as it is not in the
/// model: it is where an edit changes a decision, or reads a material,
/// which a replay does not make again. Such edits are counted, and
/// `SHOW_GAVE_UP` shows each, so a replay that gives up where it need not
/// is seen.
///
/// The programs favour decisions over literals, an `if` whose test is a
/// comparison and an index of a list literal, so that more edits change
/// one or are refused by an element or a field the read did not take.
#[test]
fn the_language_replays_what_an_edited_document_makes() {
    let dir = scratch("replay");
    let atoms = atoms();
    let (mut agreed, mut refused, mut gave_up, mut differ) = (0, 0, 0, Vec::new());
    for seed in seeds(1000) {
        let (_, w) = program(&atoms, seed, true);
        let Ok(d) = out(&dir, &w.text) else { continue };
        for site in touched(&d) {
            for now in others(&site.text) {
                let mut edited = w.text.clone();
                edited.replace_range(site.start as usize..site.end as usize, &now);
                let value = replay::read(&now).unwrap_or_else(|| panic!("`{now}` reads"));
                let replayed = replay::replay(&d, site, &value);
                let reloaded = out(&dir, &edited);
                match (replayed, reloaded) {
                    (Some(r), Ok(e)) if *fairlightui_lang::doc::described(&r) == *e.value => agreed += 1,
                    (Some(r), Ok(e)) => differ.push(format!(
                        "seed {seed}: `{}` as `{now}` replays to {}, and the document makes {}:\n{}",
                        site.text,
                        fairlightui_lang::doc::described(&r),
                        e.value,
                        w.text
                    )),
                    (Some(r), Err(e)) => differ.push(format!(
                        "seed {seed}: `{}` as `{now}` replays to {}, and the document makes nothing: {e}\n{}",
                        site.text,
                        fairlightui_lang::doc::described(&r),
                        w.text
                    )),
                    (None, Ok(e)) => {
                        gave_up += 1;
                        if std::env::var("SHOW_GAVE_UP").is_ok() {
                            eprintln!("GAVE UP seed {seed}: `{}` as `{now}` -> {}\n  out = {}\n  how {:?}", site.text, e.value, d.written, d.how);
                        }
                    }
                    (None, Err(_)) => refused += 1,
                }
            }
        }
    }
    eprintln!("{agreed} edits replayed as the document made them, {refused} neither made a value, {gave_up} only the document did");
    assert!(differ.is_empty(), "{} edits replayed otherwise than the document:\n{}", differ.len(), differ.join("\n"));
    assert!(agreed > 200, "only {agreed} edits replayed");
}
