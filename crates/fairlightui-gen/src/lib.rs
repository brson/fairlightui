//! Generated `.fui` documents, for benchmarking and for testing the language.
//!
//! A document is grown from a seed by walking the schema: an element is one
//! of `schema::ELEMENTS`, its properties are some of the ones it reads, and
//! each value is made for the property's [`Want`]. The vocabulary a value
//! draws on -- the theme's roles, the materials, the icons -- is read from
//! the prelude and the icon table, so what is generated follows the language
//! as it changes rather than a copy of it.
//!
//! Every document is meant to load completely and draw with nothing said.
//! `tests/complete.rs` holds it to that, so a seed that does not is a bug,
//! in the generator or in the language.

use std::fmt::Write as _;
use std::sync::OnceLock;

use fairlightui_lang::schema::{self, Prop, PropSpec, Want};
use rmx::rand::{RngExt as _, SeedableRng as _};
use rmx::rand_pcg::Pcg64;

/// How large a document to generate.
#[derive(Clone, Debug)]
pub struct Config {
    /// About how many elements, written out: a `for` repeats its body and
    /// counts it once.
    pub nodes: usize,
    /// How deep the containers nest, at most.
    pub depth: usize,
    /// How often a document has one value made wrong on purpose: for
    /// another property's want, an argument of another kind, a slot of
    /// another kind passed.
    ///
    /// The mistake is of one of the kinds the document has a place for, each
    /// as likely, so a kind with few places is tried as often as one with
    /// many, and at one of that kind's places, each as likely. The document
    /// is the one the seed grows with no mistake up to there. So how many documents are refused does not
    /// grow with how many places there are, and one that is refused is
    /// refused for one thing.
    ///
    /// At 0 every document is meant to load completely. Above it, a
    /// document may be refused, and what is not refused is meant to draw
    /// with nothing said all the same, which is what holds the checker to
    /// its promise.
    pub wild: f64,
    /// Whether a mistake may be one only a frame finds, as well: a carve
    /// naming no node or with a negative gap, or an id two controls have.
    ///
    /// A complete load takes such a document and its frame says what is
    /// wrong, so only a property of a lenient load can ask for these.
    pub frame: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config { nodes: 40, depth: 5, wild: 0.0, frame: false }
    }
}

/// The document grown from `seed`.
pub fn generate(seed: u64, config: &Config) -> String {
    // Whether to make a mistake, and where, is drawn apart from the
    // document, which is grown once to count the places one may go.
    let mut dice = Pcg64::seed_from_u64(!seed);
    if config.wild > 0.0 && dice.random_bool(config.wild) {
        let (clean, places) = grow(seed, config, None);
        let mut kinds: Vec<&str> = Vec::new();
        for k in &places {
            if !kinds.contains(k) {
                kinds.push(k);
            }
        }
        if kinds.is_empty() {
            return clean;
        }
        let kind = kinds[dice.random_range(0..kinds.len())];
        let at: Vec<usize> = (0..places.len()).filter(|&i| places[i] == kind).collect();
        return grow(seed, config, Some(at[dice.random_range(0..at.len())])).0;
    }
    grow(seed, config, None).0
}

/// The document grown from `seed`, with a mistake at the `wrong`th place one
/// may go, and the kind of mistake each place was for.
fn grow(seed: u64, config: &Config, wrong: Option<usize>) -> (String, Vec<&'static str>) {
    let mut g = Gen {
        rng: Pcg64::seed_from_u64(seed),
        vocab: vocab(),
        left: config.nodes.max(1),
        lets: Vec::new(),
        model: Vec::new(),
        loops: Vec::new(),
        records: Vec::new(),
        sure: Vec::new(),
        unsure: 0,
        props: Vec::new(),
        comps: Vec::new(),
        fresh: 0,
        places: Vec::new(),
        wrong,
        frame: config.frame,
        mats: Vec::new(),
        pal: Vec::new(),
        owed: None,
        written: Vec::new(),
    };
    // Materials of the file's own, which what follows may name.
    let mut blocks = String::new();
    if g.chance(0.3) {
        g.materials(&mut blocks);
    }
    let mut defs = String::new();
    // A component is worth writing only where there is room to use it.
    let comps = if config.nodes >= 20 { g.rng.random_range(1..=4) } else { 0 };
    for _ in 0..comps {
        g.component(config.depth.max(1), &mut defs);
    }
    // The file's own finishes and the theme, which the components above
    // do not see.
    if g.chance(0.3) {
        g.palette("", &mut blocks);
    }
    if g.chance(0.2) {
        g.theme(&mut blocks);
    }
    let mut body = String::new();
    g.root("column", 1, config.depth.max(1), false, Root::Fill, &mut body);
    // A rig of some fields, which may read the model's slots, for both
    // schemes, and for one written over it.
    if g.chance(0.3) {
        g.lighting("", &mut blocks);
    }
    if g.chance(0.15) {
        let scheme = g.scheme();
        g.lighting(scheme, &mut blocks);
    }

    let mut out = String::new();
    writeln!(out, "// Generated by fairlightui-gen, seed {seed}.").unwrap();
    out.push_str(&defs);
    if !g.model.is_empty() {
        let (model, written) = (g.model.clone(), std::mem::take(&mut g.written));
        let flows = g.flows(&model, &written);
        writeln!(out, "model {{").unwrap();
        for ((name, slot), flow) in model.iter().zip(&flows) {
            writeln!(out, "  {}{name}: {} = {}", flow.written(), slot.written(), slot.initial()).unwrap();
        }
        writeln!(out, "}}").unwrap();
    }
    for (name, value) in &g.lets {
        writeln!(out, "let {name} = {value}").unwrap();
    }
    out.push_str(&blocks);
    let (w, h) = (g.rng.random_range(4..=16) * 50, g.rng.random_range(3..=12) * 50);
    writeln!(out, "scene {{\n  size = ({w}px, {h}px)\n  finish = theme.bg_backdrop").unwrap();
    out.push_str(&body);
    out.push_str("}\n");
    (out, g.places)
}

/// The names a value may use, from the prelude and the icon table.
struct Vocab {
    /// The theme's roles, each of which is a finish.
    roles: Vec<String>,
    materials: Vec<String>,
    icons: Vec<&'static str>,
}

fn vocab() -> &'static Vocab {
    static VOCAB: OnceLock<Vocab> = OnceLock::new();
    VOCAB.get_or_init(|| {
        let text = fairlightui_lang::files::read_prelude().unwrap_or_else(|e| {
            panic!("reading {}: {e}", fairlightui_lang::files::prelude_path().display())
        });
        let pre = fairlightui_lang::parse::parse(&text).unwrap_or_else(|d| panic!("{}", d.render("prelude.fui", &text)));
        let dark = pre.shared.resolved(&pre.schemes[fairlightui_lang::Scheme::Dark.index()]);
        Vocab {
            roles: dark.theme.iter().map(|p| p.name.clone()).collect(),
            materials: pre.materials.iter().map(|(n, ..)| n.clone()).collect(),
            icons: fairlightui_icons::all().iter().map(|i| i.name).collect(),
        }
    })
}

/// The properties generated, of those an element reads.
///
/// The rest are left out until the generator knows how to write them
/// validly: a control's `id`, `bind` and `travel` need one another, and are
/// written together by `Gen::control` and `Gen::field`. A `role` and a
/// `label` are written on anything, since they only say what it is.
const GENERATED: &[Prop] = &[
    Prop::W,
    Prop::H,
    Prop::Size,
    Prop::MinW,
    Prop::MinH,
    Prop::MaxW,
    Prop::MaxH,
    Prop::Basis,
    Prop::AlignSelf,
    Prop::Aspect,
    Prop::Square,
    Prop::Visible,
    Prop::At,
    Prop::Pin,
    Prop::PinX,
    Prop::PlaceX,
    Prop::PlaceY,
    Prop::Cursor,
    Prop::Seed,
    Prop::Scroll,
    Prop::Role,
    Prop::Label,
    Prop::Placeholder,
    Prop::Live,
    Prop::Gap,
    Prop::Align,
    Prop::Justify,
    Prop::Grow,
    Prop::Shrink,
    Prop::Padding,
    Prop::Margin,
    Prop::Wrap,
    Prop::Clip,
    Prop::Finish,
    Prop::Radius,
    Prop::Border,
    Prop::Elevation,
    Prop::Profile,
    Prop::Dim,
    Prop::Transition,
    Prop::Animates,
    Prop::Appear,
    Prop::Direction,
    Prop::Content,
    Prop::Weight,
    Prop::Tracking,
    Prop::Valign,
    Prop::Face,
    Prop::Lines,
    Prop::Overflow,
    Prop::D,
    Prop::Fill,
    Prop::Stroke,
    Prop::Cap,
    Prop::Name,
    Prop::Carve,
];

const WORDS: &[&str] = &[
    "gain", "attack", "release", "MIX", "drive", "TONE", "level", "Q", "bypass", "low cut", "width", "sync", "rate",
];

/// Path data in the unit square, which a `path` stretches over its box.
const CURVES: &[&str] = &[
    "M 0,1 L 1,0",
    "M 0,0.5 L 1,0.5",
    "M 0,1 C 0.3,1 0.35,0.1 0.6,0.1 L 1,0.1",
    "M 0,0 L 0.5,1 L 1,0",
    "M 0.2,0.2 L 0.8,0.2 L 0.8,0.8 L 0.2,0.8 Z",
    "M 0,0.5 Q 0.25,0 0.5,0.5 Q 0.75,1 1,0.5",
];

const MOTIONS: &[&str] = &["none", "spring(120ms)", "spring(300ms, 0.2)", "spring(200ms)"];

/// What a `let` binds, so one is only used where its value is wanted.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// A small length: a gap, a padding, a margin.
    Space,
    Finish,
    Word,
    /// True or false, which only a component's prop is.
    Flag,
    /// A material, which only a component's prop is, typed a material by
    /// what is written or by its default.
    Look,
    /// A profile's name, which only a component's prop is.
    Form,
}

/// The profiles a profile's prop takes: those that are a bare name.
const FORMS: &[&str] = &["flat", "dome"];

/// What a container is besides one: the document's root, or a component's
/// that puts its caller's body last.
#[derive(Clone, Copy, PartialEq)]
enum Root {
    Inner,
    /// Takes whatever its children leave of the budget rather than a few.
    Fill,
    Children,
}

/// A component written above the scene, and what an instance of it may be
/// passed.
struct Comp {
    name: String,
    props: Vec<(String, Kind)>,
    slots: Vec<(String, Slot, Flow)>,
    /// Whether it puts its caller's body somewhere, with `children`.
    children: bool,
}

struct Gen {
    rng: Pcg64,
    vocab: &'static Vocab,
    /// Elements still to write.
    left: usize,
    /// The document's `let`s, by name, in order.
    lets: Vec<(String, String)>,
    /// The model's slots, by name, in order.
    model: Vec<(String, Slot)>,
    /// The `for` bindings in scope, innermost last.
    loops: Vec<String>,
    /// The records a `for` over a list binds, innermost last.
    records: Vec<String>,
    /// The controls' ids in scope that a frame is sure to have, which a
    /// carve may name: none in a `for`, an `if` or an instance's body.
    sure: Vec<String>,
    /// How many `if`s and instance bodies are around what is written.
    unsure: usize,
    /// The props in scope, inside a component.
    props: Vec<(String, Kind)>,
    /// The components written so far, which what follows may use.
    comps: Vec<Comp>,
    fresh: usize,
    /// The places a value might have been made wrong so far, by the kind of
    /// mistake each is for.
    places: Vec<&'static str>,
    /// The place to make one wrong at; see [`Config::wild`].
    wrong: Option<usize>,
    /// The materials the file defines, which a finish may name.
    mats: Vec<String>,
    /// The palette's entries in scope, the file's or the component's own.
    pal: Vec<String>,
    /// An entry made wrong, which the next finish in its scope reads, so
    /// that a check letting it through is found out by a frame.
    owed: Option<String>,
    /// The model's slots in scope that something here writes: a control
    /// bound to one, or an instance passed one for a slot it writes.
    written: Vec<String>,
    /// See [`Config::frame`].
    frame: bool,
}

impl Gen {
    fn chance(&mut self, p: f64) -> bool {
        self.rng.random_bool(p)
    }

    /// Something here writes the slot `s`.
    fn wrote(&mut self, s: &str) {
        if !self.written.iter().any(|w| w == s) {
            self.written.push(s.to_string());
        }
    }

    /// Which way each of `model`'s slots flows: one nothing here writes may
    /// be an `in`, its caller's to write, and one something does may be an
    /// `out`, which its controller is not told of. Made wrong, a slot
    /// something here writes is an `in`.
    fn flows(&mut self, model: &[(String, Slot)], written: &[String]) -> Vec<Flow> {
        let mut flows = Vec::new();
        for (n, _) in model {
            let flow = match written.contains(n) {
                false if self.chance(0.4) => Flow::In,
                false => Flow::Both,
                true if self.wild("in written") => Flow::In,
                true if self.chance(0.3) => Flow::Out,
                true => Flow::Both,
            };
            flows.push(flow);
        }
        flows
    }

    /// Whether to make this value wrong, with a mistake of `kind`.
    ///
    /// Draws nothing from the document's dice, so a document with a mistake
    /// is the same as the one without up to it.
    fn wild(&mut self, kind: &'static str) -> bool {
        self.places.push(kind);
        self.wrong == Some(self.places.len() - 1)
    }

    /// Whether to make this value wrong with a mistake of `kind` that only a
    /// frame finds, where [`Config::frame`] allows one.
    fn wild_frame(&mut self, kind: &'static str) -> bool {
        self.frame && self.wild(kind)
    }

    /// `n`, for a position that wants a whole number, or made wrong, a
    /// `number`: a level a knob drags, or a literal with a half.
    ///
    /// A `number` there could be whole, so a load that is not complete
    /// takes it and the frame finds it is not; a complete load refuses it.
    fn whole(&mut self, n: String) -> String {
        match self.wild("whole") {
            false => n,
            true => match self.chance(0.5) {
                true => format!("model.{}", self.slot(Slot::Level)),
                false => format!("{}.5", self.rng.random_range(0..=2)),
            },
        }
    }

    /// A `for`'s key over the count `i`, one for each repetition, or made
    /// wrong, one that is no key: a list, a tuple or a finish.
    fn key(&mut self, i: &str) -> String {
        match self.wild("key") {
            false => match self.rng.random_range(0..3) {
                0 => i.to_string(),
                1 => format!("{i} * 2"),
                _ => format!("\"k{{{i}}}\""),
            },
            true => match self.rng.random_range(0..3) {
                0 => format!("[{i}]"),
                1 => format!("(k, {i})"),
                _ => self.finish(),
            },
        }
    }

    /// Edges as a record of the four, in any order, or made wrong, one
    /// without an edge or with an edge that is no length.
    fn edges(&mut self) -> String {
        let mut sides: Vec<String> = Vec::new();
        for side in ["left", "top", "right", "bottom"] {
            sides.push(format!("{side} = {}", self.space()));
        }
        if self.wild("edges") {
            let k = self.rng.random_range(0..4);
            match self.chance(0.5) {
                true => drop(sides.remove(k)),
                false => sides[k] = format!("{} = 2", ["left", "top", "right", "bottom"][k]),
            }
        }
        for k in (1..sides.len()).rev() {
            sides.swap(k, self.rng.random_range(0..=k));
        }
        format!("{{ {} }}", sides.join(", "))
    }

    /// A carve by a control a frame is sure to have, or made wrong, one that
    /// names nothing or has no `by`.
    fn carve(&mut self) -> String {
        if self.wild("carve") {
            return self.pick(&["{ by = 3px }", "{ gap = 2px }", "{ by = (c, 0.5) }"]).to_string();
        }
        if self.wild_frame("carve by nothing") {
            return "{ by = nothing }".to_string();
        }
        let by = self.sure[self.rng.random_range(0..self.sure.len())].clone();
        if self.wild_frame("negative gap") {
            return format!("{{ by = {by}, gap = -{} }}", px(self.rng.random_range(1..=4)));
        }
        match self.rng.random_range(0..3) {
            0 => format!("{{ by = {by} }}"),
            1 => format!("{{ by = {by}, gap = {} }}", px(self.rng.random_range(0..=4))),
            _ => format!("[{{ by = {by}, fillet = {} }}]", px(self.rng.random_range(0..=4))),
        }
    }

    /// A list of records with an `id` and a `name` each, both different in
    /// each, and the name of a level slot a control in a `for` over it may
    /// bind, `model[r.slot]`, bound by a `let`: an old one or a new one.
    ///
    /// Made wrong, one row names a flag's slot, so that a control bound by
    /// it is bound to a slot that may hold a flag.
    fn rows(&mut self) -> String {
        let old: Vec<String> = self.lets.iter().filter(|(n, _)| n.starts_with("rows")).map(|(n, _)| n.clone()).collect();
        if !old.is_empty() && self.chance(0.6) {
            return self.pick(&old).clone();
        }
        let name = format!("rows{}", old.len());
        let n = self.rng.random_range(1..=4);
        let start = self.rng.random_range(0..WORDS.len());
        let wrong = self.wild("row slot").then(|| self.rng.random_range(0..n));
        let mut rows = Vec::new();
        for k in 0..n {
            let slot = match wrong == Some(k) {
                true => self.slot(Slot::Flag),
                false => self.slot(Slot::Level),
            };
            // A control in a `for` over the rows may bind it by this name.
            self.wrote(&slot);
            rows.push(format!("{{ id = {k}, name = \"{}\", slot = \"{slot}\" }}", WORDS[(start + k) % WORDS.len()]));
        }
        self.lets.push((name.clone(), format!("[{}]", rows.join(", "))));
        name
    }

    fn pick<'a, T>(&mut self, xs: &'a [T]) -> &'a T {
        &xs[self.rng.random_range(0..xs.len())]
    }

    /// A row, a column or a stack and what is in it.
    ///
    /// `in_line` is whether its parent is a row or a column, where a stack
    /// with children must have a length on both axes: one that has none is a
    /// box of no size with its contents hanging off its corner, which the
    /// check pass says.
    fn container(&mut self, name: &str, indent: usize, depth: usize, in_line: bool, out: &mut String) {
        self.root(name, indent, depth, in_line, Root::Inner, out)
    }

    /// A container, which as a root may take the rest of the budget or end
    /// with its caller's body.
    fn root(&mut self, name: &str, indent: usize, depth: usize, in_line: bool, root: Root, out: &mut String) {
        self.left = self.left.saturating_sub(1);
        let pad = "  ".repeat(indent);
        writeln!(out, "{pad}{name} {{").unwrap();
        let sized = name == "stack" && in_line;
        if sized {
            let (w, h) = (self.rng.random_range(2..=12) * 10, self.rng.random_range(2..=8) * 10);
            writeln!(out, "{pad}  size = ({w}px, {h}px)").unwrap();
        }
        let spec = schema::element_spec(name).expect("a container is an element");
        self.props(spec, &pad, |p| !(sized && matches!(p, Prop::W | Prop::H | Prop::Size)), out);
        let line = name != "stack";
        let count = if root == Root::Fill { usize::MAX } else { self.rng.random_range(1..=4) };
        for _ in 0..count {
            if self.left == 0 {
                break;
            }
            self.item(indent + 1, depth - 1, line, out);
        }
        if root == Root::Children {
            writeln!(out, "{pad}  children").unwrap();
        }
        writeln!(out, "{pad}}}").unwrap();
    }

    /// One item of a block: an element, a `for` repeating one, or an `if`
    /// choosing between two.
    fn item(&mut self, indent: usize, depth: usize, in_line: bool, out: &mut String) {
        let pad = "  ".repeat(indent);
        let roll = self.rng.random_range(0..10);
        if roll == 0 && self.loops.len() < 2 && self.chance(0.5) {
            let var = format!("i{}", self.fresh);
            self.fresh += 1;
            let n = self.rng.random_range(1..=5).to_string();
            let n = self.whole(n);
            let key = match self.chance(0.3) {
                true => format!(" key {}", self.key(&var)),
                false => String::new(),
            };
            writeln!(out, "{pad}for {var} in 0 .. {n}{key} {{").unwrap();
            self.loops.push(var);
            self.element(indent + 1, depth, in_line, out);
            self.loops.pop();
            writeln!(out, "{pad}}}").unwrap();
        } else if roll == 0 && self.loops.len() < 2 {
            // Over a list of records, keyed by one of their fields.
            let (j, r) = (format!("j{}", self.fresh), format!("r{}", self.fresh));
            self.fresh += 1;
            let rows = self.rows();
            let key = match self.wild("list key") {
                false => self.pick(&[format!("{r}.id"), format!("{r}.name"), j.clone()]).clone(),
                true => self.pick(&[r.clone(), format!("[{r}.id]")]).clone(),
            };
            writeln!(out, "{pad}for ({j}, {r}) in {rows} key {key} {{").unwrap();
            self.loops.push(j);
            self.records.push(r);
            self.element(indent + 1, depth, in_line, out);
            self.records.pop();
            self.loops.pop();
            writeln!(out, "{pad}}}").unwrap();
        } else if roll == 1 {
            let flags: Vec<String> = self.props.iter().filter(|(_, k)| *k == Kind::Flag).map(|(n, _)| n.clone()).collect();
            let cond = match self.rng.random_range(0..5) {
                0 | 1 => self.ordering(true),
                _ if flags.is_empty() || self.chance(0.5) => format!("model.{}", self.slot(Slot::Flag)),
                _ => self.pick(&flags).clone(),
            };
            writeln!(out, "{pad}if {cond} {{").unwrap();
            self.unsure += 1;
            self.element(indent + 1, depth, in_line, out);
            writeln!(out, "{pad}}} else {{").unwrap();
            self.element(indent + 1, depth, in_line, out);
            self.unsure -= 1;
            writeln!(out, "{pad}}}").unwrap();
        } else {
            self.element(indent, depth, in_line, out);
        }
    }

    fn element(&mut self, indent: usize, depth: usize, in_line: bool, out: &mut String) {
        let container = depth > 0 && self.left > 1 && self.chance(0.4);
        // A container is as often a component's instance holding the body
        // it is given, as a panel or a card is, so that much of a document
        // is built in the scope of an instance's caller.
        let wraps = self.comps.iter().any(|c| c.children) && self.loops.len() < 2;
        if container && wraps && self.chance(0.4) {
            self.left = self.left.saturating_sub(1);
            let wrappers: Vec<usize> = (0..self.comps.len()).filter(|&c| self.comps[c].children).collect();
            let c = *self.pick(&wrappers);
            return self.instance(indent, depth, Some(c), out);
        }
        if container {
            let name = *self.pick(&["row", "column", "stack"]);
            return self.container(name, indent, depth, in_line, out);
        }
        self.left = self.left.saturating_sub(1);
        // A control's id is indexed by the `for` it is in, and only by one,
        // and so is an instance's.
        if self.loops.len() < 2 && !self.comps.is_empty() && self.chance(0.15) {
            return self.instance(indent, depth, None, out);
        }
        if self.loops.len() < 2 && self.chance(0.2) {
            return self.control(indent, out);
        }
        if self.loops.len() < 2 && self.chance(0.05) {
            return self.field(indent, out);
        }
        let name = *self.pick(&["text", "text", "icon", "path"]);
        let pad = "  ".repeat(indent);
        writeln!(out, "{pad}{name} {{").unwrap();
        let spec = schema::element_spec(name).expect("a leaf is an element");
        self.props(spec, &pad, |_| true, out);
        writeln!(out, "{pad}}}").unwrap();
    }

    /// Some of the properties `spec` reads, and every one it requires.
    fn props(&mut self, spec: &schema::ElementSpec, pad: &str, allowed: impl Fn(Prop) -> bool, out: &mut String) {
        // An element's own property comes after the common one it shadows,
        // `text`'s `weight`, so the last of each name is the one it reads.
        let mut specs: Vec<PropSpec> = Vec::new();
        for p in spec.props() {
            specs.retain(|q| q.name != p.name);
            specs.push(p);
        }
        // A `path` with neither surface draws nothing, which is said; the
        // schema cannot say "one of these", so it is written here.
        let stroked = spec.name == "path" && self.chance(0.5);
        let mut painted = false;
        // `animates` says what the `transition` beside it moves, which comes
        // before it in the schema's order.
        let mut moved = false;
        // A carve names a node, and there may be none it can be sure of yet.
        let carvable = !self.sure.is_empty();
        let generated: Vec<PropSpec> = specs
            .iter()
            .filter(|q| GENERATED.contains(&q.name) && !matches!(q.want, Want::Refused(_)) && (carvable || q.name != Prop::Carve))
            .copied()
            .collect();
        for p in specs {
            let required = matches!(p.default, schema::Default_::Required { .. }) || (stroked && p.name == Prop::Stroke);
            let refused = matches!(p.want, Want::Refused(_));
            let nothing_to_carve = p.name == Prop::Carve && !carvable;
            if refused || nothing_to_carve || !GENERATED.contains(&p.name) || !allowed(p.name) || !(required || self.chance(0.15)) {
                continue;
            }
            // Made wrong, an `animates` with nothing beside it to qualify.
            if p.name == Prop::Animates && !moved && !self.wild("lone animates") {
                continue;
            }
            let v = match self.wild("value") {
                // Another property's value, under this one's name.
                true => {
                    let q = *self.pick(&generated);
                    self.value(&q)
                }
                false => self.value(&p),
            };
            writeln!(out, "{pad}  {} = {v}", p.name).unwrap();
            painted |= matches!(p.name, Prop::Fill | Prop::Stroke);
            moved |= p.name == Prop::Transition;
        }
        if spec.name == "path" && !painted {
            writeln!(out, "{pad}  fill = {}", self.finish()).unwrap();
        }
    }

    fn value(&mut self, p: &PropSpec) -> String {
        match p.want {
            Want::Length => match p.name {
                // A `text`'s or an `icon`'s size is its type size.
                Prop::Size => px(self.rng.random_range(9..=28)),
                Prop::Tracking => format!("{:.1}px", self.rng.random_range(0..=10) as f32 / 10.0),
                Prop::Elevation => px(self.rng.random_range(0..=6)),
                Prop::Gap => self.space(),
                other => todo!("a length for `{other}`"),
            },
            Want::Dim => self.dim(),
            Want::Pair => match self.chance(0.3) {
                true => self.dim(),
                false => format!("({}, {})", self.dim(), self.dim()),
            },
            Want::Edges => match self.rng.random_range(0..4) {
                0 => self.space(),
                1 => format!("({}, {})", self.space(), self.space()),
                2 => format!("({}, {}, {}, {})", self.space(), self.space(), self.space(), self.space()),
                _ => self.edges(),
            },
            Want::Corners => match self.chance(0.7) {
                true => px(self.rng.random_range(0..=12)),
                false => {
                    let r: Vec<String> = (0..4).map(|_| px(self.rng.random_range(0..=12))).collect();
                    format!("({})", r.join(", "))
                }
            },
            Want::Ratio => match p.name {
                Prop::Weight => (self.rng.random_range(3..=7) * 100).to_string(),
                Prop::Grow | Prop::Shrink => self.rng.random_range(0..=2).to_string(),
                Prop::Dim => format!("{:.1}", self.rng.random_range(3..=10) as f32 / 10.0),
                Prop::Aspect => self.pick(&["1.0", "1.5", "0.5", "2.0"]).to_string(),
                Prop::PlaceX | Prop::PlaceY => format!("{:.1}", self.rng.random_range(0..=10) as f32 / 10.0),
                other => todo!("a ratio for `{other}`"),
            },
            Want::Int => match p.name {
                Prop::Lines => {
                    let n = self.rng.random_range(1..=3).to_string();
                    self.whole(n)
                }
                Prop::Seed => {
                    let n = self.rng.random_range(0..=99).to_string();
                    self.whole(n)
                }
                other => todo!("a whole number for `{other}`"),
            },
            Want::LineWeight => match self.chance(0.7) {
                true => self.rng.random_range(1..=3).to_string(),
                false => format!("{:.1}px", self.rng.random_range(5..=25) as f32 / 10.0),
            },
            Want::Bool => {
                let flags: Vec<String> = self.props.iter().filter(|(_, k)| *k == Kind::Flag).map(|(n, _)| n.clone()).collect();
                if self.chance(0.2) {
                    return self.ordering(true);
                }
                match flags.is_empty() || self.chance(0.5) {
                    true => self.chance(0.5).to_string(),
                    false => self.pick(&flags).clone(),
                }
            }
            Want::OneOf(set) => self.pick(set).to_string(),
            Want::Finish => self.finish(),
            Want::Outline => format!("({}, {})", px(self.rng.random_range(1..=2)), self.finish()),
            Want::Profile => match self.prop_of(Kind::Form) {
                Some(p) if self.chance(0.5) => p,
                _ => {
                    let profiles = ["flat", "dome", "dome(30deg)", "bevel(2px)", "groove(1px)", "cylinder(horizontal)"];
                    self.pick(&profiles).to_string()
                }
            },
            Want::Motion => self.pick(MOTIONS).to_string(),
            // Some of what a spring moves, or made wrong, a name it moves not,
            // a number, or a string of one's name.
            Want::Animates => {
                if self.wild("animates") {
                    return self.pick(&["[banana]", "[elevation, 3px]", "[\"finish\"]"]).to_string();
                }
                let mut moves = Vec::new();
                for m in ["layout", "shape", "elevation", "dim", "finish"] {
                    if self.chance(0.4) {
                        moves.push(m);
                    }
                }
                format!("[{}]", moves.join(", "))
            }
            Want::Carve => self.carve(),
            Want::Str => match p.name {
                Prop::Content => self.content(),
                Prop::D => format!("\"{}\"", self.pick(CURVES)),
                Prop::Name => format!("\"{}\"", self.pick(&self.vocab.icons)),
                Prop::Label | Prop::Placeholder => format!("\"{}\"", self.pick(WORDS)),
                other => todo!("a string for `{other}`"),
            },
            other => todo!("a value for {other:?}"),
        }
    }

    /// A length in pixels or a percentage of the parent, and inside a `for`
    /// sometimes one that grows with it.
    fn dim(&mut self) -> String {
        // One of two, by an ordering.
        if self.chance(0.05) {
            let cond = self.ordering(true);
            return format!("if {cond} {{ {} }} else {{ {} }}", self.dim(), self.dim());
        }
        if let Some(i) = self.loops.last().cloned()
            && self.chance(0.3)
        {
            return format!("{}px + {i} * {}px", self.rng.random_range(1..=8) * 5, self.rng.random_range(1..=4) * 2);
        }
        // One that follows a level a knob drags, so what is laid out changes
        // from frame to frame.
        if self.chance(0.1) {
            let s = self.slot(Slot::Level);
            return format!("{}px + model.{s} * {}px", self.rng.random_range(1..=8) * 5, self.rng.random_range(1..=8) * 5);
        }
        match self.chance(0.8) {
            true => px(self.rng.random_range(1..=24) * 5),
            false => format!("{}pct", self.rng.random_range(1..=10) * 10),
        }
    }

    /// An ordering of two of one quantity: a level a knob drags against a
    /// fraction, a `for`'s count against a whole number, or a space against
    /// a length, with spaces round the operator or none. Made wrong, two
    /// quantities that are not one: a level and a length, a space and a bare
    /// number, or where `quoted` allows a string, a string and a number.
    ///
    /// An interpolation cannot hold a string, so one there is not `quoted`.
    fn ordering(&mut self, quoted: bool) -> String {
        let op = *self.pick(&["<", "<=", ">", ">="]);
        let (a, b) = match self.wild("ordering") {
            true => match self.rng.random_range(0..3) {
                0 => (format!("model.{}", self.slot(Slot::Level)), px(self.rng.random_range(1..=4))),
                1 if quoted => (format!("\"{}\"", self.pick(WORDS)), self.rng.random_range(0..=3).to_string()),
                _ => (self.space(), self.rng.random_range(1..=8).to_string()),
            },
            false => match self.rng.random_range(0..3) {
                0 => (format!("model.{}", self.slot(Slot::Level)), format!("0.{}", self.rng.random_range(1..=9))),
                1 if !self.loops.is_empty() => {
                    let i = self.loops[self.loops.len() - 1].clone();
                    (i, self.rng.random_range(0..=3).to_string())
                }
                _ => (self.space(), px(self.rng.random_range(0..=8))),
            },
        };
        match self.chance(0.3) {
            true => format!("{a}{op}{b}"),
            false => format!("{a} {op} {b}"),
        }
    }

    fn space(&mut self) -> String {
        match self.rng.random_range(0..3) {
            0 => {
                let name = self.bind(Kind::Space);
                match self.chance(0.5) {
                    true => format!("{name} * {}", self.rng.random_range(1..=3)),
                    false => name,
                }
            }
            _ => px(self.rng.random_range(0..=10)),
        }
    }

    fn finish(&mut self) -> String {
        if let Some(owed) = self.owed.take() {
            return owed;
        }
        if !self.pal.is_empty() && self.chance(0.25) {
            return self.pick(&self.pal.clone()).clone();
        }
        match self.rng.random_range(0..6) {
            0 => self.bind(Kind::Finish),
            1 => format!("theme.{} * 0.{}", self.pick(&self.vocab.roles), self.rng.random_range(3..=9)),
            2 => self.record(),
            _ => format!("theme.{}", self.pick(&self.vocab.roles)),
        }
    }

    /// The prelude's materials and the file's own.
    fn material_names(&self) -> Vec<String> {
        self.vocab.materials.iter().chain(&self.mats).cloned().collect()
    }

    /// A `materials` block of one or two, each of some of a material's
    /// fields. Made wrong, a field of another kind, or one a material has
    /// not.
    fn materials(&mut self, out: &mut String) {
        writeln!(out, "materials {{").unwrap();
        for _ in 0..self.rng.random_range(1..=2) {
            let name = format!("mat{}", self.mats.len());
            let mut fields = Vec::new();
            for p in schema::MATERIAL {
                if !self.chance(0.3) {
                    continue;
                }
                let v = match p.want {
                    // Not a metal, whose colour is what it reflects and so is
                    // never dark: a finish of any albedo may name it, through
                    // a prop as well as written.
                    Want::Ratio if p.name == Prop::Metallic => format!("0.{}", self.rng.random_range(0..=5)),
                    Want::Ratio => format!("0.{}", self.rng.random_range(0..=9)),
                    Want::Length => px(self.rng.random_range(0..=8)),
                    Want::Int => self.rng.random_range(0..=99).to_string(),
                    Want::Grain => match self.chance(0.5) {
                        true => "radial".to_string(),
                        false => format!("linear({}deg)", self.rng.random_range(0..=18) * 10),
                    },
                    Want::OneOf(set) => self.pick(set).to_string(),
                    other => todo!("a material's {other:?}"),
                };
                fields.push(format!("{} = {v}", p.name));
            }
            if self.wild("material") {
                fields.push(self.pick(&["roughness = 3px", "grain = banana", "texture_seed = 1.5", "glint = 1"]).to_string());
            }
            writeln!(out, "  {name} = {{ {} }}", fields.join(", ")).unwrap();
            self.mats.push(name);
        }
        writeln!(out, "}}").unwrap();
    }

    /// A `lighting` block of some of the rig's fields, for both schemes or
    /// for `scheme`, an angle or a number now and then following a slot. Made wrong, a field of another kind,
    /// or one the rig has not.
    fn lighting(&mut self, scheme: &str, out: &mut String) {
        writeln!(out, "lighting{scheme} {{").unwrap();
        for p in schema::LIGHTING {
            if !self.chance(0.2) {
                continue;
            }
            let v = match p.want {
                Want::Angle => match self.chance(0.3) {
                    true => format!("lerp(-90deg, 90deg, model.{})", self.slot(Slot::Level)),
                    false => format!("{}deg", self.rng.random_range(-9..=9) * 10),
                },
                Want::Ratio => match self.rng.random_range(0..4) {
                    0 => format!("if model.{} {{ 1 }} else {{ 0.5 }}", self.slot(Slot::Flag)),
                    1 => self.rng.random_range(0..=2).to_string(),
                    _ => format!("0.{}", self.rng.random_range(1..=9)),
                },
                Want::Length => px(self.rng.random_range(0..=8)),
                // A light with some light in it.
                Want::Colour => {
                    let [r, g, b]: [u8; 3] = std::array::from_fn(|_| self.rng.random_range(0x60..=0xff));
                    format!("#{r:02x}{g:02x}{b:02x}")
                }
                Want::Bool => self.chance(0.5).to_string(),
                other => todo!("the rig's {other:?}"),
            };
            writeln!(out, "  {} = {v}", p.name).unwrap();
        }
        if self.wild("rig") {
            let wrong = self.pick(&["key_azimuth = 0.5", "ambient = 20deg", "ao_radius = 5", "key_color = 3px", "glare = 1"]).to_string();
            writeln!(out, "  {wrong}").unwrap();
        }
        writeln!(out, "}}").unwrap();
    }

    /// A finish written out, whose material may be a prop's.
    fn record(&mut self) -> String {
        let material = match self.prop_of(Kind::Look) {
            Some(p) if self.chance(0.5) => p,
            _ => {
                let names = self.material_names();
                self.pick(&names).clone()
            }
        };
        self.swatch(&material)
    }

    /// A finish written out, of `material`.
    fn swatch(&mut self, material: &str) -> String {
        // No surface reflects more than 0.9 of what falls on it, which the
        // language holds an albedo to; 0xd0 is about 0.63 in every channel.
        let [r, g, b]: [u8; 3] = std::array::from_fn(|_| self.rng.random_range(0x10..=0xd0));
        format!("{{ albedo = #{r:02x}{g:02x}{b:02x}, material = {material} }}")
    }

    /// A finish written out, of a material named rather than a prop's,
    /// which a palette and a theme are bound before.
    fn named_swatch(&mut self) -> String {
        let names = self.material_names();
        let material = self.pick(&names).clone();
        self.swatch(&material)
    }

    fn scheme(&mut self) -> &'static str {
        self.pick(&[" light", " dark"])
    }

    /// A `palette` of one to three finishes, and now and then a block for
    /// one scheme giving some of them again. Made wrong, an entry that is no
    /// finish, or one given for one scheme only.
    fn palette(&mut self, pad: &str, out: &mut String) {
        writeln!(out, "{pad}palette {{").unwrap();
        for _ in 0..self.rng.random_range(1..=3) {
            let name = format!("pal{}", self.pal.len());
            let v = self.entry(self.pal.len());
            writeln!(out, "{pad}  {name} = {v}").unwrap();
            self.pal.push(name);
        }
        if self.wild("palette") {
            let wrong = *self.pick(&["3px", "theme.glow", "0.5", "\"lens\"", "pal9"]);
            writeln!(out, "{pad}  pal{} = {wrong}", self.pal.len()).unwrap();
        }
        writeln!(out, "{pad}}}").unwrap();
        if self.chance(0.4) {
            let scheme = self.scheme();
            writeln!(out, "{pad}palette{scheme} {{").unwrap();
            let some = self.rng.random_range(0..self.pal.len());
            for i in 0..self.pal.len() {
                if i == some || self.chance(0.4) {
                    let v = self.entry(i);
                    writeln!(out, "{pad}  pal{i} = {v}").unwrap();
                }
            }
            if self.wild("scheme palette") {
                let v = self.named_swatch();
                let name = format!("pal{}", self.pal.len());
                writeln!(out, "{pad}  {name} = {v}").unwrap();
                self.owed = Some(name);
            }
            writeln!(out, "{pad}}}").unwrap();
        }
    }

    /// A palette's entry, which may read the `before` entries above it: a
    /// finish written out, a role or an entry scaled, or one of two
    /// following a flag.
    fn entry(&mut self, before: usize) -> String {
        let role = self.pick(&self.vocab.roles).clone();
        let scale = self.rng.random_range(3..=9);
        match self.rng.random_range(0..5) {
            0 if before > 0 => format!("pal{} * 0.{scale}", self.rng.random_range(0..before)),
            1 => {
                let flag = self.slot(Slot::Flag);
                let on = self.named_swatch();
                format!("if model.{flag} {{ {on} }} else {{ theme.{role} }}")
            }
            2 => format!("theme.{role} * 0.{scale}"),
            _ => self.named_swatch(),
        }
    }

    /// A `theme` block, for both schemes or one, giving some of the
    /// prelude's roles again. Made wrong, a role the prelude has not.
    fn theme(&mut self, out: &mut String) {
        let scheme = match self.chance(0.5) {
            true => self.scheme(),
            false => "",
        };
        writeln!(out, "theme{scheme} {{").unwrap();
        let roles = self.vocab.roles.clone();
        let some = self.rng.random_range(0..roles.len());
        for (i, role) in roles.iter().enumerate() {
            if i == some || self.chance(0.2) {
                let v = self.named_swatch();
                writeln!(out, "  {role} = {v}").unwrap();
            }
        }
        if self.wild("theme") {
            let v = self.named_swatch();
            writeln!(out, "  glow = {v}").unwrap();
        }
        writeln!(out, "}}").unwrap();
    }

    fn content(&mut self) -> String {
        // What a field has had typed into it.
        let typed: Vec<String> = self.model.iter().filter(|(_, k)| *k == Slot::Text).map(|(n, _)| n.clone()).collect();
        if !typed.is_empty() && self.chance(0.2) {
            return format!("\"{{model.{}}}\"", self.pick(&typed));
        }
        // Whether an ordering holds, read out.
        if self.chance(0.05) {
            return format!("\"{} {{{}}}\"", self.pick(WORDS), self.ordering(false));
        }
        // A reading of a level a knob drags, whose text changes as it moves.
        if self.chance(0.1) {
            let s = self.slot(Slot::Level);
            return format!("\"{} {{round(model.{s} * 100)}}\"", self.pick(WORDS));
        }
        let word = match self.chance(0.25) {
            true => format!("{{{}}}", self.bind(Kind::Word)),
            false => self.pick(WORDS).to_string(),
        };
        if let Some(r) = self.records.last().cloned()
            && self.chance(0.5)
        {
            return format!("\"{{{r}.name}}\"");
        }
        match self.loops.last().cloned() {
            Some(i) if self.chance(0.6) => format!("\"{word} {{{i}}}\""),
            _ => format!("\"{word}\""),
        }
    }

    /// A model slot of `kind`, an old one or a new one.
    fn slot(&mut self, kind: Slot) -> String {
        let old: Vec<String> = self.model.iter().filter(|(_, k)| *k == kind).map(|(n, _)| n.clone()).collect();
        if !old.is_empty() && self.chance(0.6) {
            return self.pick(&old).clone();
        }
        let name = format!("s{}", self.model.len());
        self.model.push((name.clone(), kind));
        name
    }

    /// A new control's id, indexed by the `for` it is in, and kept for a
    /// carve to name where a frame is sure to have it.
    ///
    /// Made wrong, only a frame can tell: in a `for`, not indexed, and out
    /// of one, the id of a control written before.
    fn control_id(&mut self) -> String {
        if self.wild_frame("duplicate id") {
            match self.loops.is_empty() {
                false => {
                    let id = format!("c{}", self.fresh);
                    self.fresh += 1;
                    return id;
                }
                true if !self.sure.is_empty() => return self.sure[self.rng.random_range(0..self.sure.len())].clone(),
                true => {}
            }
        }
        let id = format!("c{}", self.fresh);
        self.fresh += 1;
        if self.loops.is_empty() && self.unsure == 0 {
            self.sure.push(id.clone());
        }
        match self.loops.last().cloned() {
            Some(i) => format!("({id}, {})", self.whole(i)),
            None => id,
        }
    }

    /// A `field` bound to a slot of text, or made wrong, to a level's.
    fn field(&mut self, indent: usize, out: &mut String) {
        let pad = "  ".repeat(indent);
        let id = self.control_id();
        let s = match self.wild("field slot") {
            true => self.slot(Slot::Level),
            false => self.slot(Slot::Text),
        };
        self.wrote(&s);
        let (w, h) = (self.rng.random_range(6..=20) * 5, self.rng.random_range(3..=6) * 5);
        writeln!(out, "{pad}field {{").unwrap();
        writeln!(out, "{pad}  id = {id}; bind = model.{s}; w = {w}px; h = {h}px").unwrap();
        let spec = schema::element_spec("field").expect("a field is an element");
        self.props(spec, &pad, |p| !matches!(p, Prop::W | Prop::H | Prop::Size), out);
        writeln!(out, "{pad}}}").unwrap();
    }

    /// Where a level is bound: its slot by name, or by a name held in the
    /// record of the `for` it is in; and the same read in an interpolation,
    /// where a string cannot be written.
    fn level(&mut self) -> (String, String) {
        if let Some(r) = self.records.last().cloned()
            && self.chance(0.5)
        {
            let at = format!("model[{r}.slot]");
            return (at.clone(), at);
        }
        let s = self.slot(Slot::Level);
        self.wrote(&s);
        let read = format!("model.{s}");
        match self.chance(0.1) {
            true => (format!("model[\"{s}\"]"), read),
            false => (read.clone(), read),
        }
    }

    /// A box bound to a model slot: dragged, or clicked.
    fn control(&mut self, indent: usize, out: &mut String) {
        let pad = "  ".repeat(indent);
        let id = self.control_id();
        let (w, h) = (self.rng.random_range(2..=8) * 5, self.rng.random_range(2..=8) * 5);
        writeln!(out, "{pad}stack {{").unwrap();
        writeln!(out, "{pad}  size = ({w}px, {h}px)").unwrap();
        writeln!(out, "{pad}  id = {id}").unwrap();
        let label = self.pick(WORDS).to_string();
        let mut lines = Vec::new();
        // In a `for` over rows, a level is as often bound by its row's name
        // for it as not.
        let shape = match !self.records.is_empty() && self.chance(0.5) {
            true => 0,
            false => self.rng.random_range(0..5),
        };
        match shape {
            0 => {
                let (at, read) = self.level();
                let travel = self.pick(&["vertical(120px)", "horizontal(own)", "vertical(own)", "horizontal(80px)"]).to_string();
                let role = self.pick(&["knob", "slider"]).to_string();
                lines.push(format!("bind = {at}; role = {role}; travel = {travel}"));
                lines.push(format!("label = \"{label}\"; readout = \"{{round({read} * 100)}}\""));
                if self.chance(0.5) {
                    lines.push(format!("wheel = 0.0{}", self.rng.random_range(1..=5)));
                }
                if self.chance(0.3) {
                    lines.push(format!("steps = {}", self.rng.random_range(2..=8)));
                }
            }
            1 => {
                let n = self.rng.random_range(2..=5);
                let s = self.slot(Slot::Choice(n));
                self.wrote(&s);
                let value = match self.loops.last().cloned() {
                    Some(i) if self.chance(0.5) => i.to_string(),
                    _ => self.rng.random_range(0..n).to_string(),
                };
                lines.push(format!("bind = model.{s}; value = {value}; role = button; label = \"{label}\""));
                let (on, off) = (self.finish(), self.finish());
                lines.push(format!("finish = if model.{s} == {value} {{ {on} }} else {{ {off} }}"));
            }
            2 => {
                let s = self.slot(Slot::Flag);
                self.wrote(&s);
                // A checkbox flips its slot itself; a button flips it by
                // writing what it does not hold.
                match self.chance(0.5) {
                    true => lines.push(format!("bind = model.{s}; role = checkbox; label = \"{label}\"")),
                    false => lines.push(format!("bind = model.{s}; value = not model.{s}; role = button; label = \"{label}\"")),
                }
            }
            3 => {
                let s = self.slot(Slot::Count);
                self.wrote(&s);
                let value = match self.wild("payload") {
                    true => self.of_kind(Kind::Word),
                    false => format!("model.{s} + 1"),
                };
                lines.push(format!("bind = model.{s}; value = {value}; role = button; label = \"{label}\""));
                if self.chance(0.5) {
                    lines.push("alt_value = 0".into());
                }
            }
            _ => {
                let n = self.rng.random_range(4..=16);
                let s = self.slot(Slot::Cells(n));
                self.wrote(&s);
                let j = self.rng.random_range(0..n).to_string();
                let j = self.whole(j);
                let cell = format!("model.{s}[{j}]");
                lines.push(format!("bind = {cell}; value = if {cell} == 2 {{ 0 }} else {{ {cell} + 1 }}; role = button"));
                if self.chance(0.5) {
                    lines.push("strokable = true".into());
                }
            }
        }
        if self.chance(0.4) {
            lines.push(format!("elevation = if pressed {{ 0px }} else {{ {} }}", px(self.rng.random_range(1..=4))));
        }
        if self.chance(0.4) {
            let (a, b) = (self.finish(), self.finish());
            lines.push(format!("border = (1px, if hovered {{ {a} }} else {{ {b} }})"));
        }
        for l in lines {
            writeln!(out, "{pad}  {l}").unwrap();
        }
        writeln!(out, "{pad}}}").unwrap();
    }

    /// A `let` of `kind`, an old one or a new one.
    fn bind(&mut self, kind: Kind) -> String {
        let prefix = kind.prefix();
        let lets = self.lets.iter().filter(|(n, _)| n.starts_with(prefix)).count();
        let old: Vec<String> = self
            .lets
            .iter()
            .filter(|(n, _)| n.starts_with(prefix))
            .map(|(n, _)| n.clone())
            .chain(self.props.iter().filter(|(_, k)| *k == kind).map(|(n, _)| n.clone()))
            .collect();
        // A file binds a few of each, however long it is, as one written by
        // hand does: past eight, an old one is used.
        if !old.is_empty() && (lets >= 8 || self.chance(0.6)) {
            return self.pick(&old).clone();
        }
        let name = format!("{prefix}{lets}");
        let value = match kind {
            Kind::Space => px(self.rng.random_range(1..=8)),
            Kind::Finish => match self.chance(0.5) {
                true => self.record(),
                false => format!("theme.{}", self.pick(&self.vocab.roles)),
            },
            Kind::Word => format!("\"{}\"", self.pick(WORDS)),
            Kind::Flag | Kind::Look | Kind::Form => unreachable!("only ever a prop"),
        };
        self.lets.push((name.clone(), value));
        name
    }

    fn other_kind(&mut self, kind: Kind) -> Kind {
        let others: Vec<Kind> = [Kind::Space, Kind::Finish, Kind::Word, Kind::Flag, Kind::Look, Kind::Form]
            .into_iter()
            .filter(|k| *k != kind)
            .collect();
        *self.pick(&others)
    }

    /// A value of `kind`, for a prop: a literal, or what the caller has.
    fn of_kind(&mut self, kind: Kind) -> String {
        match kind {
            Kind::Space => self.space(),
            Kind::Finish => self.finish(),
            Kind::Word => match self.chance(0.3) {
                true => self.bind(Kind::Word),
                false => format!("\"{}\"", self.pick(WORDS)),
            },
            Kind::Flag => match self.chance(0.5) {
                true => format!("model.{}", self.slot(Slot::Flag)),
                false => self.chance(0.5).to_string(),
            },
            // The caller's own prop of the kind, passed on, or a name.
            Kind::Look | Kind::Form => match self.prop_of(kind) {
                Some(p) if self.chance(0.3) => p,
                _ => self.pick(&self.words(kind)).clone(),
            },
        }
    }

    /// The names a prop of `kind` takes.
    fn words(&self, kind: Kind) -> Vec<String> {
        match kind {
            Kind::Look => self.material_names(),
            Kind::Form => FORMS.iter().map(|f| f.to_string()).collect(),
            _ => unreachable!("only a material's or a profile's prop is one of some names"),
        }
    }

    /// One of the props in scope of `kind`, if there is one.
    fn prop_of(&mut self, kind: Kind) -> Option<String> {
        let props: Vec<String> = self.props.iter().filter(|(_, k)| *k == kind).map(|(n, _)| n.clone()).collect();
        (!props.is_empty()).then(|| self.pick(&props).clone())
    }

    /// A component, written into `out` above the scene, in a scope of its
    /// own: it sees none of the file's `let`s or model, only its props and
    /// its own, and the components above it.
    fn component(&mut self, depth: usize, out: &mut String) {
        let name = format!("k{}", self.comps.len());
        let mut props = Vec::new();
        let mut decls = Vec::new();
        for i in 0..self.rng.random_range(0..=4) {
            let kind = *self.pick(&[Kind::Space, Kind::Finish, Kind::Word, Kind::Flag, Kind::Look, Kind::Form]);
            let prop = format!("{}{i}", kind.prop());
            // Every prop says its type. A profile's is the names it takes;
            // made wrong, a material's or a profile's has the other kind's
            // name for a default.
            let decl = match kind {
                Kind::Finish => format!("{prop}: finish = {}", self.record()),
                Kind::Space => format!("{prop}: px = {}", px(self.rng.random_range(0..=8))),
                Kind::Word => format!("{prop}: str = \"{}\"", self.pick(WORDS)),
                Kind::Flag => format!("{prop}: bool = {}", self.chance(0.5)),
                Kind::Look | Kind::Form => {
                    let words = self.words(kind);
                    let ty = match kind {
                        Kind::Look => "material".to_string(),
                        _ => words.join(" | "),
                    };
                    let default = match self.wild("default") {
                        true => self.pick(&self.words(if kind == Kind::Look { Kind::Form } else { Kind::Look })).clone(),
                        false => self.pick(&words).clone(),
                    };
                    format!("{prop}: {ty} = {default}")
                }
            };
            decls.push(decl);
            props.push((prop, kind));
        }

        let outer = (
            std::mem::take(&mut self.lets),
            std::mem::take(&mut self.model),
            std::mem::take(&mut self.loops),
            std::mem::replace(&mut self.props, props),
            std::mem::take(&mut self.records),
            std::mem::take(&mut self.sure),
            std::mem::take(&mut self.pal),
            std::mem::take(&mut self.written),
        );
        let mut palette = String::new();
        if self.chance(0.2) {
            self.palette("  ", &mut palette);
        }
        let budget = self.rng.random_range(3..=10).min(self.left);
        let left = std::mem::replace(&mut self.left, budget);
        let mut body = String::new();
        let root = *self.pick(&["row", "column"]);
        // The caller's body goes last in the root, when it goes anywhere.
        let children = self.chance(0.5);
        let shape = if children { Root::Children } else { Root::Inner };
        self.root(root, 2, depth.min(3), false, shape, &mut body);
        self.left = left.saturating_sub(budget - self.left);
        let (lets, model, _, props) = (
            std::mem::replace(&mut self.lets, outer.0),
            std::mem::replace(&mut self.model, outer.1),
            std::mem::replace(&mut self.loops, outer.2),
            std::mem::replace(&mut self.props, outer.3),
        );
        self.records = outer.4;
        self.sure = outer.5;
        self.pal = outer.6;
        let written = std::mem::replace(&mut self.written, outer.7);
        let flows = self.flows(&model, &written);
        // A component's entry is not the caller's to read.
        self.owed = None;

        writeln!(out, "component {name} {{").unwrap();
        out.push_str(&palette);
        if !decls.is_empty() {
            writeln!(out, "  props {{").unwrap();
            for d in &decls {
                writeln!(out, "    {d}").unwrap();
            }
            writeln!(out, "  }}").unwrap();
        }
        if !model.is_empty() {
            writeln!(out, "  model {{").unwrap();
            for ((n, slot), flow) in model.iter().zip(&flows) {
                writeln!(out, "    {}{n}: {} = {}", flow.written(), slot.written(), slot.initial()).unwrap();
            }
            writeln!(out, "  }}").unwrap();
        }
        for (n, v) in &lets {
            writeln!(out, "  let {n} = {v}").unwrap();
        }
        let (w, h) = (self.rng.random_range(2..=8) * 50, self.rng.random_range(1..=4) * 50);
        writeln!(out, "  scene {{\n    size = ({w}px, {h}px)").unwrap();
        out.push_str(&body);
        writeln!(out, "  }}\n}}").unwrap();
        let slots = model.into_iter().zip(flows).map(|((n, s), f)| (n, s, f)).collect();
        self.comps.push(Comp { name, props, slots, children });
    }

    /// An instance of one of the components above, or of `wrap` if given,
    /// with an id, some of its props, some of its slots as places of the
    /// caller's, and perhaps a body.
    ///
    /// A component given `wrap` puts its caller's body somewhere, and is
    /// given one as a container is.
    fn instance(&mut self, indent: usize, depth: usize, wrap: Option<usize>, out: &mut String) {
        let pad = "  ".repeat(indent);
        let c = match wrap {
            Some(c) => c,
            None => self.rng.random_range(0..self.comps.len()),
        };
        let (name, props, slots, children) = {
            let c = &self.comps[c];
            (c.name.clone(), c.props.clone(), c.slots.clone(), c.children)
        };
        let id = format!("u{}", self.fresh);
        self.fresh += 1;
        let id = match self.loops.last().cloned() {
            Some(i) => format!("({id}, {})", self.whole(i)),
            None => id,
        };
        writeln!(out, "{pad}{name} {{").unwrap();
        writeln!(out, "{pad}  id = {id}").unwrap();
        for (p, kind) in props {
            if self.chance(0.6) {
                let kind = if self.wild("argument") { self.other_kind(kind) } else { kind };
                let v = self.of_kind(kind);
                writeln!(out, "{pad}  {p} = {v}").unwrap();
            }
        }
        // A slot not passed is the instance's own, kept under its id.
        for (s, kind, flow) in slots {
            if self.chance(0.5) {
                // A slot of another type: one of the same type but another
                // range or length is a mistake no type says, which a complete
                // load is not held to.
                let kind = match self.wild("slot") {
                    true => {
                        let others: Vec<Slot> = [Slot::Flag, Slot::Level, Slot::Cells(4)]
                            .into_iter()
                            .filter(|o| o.ty() != kind.ty())
                            .collect();
                        *self.pick(&others)
                    }
                    // An `in` level reads a whole number's slot as well.
                    false if flow == Flow::In && kind == Slot::Level && self.chance(0.3) => Slot::Count,
                    false => kind,
                };
                let mine = self.slot(kind);
                if flow != Flow::In {
                    self.wrote(&mine);
                }
                writeln!(out, "{pad}  {s} = model.{mine}").unwrap();
            }
        }
        if self.chance(0.3) {
            writeln!(out, "{pad}  grow = 1").unwrap();
        }
        if self.chance(0.3) {
            let m = self.space();
            writeln!(out, "{pad}  margin = {m}").unwrap();
        }
        if children && depth > 0 {
            let count = match wrap {
                Some(_) => self.rng.random_range(1..=4),
                None => self.rng.random_range(0..=2),
            };
            self.unsure += 1;
            for _ in 0..count {
                if self.left == 0 {
                    break;
                }
                self.item(indent + 1, depth - 1, true, out);
            }
            self.unsure -= 1;
        }
        writeln!(out, "{pad}}}").unwrap();
    }
}

impl Kind {
    /// What a `let` of this kind is named after.
    fn prefix(self) -> &'static str {
        match self {
            Kind::Space => "space",
            Kind::Finish => "surface",
            Kind::Word => "word",
            Kind::Flag | Kind::Look | Kind::Form => unreachable!("only ever a prop"),
        }
    }

    /// What a prop of this kind is named after, apart from the `let`s.
    fn prop(self) -> &'static str {
        match self {
            Kind::Space => "room",
            Kind::Finish => "tint",
            Kind::Word => "say",
            Kind::Flag => "lit",
            Kind::Look => "look",
            Kind::Form => "form",
        }
    }
}

/// Which way a model slot flows, as its declaration says.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Flow {
    In,
    Out,
    Both,
}

impl Flow {
    fn written(self) -> &'static str {
        match self {
            Flow::In => "in ",
            Flow::Out => "out ",
            Flow::Both => "",
        }
    }
}

/// What a model slot holds, and so which controls may bind it.
#[derive(Clone, Copy, PartialEq)]
enum Slot {
    /// True or false: an `if`'s condition, a toggle's.
    Flag,
    /// A number from 0 to 1, which a drag writes.
    Level,
    /// One of so many choices, which a row of tabs writes.
    Choice(usize),
    /// A count of presses.
    Count,
    /// A list of cells, each stepped round three states.
    Cells(usize),
    /// Text, which a `field` writes.
    Text,
}

impl Slot {
    /// The type it holds: a flag, a number or a list, whatever its range or
    /// length.
    fn ty(self) -> u8 {
        match self {
            Slot::Flag => 0,
            Slot::Level | Slot::Choice(_) | Slot::Count => 1,
            Slot::Cells(_) => 2,
            Slot::Text => 3,
        }
    }

    /// Its type, as a declaration writes it.
    fn written(self) -> &'static str {
        match self {
            Slot::Flag => "bool",
            Slot::Level => "number",
            Slot::Choice(_) | Slot::Count => "int",
            Slot::Cells(_) => "[int]",
            Slot::Text => "str",
        }
    }

    fn initial(self) -> String {
        match self {
            Slot::Flag => "false".into(),
            Slot::Level => "0.5".into(),
            Slot::Choice(_) | Slot::Count => "0".into(),
            Slot::Cells(n) => format!("fill(0, {n})"),
            Slot::Text => "\"\"".into(),
        }
    }
}

fn px(n: i32) -> String {
    format!("{n}px")
}
