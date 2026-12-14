//! The finish page: pick a surface in the scene, and change what it is made
//! of where it was written.
//!
//! A click on the canvas finds the topmost thing drawn there and holds it by
//! its node's [`Key`], which a reload keeps. The scene says where that
//! node's `finish` was written ([`Sources`](fairlightui_core::source::Sources)): the literal its albedo was,
//! through however many names, and its material's definition. A slider moved
//! on the page is turned into a [`SourceEdit`] of one of those literals,
//! which the app makes in the file and reloads, and the next scene shows.
//!
//! Until that scene arrives the page holds what it sent: the literals it
//! rewrote, moved by its own edits, and the values it asked for. A scene
//! built before the last edit says nothing new and is not read for the pick.
//!
//! What the finish was made of is shown as a tree, down to every literal
//! that fed it, through names, lists, loops, a component's props and the
//! prelude's theme. Any of those literals can be chosen, and the page's
//! first sliders rewrite the one chosen: a colour by its lightness, chroma
//! and hue, a number across a range about its value. The albedo's literal,
//! when it is one, is chosen until another is.
//!
//! The edits are drafts: the app draws them at once and writes them only
//! when the page's COMMIT asks it to. Its UNDO, REDO and REVERT are
//! revisions the app makes too, and the page reads what they did from the
//! scene after them; see [`Revision`].

use std::sync::Arc;

use fairlightui_core::color::{Brush, Color};
use fairlightui_core::display::Cmd;
use fairlightui_core::finish::Finish;
use fairlightui_core::geom::Point;
use fairlightui_core::hit::drawn_at;
use fairlightui_core::material::Material;
use fairlightui_core::node::Key;
use fairlightui_core::paint_kind::Albedo;
use fairlightui_core::scene::Scene;
use fairlightui_core::source::{Derived, Drafted, How, MaterialSource, Outline, Revision, Site, SourceEdit};
use fairlightui_lang::literal::{self, Literal, Place, placed};
use fairlightui_lang::schema::{self, Prop, Want};
use fairlightui_lang::unit::Unit;

/// A material field the page can move, and how its slider shows it.
///
/// What the language says of the field, that it is a fraction from 0 to 1,
/// a length, or a whole number, is read from `schema::MATERIAL` and
/// `schema::MATERIAL_FRACTIONS`; what is here is only the page's: its label,
/// and where a slider over a field that is not a fraction runs.
pub struct Field {
    pub prop: Prop,
    pub label: &'static str,
    /// The slider's ends, of a field that is not a fraction.
    span: Option<(f32, f32)>,
    /// The unit the slider shows of a number with none: a stretch is a
    /// multiple.
    shown: &'static str,
}

const fn fraction(prop: Prop, label: &'static str) -> Field {
    Field { prop, label, span: None, shown: "" }
}

const fn span(prop: Prop, label: &'static str, lo: f32, hi: f32) -> Field {
    Field { prop, label, span: Some((lo, hi)), shown: "" }
}

impl Field {
    /// The field's name, as the `materials` block writes it.
    pub fn name(&self) -> &'static str {
        self.prop.name()
    }

    /// What the field wants.
    fn want(&self) -> Want {
        let spec = schema::MATERIAL.iter().find(|p| p.name == self.prop);
        spec.unwrap_or_else(|| panic!("`{}` is a material field", self.name())).want
    }

    /// Where the slider runs: from 0 to 1 for a fraction, and over the
    /// page's span for any other.
    pub fn bounds(&self) -> (f32, f32) {
        match (schema::MATERIAL_FRACTIONS.contains(&self.prop), self.span) {
            (true, None) => (0.0, 1.0),
            (false, Some(span)) => span,
            (true, Some(_)) => panic!("`{}` is a fraction, from 0 to 1, and is given a span", self.name()),
            (false, None) => panic!("`{}` is not a fraction, and is given no span", self.name()),
        }
    }

    /// Whether the field is a whole number.
    pub fn whole(&self) -> bool {
        self.want() == Want::Int
    }

    /// The unit the slider shows.
    pub fn unit(&self) -> &'static str {
        match self.want() {
            Want::Length => "px",
            _ => self.shown,
        }
    }
}

/// Every numeric material field, with the ranges the finish editor gives
/// those that are not fractions.
pub const FIELDS: [Field; 15] = [
    fraction(Prop::Roughness, "ROUGHNESS"),
    fraction(Prop::Metallic, "METALLIC"),
    fraction(Prop::Specular, "SPECULAR"),
    fraction(Prop::Anisotropy, "ANISOTROPY"),
    fraction(Prop::Clearcoat, "CLEARCOAT"),
    fraction(Prop::ClearcoatRoughness, "COAT ROUGHNESS"),
    fraction(Prop::Sheen, "SHEEN"),
    fraction(Prop::SheenRoughness, "SHEEN ROUGHNESS"),
    span(Prop::TextureScale, "TEXTURE SCALE", 1.0, 24.0),
    span(Prop::TextureRelief, "TEXTURE RELIEF", 0.0, 2.0),
    span(Prop::TextureTone, "TEXTURE TONE", 0.0, 0.5),
    span(Prop::TextureGloss, "TEXTURE GLOSS", 0.0, 0.5),
    Field { prop: Prop::TextureStretch, label: "TEXTURE STRETCH", span: Some((1.0, 64.0)), shown: "x" },
    fraction(Prop::TextureDetail, "TEXTURE DETAIL"),
    span(Prop::TextureSeed, "TEXTURE SEED", 0.0, 64.0),
];

/// The most lines the tree of what a finish was made of takes, past which
/// the rest is counted.
pub const MADE: usize = 10;

/// A colour literal's three sliders: CIE L*, C* and h, D65.
pub const LCH: [(&str, &str, f32); 3] = [("L*", "", 100.0), ("C*", "", 150.0), ("HUE", "deg", 360.0)];

/// What the page shows, all of it, so two equal ones draw the same.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct View {
    /// What was picked and where it is written, or what to do.
    pub title: String,
    pub picked: bool,
    /// The albedo as drawn, to show as a light.
    pub colour: Color,
    pub hex: String,
    /// Where the albedo is written, or why it cannot be changed.
    pub albedo: String,
    /// The albedo's L*, C* and h.
    pub lch: String,
    /// Its eight-bit sRGB and its linear value.
    pub readout: String,
    pub emission: String,
    pub material: String,
    /// How many edits are drafted and not yet written.
    pub drafted: String,
    /// What the finish was made of, a line a part.
    pub made: Vec<Made>,
    /// The literal the first sliders rewrite, by its index in the lines'
    /// [`Made::leaf`].
    pub chosen: Option<usize>,
    /// The chosen literal's sliders, then the material's.
    pub sliders: Vec<Slider>,
    /// The chosen literal, when it is a boolean: what it is.
    pub flag: Option<bool>,
    /// The chosen part, when it is a material named in a file: the names
    /// of the materials it could be, and which it is.
    pub names: Vec<String>,
    pub named: Option<usize>,
}

/// One line of the tree of what a finish was made of.
#[derive(Clone, PartialEq, Debug)]
pub struct Made {
    /// How far in it is: 0 for a part of the finish as written.
    pub depth: u32,
    /// The part as written.
    pub written: String,
    /// What it came to, or where a literal is written.
    pub note: String,
    /// For a literal, which: the page chooses it by this.
    pub leaf: Option<usize>,
}

/// One of the finish page's sliders.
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

#[derive(Clone, Debug)]
struct Pick {
    element: Arc<str>,
    at: Site,
    /// As drawn by the scene, then as the page last asked for.
    finish: Finish,
    albedo: Option<Site>,
    emission: Option<Site>,
    material: Option<(MaterialSource, Material)>,
    /// Every literal the finish was made of, each once, in the order the
    /// tree first shows them.
    leaves: Vec<Site>,
    /// What each of `leaves` that is a literal was written for, by every
    /// use of it, which an edit of it keeps; and of each that names a
    /// material, the names it could be instead.
    kinds: Vec<Leaf>,
    /// The tree, as the page draws it.
    made: Vec<Made>,
}

impl Pick {
    /// Every literal held, moved by `edit`.
    fn after(&mut self, edit: &SourceEdit) {
        self.at = self.at.after(edit);
        for s in [&mut self.albedo, &mut self.emission].into_iter().flatten().chain(&mut self.leaves) {
            *s = s.after(edit);
        }
        if let Some((m, _)) = &mut self.material {
            m.at = m.at.after(edit);
            for (_, _, s) in &mut m.fields {
                *s = s.after(edit);
            }
        }
    }

    /// The material fields the page can move, each with its index in the
    /// source's fields and its place in [`FIELDS`].
    fn fields(&self) -> Vec<(usize, &'static Field)> {
        let Some((m, _)) = &self.material else { return Vec::new() };
        m.fields
            .iter()
            .enumerate()
            .filter_map(|(i, (name, ..))| FIELDS.iter().find(|f| f.name() == &**name).map(|f| (i, f)))
            .collect()
    }

    /// The literal the first sliders rewrite, by its index in the leaves:
    /// `asked`, while it is one of them, or else the albedo's, or else the
    /// first with sliders, or else the first that can be edited at all. A
    /// boolean comes after any slider, since a finish's condition is less
    /// often what is being tuned than what it chose.
    fn chosen(&self, asked: Option<&Site>) -> Option<usize> {
        let at = |s: &Site| self.leaves.iter().position(|l| same(l, s));
        asked
            .and_then(at)
            .or_else(|| self.albedo.as_ref().and_then(at))
            .or_else(|| (0..self.leaves.len()).find(|i| self.editor(*i).sliders() > 0))
            .or_else(|| (0..self.leaves.len()).find(|i| !matches!(self.editor(*i), Editor::None)))
    }

    /// How leaf `i` is edited.
    fn editor(&self, i: usize) -> Editor {
        match &self.kinds[i] {
            Leaf::Literal(place) => editor(&Literal::read(&self.leaves[i].text), *place),
            Leaf::Material(names) => {
                let at = names.iter().position(|n| **n == *self.leaves[i].text);
                Editor::Name(at.expect("a material is named by a name in scope"))
            }
        }
    }
}

/// Whether two sites are the same literal.
fn same(a: &Site, b: &Site) -> bool {
    a.file == b.file && a.start == b.start
}

/// What one of the parts a finish was made of that the page can change is.
#[derive(Clone, Debug)]
enum Leaf {
    /// A literal, written for this place.
    Literal(Place),
    /// A material named where it is written, which could be any of these.
    Material(Vec<Arc<str>>),
}

/// How the page edits a literal or a material's name.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Editor {
    /// By its lightness, chroma and hue.
    Colour(u32),
    /// By a slider across its range: of whole numbers, or from 0 to 1 for
    /// a fraction.
    Number { value: f32, unit: Unit, whole: bool, fraction: bool },
    /// By a switch.
    Flag(bool),
    /// By the names of the materials in scope, this one now.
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

/// How a literal written for `place` is edited. A number written whole
/// where a fraction or a factor goes is not held to whole ones: the place
/// takes any, and `1` where a fraction goes is the end of one.
fn editor(l: &Literal, place: Place) -> Editor {
    let fraction = place == Place::Fraction;
    match *l {
        Literal::Colour(v) => Editor::Colour(v),
        Literal::Int(n) => {
            let whole = !matches!(place, Place::Fraction | Place::Number(Unit::None));
            Editor::Number { value: n as f32, unit: Unit::None, whole, fraction }
        }
        Literal::Num(value, unit) => Editor::Number { value, unit, whole: false, fraction },
        Literal::Bool(b) => Editor::Flag(b),
        Literal::Str(_) => Editor::None,
    }
}

/// The range a number's slider spans: an angle once round, a fraction
/// from nothing to one, as a lightness or a mix is; and otherwise from
/// nothing to twice it, or either side of nothing for a negative one, and
/// at least a whole one. A whole number's is whole numbers. A fraction's,
/// where one is wanted, is 0 to 1 whatever it is now.
fn range(value: f32, unit: Unit, whole: bool, fraction: bool) -> (f32, f32) {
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
        if let How::Material { at, names } = &d.how {
            out.push((at.clone(), names.clone()));
        }
        stack.extend(d.parts.iter().map(|p| &**p));
    }
    out
}

/// Every literal `d` was made of, and every material named, each once, in
/// the order a walk down it first reaches them; not the numbers a
/// material's definition writes, which are the material's sliders.
fn leaves(d: &Derived) -> Vec<Site> {
    fn walk(d: &Derived, out: &mut Vec<Site>) {
        if let How::Literal(site) | How::Material { at: site, .. } = &d.how
            && !out.iter().any(|l| same(l, site))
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

/// The tree of the parts of `d`, a line a part, the literals among them by
/// their index in `leaves`, at most [`MADE`] lines. A part reached twice is
/// shown once. A literal says where it is written, and how many other
/// elements, `others`, it is a leaf of too, since rewriting it changes them.
fn made_of(d: &Arc<Derived>, leaves: &[Site], others: &[usize]) -> Vec<Made> {
    struct Walk<'a> {
        out: Vec<Made>,
        leaves: &'a [Site],
        others: &'a [usize],
        seen: Vec<*const Derived>,
        cut: usize,
    }
    fn walk(w: &mut Walk<'_>, d: &Arc<Derived>, depth: u32) {
        let Walk { out, leaves, others, seen, cut } = w;
        if out.len() == MADE {
            *cut += 1;
            return;
        }
        let ptr = Arc::as_ptr(d);
        if seen.contains(&ptr) {
            out.push(Made { depth, written: d.written.to_string(), note: "as above".into(), leaf: None });
            return;
        }
        seen.push(ptr);
        let (note, leaf) = match &d.how {
            How::Literal(site) | How::Material { at: site, .. } => {
                let leaf = leaves.iter().position(|l| same(l, site)).expect("every literal is a leaf");
                let note = match others[leaf] {
                    0 => site.place(),
                    n => format!("{}, in {n} more", site.place()),
                };
                (note, Some(leaf))
            }
            How::Input => ("input".into(), None),
            _ if d.value == d.written => (String::new(), None),
            _ => (d.value.to_string(), None),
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
    // From its parts: the finish as written is the element's, which the
    // title says where to find, and what it came to is the swatch.
    let mut w = Walk { out: Vec::new(), leaves, others, seen: Vec::new(), cut: 0 };
    for p in &d.parts {
        walk(&mut w, p, 0);
    }
    if w.cut > 0 {
        w.out.push(Made { depth: 0, written: "...".into(), note: format!("{} more parts", w.cut), leaf: None });
    }
    w.out
}

/// How many elements of `o` each of `leaves` is a leaf of a property of,
/// besides element `but` and those it is inside: an instance that passed a
/// literal down to it as a prop is the same use, seen from the caller.
fn others(o: &Outline, but: Option<usize>, leaves: &[Site]) -> Vec<usize> {
    let mut counts = vec![0; leaves.len()];
    let inside: Vec<usize> = but.map(|b| o.ancestry(b).collect()).unwrap_or_default();
    for (_, w) in o.written.iter().enumerate().filter(|(i, _)| !inside.contains(i)) {
        let mut found = vec![false; leaves.len()];
        for d in w.props.iter().filter_map(|f| f.derived.as_deref()) {
            for site in d.literals() {
                if let Some(at) = leaves.iter().position(|l| same(l, site)) {
                    found[at] = true;
                }
            }
        }
        for (c, f) in counts.iter_mut().zip(found) {
            *c += f as usize;
        }
    }
    counts
}

#[derive(Default)]
pub struct Picker {
    key: Option<Key>,
    pick: Option<Pick>,
    /// The literal asked for, held where it is written and moved by the
    /// page's own edits, so a scene that orders its leaves otherwise keeps
    /// it; `None` until one is, which leaves it to [`Pick::chosen`].
    asked: Option<Site>,
    /// Where the colour sliders are, which the colour is made from, kept so
    /// a grey keeps the hue it had.
    lch: [f32; 3],
    /// The chosen number's range, by the literal it was set for, kept
    /// while the slider moves it so the range does not move under the drag.
    range: Option<(Site, f32, f32)>,
    /// How many revisions have been sent.
    sent: u64,
    /// Where the app's drafts stood, as of the last scene built after
    /// everything sent.
    drafted: Drafted,
}

impl Picker {
    /// Pick the topmost thing drawn at `p`, in the scene's own units.
    pub fn pick(&mut self, scene: &Scene, p: Point) {
        self.choose(scene, drawn_at(&scene.display, p).and_then(Cmd::key));
    }

    /// Pick the node keyed `key` in `scene`, or nothing.
    pub fn choose(&mut self, scene: &Scene, key: Option<Key>) {
        self.key = key;
        self.pick = None;
        self.asked = None;
        self.observe(scene);
    }

    /// Choose the literal the first sliders rewrite, by its index in the
    /// lines' [`Made::leaf`].
    pub fn choose_literal(&mut self, leaf: usize) {
        let Some(pick) = &self.pick else { return };
        self.asked = Some(pick.leaves[leaf].clone());
        self.follow();
    }

    /// Start the sliders from the chosen literal, where they did not write
    /// it: a new pick or a new choice, or an edit in an editor.
    fn follow(&mut self) {
        let Some(pick) = &self.pick else { return };
        let Some(i) = pick.chosen(self.asked.as_ref()) else { return };
        let site = &pick.leaves[i];
        let (value, unit, whole, fraction) = match pick.editor(i) {
            Editor::Colour(v) => {
                if v != lch_hex(self.lch) {
                    self.lch = lch_of(Color::hex(v));
                }
                return;
            }
            Editor::Number { value, unit, whole, fraction } => (value, unit, whole, fraction),
            Editor::Flag(_) | Editor::Name(_) | Editor::None => return,
        };
        let keep = self.range.as_ref().is_some_and(|(at, lo, hi)| same(at, site) && (*lo..=*hi).contains(&value));
        if !keep {
            let (lo, hi) = range(value, unit, whole, fraction);
            self.range = Some((site.clone(), lo, hi));
        }
    }

    /// A revision other than an edit was sent: what is picked is read
    /// again from the scene built after it.
    pub fn revised(&mut self, revision: &Revision) {
        assert!(!matches!(revision, Revision::Edit(_)), "edits are made by `set` and `flag`");
        self.sent += 1;
    }

    /// Read what the newest scene says of the pick, unless it was built
    /// before the last revision sent.
    pub fn observe(&mut self, scene: &Scene) {
        let Some(sources) = scene.sources.as_deref() else { return };
        if sources.edits != self.sent {
            return;
        }
        self.drafted = sources.drafted;
        let Some(key) = self.key else { return };
        let drawn = scene.display.cmds.iter().find(|c| c.key() == Some(key));
        let Some(finish) = drawn.and_then(|c| c.finishes().next()) else {
            self.pick = None;
            return;
        };
        let Some(made) = sources.get(key) else {
            self.pick = None;
            return;
        };
        // How the finish was made, from the element that wore it as written,
        // and the material it names, read off that.
        let o = &sources.outline;
        let element = o.find(key, &made.element);
        let derived = element
            .and_then(|w| o.written[w].props.iter().find(|f| &*f.name == "finish"))
            .and_then(|f| f.derived.clone());
        let table = scene.materials.get(finish.material);
        let material = derived.as_deref().and_then(|d| literal::material(d, &table.name)).map(|m| (m, table.clone()));
        let leaves = derived.as_deref().map(leaves).unwrap_or_default();
        // What each is written for, of every use the document shows: a
        // literal named elsewhere too is held to those places as well.
        let placed = placed(o);
        let named = derived.as_deref().map(materials_named).unwrap_or_default();
        let kinds = leaves
            .iter()
            .map(|l| match named.iter().find(|(s, _)| same(s, l)) {
                Some((_, names)) => Leaf::Material(names.clone()),
                None => Leaf::Literal(placed.iter().find(|(s, _)| same(s, l)).expect("every literal of a property is placed").1),
            })
            .collect();
        let others = others(o, element, &leaves);
        let made_lines = derived.as_ref().map(|d| made_of(d, &leaves, &others)).unwrap_or_default();
        self.pick = Some(Pick {
            element: made.element.clone(),
            at: made.at.clone(),
            finish,
            albedo: made.albedo.clone(),
            emission: made.emission.clone(),
            material,
            leaves,
            kinds,
            made: made_lines,
        });
        self.follow();
    }

    /// Slider `i` of [`View::sliders`] moved to `normalized`: the edit it
    /// makes, if it changes what is written, for the app to draft.
    pub fn set(&mut self, i: usize, normalized: f32) -> Option<SourceEdit> {
        let pick = self.pick.as_mut()?;
        let n = normalized.clamp(0.0, 1.0);
        let chosen = pick.chosen(self.asked.as_ref());
        let editor = chosen.map_or(Editor::None, |c| pick.editor(c));
        let edit = if i < editor.sliders() {
            let site = &pick.leaves[chosen.expect("a literal has sliders only when chosen")];
            // What is moved stays chosen, though the edit makes another the
            // albedo's or reorders the tree.
            self.asked = Some(site.clone());
            let new = match editor {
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
            // The albedo as it will be drawn, until the scene says.
            if let (Literal::Colour(hex), Some(albedo)) = (&new, &pick.albedo)
                && same(albedo, site)
            {
                pick.finish.albedo = Brush::Solid(Color::hex(*hex));
            }
            site.edit(text)
        } else {
            let i = i - editor.sliders();
            let (at, f) = *pick.fields().get(i)?;
            let (m, _) = pick.material.as_mut().expect("it has fields");
            let site = &m.fields[at].2;
            let (lo, hi) = f.bounds();
            let v = lo + n * (hi - lo);
            // A field is a number written as a whole one or with its unit:
            // `4px` stays in pixels, and a whole one stays whole while it is.
            let new = match Literal::read(&site.text) {
                Literal::Int(_) if f.whole() || v.round() == v => Literal::Int(v.round() as i64),
                Literal::Int(_) => Literal::Num(step(v, &site.text), Unit::None),
                Literal::Num(_, u) if f.whole() => Literal::Num(v.round(), u),
                Literal::Num(_, u) => Literal::Num(step(v, &site.text), u),
                other => unreachable!("a material field is a number, not {other:?}"),
            };
            let text = new.write(&site.text);
            if text == *site.text {
                return None;
            }
            let edit = site.edit(text);
            m.fields[at].1 = match new {
                Literal::Int(n) => n as f32,
                Literal::Num(v, _) => v,
                _ => unreachable!(),
            };
            edit
        };
        self.after(&edit);
        Some(edit)
    }

    /// The chosen literal, a boolean, set to `on`: the edit, if it changes
    /// what is written, for the app to draft.
    pub fn flag(&mut self, on: bool) -> Option<SourceEdit> {
        let pick = self.pick.as_ref()?;
        let i = pick.chosen(self.asked.as_ref())?;
        let Editor::Flag(was) = pick.editor(i) else { panic!("the page sets a flag only of a boolean") };
        if was == on {
            return None;
        }
        let site = &pick.leaves[i];
        self.asked = Some(site.clone());
        let edit = site.edit(Literal::Bool(on).write(&site.text));
        self.after(&edit);
        Some(edit)
    }

    /// The chosen part, a material's name, named `i`th of [`View::names`]
    /// instead: the edit, if it changes what is written, for the app to
    /// draft.
    pub fn name_material(&mut self, i: usize) -> Option<SourceEdit> {
        let pick = self.pick.as_ref()?;
        let at = pick.chosen(self.asked.as_ref())?;
        let Leaf::Material(names) = &pick.kinds[at] else { panic!("the page names a material only of a material's name") };
        let site = &pick.leaves[at];
        self.asked = Some(site.clone());
        if *site.text == *names[i] {
            return None;
        }
        let edit = site.edit(names[i].to_string());
        self.after(&edit);
        Some(edit)
    }

    /// Everything held, moved by an edit the page sent.
    fn after(&mut self, edit: &SourceEdit) {
        if let Some(asked) = &mut self.asked {
            *asked = asked.after(edit);
        }
        if let Some((at, ..)) = &mut self.range {
            *at = at.after(edit);
        }
        self.pick.as_mut().expect("an edit is of a pick").after(edit);
        self.sent += 1;
    }

    /// What the page shows.
    pub fn view(&self) -> View {
        let drafted = match self.drafted.uncommitted {
            0 => "nothing uncommitted".into(),
            1 => "1 uncommitted step".into(),
            n => format!("{n} uncommitted steps"),
        };
        let Some(p) = &self.pick else {
            let title = match self.key {
                Some(_) => "nothing there was given a finish; pick another".into(),
                None => "click a surface in the scene to pick it".into(),
            };
            return View { title, drafted, ..View::default() };
        };
        let mut sliders = Vec::new();
        let chosen = p.chosen(self.asked.as_ref());
        let mut flag = None;
        let (mut names, mut named) = (Vec::new(), None);
        match chosen.map(|i| (i, p.editor(i))) {
            Some((_, Editor::Colour(_))) => {
                for (i, (label, unit, hi)) in LCH.iter().enumerate() {
                    let unit = unit.to_string();
                    sliders.push(Slider { label: label.to_string(), unit, lo: 0.0, hi: *hi, literal: true, at: self.lch[i] / hi });
                }
            }
            Some((i, Editor::Number { value, unit, .. })) => {
                let (_, lo, hi) = self
                    .range
                    .clone()
                    .filter(|(at, ..)| same(at, &p.leaves[i]))
                    .expect("a number's range is set when it is chosen");
                let at = ((value - lo) / (hi - lo)).clamp(0.0, 1.0);
                sliders.push(Slider { label: "VALUE".into(), unit: unit.as_str().into(), lo, hi, literal: true, at });
            }
            Some((_, Editor::Flag(on))) => flag = Some(on),
            Some((i, Editor::Name(at))) => {
                let Leaf::Material(all) = &p.kinds[i] else { unreachable!("named only of a material") };
                names = all.iter().map(|n| n.to_string()).collect();
                named = Some(at);
            }
            Some((_, Editor::None)) | None => {}
        }
        let colour = p.finish.solid();
        let [r, g, b, _] = colour.to_srgb8();
        let lab = lab(colour);
        let albedo = match (&p.albedo, p.finish.albedo) {
            (Some(s), _) => format!("ALBEDO {}  {}", s.text, s.place()),
            (None, Brush::Linear { .. }) => "ALBEDO a gradient, which is not edited here".into(),
            (None, Brush::Solid(_)) if p.leaves.is_empty() => "ALBEDO made by the host, of no literal".into(),
            (None, Brush::Solid(_)) => "ALBEDO made of the literals below".into(),
        };
        let c = (lab[1] * lab[1] + lab[2] * lab[2]).sqrt();
        let h = lab[2].atan2(lab[1]).to_degrees().rem_euclid(360.0);
        // A grey's hue is noise in the last place.
        let lch = match c < 0.5 {
            true => format!("L* {:.1}  C* {c:.1}", lab[0]),
            false => format!("L* {:.1}  C* {c:.1}  h {h:.0}", lab[0]),
        };
        let readout = format!("{r} {g} {b}   LINEAR {:.3} {:.3} {:.3}", colour.r, colour.g, colour.b);
        let emission = match (&p.emission, p.finish.emission == Color::BLACK) {
            (Some(s), _) => format!("EMISSION {}  {}", s.text, s.place()),
            (None, true) => "EMISSION none".into(),
            (None, false) => {
                let e = p.finish.emission;
                format!("EMISSION {:.3} {:.3} {:.3}, not a literal", e.r, e.g, e.b)
            }
        };
        let material = match &p.material {
            Some((m, _)) => format!("MATERIAL {}  {}", m.name, m.at.place()),
            None => "MATERIAL the prelude's default".into(),
        };
        for (at, f) in p.fields() {
            let v = p.material.as_ref().expect("it has fields").0.fields[at].1;
            let (lo, hi) = f.bounds();
            sliders.push(Slider {
                label: f.label.to_string(),
                unit: f.unit().to_string(),
                lo,
                hi,
                literal: false,
                at: ((v - lo) / (hi - lo)).clamp(0.0, 1.0),
            });
        }
        View {
            title: format!("{}  {}", p.element.to_uppercase(), p.at.place()),
            picked: true,
            colour,
            hex: format!("#{r:02x}{g:02x}{b:02x}"),
            albedo,
            lch,
            readout,
            emission,
            material,
            drafted,
            made: p.made.clone(),
            chosen,
            sliders,
            flag,
            names,
            named,
        }
    }
}

/// `v` rounded to the slider's steps, of a thousandth, or as finely as
/// `written` was, so that a slider let go where it was taken writes what
/// was there.
fn step(v: f32, written: &str) -> f32 {
    let scale = 10f32.powi(Literal::decimals(written).max(3) as i32);
    (v * scale).round() / scale
}

// -- colour ----------------------------------------------------------------

const WHITE: [f32; 3] = [0.950_47, 1.0, 1.088_83];

/// CIE L*a*b* of a linear sRGB colour, D65.
fn lab(c: Color) -> [f32; 3] {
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

    /// The page moves every numeric field a material has, in the order the
    /// schema has them, and each one's slider is what the language says of
    /// it: a fraction from 0 to 1, a length in pixels, a whole number whole.
    #[test]
    fn the_page_moves_every_numeric_material_field() {
        let numeric: Vec<Prop> = schema::MATERIAL
            .iter()
            .filter(|p| matches!(p.want, Want::Ratio | Want::Length | Want::Int))
            .map(|p| p.name)
            .collect();
        let moved: Vec<Prop> = FIELDS.iter().map(|f| f.prop).collect();
        assert_eq!(moved, numeric);
        for f in &FIELDS {
            let (lo, hi) = f.bounds();
            assert!(lo < hi, "`{}` runs from {lo} to {hi}", f.name());
        }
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
        assert_eq!(range(0.66, Unit::None, false, false), (0.0, 1.0), "a fraction stays one");
        assert_eq!(range(0.0, Unit::None, false, false), (0.0, 1.0));
        assert_eq!(range(23.0, Unit::Deg, false, false), (0.0, 360.0), "a hue goes round");
        assert_eq!(range(1.5, Unit::None, false, false), (0.0, 3.0));
        assert_eq!(range(1.0, Unit::None, true, false), (0.0, 2.0), "a whole one is no fraction");
        assert_eq!(range(1.0, Unit::None, true, true), (0.0, 1.0), "unless one is wanted");
        assert_eq!(range(1.5, Unit::None, false, true), (0.0, 1.0));
        assert_eq!(range(20.0, Unit::Px, false, false), (0.0, 40.0));
        assert_eq!(range(-2.0, Unit::None, false, false), (-4.0, 4.0));
    }

    #[test]
    fn a_slider_steps_as_finely_as_the_number_was_written() {
        assert_eq!(step(0.886_9, "0.8869"), 0.886_9, "kept, not rounded to 0.887");
        assert_eq!(step(0.613_4, "0.5"), 0.613);
        assert_eq!(step(20.25, "20px"), 20.25);
    }
}
