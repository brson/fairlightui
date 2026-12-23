//! Differential tests of the check pass against the Lean model in `formal/`.
//!
//! The model transcribes the check pass's types and the readers' rules and
//! proves things about them; these tests are what tie the transcription to
//! the code. They generate types, values and wants, ask the Rust and the
//! model's oracle the same questions, and compare the answers. See
//! `botdocs/formal.md`.

use rmx::prelude::*;
use rmx::rand_pcg::Pcg64;
use rmx::serde_json::{self, Value as Json, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use fairlightui_core::color::{Brush, Color};
use fairlightui_core::finish::Finish;
use fairlightui_core::material::MaterialId;
use fairlightui_lang::check::{Ty, UnitOf};
use fairlightui_lang::schema::Want;
use fairlightui_lang::unit::Unit;
use fairlightui_lang::value::Value;

/// The oracle executable `lake build` makes in `formal/`.
pub fn oracle_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../formal/.lake/build/bin/fairlight-oracle")
}

/// A question for both sides: what to print if they differ, the query the
/// oracle reads, and what the Rust said.
pub struct Question<T> {
    pub what: String,
    pub query: Json,
    pub rust: T,
}

/// How many seeds' questions are held at once.
const BATCH: usize = 50;

/// Ask the oracle the questions `of` makes of each seed, give `check` each
/// with the oracle's answer, in order, and return how many there were.
///
/// They are asked [`BATCH`] seeds at a time, and each batch is dropped
/// before the next is made, so that a run of many seeds takes no more
/// memory than a short one.
pub fn ask_seeds<T>(
    mut seeds: Seeds,
    mut of: impl FnMut(u64) -> Vec<Question<T>>,
    mut check: impl FnMut(Question<T>, Json),
) -> usize {
    let mut asked = 0;
    loop {
        let mut made = 0;
        let questions: Vec<Question<T>> =
            seeds.by_ref().take(BATCH).inspect(|_| made += 1).flat_map(&mut of).collect();
        if made == 0 {
            return asked;
        }
        seeds.pause();
        let answers = ask_oracle(&questions);
        asked += questions.len();
        for (q, model) in questions.into_iter().zip(answers) {
            check(q, model);
        }
    }
}

/// What disagreed: how many, and the first few of them to print.
#[derive(Default)]
pub struct Failures {
    pub count: usize,
    shown: Vec<String>,
}

impl Failures {
    pub fn push(&mut self, what: String) {
        self.count += 1;
        if self.shown.len() < 20 {
            self.shown.push(what);
        }
    }

    pub fn shown(&self) -> String {
        self.shown.join("\n")
    }
}

/// Ask the oracle each question's query, and return its answers in order.
fn ask_oracle<T>(questions: &[Question<T>]) -> Vec<Json> {
    let oracle = oracle_path();
    assert!(
        oracle.exists(),
        "no oracle at {}; run `just formal-build` (needs Lean, see botdocs/formal.md)",
        oracle.display(),
    );
    let dir = rmx::tempfile::tempdir().X();
    let path = dir.path().join("queries.jsonl");
    let text: String = questions.iter().map(|q| fmt!("{}\n", q.query)).collect();
    std::fs::write(&path, text).X();
    let output = std::process::Command::new(&oracle).arg(&path).output().X();
    assert!(output.status.success(), "the oracle failed: {}", String::from_utf8_lossy(&output.stderr));
    let answers: Vec<Json> =
        String::from_utf8(output.stdout).X().lines().map(|line| serde_json::from_str(line).X()).collect();
    assert_eq!(answers.len(), questions.len(), "the oracle answered a different number of queries");
    answers
}

/// The seeds a suite runs: `COUNT` of them from `SEED`, each read from the
/// environment as `{prefix}_SEED` and `{prefix}_COUNT`.
///
/// One case that runs for longer than `FORMAL_CASE_SECONDS`, 60 by default,
/// is taken for a hang: the process says which seed it was, and how to run
/// it alone, and exits. A hang otherwise says nothing until whatever runs
/// the suite gives up on it.
pub fn env_seeds(prefix: &'static str, seed: u64, count: u64) -> Seeds {
    let read = |name: &str, default: u64| match std::env::var(fmt!("{prefix}_{name}")) {
        Ok(s) => s.parse().unwrap_or_else(|_| panic!("{prefix}_{name} is a number, not `{s}`")),
        Err(_) => default,
    };
    let seed = read("SEED", seed);
    let limit = match std::env::var("FORMAL_CASE_SECONDS") {
        Ok(s) => s.parse().unwrap_or_else(|_| panic!("FORMAL_CASE_SECONDS is a number, not `{s}`")),
        Err(_) => 60,
    };
    let watch = Arc::new(std::sync::Mutex::new(Watched { running: None, done: false }));
    let seen = watch.clone();
    std::thread::spawn(move || watchdog(prefix, std::time::Duration::from_secs(limit), &seen));
    Seeds { seeds: seed..seed + read("COUNT", count), watch }
}

/// The seeds of a suite, each watched while it runs; see [`env_seeds`].
pub struct Seeds {
    seeds: std::ops::Range<u64>,
    watch: Arc<std::sync::Mutex<Watched>>,
}

/// The seed running and since when, and whether the suite is past them.
struct Watched {
    running: Option<(u64, std::time::Instant)>,
    done: bool,
}

impl Seeds {
    /// How many seeds are left to run.
    pub fn total(&self) -> u64 {
        self.seeds.end - self.seeds.start
    }

    /// Stop timing the last seed, while its batch is asked of the oracle.
    fn pause(&self) {
        self.watch.lock().expect("the watchdog does not panic").running = None;
    }

    fn stop(&self) {
        let mut w = self.watch.lock().expect("the watchdog does not panic");
        w.done = true;
    }
}

impl Iterator for Seeds {
    type Item = u64;

    fn next(&mut self) -> Option<u64> {
        let next = self.seeds.next();
        match next {
            Some(seed) => self.watch.lock().expect("the watchdog does not panic").running = Some((seed, std::time::Instant::now())),
            None => self.stop(),
        }
        next
    }
}

impl Drop for Seeds {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Watch the seeds of the suite `prefix`, and end the process if one runs
/// past `limit`.
fn watchdog(prefix: &str, limit: std::time::Duration, watch: &std::sync::Mutex<Watched>) {
    loop {
        std::thread::sleep(std::time::Duration::from_millis(250));
        let w = watch.lock().expect("the suite does not panic holding the watch");
        if w.done {
            return;
        }
        if let Some((seed, since)) = w.running
            && since.elapsed() > limit
        {
            // Past the test harness's capture, which the exit would lose.
            let said = fmt!(
                "{prefix} seed {seed} has run for more than {}s, which is taken for a hang; \
                 run it alone with {prefix}_SEED={seed} {prefix}_COUNT=1\n",
                limit.as_secs()
            );
            std::io::Write::write_all(&mut std::io::stderr(), said.as_bytes()).expect("stderr takes a line");
            std::process::exit(101);
        }
    }
}

// -- the encoding, as `formal/Fairlight/Json.lean` reads it ---------------------

pub fn unit_to_json(u: Unit) -> Json {
    json!(match u {
        Unit::None => "none",
        other => other.as_str(),
    })
}

pub fn ty_to_json(t: &Ty) -> Json {
    match t {
        Ty::Num(UnitOf::Known(u)) => json!({ "num": unit_to_json(*u) }),
        Ty::Num(UnitOf::Unknown) => json!({ "num": null }),
        Ty::Int => json!("int"),
        Ty::Str => json!("str"),
        Ty::Bool => json!("bool"),
        Ty::Colour => json!("colour"),
        Ty::Finish => json!("finish"),
        Ty::Word => json!("word"),
        Ty::Material => json!("material"),
        Ty::Unknown => json!("unknown"),
        Ty::List(t) => json!({ "list": ty_to_json(t) }),
        Ty::Tuple(ts) => json!({ "tuple": ts.iter().map(ty_to_json).collect::<Vec<_>>() }),
        Ty::Record(fs) => json!({ "record": fs.iter().map(|(k, t)| json!([k, ty_to_json(t)])).collect::<Vec<_>>() }),
        Ty::Ident(n) => json!({ "ident": n }),
        Ty::Tagged(n, args) => json!({ "tagged": [n, args.iter().map(ty_to_json).collect::<Vec<_>>()] }),
        Ty::Lit(text) => json!({ "lit": text }),
        Ty::Either(ts) => json!({ "either": ts.iter().map(ty_to_json).collect::<Vec<_>>() }),
    }
}

pub fn value_to_json(v: &Value) -> Json {
    match v {
        Value::Num(_, u) => json!({ "num": unit_to_json(*u) }),
        Value::Int(_) => json!("int"),
        Value::Str(s) => json!({ "str": s.as_str() }),
        Value::Bool(_) => json!("bool"),
        Value::Colour(..) => json!("colour"),
        Value::Finish(..) => json!("finish"),
        Value::Material(_) => json!("material"),
        Value::List(xs) => json!({ "list": xs.iter().map(value_to_json).collect::<Vec<_>>() }),
        Value::Tuple(xs) => json!({ "tuple": xs.iter().map(value_to_json).collect::<Vec<_>>() }),
        Value::Record(fs) => json!({ "record": fs.iter().map(|(k, x)| json!([k, value_to_json(x)])).collect::<Vec<_>>() }),
        Value::Name(n) => json!({ "name": &**n }),
        Value::Call(n, args) => json!({ "call": [&**n, args.iter().map(value_to_json).collect::<Vec<_>>()] }),
        Value::Nil => json!("nil"),
    }
}

pub fn want_to_json(w: Want) -> Json {
    match w {
        Want::Ratio => json!("ratio"),
        Want::Int => json!("int"),
        Want::Length => json!("length"),
        Want::Dim => json!("dim"),
        Want::Angle => json!("angle"),
        Want::Duration => json!("duration"),
        Want::Str => json!("str"),
        Want::Bool => json!("bool"),
        Want::List => json!("list"),
        Want::Ident => json!("ident"),
        Want::Pair => json!("pair"),
        Want::Edges => json!("edges"),
        Want::Corners => json!("corners"),
        Want::OneOf(names) => json!({ "oneOf": names }),
        Want::Motion => json!("motion"),
        Want::Profile => json!("profile"),
        Want::Finish => json!("finish"),
        Want::Material => json!("material"),
        Want::Colour => json!("colour"),
        Want::Albedo => json!("albedo"),
        Want::Edge => json!("edge"),
        Want::Travel => json!("travel"),
        Want::Extent => json!("extent"),
        Want::Outline => json!("outline"),
        Want::Carve => json!("carve"),
        other => panic!("{other:?} is not a want the model has"),
    }
}

// -- generation ----------------------------------------------------------------

/// The names and texts generated: a few of every kind a rule tells apart.
pub const NAMES: &[&str] = &["a", "b", "auto", "none", "self", "left", "top", "right", "bottom", "own", "linear"];

/// How many arguments a function takes, of those the generator calls.
fn fixed_arity(f: &str) -> usize {
    match f {
        "lerp" | "clamp" => 3,
        "min" | "max" | "fill" => 2,
        _ => 1,
    }
}

/// The fields an expression asks for: a record's, a range record's and a
/// finish's. Not a material's `name`, which only a document's table has.
pub const FIELDS: &[&str] = &["left", "top", "a", "b", "albedo", "lo", "hi", "emission", "material", "w", "inset"];

/// The model slots and theme entries an expression is generated over, and
/// a name of each that the document does not have.
pub const SLOTS: &[&str] = &["s0", "s1", "zz"];
pub const THEME: &[&str] = &["accent", "zz"];

/// The binary operators.
pub const OPS: &[&str] = &["+", "-", "*", "/", "<", "<=", ">", ">=", "==", "!=", "and", "or"];

/// The settings a generated `OneOf` has.
pub const SETTINGS: &[&[&str]] = &[&[], &["a"], &["a", "b"], &["auto", "none"], &["left", "top", "self"]];

/// A record's field names, which the four edges are among.
pub const KEYS: &[&str] = &["left", "top", "right", "bottom", "a", "b", "albedo"];

/// The colour generated: one a surface can be, since a reader says one too
/// dark or too bright to be, which is a magnitude the model has not.
pub const GREY: Color = Color::hex(0x808080);

pub const UNITS: &[Unit] = &[Unit::None, Unit::Px, Unit::Pct, Unit::Db, Unit::Deg, Unit::Ms];

/// The wants the model has.
pub fn wants() -> Vec<Want> {
    let mut all = vec![
        Want::Ratio,
        Want::Int,
        Want::Length,
        Want::Dim,
        Want::Angle,
        Want::Duration,
        Want::Str,
        Want::Bool,
        Want::List,
        Want::Ident,
        Want::Pair,
        Want::Edges,
        Want::Corners,
        Want::Motion,
        Want::Profile,
        Want::Finish,
        Want::Material,
        Want::Colour,
        Want::Albedo,
        Want::Edge,
        Want::Travel,
        Want::Extent,
        Want::Outline,
        Want::Carve,
    ];
    all.extend(SETTINGS.iter().map(|s| Want::OneOf(s)));
    all
}

pub struct Gen {
    pub rng: Pcg64,
}

impl Gen {
    pub fn new(seed: u64) -> Self {
        Gen { rng: Pcg64::seed_from_u64(seed) }
    }

    pub fn pick<T: Clone>(&mut self, xs: &[T]) -> T {
        xs[self.rng.random_range(0..xs.len())].clone()
    }

    fn name(&mut self) -> String {
        self.pick(NAMES).to_string()
    }

    /// Field names, often the four edges, and now and then one twice.
    fn keys(&mut self) -> Vec<&'static str> {
        if self.rng.random_range(0..3) == 0 {
            let mut edges = KEYS[..4].to_vec();
            if self.rng.random_range(0..2) == 0 {
                edges[3] = "a";
            }
            return edges;
        }
        let n = self.rng.random_range(0..=KEYS.len());
        let mut keys = KEYS.to_vec();
        for i in 0..keys.len() {
            let j = self.rng.random_range(i..keys.len());
            keys.swap(i, j);
        }
        keys.truncate(n);
        // Now and then a name twice, which no rule may assume away.
        if !keys.is_empty() && self.rng.random_range(0..5) == 0 {
            let again = self.pick(&keys);
            keys.push(again);
        }
        keys
    }

    /// A type. A union's members are never none and never unions, as the
    /// check pass makes them.
    pub fn ty(&mut self, depth: u32) -> Ty {
        let leaf = depth == 0;
        match self.rng.random_range(0..if leaf { 14 } else { 21 }) {
            0 => Ty::Num(UnitOf::Known(self.pick(UNITS))),
            1 => Ty::Num(UnitOf::Unknown),
            2 => Ty::Str,
            3 => Ty::Bool,
            4 => Ty::Colour,
            5 => Ty::Finish,
            // The record `range` names.
            6 => Ty::Record(vec![("lo".into(), Ty::Num(UnitOf::Known(Unit::None))), ("hi".into(), Ty::Num(UnitOf::Known(Unit::None)))]),
            7 => Ty::Ident(self.name()),
            8 => Ty::Word,
            9 => Ty::Tuple(vec![Ty::Word, Ty::Int]),
            10 => Ty::Material,
            11 => Ty::Lit(self.name()),
            12 => Ty::Unknown,
            13 => Ty::Int,
            14 => Ty::List(Box::new(self.ty(depth - 1))),
            15 => Ty::Record(self.keys().into_iter().map(|k| (k.to_string(), self.ty(depth - 1))).collect()),
            16 => {
                let n = self.rng.random_range(0..=2);
                Ty::Tagged(self.name(), (0..n).map(|_| self.ty(depth - 1)).collect())
            }
            17 => {
                let n = self.pick(&[1, 2, 2, 3, 4]);
                Ty::Tuple((0..n).map(|_| self.ty(depth - 1)).collect())
            }
            // A width and a finish, as an outline's is, now and then the
            // other way round; as many lengths as a pair, edges or corners
            // take, or one more or fewer; and as many carves as a box takes,
            // or one more.
            18 | 19 => {
                const LENGTHS: [Ty; 4] = [Ty::Num(UnitOf::Known(Unit::Px)), Ty::Num(UnitOf::Known(Unit::Pct)), Ty::Num(UnitOf::Unknown), Ty::Int];
                match self.rng.random_range(0..3) {
                    0 => {
                        let width = self.pick(&LENGTHS);
                        let finish = match self.rng.random_range(0..3) {
                            0 => Ty::Finish,
                            1 => Ty::Colour,
                            _ => self.ty(depth - 1),
                        };
                        match self.rng.random_range(0..4) {
                            0 => Ty::Tuple(vec![finish, width]),
                            _ => Ty::Tuple(vec![width, finish]),
                        }
                    }
                    1 => {
                        let n = self.pick(&[1, 2, 2, 3, 3, 4, 5]);
                        Ty::Tuple((0..n).map(|_| self.pick(&LENGTHS)).collect())
                    }
                    _ => {
                        let carve = Ty::Record(vec![("by".to_string(), Ty::Ident("knob".to_string()))]);
                        match self.rng.random_range(0..2) {
                            0 => Ty::Tuple(vec![carve; self.pick(&[2, 8, 9])]),
                            _ => Ty::List(Box::new(carve)),
                        }
                    }
                }
            }
            _ => {
                let n = self.rng.random_range(1..=3);
                let mut ts = Vec::new();
                while ts.len() < n {
                    match self.ty(depth - 1) {
                        Ty::Either(more) => ts.extend(more),
                        t => ts.push(t),
                    }
                }
                Ty::Either(ts)
            }
        }
    }

    /// A type like `t`: of its shape, with what is inside it changed now and
    /// then, and a record's field name now and then swapped for another or
    /// for one of its others. Where `join` has rules for two alike, two at
    /// random rarely reach them.
    /// An operand's type: a number of some unit as often as anything else,
    /// since that is where an operator's rules are.
    pub fn operand(&mut self, depth: u32) -> Ty {
        match self.rng.random_range(0..4) {
            0 => Ty::Num(UnitOf::Known(self.pick(UNITS))),
            1 => Ty::Int,
            _ => self.ty(depth),
        }
    }

    /// An expression over the names in `vars`, as `.fui` writes it and as
    /// the model's `Expr` in JSON.
    pub fn expr(&mut self, depth: u32, vars: &[String]) -> (String, Json) {
        let which = match depth == 0 {
            true => self.pick(&[0, 1, 2, 3, 4, 5, 18, 19]),
            false => self.rng.random_range(0..23),
        };
        match which {
            0 => ("1".into(), json!("int")),
            1 => {
                let u = self.pick(UNITS);
                let src = match u {
                    Unit::None => "2.0".to_string(),
                    u => fmt!("2{}", u.as_str()),
                };
                (src, json!({ "num": unit_to_json(u) }))
            }
            2 => {
                let n = self.pick(&["a", "b"]);
                (fmt!("\"{n}\""), json!({ "str": n }))
            }
            3 => ("true".into(), json!("bool")),
            4 => match vars.is_empty() {
                true => ("1".into(), json!("int")),
                false => {
                    let n = vars[self.rng.random_range(0..vars.len())].clone();
                    (n.clone(), json!({ "var": n }))
                }
            },
            5 => ("#102030".into(), json!("hex")),
            6 => {
                let n = self.rng.random_range(0..=3);
                let (srcs, asts): (Vec<String>, Vec<Json>) = (0..n).map(|_| self.expr(depth - 1, vars)).unzip();
                self.list_or_tuple(srcs, asts)
            }
            7 => {
                // A record names each field once, or it does not parse.
                let keys: Vec<&str> = self.keys().into_iter().unique().take(3).collect();
                let (srcs, asts): (Vec<String>, Vec<Json>) = keys
                    .iter()
                    .map(|k| {
                        let (src, ast) = self.expr(depth - 1, vars);
                        (fmt!("{k} = ({src})"), json!([k, ast]))
                    })
                    .unzip();
                (fmt!("{{ {} }}", srcs.join(", ")), json!({ "record": asts }))
            }
            8 => {
                let k = self.pick(FIELDS);
                let (src, ast) = self.expr(depth - 1, vars);
                (fmt!("({src}).{k}"), json!({ "field": [ast, k] }))
            }
            9 => {
                // Now and then one of two lists of different lengths, whose
                // type is one of the two.
                let (e, ea) = match self.rng.random_range(0..3) {
                    0 => {
                        let (a, aa) = self.expr(depth - 1, vars);
                        let (b, ba) = self.expr(depth - 1, vars);
                        (fmt!("(if true {{ [{a}, {b}] }} else {{ [{a}] }})"), json!({ "cond": ["bool", { "list": [aa, ba] }, { "list": [aa] }] }))
                    }
                    _ => self.expr(depth - 1, vars),
                };
                // Now and then a bare number, which could be whole and so is
                // taken as an index by any check but a complete one.
                let (i, ia) = match self.rng.random_range(0..4) {
                    0 => self.pick(&[
                        ("2.0".to_string(), json!({ "num": "none" })),
                        ("(if true { 1 } else { 2.0 })".to_string(), json!({ "cond": ["bool", "int", { "num": "none" }] })),
                    ]),
                    _ => self.expr(depth - 1, vars),
                };
                (fmt!("({e})[{i}]"), json!({ "index": [ea, ia] }))
            }
            10 => {
                let (a, aa) = self.expr(depth - 1, vars);
                let (b, ba) = self.expr(depth - 1, vars);
                (fmt!("{{ lo = {a}, hi = {b} }}"), json!({ "record": [["lo", aa], ["hi", ba]] }))
            }
            11 => {
                let n = self.pick(&["bevel", "linear", "own"]);
                let k = self.rng.random_range(0..=3);
                let (srcs, asts): (Vec<String>, Vec<Json>) = (0..k).map(|_| self.expr(depth - 1, vars)).unzip();
                (fmt!("{n}({})", srcs.join(", ")), json!({ "tag": [n, asts] }))
            }
            15 | 16 => {
                let f = self.pick(&["lerp", "clamp", "min", "max", "abs", "floor", "round", "sin", "cos", "sqrt", "fill"]);
                let n = match self.rng.random_range(0..4) {
                    0 => self.rng.random_range(0..=3),
                    _ => fixed_arity(f),
                };
                // Half the arguments numbers, where a function's rules are.
                let (mut srcs, mut asts): (Vec<String>, Vec<Json>) = (0..n)
                    .map(|_| match self.rng.random_range(0..2) {
                        0 => self.number(),
                        _ => self.expr(depth - 1, vars),
                    })
                    .unzip();
                // How long `fill` makes a list is its count's magnitude, which
                // the model has not: a count is written, of what it may be.
                if f == "fill" && n == 2 {
                    let (src, ast) = match self.rng.random_range(0..5) {
                        0 => ("0", json!("int")),
                        1 => ("1", json!("int")),
                        2 => ("2.0", json!({ "num": "none" })),
                        3 => ("1px", json!({ "num": "px" })),
                        _ => ("\"a\"", json!({ "str": "a" })),
                    };
                    srcs[1] = src.to_string();
                    asts[1] = ast;
                }
                (fmt!("{f}({})", srcs.join(", ")), json!({ "call": [f, asts] }))
            }
            12 => {
                let op = self.pick(&["-", "not"]);
                let (src, ast) = self.expr(depth - 1, vars);
                (fmt!("{op} ({src})"), json!({ "unary": [op, ast] }))
            }
            // Now and then a colour or a gradient scaled, which is refused
            // by a factor below 0, as the model has no magnitude to tell.
            13 if self.rng.random_range(0..3) == 0 => {
                let (a, aa) = match self.rng.random_range(0..3) {
                    0 => ("#102030".to_string(), json!("hex")),
                    1 => (
                        "linear(90deg, #102030, #405060)".to_string(),
                        json!({ "tag": ["linear", [{ "num": "deg" }, "hex", "hex"]] }),
                    ),
                    _ => self.expr(depth - 1, vars),
                };
                let (b, ba) = match self.rng.random_range(0..3) {
                    0 => ("(- (2.0))".to_string(), json!({ "unary": ["-", { "num": "none" }] })),
                    1 => self.number(),
                    _ => self.expr(depth - 1, vars),
                };
                match self.rng.random_range(0..2) {
                    0 => (fmt!("({a} * {b})"), json!({ "binary": ["*", aa, ba] })),
                    _ => (fmt!("({b} * {a})"), json!({ "binary": ["*", ba, aa] })),
                }
            }
            13 | 14 => {
                let op = self.pick(OPS);
                let (a, aa) = self.expr(depth - 1, vars);
                let (b, ba) = self.expr(depth - 1, vars);
                (fmt!("({a} {op} {b})"), json!({ "binary": [op, aa, ba] }))
            }
            17 => {
                let (c, ca) = self.expr(depth - 1, vars);
                let (a, aa) = self.expr(depth - 1, vars);
                let (b, ba) = self.expr(depth - 1, vars);
                (fmt!("(if {c} {{ {a} }} else {{ {b} }})"), json!({ "cond": [ca, aa, ba] }))
            }
            // A name the evaluator binds itself, or a word no binding has.
            18 => {
                let n = self.pick(&["t", "text_scale", "window", "pressed", "hovered", "enabled", "dome"]);
                (n.to_string(), json!({ "var": n }))
            }
            19 => {
                let (root, k) = match self.rng.random_range(0..2) {
                    0 => ("model", self.pick(SLOTS)),
                    _ => ("theme", self.pick(THEME)),
                };
                (fmt!("{root}.{k}"), json!({ "entry": [root, k] }))
            }
            // A slot named by a string, mostly one the file writes.
            20 => {
                let (i, ia) = match self.rng.random_range(0..3) {
                    0 => self.expr(depth - 1, vars),
                    _ => {
                        let k = self.pick(SLOTS);
                        (fmt!("\"{k}\""), json!({ "str": k }))
                    }
                };
                (fmt!("model[{i}]"), json!({ "slotAt": ia }))
            }
            // A colour function, mostly of as many arguments as it takes,
            // each a colour, a number of some unit, or any expression.
            22 => {
                let f = self.pick(&["oklch", "linear_rgb", "mix", "lighten", "darken", "saturate", "desaturate", "metal"]);
                let n = match self.rng.random_range(0..4) {
                    0 => self.rng.random_range(0..=4),
                    _ if f == "oklch" || f == "linear_rgb" || f == "mix" => 3,
                    _ if f == "metal" => 1,
                    _ => 2,
                };
                let (srcs, asts): (Vec<String>, Vec<Json>) = (0..n)
                    .map(|_| match self.rng.random_range(0..3) {
                        0 => ("#102030".to_string(), json!("hex")),
                        1 => self.number(),
                        _ => self.expr(depth - 1, vars),
                    })
                    .unzip();
                (fmt!("{f}({})", srcs.join(", ")), json!({ "call": [f, asts] }))
            }
            _ => {
                let n = self.rng.random_range(1..=2);
                let (srcs, asts): (Vec<String>, Vec<Json>) = (0..n).map(|_| self.hole(depth - 1, vars)).unzip();
                let body: String = srcs.iter().map(|h| fmt!("x{{{h}}}")).collect();
                (fmt!("\"{body}y\""), json!({ "text": asts }))
            }
        }
    }

    /// An expression as one is written where a want is: a word, a form, a
    /// gradient, a finish's record, a list of measures, an `if` of them, or
    /// any expression. Each is right or wrong in one of the ways the check
    /// pass tells apart.
    pub fn written(&mut self, depth: u32, vars: &[String]) -> (String, Json) {
        let which = match depth == 0 {
            true => self.pick(&[0, 1, 6]),
            false => self.rng.random_range(0..10),
        };
        match which {
            // A word, or a name the scope has, which is how a finish or a
            // profile held in a binding is written.
            0 => {
                let n = match vars.is_empty() || self.rng.random_range(0..2) == 0 {
                    true => self.pick(&["flat", "dome", "none", "horizontal", "own", "auto", "a"]).to_string(),
                    false => self.pick(vars),
                };
                (n.clone(), json!({ "var": n }))
            }
            1 => self.measure(),
            2 | 3 => {
                let tag = self.pick(&["bevel", "groove", "dome", "cylinder", "edge", "spring", "linear", "vertical", "horizontal", "a"]);
                let n = self.pick(&[0, 1, 1, 2, 3, 4]);
                // An edge's arguments are mostly sides, so that how many there
                // are is what is wrong with it.
                let (srcs, asts): (Vec<String>, Vec<Json>) = (0..n)
                    .map(|_| match tag == "edge" && self.rng.random_range(0..4) != 0 {
                        true => self.side(),
                        false => self.argument(depth - 1, vars),
                    })
                    .unzip();
                (fmt!("{tag}({})", srcs.join(", ")), json!({ "tag": [tag, asts] }))
            }
            4 => {
                // A finish's fields or a carve's, as either is written.
                let keys = match self.rng.random_range(0..2) {
                    0 => ["albedo", "emission", "material", "a"],
                    _ => ["by", "gap", "edge", "fillet"],
                };
                let mut fields = Vec::new();
                for k in keys {
                    if self.rng.random_range(0..3) == 0 || (k == "by" && self.rng.random_range(0..4) != 0) {
                        let v = match k {
                            "by" => ("knob".to_string(), json!({ "var": "knob" })),
                            "edge" => self.side(),
                            _ => self.written(depth - 1, vars),
                        };
                        fields.push((k, v));
                    }
                }
                let srcs: Vec<String> = fields.iter().map(|(k, (src, _))| fmt!("{k} = ({src})")).collect();
                let asts: Vec<Json> = fields.iter().map(|(k, (_, ast))| json!([k, ast])).collect();
                (fmt!("{{ {} }}", srcs.join(", ")), json!({ "record": asts }))
            }
            5 => {
                let n = self.pick(&[0, 1, 2, 3, 4, 5]);
                let (srcs, asts): (Vec<String>, Vec<Json>) = (0..n).map(|_| self.argument(depth - 1, vars)).unzip();
                self.list_or_tuple(srcs, asts)
            }
            6 => ("#808080".into(), json!("hex")),
            // A width and a finish, as an outline is written, now and then of
            // one or three.
            9 => {
                let n = self.pick(&[2, 2, 1, 3]);
                let (srcs, asts): (Vec<String>, Vec<Json>) = (0..n)
                    .map(|i| match i {
                        0 => self.argument(depth - 1, vars),
                        _ => self.written(depth - 1, vars),
                    })
                    .unzip();
                self.list_or_tuple(srcs, asts)
            }
            7 => {
                let (c, ca) = match self.rng.random_range(0..2) {
                    0 => ("true".to_string(), json!("bool")),
                    _ => self.expr(depth - 1, vars),
                };
                let (a, aa) = self.written(depth - 1, vars);
                let (b, ba) = self.written(depth - 1, vars);
                (fmt!("(if {c} {{ {a} }} else {{ {b} }})"), json!({ "cond": [ca, aa, ba] }))
            }
            _ => self.expr(depth, vars),
        }
    }

    /// A number written with a unit, or none, or a whole one.
    fn measure(&mut self) -> (String, Json) {
        match self.pick(&[Some(Unit::Px), Some(Unit::Pct), Some(Unit::Deg), Some(Unit::Ms), Some(Unit::None), None]) {
            Some(Unit::None) => ("2.0".into(), json!({ "num": "none" })),
            Some(u) => (fmt!("2{}", u.as_str()), json!({ "num": unit_to_json(u) })),
            None => ("2".into(), json!("int")),
        }
    }

    /// An argument of a form: a measure, a word or a name in scope, `own`
    /// less a measure, a side of an edge, or any written expression.
    ///
    /// A name in scope is as often an argument as a word, so that a form of
    /// a prop, `cylinder(axis)`, is held where a form of a word is.
    fn argument(&mut self, depth: u32, vars: &[String]) -> (String, Json) {
        match self.rng.random_range(0..6) {
            0 | 1 => self.measure(),
            2 => {
                let n = match vars.is_empty() || self.rng.random_range(0..2) == 0 {
                    true => self.pick(&["horizontal", "vertical", "none", "own", "a"]).to_string(),
                    false => self.pick(vars),
                };
                (n.clone(), json!({ "var": n }))
            }
            3 => {
                let (b, ba) = self.measure();
                (fmt!("(own - {b})"), json!({ "binary": ["-", { "var": "own" }, ba] }))
            }
            4 => self.side(),
            _ => match depth {
                0 => self.measure(),
                _ => self.written(depth, vars),
            },
        }
    }

    /// A side of an edge as one is written, `none` or a record, now and then
    /// with a field too few or one it has not.
    fn side(&mut self) -> (String, Json) {
        if self.rng.random_range(0..4) == 0 {
            return ("none".into(), json!({ "var": "none" }));
        }
        let mut keys = vec!["cove", "round", "meet"];
        match self.rng.random_range(0..4) {
            0 => keys.push(self.pick(&["angle", "plateau_radius", "a"])),
            1 => {
                keys.remove(self.rng.random_range(0..3));
            }
            _ => {}
        }
        let fields: Vec<(&str, (String, Json))> = keys.into_iter().map(|k| (k, self.measure())).collect();
        let srcs: Vec<String> = fields.iter().map(|(k, (src, _))| fmt!("{k} = {src}")).collect();
        let asts: Vec<Json> = fields.iter().map(|(k, (_, ast))| json!([k, ast])).collect();
        (fmt!("{{ {} }}", srcs.join(", ")), json!({ "record": asts }))
    }

    /// An expression to put in a string's hole: one with no string in it,
    /// whose quotes would end the string around it.
    fn hole(&mut self, depth: u32, vars: &[String]) -> (String, Json) {
        for _ in 0..8 {
            let (src, ast) = self.expr(depth, vars);
            if !src.contains('"') {
                return (src, ast);
            }
        }
        ("1".into(), json!("int"))
    }

    /// A number written: whole, or of some unit, or in `sp`, which the
    /// model is given as the product the parser makes it.
    pub fn number(&mut self) -> (String, Json) {
        match self.rng.random_range(0..UNITS.len() + 2) {
            0 => ("1".into(), json!("int")),
            i if i == UNITS.len() + 1 => ("2sp".into(), json!({ "binary": ["*", { "num": "px" }, { "var": "text_scale" }] })),
            i => {
                let u = UNITS[i - 1];
                let src = match u {
                    Unit::None => "2.0".to_string(),
                    u => fmt!("2{}", u.as_str()),
                };
                (src, json!({ "num": unit_to_json(u) }))
            }
        }
    }

    /// Parts written as a tuple, `(a, b)`, where there are two or more, as
    /// often as not, and otherwise as a list, `[a, b]`: one in parentheses
    /// is no tuple but the one.
    fn list_or_tuple(&mut self, srcs: Vec<String>, asts: Vec<Json>) -> (String, Json) {
        match srcs.len() >= 2 && self.rng.random_range(0..3) != 0 {
            true => (fmt!("({})", srcs.join(", ")), json!({ "tuple": asts })),
            false => (fmt!("[{}]", srcs.join(", ")), json!({ "list": asts })),
        }
    }

    /// A join of two expressions a run makes one side of: an `if`, a list
    /// of both, an element of one and a field of one of two records. Each
    /// side is a whole or a bare number, or a list or a record of them, as
    /// often as any expression: where a run makes one side's whole number
    /// and the join's type says a bare one.
    pub fn joined(&mut self, depth: u32, vars: &[String]) -> (String, Json) {
        let side = |g: &mut Self| match g.rng.random_range(0..6) {
            0 => ("1".to_string(), json!("int")),
            1 => ("2.0".to_string(), json!({ "num": "none" })),
            2 => match g.rng.random_range(0..2) {
                0 => ("[1, 2.0]".to_string(), json!({ "list": ["int", { "num": "none" }] })),
                _ => ("(1, 2.0)".to_string(), json!({ "tuple": ["int", { "num": "none" }] })),
            },
            3 => ("{ a = 1 }".to_string(), json!({ "record": [["a", "int"]] })),
            _ => g.expr(depth, vars),
        };
        let ((a, aa), (b, ba)) = (side(self), side(self));
        let c = self.pick(&["true", "false"]);
        match self.rng.random_range(0..4) {
            3 => (fmt!("[{a}, {b}]"), json!({ "list": [aa, ba] })),
            0 => (fmt!("(if {c} {{ {a} }} else {{ {b} }})"), json!({ "cond": ["bool", aa, ba] })),
            1 => {
                let i = self.pick(&["0", "1"]);
                (fmt!("([{a}, {b}])[{i}]"), json!({ "index": [{ "list": [aa, ba] }, "int"] }))
            }
            _ => (
                fmt!("(if {c} {{ {{ k = ({a}), j = 1 }} }} else {{ {{ k = ({b}) }} }}).k"),
                json!({ "field": [{ "cond": ["bool", { "record": [["k", aa], ["j", "int"]] }, { "record": [["k", ba]] }] }, "k"] }),
            ),
        }
    }

    /// A call of `fixed` or `signed`, whose text is a number's
    /// digits, which the model has not: its text is any, so a test compares
    /// it only as a string.
    pub fn text_call(&mut self, depth: u32, vars: &[String]) -> (String, Json) {
        let f = self.pick(&["fixed", "signed"]);
        let n = self.rng.random_range(0..=3);
        let (srcs, asts): (Vec<String>, Vec<Json>) = (0..n).map(|_| self.expr(depth, vars)).unzip();
        (fmt!("{f}({})", srcs.join(", ")), json!({ "call": [f, asts] }))
    }

    pub fn near(&mut self, t: &Ty, depth: u32) -> Ty {
        match t {
            Ty::List(e) => Ty::List(Box::new(self.near(e, depth.saturating_sub(1)))),
            Ty::Tuple(ts) => {
                let mut ts: Vec<Ty> = ts.iter().map(|t| self.near(t, depth.saturating_sub(1))).collect();
                // Now and then one place a number of another unit, which
                // compared with the first is a mismatch there.
                if self.rng.random_range(0..3) == 0 {
                    let i = self.rng.random_range(0..ts.len());
                    ts[i] = Ty::Num(UnitOf::Known(self.pick(UNITS)));
                }
                match self.rng.random_range(0..4) {
                    0 => ts.push(self.ty(depth.saturating_sub(1))),
                    1 if ts.len() > 1 => {
                        ts.pop();
                    }
                    _ => {}
                }
                match self.rng.random_range(0..4) {
                    0 => Ty::List(Box::new(ts[0].clone())),
                    _ => Ty::Tuple(ts),
                }
            }
            Ty::Record(fs) => {
                let mut fs: Vec<(String, Ty)> =
                    fs.iter().map(|(k, t)| (k.clone(), self.near(t, depth.saturating_sub(1)))).collect();
                if !fs.is_empty() && self.rng.random_range(0..2) == 0 {
                    let i = self.rng.random_range(0..fs.len());
                    let j = self.rng.random_range(0..fs.len());
                    fs[i].0 = if self.rng.random_range(0..2) == 0 { fs[j].0.clone() } else { self.pick(KEYS).to_string() };
                }
                for i in 0..fs.len() {
                    let j = self.rng.random_range(i..fs.len());
                    fs.swap(i, j);
                }
                Ty::Record(fs)
            }
            t if self.rng.random_range(0..2) == 0 => t.clone(),
            _ => self.ty(depth),
        }
    }

    /// A value.
    pub fn value(&mut self, depth: u32) -> Value {
        let leaf = depth == 0;
        match self.rng.random_range(0..if leaf { 11 } else { 14 }) {
            0 => Value::Num(1.0, self.pick(UNITS)),
            10 => Value::Int(1),
            1 => Value::Str(self.name().into()),
            2 => Value::Bool(true),
            3 => Value::Colour(GREY, None),
            4 => self.finish(),
            5 => Value::Material(MaterialId(0)),
            6 => Value::Record(vec![("lo".to_string(), Value::Num(0.0, Unit::None)), ("hi".to_string(), Value::Num(1.0, Unit::None))].into()),
            7 => Value::Name(self.name().into()),
            8 => Value::Tuple([Value::Name(self.name().into()), Value::Int(0)].into()),
            9 => Value::Nil,
            11 => {
                let n = self.rng.random_range(0..=4);
                let xs: Vec<Value> = (0..n).map(|_| self.value(depth - 1)).collect();
                match n >= 2 && self.rng.random_range(0..2) == 0 {
                    true => Value::Tuple(xs.into()),
                    false => Value::List(xs.into()),
                }
            }
            12 => Value::Record(
                self.keys().into_iter().map(|k| (k.to_string(), self.value(depth - 1))).collect::<Vec<_>>().into(),
            ),
            _ => {
                let n = self.rng.random_range(0..=2);
                Value::Call(self.name().into(), (0..n).map(|_| self.value(depth - 1)).collect::<Vec<_>>().into())
            }
        }
    }

    /// A finish, its albedo a colour or, now and then, a gradient: the two
    /// a finish's `albedo` may be.
    pub fn finish(&mut self) -> Value {
        let albedo = match self.rng.random_range(0..2) {
            0 => Brush::Solid(Color::BLACK),
            _ => Brush::Linear { angle_deg: 90.0, from: Color::BLACK, to: Color::WHITE },
        };
        Value::Finish(Finish { albedo, ..Finish::default() }, None)
    }

    /// A value written as a motion, a profile, a finish or a material is,
    /// right or wrong in one of the ways a reader tells apart, with every
    /// magnitude one the reader takes: a time above zero, a bounce below
    /// one, an angle between none and a right one.
    pub fn form(&mut self) -> Value {
        let n = |s: &str| Value::Name(s.into());
        let call = |s: &str, args: Vec<Value>| Value::Call(s.into(), args.into());
        let num = |u: Unit| Value::Num(0.5, u);
        // Each magnitude one a reader takes where the kind is right: a whole
        // number of 0, since one of 1 is a bounce past its bound.
        let any = [num(Unit::Px), num(Unit::Pct), num(Unit::Deg), num(Unit::Ms), num(Unit::None), Value::Int(0), n("none")];
        let arg = |g: &mut Gen| g.pick(&any);
        match self.rng.random_range(0..21) {
            // Measures as a pair, edges or corners are written, of as many
            // as one of them takes or not, as a tuple or as a list, which no
            // reader of them takes.
            20 => {
                let k = self.pick(&[1, 2, 2, 3, 4, 4, 5]);
                let xs: Vec<Value> = (0..k).map(|_| self.pick(&[num(Unit::Px), num(Unit::Px), num(Unit::Pct), num(Unit::None)])).collect();
                match self.rng.random_range(0..3) {
                    0 => Value::List(xs.into()),
                    _ => Value::Tuple(xs.into()),
                }
            }
            0 => n(self.pick(&["none", "flat", "dome", "horizontal", "a"])),
            1 => {
                let k = self.rng.random_range(0..=3);
                let args = (0..k).map(|_| arg(self)).collect();
                call(self.pick(&["spring", "bevel", "groove", "dome", "cylinder", "edge", "linear"]), args)
            }
            2 => {
                let mut args = vec![num(self.pick(&[Unit::Ms, Unit::Px]))];
                if self.rng.random_range(0..2) == 0 {
                    args.push(self.pick(&[num(Unit::None), num(Unit::Pct), Value::Int(0)]));
                }
                call("spring", args)
            }
            3 => {
                let mut args = vec![n(self.pick(&["horizontal", "vertical", "a"]))];
                if self.rng.random_range(0..2) == 0 {
                    args.push(self.pick(&[num(Unit::Deg), num(Unit::Px)]));
                }
                call("cylinder", args)
            }
            // The most ways to be wrong, so the most often.
            4 | 12 | 13 => {
                let k = self.pick(&[1, 4, 2]);
                let sides = (0..k).map(|_| self.edge_side()).collect();
                call("edge", sides)
            }
            5 => call(self.pick(&["bevel", "groove", "dome"]), vec![self.pick(&[num(Unit::Px), num(Unit::Pct), num(Unit::Deg)])]),
            6 | 7 => {
                let mut fs = Vec::new();
                for k in ["albedo", "emission", "material", "a"] {
                    if self.rng.random_range(0..3) != 0 {
                        continue;
                    }
                    let v = match k {
                        "albedo" => match self.rng.random_range(0..4) {
                            0 => Value::Colour(GREY, None),
                            1 => call("linear", vec![num(Unit::Deg), Value::Colour(GREY, None), Value::Colour(GREY, None)]),
                            2 => call("linear", vec![num(Unit::Px), Value::Colour(GREY, None), Value::Colour(GREY, None)]),
                            _ => num(Unit::None),
                        },
                        "emission" => self.pick(&[Value::Colour(GREY, None), num(Unit::None)]),
                        "material" => self.pick(&[Value::Material(MaterialId(0)), n("a"), Value::Str("a".into())]),
                        _ => Value::Colour(GREY, None),
                    };
                    fs.push((k.to_string(), v));
                }
                Value::Record(fs.into())
            }
            8 => self.finish(),
            14 => {
                let k = self.pick(&[1, 1, 0, 2]);
                let args = (0..k).map(|_| self.extent()).collect();
                call(self.pick(&["vertical", "horizontal", "a"]), args)
            }
            15 => {
                let width = self.pick(&[num(Unit::Px), num(Unit::Pct), Value::Int(1), Value::Colour(GREY, None)]);
                let finish = match self.rng.random_range(0..4) {
                    0 => self.finish(),
                    1 => Value::Record(vec![("albedo".to_string(), Value::Colour(GREY, None))].into()),
                    2 => Value::Colour(GREY, None),
                    _ => num(Unit::Px),
                };
                let mut xs = vec![width, finish];
                match self.rng.random_range(0..6) {
                    0 => xs.reverse(),
                    1 => {
                        xs.pop();
                    }
                    2 => xs.push(num(Unit::Px)),
                    // A list of them, which is no tuple.
                    3 => return Value::List(xs.into()),
                    _ => {}
                }
                Value::Tuple(xs.into())
            }
            16 | 17 => self.carve(),
            18 => match self.pick(&[0, 1, 2, 8, 9]) {
                // As many good carves as there may be, and one more, so that
                // how many is what is wrong with it.
                k @ (8 | 9) => {
                    let one = Value::Record(vec![("by".to_string(), Value::Name("knob".into()))].into());
                    match self.rng.random_range(0..4) {
                        0 => Value::Tuple(vec![one; k].into()),
                        _ => Value::List(vec![one; k].into()),
                    }
                }
                k => Value::List((0..k).map(|_| self.carve()).collect::<Vec<_>>().into()),
            },
            19 => self.extent(),
            9 => Value::Material(MaterialId(0)),
            10 => Value::Str("a".into()),
            _ => Value::Colour(GREY, None),
        }
    }

    /// A travel's distance as it evaluates, or what is not one.
    fn extent(&mut self) -> Value {
        let own = |u: Unit| Value::Call("own".into(), vec![Value::Num(0.5, u)].into());
        self.pick(&[Value::Num(0.5, Unit::Px), Value::Name("own".into()), own(Unit::Px), own(Unit::Pct), Value::Num(0.5, Unit::Pct)])
    }

    /// A carve as it evaluates: a record of a carve's fields, now and then
    /// without its `by`, with one it has not, or one of the wrong kind.
    fn carve(&mut self) -> Value {
        let mut fs: Vec<(String, Value)> = Vec::new();
        if self.rng.random_range(0..5) != 0 {
            let by = self.pick(&[Value::Name("knob".into()), Value::Str("knob".into()), Value::Tuple([Value::Name("dot".into()), Value::Int(1)].into()), Value::Tuple([Value::Str("dot".into()), Value::Num(1.0, Unit::None)].into()), Value::Num(0.5, Unit::Px)]);
            fs.push(("by".into(), by));
        }
        for k in ["gap", "fillet", "edge", "a"] {
            if self.rng.random_range(0..3) != 0 {
                continue;
            }
            let v = match k {
                "edge" => self.edge_side(),
                "a" => Value::Num(0.5, Unit::Px),
                _ => self.pick(&[Value::Num(0.5, Unit::Px), Value::Num(0.5, Unit::Pct)]),
            };
            fs.push((k.to_string(), v));
        }
        Value::Record(fs.into())
    }

    /// One side of an `edge` profile, or what is not one.
    fn edge_side(&mut self) -> Value {
        let m = |u: Unit| Value::Num(0.5, u);
        match self.rng.random_range(0..4) {
            0 => Value::Name("none".into()),
            1 => Value::Num(0.5, Unit::Px),
            _ => {
                let mut fs = vec![
                    ("cove".to_string(), m(self.pick(&[Unit::Px, Unit::Pct]))),
                    ("round".to_string(), m(Unit::Pct)),
                    ("meet".to_string(), m(Unit::Px)),
                ];
                match self.rng.random_range(0..6) {
                    0 => fs.push(("angle".into(), m(self.pick(&[Unit::Deg, Unit::Px])))),
                    1 => fs.push(("plateau_radius".into(), m(self.pick(&[Unit::Px, Unit::Pct])))),
                    2 => {
                        fs.remove(self.rng.random_range(0..3));
                    }
                    3 => fs.push(("a".into(), m(Unit::Px))),
                    4 => fs[0].1 = m(Unit::Deg),
                    _ => {}
                }
                Value::Record(fs.into())
            }
        }
    }

    /// A value of `t` where one is easy to make, else any: so that a type and
    /// a value asked about together often conform.
    pub fn value_of(&mut self, t: &Ty, depth: u32) -> Value {
        if self.rng.random_range(0..4) == 0 {
            return self.value(depth);
        }
        match t {
            Ty::Num(UnitOf::Known(u)) => Value::Num(1.0, *u),
            Ty::Int => Value::Int(1),
            Ty::Finish => self.finish(),
            Ty::Lit(text) => Value::Str(text.clone().into()),
            Ty::Ident(n) => Value::Name(n.as_str().into()),
            // A gradient as one is written, now and then, so that scaling
            // one is asked about.
            Ty::Tagged(n, _) if n == "linear" && self.rng.random_range(0..2) == 0 => Value::Call(
                n.as_str().into(),
                Arc::from([Value::Num(1.0, Unit::Deg), Value::Colour(GREY, None), Value::Colour(GREY, None)]),
            ),
            Ty::Tagged(n, args) => {
                let args: Vec<Value> = args.iter().map(|t| self.value_of(t, depth.saturating_sub(1))).collect();
                Value::Call(n.as_str().into(), args.into())
            }
            Ty::List(t) => {
                let n = self.rng.random_range(0..=4);
                Value::List((0..n).map(|_| self.value_of(t, depth.saturating_sub(1))).collect::<Vec<_>>().into())
            }
            Ty::Tuple(ts) => Value::Tuple(ts.iter().map(|t| self.value_of(t, depth.saturating_sub(1))).collect::<Vec<_>>().into()),
            Ty::Record(fs) => Value::Record(
                fs.iter().map(|(k, t)| (k.clone(), self.value_of(t, depth.saturating_sub(1)))).collect::<Vec<_>>().into(),
            ),
            Ty::Either(ts) => {
                let t = ts[self.rng.random_range(0..ts.len())].clone();
                self.value_of(&t, depth)
            }
            _ => self.value(depth),
        }
    }
}
