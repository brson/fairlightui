//! The literals a value was made of, as a page edits them.
//!
//! A [`Tree`] is what a page shows of one value's derivation: a line a part,
//! down to every literal that fed it, through names, lists, loops, a
//! component's props and the prelude's theme, each literal a switch. A
//! [`Chooser`] holds which of them the page's first sliders rewrite, and
//! makes the edit a slider, a switch or a name asks for: a colour by its
//! lightness, chroma and hue, a number across a range about its value, a
//! boolean by TRUE and FALSE, and a material's name or a word by the others
//! it could be.
//!
//! Each literal is edited as its place takes it ([`fairlightui_lang::literal::placed`]), of
//! every use the document shows, so a name read where a fraction goes and
//! where a count does stays whole; and a number is slid across where its
//! place says it is usefully moved ([`fairlightui_lang::literal::spans`]), or else across a
//! range about its value.
//!
//! The element page ([`crate::picker`]) and the lighting page
//! ([`crate::lighting_page`]) are both made of these.

use rmx::rustc_hash::FxHashMap as HashMap;
use std::rc::Rc;
use std::sync::Arc;

use fairlightui_core::color::Color;
use fairlightui_core::paint_kind::Albedo;
use fairlightui_core::source::{Derived, How, Outline, Revision, Site, SourceEdit, Sources, Written};
use fairlightui_lang::literal::{Literal, Place, is_literal, placed, read_as_is, spans_of};
use fairlightui_lang::ast::ExprKind;
use fairlightui_lang::parse::parse_expr;
use fairlightui_lang::replay;
use fairlightui_lang::value::{Value, format_num};
use fairlightui_lang::unit::Unit;

/// A colour literal's three sliders: CIE L*, C* and h, D65.
pub const LCH: [(&str, &str, f32); 3] = [("L*", "", 100.0), ("C*", "", 150.0), ("HUE", "deg", 360.0)];

/// One line of the tree of what a value was made of.
#[derive(Clone, PartialEq, Debug)]
pub struct Made {
    /// How far in it is: 0 for the outermost part shown.
    pub depth: u32,
    /// The part as written.
    pub written: String,
    /// What it came to, or where a literal is written.
    pub note: String,
    /// For a literal, which: the page chooses it by this.
    pub leaf: Option<usize>,
}

/// One of a page's sliders.
#[derive(Clone, PartialEq, Debug)]
pub struct Slider {
    pub label: String,
    pub unit: String,
    pub lo: f32,
    pub hi: f32,
    /// Whether it rewrites the chosen literal, rather than a material field.
    pub literal: bool,
    /// Where it is, 0 to 1.
    pub at: f32,
}

/// What the chosen literal's controls show.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Shown {
    /// The literal chosen, by its index in the lines' [`Made::leaf`].
    pub chosen: Option<usize>,
    /// Its sliders, when it is a colour or a number.
    pub sliders: Vec<Slider>,
    /// What it is, when it is a boolean.
    pub flag: Option<bool>,
    /// When it is a material named in a file, the names of the materials it
    /// could be, and which it is; or likewise the words a word could be.
    pub names: Vec<String>,
    pub named: Option<usize>,
}

/// What one of the parts a value was made of that a page can change is.
#[derive(Clone, Debug)]
enum Leaf {
    /// A literal, written for this place, and usefully moved across this
    /// where a place it is written for says.
    Literal(Place, Option<(f32, f32)>),
    /// A material named where it is written, which could be any of these.
    Material(Vec<Arc<str>>),
    /// A word, which could be any of these: those its place takes that are
    /// not bound where it is written, or none where its place says nothing.
    Word(Vec<&'static str>),
}

/// How a page edits a literal or a material's name.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Editor {
    /// By its lightness, chroma and hue.
    Colour(u32),
    /// By a slider across its range: of whole numbers, or from 0 to 1 for
    /// a fraction, or across its span.
    Number { value: f32, unit: Unit, whole: bool, fraction: bool, span: Option<(f32, f32)> },
    /// By a switch.
    Flag(bool),
    /// By the names it could be, the materials in scope or the words its
    /// place takes, this one now.
    Name(usize),
    None,
}

impl Editor {
    /// How many sliders it has.
    fn sliders(self) -> usize {
        match self {
            Editor::Colour(_) => LCH.len(),
            Editor::Number { .. } => 1,
            Editor::Flag(_) | Editor::Name(_) | Editor::None => 0,
        }
    }
}

/// How a literal written for `place` is edited.
///
/// A number written whole where a fraction or a factor goes is not held to
/// whole ones: the place takes any, and `1` where a fraction goes is the end
/// of one.
fn editor(l: &Literal, place: Place, span: Option<(f32, f32)>) -> Editor {
    let fraction = place == Place::Fraction;
    match *l {
        Literal::Colour(v) => Editor::Colour(v),
        Literal::Int(n) => {
            let whole = !matches!(place, Place::Fraction | Place::Number(Unit::None));
            Editor::Number { value: n as f32, unit: Unit::None, whole, fraction, span }
        }
        Literal::Num(value, unit) => Editor::Number { value, unit, whole: false, fraction, span },
        Literal::Bool(b) => Editor::Flag(b),
        Literal::Str(_) => Editor::None,
    }
}

/// The range a number's slider spans: its span, where a place it is written
/// for says where it is usefully moved, stretched to take it where it is past
/// that; an angle once round, a fraction from nothing to one, as a lightness
/// or a mix is; and otherwise from nothing to twice it, or either side of
/// nothing for a negative one, and at least a whole one.
///
/// A whole number's is whole numbers. A fraction's, where one is wanted, is 0
/// to 1 whatever it is now.
fn range(value: f32, unit: Unit, whole: bool, fraction: bool, span: Option<(f32, f32)>) -> (f32, f32) {
    if let Some((lo, hi)) = span {
        return (lo.min(value), hi.max(value));
    }
    if fraction {
        return (0.0, 1.0);
    }
    if unit == Unit::Deg && (0.0..=360.0).contains(&value) {
        return (0.0, 360.0);
    }
    if !whole && unit == Unit::None && (0.0..=1.0).contains(&value) {
        return (0.0, 1.0);
    }
    let m = (2.0 * value.abs()).max(1.0);
    if value < 0.0 { (-m, m) } else { (0.0, m) }
}

/// Where each material `d` was made of is named, and the names it could
/// be instead.
fn materials_named(d: &Derived) -> Vec<(Site, Vec<Arc<str>>)> {
    let mut out = Vec::new();
    let mut stack = vec![d];
    while let Some(d) = stack.pop() {
        if let How::Material { at, names, .. } = &d.how {
            out.push((at.clone(), names.clone()));
        }
        stack.extend(d.parts.iter().map(|p| &**p));
    }
    out
}

/// Where each word `d` was made of is written, and the words bound there.
fn words(d: &Derived) -> Vec<(Site, &[Arc<str>])> {
    let mut out = Vec::new();
    let mut stack = vec![d];
    while let Some(d) = stack.pop() {
        match &d.how {
            How::Word { at, bound } => out.push((at.clone(), &bound[..])),
            How::Material { .. } => {}
            _ => stack.extend(d.parts.iter().map(|p| &**p)),
        }
    }
    out
}

/// Every literal `d` was made of, every word and every material named,
/// each once, in the order a walk down it first reaches them; not what a
/// material's definition writes, which is the material's own controls'.
fn leaves(d: &Derived) -> Vec<Site> {
    fn walk(d: &Derived, out: &mut Vec<Site>) {
        if let How::Literal(site) | How::Word { at: site, .. } | How::Material { at: site, .. } = &d.how
            && !out.iter().any(|l| l.same_literal(site))
        {
            out.push(site.clone());
        }
        if matches!(d.how, How::Material { .. }) {
            return;
        }
        for p in &d.parts {
            walk(p, out);
        }
    }
    let mut out = Vec::new();
    walk(d, &mut out);
    out
}

/// The tree of `d`, or of its parts, a line a part, the literals among them by
/// their index in `leaves`, every one: the page scrolls the tree, so none
/// is cut that a slider might need to reach.
///
/// A part reached twice is shown once. A literal says where it is written, and
/// how many other elements, `others`, it is a leaf of too, since rewriting it
/// changes them.
fn made_of(d: &Arc<Derived>, whole: bool, leaves: &[Site], others: &[usize]) -> Vec<Made> {
    struct Walk<'a> {
        out: Vec<Made>,
        leaves: &'a [Site],
        others: &'a [usize],
        seen: Vec<*const Derived>,
    }
    fn walk(w: &mut Walk<'_>, d: &Arc<Derived>, depth: u32) {
        let Walk { out, leaves, others, seen } = w;
        let ptr = Arc::as_ptr(d);
        if seen.contains(&ptr) {
            out.push(Made { depth, written: d.written.to_string(), note: "as above".into(), leaf: None });
            return;
        }
        seen.push(ptr);
        let (note, leaf) = match &d.how {
            How::Literal(site) | How::Word { at: site, .. } | How::Material { at: site, .. } => {
                let leaf = leaves.iter().position(|l| l.same_literal(site)).expect("every literal is a leaf");
                let note = match others[leaf] {
                    0 => site.place(),
                    n => format!("{}, in {n} more", site.place()),
                };
                (note, Some(leaf))
            }
            How::Input => ("input".into(), None),
            _ if d.value == d.written => (String::new(), None),
            _ => (rounded(&d.value), None),
        };
        out.push(Made { depth, written: d.written.to_string(), note, leaf });
        // A material's definition is its sliders', below the tree.
        if matches!(d.how, How::Material { .. }) {
            return;
        }
        for p in &d.parts {
            walk(w, p, depth + 1);
        }
    }
    let mut w = Walk { out: Vec::new(), leaves, others, seen: Vec::new() };
    match whole {
        true => walk(&mut w, d, 0),
        false => {
            for p in &d.parts {
                walk(&mut w, p, 0);
            }
        }
    }
    w.out
}

/// What a page knows of the literals of one reading of a document
/// ([`Sources::reading`]), which every scene built from it shares: where
/// each is placed, which elements each is a leaf of a property of, and
/// where those a page asked of are usefully moved.
///
/// Finding them walks everything the document was made of, which takes
/// far longer than a tree of one value does, and an animated document
/// builds a scene every frame; so they are found once a reading. And
/// since a slider's step, which reads the document again, only rewrites a
/// literal as another, what is known is moved by such an edit and taken
/// into the reading after it, as long as the document is built of the same
/// elements: see [`Known::revised`].
///
/// Moved, it is as of the reading it was found in in two ways. Where each
/// literal is usefully moved is not solved again, which keeps a slider's
/// range still while it is dragged. And which elements a literal is a leaf
/// of is as the branches taken then said, where a literal rewritten
/// changes which an `if` takes without changing what it builds.
#[derive(Default)]
pub struct Known {
    reading: u64,
    /// The [`Sources::origin`] of the reading what is known was found in,
    /// and how many revisions it has been moved through, from the first the
    /// producer made: `None` once one was sent that it could not be.
    followed: Option<(u64, u64)>,
    /// Each element as written, as when what is known was found: its name,
    /// its file and line and its parent. A reading it is moved into is of
    /// the same elements.
    shape: Vec<Shape>,
    placed: Vec<(Site, Place)>,
    /// By literal, the elements whose properties it is a leaf of, each
    /// once, in order.
    users: HashMap<(Arc<str>, u32), Vec<usize>>,
    /// Where the literals last asked of are usefully moved.
    spans: Vec<(Site, (f32, f32))>,
    asked: Vec<(Arc<str>, u32)>,
}

impl Known {
    /// What is known of the literals of `sources`, those of `literals`
    /// spanned: found again only for another reading, or other literals.
    pub fn of(&mut self, sources: &Sources, literals: &[&Site]) -> &Known {
        let o = &sources.outline;
        let asked: Vec<(Arc<str>, u32)> = literals.iter().map(|s| (s.file.clone(), s.start)).collect();
        // What is known is of this reading, or was moved by every revision
        // made since one it is made from by edits, and the elements are
        // those it was found among.
        let follows = self.followed == Some((sources.origin, sources.edits))
            && (self.reading == sources.reading
                || self.shape.len() == o.written.len() && self.shape.iter().zip(&o.written).all(|(s, w)| same(s, w)));
        let read_again = !follows;
        self.reading = sources.reading;
        self.followed = Some((sources.origin, sources.edits));
        if read_again {
            self.shape = o.written.iter().map(shape).collect();
            self.placed = placed(o);
            let mut sets = LiteralSets::default();
            let mut users: Vec<Vec<usize>> = Vec::new();
            for (i, w) in o.written.iter().enumerate() {
                for d in w.props.iter().filter_map(|f| f.derived.as_deref()) {
                    for &id in sets.of(d).iter() {
                        let id = id as usize;
                        if users.len() <= id {
                            users.resize_with(id + 1, Vec::new);
                        }
                        if users[id].last() != Some(&i) {
                            users[id].push(i);
                        }
                    }
                }
            }
            self.users = sets.sites.into_iter().zip(users).collect();
        }
        if read_again || self.asked != asked {
            self.spans = spans_of(o, literals);
            self.asked = asked;
        }
        self
    }

    /// `revision` was sent: what is known is moved by it, where it is an
    /// edit that rewrites a literal placed as another literal, or one that
    /// changes no text, and is otherwise found again from the next reading.
    pub fn revised(&mut self, revision: &Revision) {
        let Some((origin, edits)) = self.followed else { return };
        self.followed = match revision {
            Revision::Edit(edit) if self.rewrites(edit) => {
                self.moved(edit);
                Some((origin, edits + 1))
            }
            Revision::Close | Revision::Commit => Some((origin, edits + 1)),
            _ => None,
        };
    }

    /// Whether `edit` rewrites a literal placed, and only it, as another
    /// literal on the same line.
    fn rewrites(&self, edit: &SourceEdit) -> bool {
        let placed = self.placed.iter().any(|(s, _)| s.file == edit.file && (s.start, s.end) == (edit.start, edit.end));
        placed && is_literal(&edit.was) && is_literal(&edit.now)
    }

    /// Every literal known of, moved by `edit`.
    fn moved(&mut self, edit: &SourceEdit) {
        let after = |file: &Arc<str>, start: u32| {
            let delta = edit.now.len() as i64 - (edit.end - edit.start) as i64;
            match *file == edit.file && start >= edit.end && start != edit.start {
                true => (start as i64 + delta) as u32,
                false => start,
            }
        };
        for (s, _) in &mut self.placed {
            *s = s.after(edit);
        }
        for (s, _) in &mut self.spans {
            *s = s.after(edit);
        }
        for (file, start) in &mut self.asked {
            *start = after(file, *start);
        }
        self.users = std::mem::take(&mut self.users).into_iter().map(|((file, start), u)| ((file.clone(), after(&file, start)), u)).collect();
    }

    /// How many elements of `o` each of `leaves` is a leaf of a property
    /// of, besides element `but` and those it is inside: an instance that
    /// passed a literal down to it as a prop is the same use, seen from the
    /// caller.
    fn others(&self, o: &Outline, but: Option<usize>, leaves: &[Site]) -> Vec<usize> {
        let inside: Vec<usize> = but.map(|b| o.ancestry(b).collect()).unwrap_or_default();
        leaves
            .iter()
            .map(|l| {
                let users = self.users.get(&(l.file.clone(), l.start));
                users.map_or(0, |users| users.iter().filter(|i| !inside.contains(i)).count())
            })
            .collect()
    }
}

/// What [`Known`] holds of an element as written: its name, its file and
/// line, and its parent.
type Shape = (Arc<str>, Arc<str>, u32, Option<u32>);

fn shape(w: &Written) -> Shape {
    (w.name.clone(), w.file.clone(), w.line, w.parent)
}

fn same((name, file, line, parent): &Shape, w: &Written) -> bool {
    *name == w.name && *file == w.file && *line == w.line && *parent == w.parent
}

/// The literals each part of a document's derivations can be changed by,
/// as [`Derived::literals`] finds them, worked out once a part: a part
/// shared by many, a palette's colour or a list a loop reads from, is
/// shared by every property made of it, and walking it again for each
/// would cost as much as the document is big for every one of them.
#[derive(Default)]
struct LiteralSets {
    /// Each literal met, by where it is written, numbered as `sites` lists it.
    ids: HashMap<(Arc<str>, u32), u32>,
    sites: Vec<(Arc<str>, u32)>,
    /// Each part's literals, by number, ascending.
    of: HashMap<*const Derived, Rc<[u32]>>,
}

impl LiteralSets {
    fn of(&mut self, d: &Derived) -> Rc<[u32]> {
        if let Some(set) = self.of.get(&(d as *const Derived)) {
            return set.clone();
        }
        let set: Rc<[u32]> = match &d.how {
            How::Literal(site) | How::Word { at: site, .. } => {
                let next = self.sites.len() as u32;
                let id = *self.ids.entry((site.file.clone(), site.start)).or_insert_with(|| {
                    self.sites.push((site.file.clone(), site.start));
                    next
                });
                Rc::from([id])
            }
            _ => {
                let parts: Vec<Rc<[u32]>> = d.parts.iter().map(|p| self.of(p)).filter(|s| !s.is_empty()).collect();
                match parts.len() {
                    0 => Rc::from([]),
                    1 => parts[0].clone(),
                    _ => {
                        let mut all: Vec<u32> = parts.iter().flat_map(|s| s.iter().copied()).collect();
                        all.sort_unstable();
                        all.dedup();
                        Rc::from(all)
                    }
                }
            }
        };
        self.of.insert(d, set.clone());
        set
    }
}

/// What a page shows of one value's derivation, and the literals in it.
#[derive(Clone, Debug, Default)]
pub struct Tree {
    /// Every literal the value was made of, each once, in the order the
    /// tree first shows them.
    pub leaves: Vec<Site>,
    /// What each of `leaves` that is a literal was written for, by every
    /// use of it, which an edit of it keeps; and of each that names a
    /// material, the names it could be instead.
    kinds: Vec<Leaf>,
    /// The tree, as the page draws it.
    pub made: Vec<Made>,
}

impl Tree {
    /// The tree of `d`, of the outline `o` whose literals are `placed`: from
    /// `d` itself when `whole`, and otherwise from its parts, which a page
    /// that says where `d` is written does.
    ///
    /// A literal says how many elements but `element`, and those it is inside,
    /// it reaches.
    pub fn of(d: &Arc<Derived>, whole: bool, o: &Outline, known: &Known, element: Option<usize>) -> Tree {
        let leaves = leaves(d);
        let named = materials_named(d);
        let words = words(d);
        let kinds = leaves
            .iter()
            .map(|l| match named.iter().find(|(s, _)| s.same_literal(l)) {
                Some((_, names)) => Leaf::Material(names.clone()),
                None => {
                    let place = known.placed.iter().find(|(s, _)| s.same_literal(l)).expect("every literal of a use is placed").1;
                    match (words.iter().find(|(w, _)| w.same_literal(l)), place) {
                        (Some((_, bound)), Place::Word(words)) => {
                            Leaf::Word(words.iter().copied().filter(|w| !bound.iter().any(|b| **b == **w)).collect())
                        }
                        (Some(_), _) => Leaf::Word(Vec::new()),
                        (None, _) => Leaf::Literal(place, known.spans.iter().find(|(s, _)| s.same_literal(l)).map(|(_, span)| *span)),
                    }
                }
            })
            .collect();
        let others = known.others(o, element, &leaves);
        let made = made_of(d, whole, &leaves, &others);
        Tree { leaves, kinds, made }
    }

    /// Every literal held, moved by `edit`.
    pub fn after(&mut self, edit: &SourceEdit) {
        for s in &mut self.leaves {
            *s = s.after(edit);
        }
    }

    /// How leaf `i` is edited.
    fn editor(&self, i: usize) -> Editor {
        match &self.kinds[i] {
            Leaf::Literal(place, span) => editor(&Literal::read(&self.leaves[i].text), *place, *span),
            Leaf::Material(names) => {
                let at = names.iter().position(|n| **n == *self.leaves[i].text);
                Editor::Name(at.expect("a material is named by a name in scope"))
            }
            // A word its place does not take is the check's to say, and is
            // left as it is.
            Leaf::Word(words) => match words.iter().position(|w| *w == &*self.leaves[i].text) {
                Some(at) => Editor::Name(at),
                None => Editor::None,
            },
        }
    }

    /// What leaf `i`, a material's name or a word, could be named instead.
    fn names(&self, i: usize) -> Vec<&str> {
        match &self.kinds[i] {
            Leaf::Material(names) => names.iter().map(|n| &**n).collect(),
            Leaf::Word(words) => words.clone(),
            Leaf::Literal(..) => panic!("a literal is not named"),
        }
    }
}

/// Which literal of a tree a page's first sliders rewrite, and where they
/// stand.
#[derive(Default)]
pub struct Chooser {
    /// The literal asked for, held where it is written and moved by the
    /// page's own edits, so a scene that orders its leaves otherwise keeps
    /// it; `None` until one is, which leaves it to [`Chooser::chosen`].
    asked: Option<Site>,
    /// Where the colour sliders are, which the colour is made from, kept so
    /// a grey keeps the hue it had.
    lch: [f32; 3],
    /// The chosen number's range, by the literal it was set for, kept
    /// while the slider moves it so the range does not move under the drag.
    range: Option<(Site, f32, f32)>,
}

impl Chooser {
    /// Ask for nothing: a new value is shown.
    pub fn forget(&mut self) {
        self.asked = None;
    }

    /// Ask for leaf `leaf` of `tree`.
    pub fn ask(&mut self, tree: &Tree, leaf: usize) {
        self.asked = Some(tree.leaves[leaf].clone());
    }

    /// The literal the first sliders rewrite, by its index in the leaves: the
    /// one asked for, while it is one of them, or else `prefer`, or else the
    /// first with sliders, or else the first that can be edited at all.
    ///
    /// A boolean comes after any slider, since a condition is less often what
    /// is being tuned than what it chose.
    pub fn chosen(&self, tree: &Tree, prefer: Option<&Site>) -> Option<usize> {
        let at = |s: &Site| tree.leaves.iter().position(|l| l.same_literal(s));
        self.asked
            .as_ref()
            .and_then(at)
            .or_else(|| prefer.and_then(at))
            .or_else(|| (0..tree.leaves.len()).find(|i| tree.editor(*i).sliders() > 0))
            .or_else(|| (0..tree.leaves.len()).find(|i| !matches!(tree.editor(*i), Editor::None)))
    }

    /// Start the sliders from the chosen literal, where they did not write
    /// it: a new value or a new choice, or an edit in an editor.
    pub fn follow(&mut self, tree: &Tree, prefer: Option<&Site>) {
        let Some(i) = self.chosen(tree, prefer) else { return };
        let site = &tree.leaves[i];
        let number = match tree.editor(i) {
            Editor::Colour(v) => {
                if v != lch_hex(self.lch) {
                    self.lch = lch_of(Color::hex(v));
                }
                return;
            }
            Editor::Number { value, unit, whole, fraction, span } => (value, unit, whole, fraction, span),
            Editor::Flag(_) | Editor::Name(_) | Editor::None => return,
        };
        let (value, unit, whole, fraction, span) = number;
        let keep = self.range.as_ref().is_some_and(|(at, lo, hi)| at.same_literal(site) && (*lo..=*hi).contains(&value));
        if !keep {
            let (lo, hi) = range(value, unit, whole, fraction, span);
            self.range = Some((site.clone(), lo, hi));
        }
    }

    /// How many of the page's first sliders are the chosen literal's.
    pub fn sliders(&self, tree: &Tree, prefer: Option<&Site>) -> usize {
        self.chosen(tree, prefer).map_or(0, |i| tree.editor(i).sliders())
    }

    /// The chosen literal's slider `i` moved to `normalized`: what it is
    /// written as now, and the edit, if it changes what is written.
    pub fn set(&mut self, tree: &Tree, prefer: Option<&Site>, i: usize, normalized: f32) -> Option<(Literal, SourceEdit)> {
        let n = normalized.clamp(0.0, 1.0);
        let chosen = self.chosen(tree, prefer).expect("a literal has sliders only when chosen");
        let site = &tree.leaves[chosen];
        // What is moved stays chosen, though the edit makes another the one
        // preferred or reorders the tree.
        self.asked = Some(site.clone());
        let new = match tree.editor(chosen) {
            Editor::Colour(_) => {
                self.lch[i] = n * LCH[i].2;
                Literal::Colour(lch_hex(self.lch))
            }
            Editor::Number { unit, whole, .. } => {
                let (_, lo, hi) = self.range.as_ref().expect("a number's range is set when it is chosen");
                let v = lo + n * (hi - lo);
                match whole {
                    true => Literal::Int(v.round() as i64),
                    false => Literal::Num(step(v, &site.text), unit),
                }
            }
            Editor::Flag(_) | Editor::Name(_) | Editor::None => unreachable!("no sliders"),
        };
        let text = new.write(&site.text);
        if text == *site.text {
            return None;
        }
        let edit = site.edit(text);
        Some((new, edit))
    }

    /// The chosen literal, a boolean, set to `on`: the edit, if it changes
    /// what is written.
    pub fn flag(&mut self, tree: &Tree, prefer: Option<&Site>, on: bool) -> Option<SourceEdit> {
        let i = self.chosen(tree, prefer)?;
        let Editor::Flag(was) = tree.editor(i) else { panic!("a page sets a flag only of a boolean") };
        let site = &tree.leaves[i];
        self.asked = Some(site.clone());
        if was == on {
            return None;
        }
        Some(site.edit(Literal::Bool(on).write(&site.text)))
    }

    /// The chosen part, a material's name or a word, named `i`th of
    /// [`Shown::names`] instead: the edit, if it changes what is written.
    pub fn name(&mut self, tree: &Tree, prefer: Option<&Site>, i: usize) -> Option<SourceEdit> {
        let at = self.chosen(tree, prefer)?;
        let name = tree.names(at)[i];
        let site = &tree.leaves[at];
        self.asked = Some(site.clone());
        if *site.text == *name {
            return None;
        }
        Some(site.edit(name.to_string()))
    }

    /// Everything held, moved by `edit`.
    pub fn after(&mut self, edit: &SourceEdit) {
        if let Some(asked) = &mut self.asked {
            *asked = asked.after(edit);
        }
        if let Some((at, ..)) = &mut self.range {
            *at = at.after(edit);
        }
    }

    /// What the chosen literal's controls show.
    pub fn shown(&self, tree: &Tree, prefer: Option<&Site>) -> Shown {
        let chosen = self.chosen(tree, prefer);
        let mut shown = Shown { chosen, ..Shown::default() };
        match chosen.map(|i| (i, tree.editor(i))) {
            Some((_, Editor::Colour(_))) => {
                for (i, (label, unit, hi)) in LCH.iter().enumerate() {
                    let unit = unit.to_string();
                    shown.sliders.push(Slider { label: label.to_string(), unit, lo: 0.0, hi: *hi, literal: true, at: self.lch[i] / hi });
                }
            }
            Some((i, Editor::Number { value, unit, .. })) => {
                let (_, lo, hi) = self
                    .range
                    .clone()
                    .filter(|(at, ..)| at.same_literal(&tree.leaves[i]))
                    .expect("a number's range is set when it is chosen");
                let at = ((value - lo) / (hi - lo)).clamp(0.0, 1.0);
                shown.sliders.push(Slider { label: "VALUE".into(), unit: unit.as_str().into(), lo, hi, literal: true, at });
            }
            Some((_, Editor::Flag(on))) => shown.flag = Some(on),
            Some((i, Editor::Name(at))) => {
                shown.names = tree.names(i).into_iter().map(str::to_string).collect();
                shown.named = Some(at);
            }
            Some((_, Editor::None)) | None => {}
        }
        shown
    }
}

/// One of the values a page lists, each a switch that chooses it.
#[derive(Clone, PartialEq, Debug)]
pub struct Line {
    /// What it is called: a rig field, a property.
    pub name: String,
    /// The literal it is written as, or what it came to where it is not
    /// one.
    pub value: String,
    /// Whether the document writes it, rather than the prelude.
    pub written: bool,
}

/// What a page lists the value `d` as: a literal as it is written, and
/// anything else as what it came to.
pub fn listed(d: &Derived) -> String {
    match d.how {
        How::Literal(_) | How::Word { .. } => d.written.to_string(),
        _ => rounded(&d.value),
    }
}

/// What a derivation says a value came to, as a page shows it: a number,
/// which it says exactly, to thousandths, as each in a list, a tuple or a
/// colour's channels, and anything else as it says.
pub fn rounded(value: &str) -> String {
    let each = |xs: &[fairlightui_lang::ast::Expr]| -> Vec<String> {
        xs.iter().map(|x| rounded(&value[x.span.start..x.span.end])).collect()
    };
    match parse_expr(value).map(|e| e.kind) {
        Ok(ExprKind::Num(v, u)) => format!("{}{}", format_num(v), u.as_str()),
        Ok(ExprKind::Unary("-", x)) if let ExprKind::Num(v, u) = x.kind => format!("-{}{}", format_num(v), u.as_str()),
        Ok(ExprKind::List(xs)) => format!("[{}]", each(&xs).join(", ")),
        Ok(ExprKind::Tuple(xs)) => format!("({})", each(&xs).join(", ")),
        Ok(ExprKind::Call(f, xs)) => format!("{}({})", f.0, each(&xs).join(", ")),
        _ => value.to_string(),
    }
}

/// The literal a value's own slider moves, and the slider's span: the literal
/// chosen in the tree the value is of, where it is a number that feeds the
/// value through an operator or a function, and the value is a number with a
/// span.
///
/// A value its literal is as it is needs no slider but the literal's; nor does
/// one the literal is not of, one of a pair whose other the literal makes.
pub fn solved(d: &Derived, tree: &Tree, chooser: &Chooser, span: Option<(f32, f32)>) -> Option<(Site, (f32, f32))> {
    let site = &tree.leaves[chooser.chosen(tree, None)?];
    if !matches!(Literal::read(&site.text), Literal::Int(_) | Literal::Num(..)) {
        return None;
    }
    if !d.literals().iter().any(|s| s.same_literal(site)) {
        return None;
    }
    let mut as_is = Vec::new();
    read_as_is(d, &mut as_is);
    if as_is.iter().any(|s| s.same_literal(site)) {
        return None;
    }
    replay::quantity(d)?;
    Some((site.clone(), span?))
}

/// The value `d`'s own slider, named `label`, across `(lo, hi)`, where `d`
/// is now.
pub fn own_slider(label: &str, d: &Derived, (lo, hi): (f32, f32)) -> Slider {
    let (now, unit) = replay::quantity(d).expect("a value with a slider of its own is a number");
    Slider { label: label.to_uppercase(), unit: unit.as_str().into(), lo, hi, literal: true, at: ((now - lo) / (hi - lo)).clamp(0.0, 1.0) }
}

/// The edit the value `d`'s own slider, across `(lo, hi)`, moved to
/// `normalized`, makes of the literal at `site`: written as what makes `d`
/// come to there, or as near as it comes, if that changes what is written.
///
/// A number is written to as few places as keep what `d` comes to within a
/// ten-thousandth of the slider of where the solve put it, and never fewer
/// than the slider's own steps, or else exactly: a literal `d` multiplies
/// by a thousand is written finer than one it adds.
pub fn solve_edit(d: &Derived, site: &Site, (lo, hi): (f32, f32), normalized: f32) -> Option<SourceEdit> {
    let target = lo + normalized.clamp(0.0, 1.0) * (hi - lo);
    let x = replay::solve(d, site, target)?;
    let new = match Literal::read(&site.text) {
        Literal::Int(_) => Literal::Int(x.round() as i64),
        Literal::Num(_, unit) => {
            let made = |v: f32| replay::replay(d, site, &Value::Num(v, unit.valued())).and_then(|v| v.quantity()).map(|(y, _)| y);
            let solved = made(x).expect("a solve lands where the replay makes a number");
            let fine = (Literal::decimals(&site.text).max(3)..=9)
                .map(|n| to_places(x, n))
                .find(|v| made(*v).is_some_and(|y| (y - solved).abs() <= (hi - lo) * 1e-4));
            Literal::Num(fine.unwrap_or(x), unit)
        }
        other => unreachable!("a number is solved for, not {other:?}"),
    };
    let text = new.write(&site.text);
    (text != *site.text).then(|| site.edit(text))
}

/// `v` rounded to the slider's steps, of a thousandth, or as finely as
/// `written` was, so that a slider let go where it was taken writes what
/// was there.
pub fn step(v: f32, written: &str) -> f32 {
    to_places(v, Literal::decimals(written).max(3))
}

/// `v` rounded to `n` places after the point.
fn to_places(v: f32, n: usize) -> f32 {
    let scale = 10f64.powi(n as i32);
    ((v as f64 * scale).round() / scale) as f32
}

// -- colour ----------------------------------------------------------------

const WHITE: [f32; 3] = [0.950_47, 1.0, 1.088_83];

/// CIE L*a*b* of a linear sRGB colour, D65.
pub fn lab(c: Color) -> [f32; 3] {
    let x = 0.412_456_4 * c.r + 0.357_576_1 * c.g + 0.180_437_5 * c.b;
    let y = 0.212_672_9 * c.r + 0.715_152_2 * c.g + 0.072_175 * c.b;
    let z = 0.019_333_9 * c.r + 0.119_192 * c.g + 0.950_304_1 * c.b;
    let f = |t: f32| if t > 216.0 / 24389.0 { t.cbrt() } else { (24389.0 / 27.0 * t + 16.0) / 116.0 };
    let (fx, fy, fz) = (f(x / WHITE[0]), f(y / WHITE[1]), f(z / WHITE[2]));
    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

/// Linear sRGB of a CIE L*a*b* colour, unclamped.
fn from_lab([l, a, b]: [f32; 3]) -> [f32; 3] {
    let fy = (l + 16.0) / 116.0;
    let (fx, fz) = (fy + a / 500.0, fy - b / 200.0);
    let inv = |t: f32| if t.powi(3) > 216.0 / 24389.0 { t.powi(3) } else { (116.0 * t - 16.0) * 27.0 / 24389.0 };
    let (x, y, z) = (inv(fx) * WHITE[0], inv(fy) * WHITE[1], inv(fz) * WHITE[2]);
    [
        3.240_454_2 * x - 1.537_138_5 * y - 0.498_531_4 * z,
        -0.969_266 * x + 1.876_010_8 * y + 0.041_556 * z,
        0.055_643_4 * x - 0.204_025_9 * y + 1.057_225_2 * z,
    ]
}

/// L*, C* and h of a colour.
fn lch_of(c: Color) -> [f32; 3] {
    let [l, a, b] = lab(c);
    [l, (a * a + b * b).sqrt(), b.atan2(a).to_degrees().rem_euclid(360.0)]
}

/// The literal nearest L*, C* and h that is reflectance: the chroma given
/// up first, so the lightness and hue asked for are kept as far as there is
/// a colour with them.
fn lch_hex([l, c, h]: [f32; 3]) -> u32 {
    let rgb = |c: f32| {
        let (a, b) = (c * h.to_radians().cos(), c * h.to_radians().sin());
        from_lab([l, a, b])
    };
    let fits = |v: [f32; 3]| v.iter().all(|x| (-1e-4..=1.0 + 1e-4).contains(x));
    let mut v = rgb(c);
    if !fits(v) {
        let (mut lo, mut hi) = (0.0, c);
        for _ in 0..24 {
            let mid = (lo + hi) / 2.0;
            if fits(rgb(mid)) { lo = mid } else { hi = mid }
        }
        v = rgb(lo);
    }
    let colour = Color::linear(v[0].clamp(0.0, 1.0), v[1].clamp(0.0, 1.0), v[2].clamp(0.0, 1.0), 1.0);
    let [r, g, b, _] = colour.to_srgb8();
    let hex = ((r as u32) << 16) | ((g as u32) << 8) | b as u32;
    match Albedo::coerced(Color::hex(hex)).1 {
        Some(out) => out.nearest,
        None => hex,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_rounds_a_number_alone_or_in_a_list_and_nothing_else() {
        assert_eq!(rounded("0.1234567"), "0.123");
        assert_eq!(rounded("-0.1234567px"), "-0.123px");
        assert_eq!(rounded("[3, -0.1234567, [0.5, #336699]]"), "[3, -0.123, [0.5, #336699]]");
        assert_eq!(rounded("(0.1234567px, 10px)"), "(0.123px, 10px)");
        assert_eq!(rounded("linear_rgb(0.033104766, 6, 0.31854677)"), "linear_rgb(0.033, 6, 0.319)");
        assert_eq!(rounded("[linear_rgb(0.0331, 0, 1), #336699]"), "[linear_rgb(0.033, 0, 1), #336699]");
        assert_eq!(rounded("albedo #336699 emission 0.1 0.2 0.3"), "albedo #336699 emission 0.1 0.2 0.3");
    }

    #[test]
    fn a_literal_survives_the_trip_through_lch() {
        for hex in [0x1d1d1d, 0x7f7f7f, 0xf33535, 0x357bf3, 0x35c944, 0x000000, 0xf3f3f3] {
            assert_eq!(lch_hex(lch_of(Color::hex(hex))), hex, "#{hex:06x}");
        }
    }

    #[test]
    fn a_grey_has_no_chroma_and_white_is_the_ceiling() {
        let [l, c, _] = lch_of(Color::hex(0x7f7f7f));
        assert!((l - 53.2).abs() < 0.2, "{l}");
        assert!(c < 0.01, "{c}");
        // Past what reflectance allows, the nearest that is.
        assert_eq!(lch_hex([100.0, 0.0, 0.0]), 0xf3f3f3);
    }

    #[test]
    fn too_much_chroma_gives_up_chroma_and_keeps_the_lightness() {
        let hex = lch_hex([50.0, 150.0, 30.0]);
        let [l, c, _] = lch_of(Color::hex(hex));
        assert!((l - 50.0).abs() < 1.0, "{l}");
        assert!(c < 150.0 && c > 40.0, "{c}");
    }

    #[test]
    fn a_numbers_slider_spans_what_the_number_is_for() {
        assert_eq!(range(0.66, Unit::None, false, false, None), (0.0, 1.0), "a fraction stays one");
        assert_eq!(range(0.0, Unit::None, false, false, None), (0.0, 1.0));
        assert_eq!(range(23.0, Unit::Deg, false, false, None), (0.0, 360.0), "a hue goes round");
        assert_eq!(range(1.5, Unit::None, false, false, None), (0.0, 3.0));
        assert_eq!(range(1.0, Unit::None, true, false, None), (0.0, 2.0), "a whole one is no fraction");
        assert_eq!(range(1.0, Unit::None, true, true, None), (0.0, 1.0), "unless one is wanted");
        assert_eq!(range(1.5, Unit::None, false, true, None), (0.0, 1.0));
        assert_eq!(range(20.0, Unit::Px, false, false, None), (0.0, 40.0));
        assert_eq!(range(-2.0, Unit::None, false, false, None), (-4.0, 4.0));
    }

    /// What [`Known`] holds of a document's literals, opened to be edited,
    /// and how it follows the edits sent to it.
    mod known {
        use super::*;
        use fairlightui_core::text::FixedMetrics;
        use fairlightui_lang::{Document, Hosted};

        const DOC: &str = "lighting { key_azimuth = -35deg; key_elevation = 22deg }\nlet n = 2\nscene {\n  size = (100px, 40px)\n  row { for i in 0 .. n { stack { w = 10px + 2px; h = 10px } } }\n}\n";

        struct Followed {
            hosted: Hosted,
            known: Known,
        }

        impl Followed {
            fn open(name: &str) -> Followed {
                let d = std::env::temp_dir().join(format!("fairlightui-known-{}-{name}", std::process::id()));
                std::fs::create_dir_all(&d).unwrap();
                let path = d.join("doc.fui");
                std::fs::write(&path, DOC).unwrap();
                let mut hosted = Hosted::new(Document::open(&path).unwrap_or_else(|e| panic!("{e}")));
                hosted.set_sources(true);
                let mut f = Followed { hosted, known: Known::default() };
                f.read();
                f
            }

            fn sources(&mut self) -> Arc<Sources> {
                self.hosted.frame(0.0, &mut FixedMetrics::default()).sources.expect("asked for")
            }

            /// The newest scene read, with every literal spanned; and
            /// whether what was known was moved into it rather than found
            /// again, which keeps the elements it was found among.
            fn read(&mut self) -> bool {
                let sources = self.sources();
                let all: Vec<Site> = self.known.placed.iter().map(|(s, _)| s.clone()).collect();
                let all: Vec<&Site> = all.iter().collect();
                self.known.of(&sources, &all);
                !Arc::ptr_eq(&self.known.shape[0].0, &sources.outline.written[0].name)
            }

            /// What a page that never saw an edit knows of the newest scene.
            fn fresh(&mut self) -> Known {
                let sources = self.sources();
                let mut k = Known::default();
                k.of(&sources, &[]);
                k
            }

            fn send(&mut self, revision: Revision) {
                self.known.revised(&revision);
                let _ = self.hosted.revise(revision);
            }

            /// The literal written `text`, as known.
            fn site(&self, text: &str) -> Site {
                self.known.placed.iter().map(|(s, _)| s.clone()).find(|s| &*s.text == text).expect("placed")
            }
        }

        fn same(a: &Known, b: &Known) {
            assert_eq!(a.placed, b.placed);
            let users = |k: &Known| {
                let mut u: Vec<_> = k.users.iter().map(|((f, s), u)| (f.to_string(), *s, u.clone())).collect();
                u.sort();
                u
            };
            assert_eq!(users(a), users(b));
        }

        #[test]
        fn a_literal_rewritten_as_another_moves_what_is_known() {
            let mut f = Followed::open("rewritten");
            // Longer, so every literal after it moves.
            let azimuth = f.site("-35deg");
            f.send(Revision::Edit(azimuth.edit("-140deg")));
            let width = f.site("2px");
            f.send(Revision::Edit(width.edit("3px")));
            f.send(Revision::Close);
            assert!(f.read(), "moved, not found again");
            let fresh = f.fresh();
            same(&f.known, &fresh);
            // And what is spanned of it too.
            assert_eq!(f.known.spans.iter().find(|(s, _)| &*s.text == "-140deg").map(|(_, r)| *r), fresh_spans(&mut f, "-140deg"));
        }

        fn fresh_spans(f: &mut Followed, text: &str) -> Option<(f32, f32)> {
            let sources = f.sources();
            let k = f.fresh();
            let site = k.placed.iter().map(|(s, _)| s.clone()).find(|s| &*s.text == text).unwrap();
            spans_of(&sources.outline, &[&site]).first().map(|(_, r)| *r)
        }

        #[test]
        fn anything_else_has_it_found_again() {
            let mut f = Followed::open("else");
            // Text that is no literal.
            let file = f.site("-35deg").file;
            f.send(Revision::Edit(SourceEdit { file, start: 0, end: 0, was: "".into(), now: "// above\n".into() }));
            assert!(!f.read(), "an edit of no literal");
            let fresh = f.fresh();
            same(&f.known, &fresh);
            // An undo.
            f.send(Revision::Undo);
            assert!(!f.read(), "an undo");
            // A literal rewritten that builds other elements.
            let n = f.site("2");
            f.send(Revision::Edit(n.edit("3")));
            assert!(!f.read(), "a count of elements");
            let fresh = f.fresh();
            same(&f.known, &fresh);
            // And after that, a rewrite is followed again.
            let azimuth = f.site("-35deg");
            f.send(Revision::Edit(azimuth.edit("-30deg")));
            assert!(f.read());
        }
    }

    #[test]
    fn a_slider_steps_as_finely_as_the_number_was_written() {
        assert_eq!(step(0.886_9, "0.8869"), 0.886_9, "kept, not rounded to 0.887");
        assert_eq!(step(0.613_4, "0.5"), 0.613);
        assert_eq!(step(20.25, "20px"), 20.25);
    }
}
