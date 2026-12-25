//! The element page: pick an element in the scene, and change its finish
//! and its other properties where they were written.
//!
//! A click on the canvas finds the innermost element there, what painted
//! there or what holds it and painted nothing there, such as a `row`
//! between its children, and holds it by its own box's
//! [`Key`](fairlightui_core::node::Key) and its name, which a reload keeps.
//! The scene says where that element's `finish` was written, where it drew one
//! ([`Sources`]): the literal its albedo
//! was, through however many names, and its material's definition. A
//! slider moved on the page is turned into a [`SourceEdit`] of one of those
//! literals, which the app makes in the file and reloads, and the next
//! scene shows. So is a switch of the material's texture's pattern or its
//! grain. A material field its definition does not write has a control at
//! its default all the same, and moved is written where the definition
//! takes a field ([`Insertion`]).
//!
//! Until that scene arrives the page holds what was sent: the literals it
//! rewrote, moved by every edit sent, its own or another's, and the values
//! it asked for, and a field it wrote where it knows it to be, since it
//! wrote it. A scene built before the last revision sent arrived says
//! nothing new and is not read for the pick.
//!
//! What the finish was made of is shown as a tree, down to every literal
//! that fed it, through names, lists, loops, a component's props and the
//! prelude's theme. Any of those literals can be chosen, and the page's
//! first sliders rewrite the one chosen: a colour by its lightness, chroma
//! and hue, a number across a range about its value. The albedo's literal,
//! when it is one, is chosen until another is.
//!
//! The edits are drafts: the app draws them at once and writes them only
//! when the top bar's COMMIT asks it to. Its UNDO, REDO and REVERT are
//! revisions the app makes too, and the page reads what they did from the
//! scene after them; see [`Revision`](fairlightui_core::source::Revision).

use std::sync::Arc;

use fairlightui_core::color::{Brush, Color};
use fairlightui_core::finish::Finish;
use fairlightui_core::geom::Point;
use fairlightui_core::hit::element_at;
use fairlightui_core::material::Material;
use fairlightui_core::scene::Scene;
use fairlightui_core::source::{Derived, GrainSource, Insertion, MaterialSource, Revision, Site, SourceEdit, Sources};
use fairlightui_lang::literal::{self, Literal};
use fairlightui_lang::schema::{self, Prop, Want};
use fairlightui_lang::unit::Unit;

use crate::browser::Ident;
use crate::literals::{Chooser, Known, Line, Made, Slider, Tree, lab, listed, own_slider, solve_edit, solved, step};

/// A material field the page can move, and how its slider shows it.
///
/// What the language says of the field, that it is a fraction from 0 to 1
/// or where it is usefully moved, and whether it is a whole number, is read
/// from `schema::MATERIAL`; what is here is only the page's: its label, and
/// the unit a number with none is shown in.
pub struct Field {
    pub prop: Prop,
    pub label: &'static str,
    /// The unit the slider shows of a number with none: a stretch is a
    /// multiple.
    shown: &'static str,
}

const fn field(prop: Prop, label: &'static str) -> Field {
    Field { prop, label, shown: "" }
}

impl Field {
    /// The field's name, as the `materials` block writes it.
    pub fn name(&self) -> &'static str {
        self.prop.name()
    }

    /// What the language says of the field.
    fn spec(&self) -> &'static schema::PropSpec {
        spec(self.prop)
    }

    /// Where the slider runs: from 0 to 1 for a fraction, and over its span
    /// for any other.
    pub fn bounds(&self) -> (f32, f32) {
        let bounds = self.spec().bounds.unwrap_or_else(|| panic!("`{}` is a fraction or has a span", self.name()));
        bounds.span()
    }

    /// Whether the field is a whole number.
    pub fn whole(&self) -> bool {
        self.spec().want == Want::Int
    }

    /// What the field is where a definition does not write it.
    fn default(&self) -> f32 {
        match self.spec().default {
            schema::Default_::Ratio(v) | schema::Default_::Length(v) => v,
            other => unreachable!("a numeric material field's default is a number, not {other:?}"),
        }
    }

    /// The literal that writes `v` for the field, new, where nothing was
    /// written: a length in pixels, and a whole number whole.
    fn literal(&self, v: f32) -> Literal {
        match self.spec().want {
            Want::Int => Literal::Int(v.round() as i64),
            Want::Length => Literal::Num(step(v, ""), Unit::Px),
            _ => Literal::Num(step(v, ""), Unit::None),
        }
    }

    /// The unit the slider shows.
    pub fn unit(&self) -> &'static str {
        match self.spec().want {
            Want::Length => "px",
            _ => self.shown,
        }
    }
}

/// The words the material field `prop` takes.
fn words(prop: Prop) -> &'static [&'static str] {
    schema::words(spec(prop).want)
}

/// The word the material field `prop` is where a definition does not
/// write it.
fn default_word(prop: Prop) -> &'static str {
    match spec(prop).default {
        schema::Default_::Name(w) => w,
        other => unreachable!("`{}` defaults to a word, not {other:?}", prop.name()),
    }
}

/// What the language says of the material field `prop`.
fn spec(prop: Prop) -> &'static schema::PropSpec {
    schema::MATERIAL.iter().find(|p| p.name == prop).expect("a material field")
}

/// Where a linear grain's slider runs, in degrees: a grain is an
/// orientation, so half a turn is every one.
const GRAIN_ANGLE: (f32, f32) = (0.0, 180.0);

/// One of the material's sliders: a numeric field, written or not, or a
/// linear grain's angle.
#[derive(Clone, Copy)]
enum Knob {
    Field(&'static Field),
    Angle,
}

/// The grain `at` is written as now, as an edit of the whole of it left it.
///
/// What a page writes is `radial`, `linear` or `linear(angle)`: the angle
/// is where that puts it.
fn regrained(at: Site) -> GrainSource {
    if *at.text == *"radial" {
        return GrainSource::Radial(at);
    }
    let angle = at.text.strip_prefix("linear(").and_then(|r| r.strip_suffix(')')).and_then(|lit| {
        let start = at.start + "linear(".len() as u32;
        let site = Site { start, end: start + lit.len() as u32, text: Arc::from(lit), ..at.clone() };
        match literal::is_literal(lit).then(|| Literal::read(lit)) {
            Some(Literal::Num(v, Unit::Deg)) => Some((v, site)),
            _ => None,
        }
    });
    GrainSource::Linear { at, angle }
}

/// Every numeric material field, as the finish editor labels it.
pub const FIELDS: [Field; 15] = [
    field(Prop::Roughness, "ROUGHNESS"),
    field(Prop::Metallic, "METALLIC"),
    field(Prop::Specular, "SPECULAR"),
    field(Prop::Anisotropy, "ANISOTROPY"),
    field(Prop::Clearcoat, "CLEARCOAT"),
    field(Prop::ClearcoatRoughness, "COAT ROUGHNESS"),
    field(Prop::Sheen, "SHEEN"),
    field(Prop::SheenRoughness, "SHEEN ROUGHNESS"),
    field(Prop::TextureScale, "TEXTURE SCALE"),
    field(Prop::TextureRelief, "TEXTURE RELIEF"),
    field(Prop::TextureTone, "TEXTURE TONE"),
    field(Prop::TextureGloss, "TEXTURE GLOSS"),
    Field { prop: Prop::TextureStretch, label: "TEXTURE STRETCH", shown: "x" },
    field(Prop::TextureDetail, "TEXTURE DETAIL"),
    field(Prop::TextureSeed, "TEXTURE SEED"),
];

/// What the page shows, all of it, so two equal ones draw the same.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct View {
    /// What was picked and where it is written, or what to do.
    pub title: String,
    pub picked: bool,
    /// Whether the finish is shown, and what follows of it.
    pub finish: bool,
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
    /// The material's texture's patterns, where its definition writes one
    /// as a word, and which it is.
    pub textures: Vec<String>,
    pub texture: Option<usize>,
    /// The material's grains, where its definition writes one, and which
    /// it is.
    pub grains: Vec<String>,
    pub grain: Option<usize>,
    /// The picked element's properties, its finish first where it drew
    /// one, each a switch.
    pub props: Vec<Line>,
    /// Which of `props` the page shows: the finish, or another, whose tree
    /// and sliders are shown in the finish's place.
    pub prop: usize,
}

#[derive(Clone, Debug)]
struct Pick {
    element: Arc<str>,
    /// Where the element is written.
    place: String,
    /// Its finish, where it drew one.
    finish: Option<Finished>,
    /// Every other property the element was given, as written.
    props: Vec<Property>,
}

/// The finish a picked element drew, and where it was written.
#[derive(Clone, Debug)]
struct Finished {
    at: Site,
    /// As drawn by the scene, then as the page last asked for.
    finish: Finish,
    albedo: Option<Site>,
    emission: Option<Site>,
    material: Option<(MaterialSource, Material)>,
    /// Where a field the material's definition does not write goes, until
    /// an edit across it leaves the page waiting for a scene to say.
    insert: Option<Insertion>,
    /// What the finish was made of.
    tree: Tree,
}

/// One property of the picked element but its finish.
#[derive(Clone, Debug)]
struct Property {
    name: Arc<str>,
    derived: Arc<Derived>,
    tree: Tree,
    /// What it has a slider of its own over, each named, with where it is
    /// usefully moved: itself, where it is one number and its place says,
    /// or each of a pair it is written as (`literal::own_spans`).
    owns: Vec<(String, Arc<Derived>, (f32, f32))>,
}

/// One of a property's own sliders: the name of the value it moves, how
/// that value was made, the literal it rewrites, and its span.
type Own<'a> = (&'a str, &'a Arc<Derived>, Site, (f32, f32));

impl Property {
    /// Its sliders of its own the literal chosen moves.
    fn solved(&self, chooser: &Chooser) -> Vec<Own<'_>> {
        self.owns
            .iter()
            .filter_map(|(label, d, span)| {
                let (site, span) = solved(d, &self.tree, chooser, Some(*span))?;
                Some((label.as_str(), d, site, span))
            })
            .collect()
    }
}

impl Pick {
    /// Every literal held, moved by `edit`.
    fn after(&mut self, edit: &SourceEdit) {
        if let Some(f) = &mut self.finish {
            f.after(edit);
        }
        for p in &mut self.props {
            p.tree.after(edit);
        }
    }

    /// What [`View::props`] lists, by name: the finish, as `None`, first
    /// where there is one.
    fn lines(&self) -> impl Iterator<Item = Option<&Arc<str>>> {
        let finish = self.finish.as_ref().map(|_| None);
        finish.into_iter().chain(self.props.iter().map(|p| Some(&p.name)))
    }
}

impl Finished {
    /// Every literal held, moved by `edit`.
    fn after(&mut self, edit: &SourceEdit) {
        self.at = self.at.after(edit);
        for s in [&mut self.albedo, &mut self.emission].into_iter().flatten() {
            *s = s.after(edit);
        }
        self.tree.after(edit);
        if let Some((m, _)) = &mut self.material {
            m.at = m.at.after(edit);
            for (_, _, s) in &mut m.fields {
                *s = s.after(edit);
            }
            if let Some(s) = &mut m.texture {
                *s = s.after(edit);
            }
            if let Some(g) = &mut m.grain {
                let at = g.at();
                *g = match (edit.start, edit.end) == (at.start, at.end) && edit.file == at.file {
                    true => regrained(at.after(edit)),
                    false => match g {
                        GrainSource::Radial(at) => GrainSource::Radial(at.after(edit)),
                        GrainSource::Linear { at, angle } => GrainSource::Linear {
                            at: at.after(edit),
                            angle: angle.as_ref().map(|(v, s)| (*v, s.after(edit))),
                        },
                    },
                };
            }
            self.insert = self.insert.take().and_then(|i| inserted(m, i, edit));
        }
    }

    /// The material's sliders: every numeric field the definition writes as
    /// a literal or does not write, then a linear grain's angle where it is
    /// written as a literal, as `linear` or not at all.
    fn knobs(&self) -> Vec<Knob> {
        let Some((m, _)) = &self.material else { return Vec::new() };
        let fields = FIELDS.iter().filter(|f| literal_of(m, f).is_some() || !written(m, f.name())).map(Knob::Field);
        let angle = match &m.grain {
            Some(GrainSource::Linear { angle: Some(_), .. }) => true,
            Some(GrainSource::Linear { at, angle: None }) => *at.text == *"linear",
            Some(GrainSource::Radial(_)) => false,
            None => !written(m, "grain"),
        };
        fields.chain(angle.then_some(Knob::Angle)).collect()
    }
}

/// Where `m` writes the numeric field `f` as a literal, by its index in its
/// fields.
fn literal_of(m: &MaterialSource, f: &Field) -> Option<usize> {
    m.fields.iter().position(|(name, ..)| **name == *f.name())
}

/// Whether `m`'s definition writes the field `name`, as a literal or not.
fn written(m: &MaterialSource, name: &str) -> bool {
    m.written.iter().any(|w| **w == *name)
}

/// The insertion `ins` once `edit` is made, with the field the edit wrote
/// there, where it is one, read into `m`: a field written at the insertion
/// is where the page knows it to be, since it wrote it, and the next goes
/// after it. An edit across the insertion, or another written there, leaves
/// none until a scene says where.
fn inserted(m: &mut MaterialSource, ins: Insertion, edit: &SourceEdit) -> Option<Insertion> {
    let at = &ins.at;
    if edit.file != at.file {
        return Some(ins);
    }
    if (edit.start, edit.end) == (at.start, at.end) {
        let field = edit.now.strip_prefix(&*ins.before)?.strip_suffix(&*ins.after)?;
        let (name, value) = field.split_once(" = ")?;
        let start = edit.start + (ins.before.len() + name.len() + " = ".len()) as u32;
        let line = at.line + ins.before.matches('\n').count() as u32;
        let site = Site { start, end: start + value.len() as u32, line, text: Arc::from(value), ..at.clone() };
        match name {
            "texture" => m.texture = Some(site),
            "grain" => m.grain = Some(regrained(site)),
            _ if FIELDS.iter().any(|f| f.name() == name) => {
                let v = match Literal::read(value) {
                    Literal::Int(n) => n as f32,
                    Literal::Num(v, _) => v,
                    other => unreachable!("a numeric field is written a number, not {other:?}"),
                };
                m.fields.push((Arc::from(name), v, site));
            }
            _ => return None,
        }
        m.written.push(Arc::from(name));
        // A record that had no field has one now, which the next follows.
        let end = edit.start + (ins.before.len() + field.len()) as u32;
        let before = if ins.after.is_empty() { ins.before.clone() } else { Arc::from(", ") };
        let at = Site { start: end, end, line, text: Arc::from(""), ..at.clone() };
        return Some(Insertion { at, before, after: Arc::from("") });
    }
    let across = match at.start == at.end {
        true => edit.start < at.start && at.start < edit.end,
        false => edit.start < at.end && at.start < edit.end,
    };
    (!across).then(|| Insertion { at: at.after(edit), ..ins.clone() })
}

/// The element page's state: what is picked in the viewed scene, what its
/// finish was made of, and the literal chosen in that.
///
/// An edit it makes is not yet sent: whoever sends it moves what the page
/// holds by it with [`moved`](Self::moved), as they do by every edit sent.
#[derive(Default)]
pub struct Picker {
    /// The element picked, by its own box's key and its name, which is how
    /// a frame knows it from the last.
    picked: Option<Ident>,
    pick: Option<Pick>,
    /// Which literal of what is shown the first sliders rewrite: the one
    /// asked for, or else, of the finish, the albedo's.
    chooser: Chooser,
    /// The property shown in the finish's place, by name; the finish while
    /// `None`, or, of an element that drew none, its first property.
    prop: Option<Arc<str>>,
    /// What the scene last read said, which a scene saying the same
    /// shares.
    read: Option<Arc<Sources>>,
    known: Known,
}

impl Picker {
    /// Pick the innermost element under `p`, in the scene's own units: what
    /// was drawn there, or what holds it and drew nothing there (see
    /// [`element_at`]); read from `scene` unless it was built before the
    /// last of the `sent` revisions arrived.
    ///
    /// A scene that says only its text, while it is typed into, has nothing
    /// to pick from, and the pick is kept.
    pub fn pick(&mut self, scene: &Scene, p: Point, sent: u64) {
        let sources = scene.sources.as_deref().expect("a scene picked in says where it was written");
        if !sources.explained {
            return;
        }
        let o = &sources.outline;
        let picked = element_at(o, &scene.display, p).and_then(|i| {
            let w = &o.written[i];
            Some((o.key(w)?, w.name.clone()))
        });
        self.choose(scene, picked, sent);
    }

    /// The element picked, by its own box's key and its name, if any is.
    pub fn picked(&self) -> Option<&Ident> {
        self.picked.as_ref()
    }

    /// Pick the element `picked` names in `scene`, or nothing, as
    /// [`pick`](Self::pick) does.
    pub fn choose(&mut self, scene: &Scene, picked: Option<Ident>, sent: u64) {
        self.picked = picked;
        self.pick = None;
        self.prop = None;
        self.chooser.forget();
        self.read(scene, sent);
    }

    /// Choose the literal the first sliders rewrite, by its index in the
    /// lines' [`Made::leaf`].
    pub fn choose_literal(&mut self, leaf: usize) {
        let Some((tree, prefer)) = self.pick.as_ref().and_then(|p| shown(p, self.prop.as_ref())) else { return };
        self.chooser.ask(tree, leaf);
        self.chooser.follow(tree, prefer);
    }

    /// Show line `i` of [`View::props`] in the finish's place.
    pub fn choose_prop(&mut self, i: usize) {
        let Some(pick) = &self.pick else { return };
        self.prop = pick.lines().nth(i).expect("a line the page listed").cloned();
        self.chooser.forget();
        let (tree, prefer) = shown(pick, self.prop.as_ref()).expect("a line listed is shown");
        self.chooser.follow(tree, prefer);
    }

    /// Read what the newest scene says of the pick, unless it says what the
    /// scene read last did, or was built before the last of the `sent`
    /// revisions arrived.
    pub fn observe(&mut self, scene: &Scene, sent: u64) {
        let Some(sources) = scene.sources.as_ref().filter(|s| s.explained) else { return };
        if self.read.as_ref().is_some_and(|r| Arc::ptr_eq(r, sources)) {
            return;
        }
        self.read(scene, sent);
    }

    /// Read what `scene` says of the pick, unless it was built before the
    /// last of the `sent` revisions arrived.
    fn read(&mut self, scene: &Scene, sent: u64) {
        let Some(sources) = scene.sources.as_ref().filter(|s| s.explained) else { return };
        if sources.edits < sent {
            return;
        }
        self.read = Some(sources.clone());
        // The files beneath the drafts are where no edit goes, so what the
        // page holds of the drafts is kept for when they are shown again.
        if sources.drafted.disk {
            return;
        }
        let Some((key, name)) = &self.picked else { return };
        let o = &sources.outline;
        let Some(element) = o.find(*key, name) else {
            self.pick = None;
            return;
        };
        let written = &o.written[element];
        // What each literal is written for, of every use the document shows:
        // a literal named elsewhere too is held to those places as well.
        // Spanned are only the element's own, which are all it shows.
        let literals: Vec<&Site> = written.props.iter().filter_map(|f| f.derived.as_deref()).flat_map(|d| d.literals()).collect();
        let known = self.known.of(sources, &literals);
        // The finish the element drew, where it drew one: how it was made,
        // from the element as written, and the material it names, read off
        // that.
        let drawn = scene.display.cmds.iter().find(|c| c.key() == Some(*key)).and_then(|c| c.finishes().next());
        let made = sources.get(*key).filter(|m| m.element == *name);
        let finish = drawn.zip(made).map(|(finish, made)| {
            let derived = written.props.iter().find(|f| &*f.name == "finish").and_then(|f| f.derived.clone());
            let table = scene.materials.get(finish.material);
            let material =
                derived.as_deref().and_then(|d| literal::material(d, &table.name)).map(|m| (m, table.clone()));
            let tree =
                derived.map(|d| Tree::of(&d, false, o, known, Some(element))).unwrap_or_default();
            Finished {
                at: made.at.clone(),
                finish,
                albedo: made.albedo.clone(),
                emission: made.emission.clone(),
                insert: material.as_ref().map(|(m, _)| m.insert.clone()),
                material,
                tree,
            }
        });
        let props = written
            .props
            .iter()
            .filter(|f| &*f.name != "finish")
            .filter_map(|f| {
                let derived = f.derived.clone()?;
                let tree = Tree::of(&derived, true, o, known, Some(element));
                Some(Property { name: f.name.clone(), derived, tree, owns: literal::own_spans(o, element, f) })
            })
            .collect();
        let pick = Pick { element: name.clone(), place: written.place(), finish, props };
        // A property no longer written is not shown, and an element that
        // drew no finish shows its first.
        if self.prop.as_ref().is_some_and(|n| !pick.props.iter().any(|p| p.name == *n)) {
            self.prop = None;
        }
        if self.prop.is_none() && pick.finish.is_none() {
            self.prop = pick.props.first().map(|p| p.name.clone());
        }
        if let Some((tree, prefer)) = shown(&pick, self.prop.as_ref()) {
            self.chooser.follow(tree, prefer);
        }
        self.pick = Some(pick);
    }

    /// Slider `i` of [`View::sliders`] moved to `normalized`: the edit it
    /// makes, if it changes what is written, for the app to draft.
    pub fn set(&mut self, i: usize, normalized: f32) -> Option<SourceEdit> {
        let pick = self.pick.as_mut()?;
        // Another property: the chosen literal's sliders, and then its own.
        if let Some(prop) = property(pick, self.prop.as_ref()) {
            let edit = match i < self.chooser.sliders(&prop.tree, None) {
                true => self.chooser.set(&prop.tree, None, i, normalized)?.1,
                false => {
                    let literal = self.chooser.sliders(&prop.tree, None);
                    let solved = prop.solved(&self.chooser);
                    let (_, d, site, span) = &solved[i - literal];
                    solve_edit(d, site, *span, normalized)?
                }
            };
            return Some(edit);
        }
        let pick = pick.finish.as_mut().expect("the finish is shown where no other property is");
        let literal = self.chooser.sliders(&pick.tree, pick.albedo.as_ref());
        let edit = if i < literal {
            let (new, edit) = self.chooser.set(&pick.tree, pick.albedo.as_ref(), i, normalized)?;
            // The albedo as it will be drawn, until the scene says.
            if let (Literal::Colour(hex), Some(albedo)) = (&new, &pick.albedo)
                && albedo.start == edit.start
                && albedo.file == edit.file
            {
                pick.finish.albedo = Brush::Solid(Color::hex(*hex));
            }
            edit
        } else {
            let n = normalized.clamp(0.0, 1.0);
            let i = i - literal;
            let f = match *pick.knobs().get(i)? {
                Knob::Field(f) => f,
                Knob::Angle => {
                    let (m, _) = pick.material.as_mut().expect("it has a grain");
                    let (lo, hi) = GRAIN_ANGLE;
                    let angle = |like: &str| Literal::Num(step(lo + n * (hi - lo), like), Unit::Deg).write(like);
                    return match &mut m.grain {
                        Some(GrainSource::Linear { angle: Some((v, site)), .. }) => {
                            let text = angle(&site.text);
                            if text == *site.text {
                                return None;
                            }
                            let edit = site.edit(text);
                            let Literal::Num(now, _) = Literal::read(&edit.now) else { unreachable!("an angle") };
                            *v = now;
                            Some(edit)
                        }
                        // `linear`, or no grain, which is `linear`, written
                        // with the angle, which the page then holds.
                        Some(GrainSource::Linear { at, angle: None }) => Some(at.edit(format!("linear({})", angle("")))),
                        None => Some(pick.insert.as_ref()?.edit("grain", &format!("linear({})", angle("")))),
                        Some(GrainSource::Radial(_)) => unreachable!("a radial grain has no angle"),
                    };
                }
            };
            let (m, _) = pick.material.as_mut().expect("it has fields");
            let (lo, hi) = f.bounds();
            let v = lo + n * (hi - lo);
            // A field the definition does not write is written at the
            // insertion, unless it would be written as its default.
            let Some(at) = literal_of(m, f) else {
                let text = f.literal(v).write("");
                if text == f.literal(f.default()).write("") {
                    return None;
                }
                return Some(pick.insert.as_ref()?.edit(f.name(), &text));
            };
            let site = &m.fields[at].2;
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
        Some(edit)
    }

    /// The chosen literal, a boolean, set to `on`: the edit, if it changes
    /// what is written, for the app to draft.
    pub fn flag(&mut self, on: bool) -> Option<SourceEdit> {
        let (tree, prefer) = shown(self.pick.as_ref()?, self.prop.as_ref())?;
        self.chooser.flag(tree, prefer, on)
    }

    /// The chosen part, a material's name, named `i`th of [`View::names`]
    /// instead: the edit, if it changes what is written, for the app to
    /// draft.
    pub fn name_material(&mut self, i: usize) -> Option<SourceEdit> {
        let (tree, prefer) = shown(self.pick.as_ref()?, self.prop.as_ref())?;
        self.chooser.name(tree, prefer, i)
    }

    /// The material's texture's pattern set to the `i`th of
    /// [`View::textures`]: the edit, if it changes what is written.
    pub fn texture(&mut self, i: usize) -> Option<SourceEdit> {
        let (m, insert) = self.material()?;
        let now = words(Prop::Texture)[i];
        match &m.texture {
            Some(site) => (*site.text != *now).then(|| site.edit(now.to_string())),
            None if written(m, "texture") => None,
            None if now == default_word(Prop::Texture) => None,
            None => Some(insert?.edit("texture", now)),
        }
    }

    /// The material's grain set to the `i`th of [`View::grains`]: the edit,
    /// if it changes what is written. A grain made linear is written with
    /// its angle, so the page has a slider for it.
    pub fn grain(&mut self, i: usize) -> Option<SourceEdit> {
        let (m, insert) = self.material()?;
        let now = words(Prop::Grain)[i];
        let Some(grain) = &m.grain else {
            return match written(m, "grain") || now == default_word(Prop::Grain) {
                true => None,
                false => Some(insert?.edit("grain", now)),
            };
        };
        let now = match (now, grain) {
            ("radial", GrainSource::Radial(_)) | ("linear", GrainSource::Linear { .. }) => return None,
            ("radial", _) => "radial",
            ("linear", _) => "linear(0deg)",
            (other, _) => unreachable!("a grain is not `{other}`"),
        };
        Some(grain.at().edit(now.to_string()))
    }

    /// The source of the material the picked finish was made with, while
    /// the finish is shown, and where a field it does not write goes.
    fn material(&self) -> Option<(&MaterialSource, Option<&Insertion>)> {
        let pick = self.pick.as_ref()?;
        if property(pick, self.prop.as_ref()).is_some() {
            return None;
        }
        let f = pick.finish.as_ref()?;
        f.material.as_ref().map(|(m, _)| (m, f.insert.as_ref()))
    }

    /// `revision` was sent, the page's own or another's: everything held
    /// is moved by it, where it is an edit, and what is known of the
    /// document's literals follows it.
    pub fn revised(&mut self, revision: &Revision) {
        if let Revision::Edit(edit) = revision {
            self.moved(edit);
        }
        self.known.revised(revision);
    }

    /// Everything held, moved by `edit`.
    fn moved(&mut self, edit: &SourceEdit) {
        self.chooser.after(edit);
        if let Some(pick) = &mut self.pick {
            pick.after(edit);
        }
    }

    /// What the page shows.
    pub fn view(&self) -> View {
        let Some(p) = &self.pick else {
            let title = match self.picked {
                Some(_) => "that is not in the scene now; pick another".into(),
                None => "click the scene to pick what is there".into(),
            };
            return View { title, ..View::default() };
        };
        let props = p
            .lines()
            .map(|n| match n {
                None => Line { name: "finish".into(), value: p.finish.as_ref().expect("listed").at.text.to_string(), written: true },
                Some(n) => {
                    let q = property(p, Some(n)).expect("listed");
                    Line { name: n.to_string(), value: listed(&q.derived), written: true }
                }
            })
            .collect();
        let at = p.lines().position(|n| n == self.prop.as_ref()).unwrap_or(0);
        let Some((tree, prefer)) = shown(p, self.prop.as_ref()) else {
            let title = format!("{}  {}, which is given nothing to change here", p.element.to_uppercase(), p.place);
            return View { title, picked: true, ..View::default() };
        };
        let shown = self.chooser.shown(tree, prefer);
        let mut sliders = shown.sliders;
        let common = View {
            title: format!("{}  {}", p.element.to_uppercase(), p.place),
            picked: true,
            made: tree.made.clone(),
            chosen: shown.chosen,
            flag: shown.flag,
            names: shown.names,
            named: shown.named,
            props,
            prop: at,
            ..View::default()
        };
        if let Some(q) = property(p, self.prop.as_ref()) {
            for (label, d, _, span) in q.solved(&self.chooser) {
                sliders.push(own_slider(label, d, span));
            }
            return View { sliders, ..common };
        }
        let f = p.finish.as_ref().expect("the finish is shown where no other property is");
        let colour = f.finish.solid();
        let [r, g, b, _] = colour.to_srgb8();
        let lab = lab(colour);
        let albedo = match (&f.albedo, f.finish.albedo) {
            (Some(s), _) => format!("ALBEDO {}  {}", s.text, s.place()),
            (None, Brush::Linear { .. }) => "ALBEDO a gradient, which is not edited here".into(),
            (None, Brush::Solid(_)) if f.tree.leaves.is_empty() => "ALBEDO made by the host, of no literal".into(),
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
        let emission = match (&f.emission, f.finish.emission == Color::BLACK) {
            (Some(s), _) => format!("EMISSION {}  {}", s.text, s.place()),
            (None, true) => "EMISSION none".into(),
            (None, false) => {
                let e = f.finish.emission;
                format!("EMISSION {:.3} {:.3} {:.3}, not a literal", e.r, e.g, e.b)
            }
        };
        let material = match &f.material {
            Some((m, _)) => format!("MATERIAL {}  {}", m.name, m.at.place()),
            None => "MATERIAL the prelude's default".into(),
        };
        let source = f.material.as_ref().map(|(m, _)| m);
        for knob in f.knobs() {
            let m = source.expect("it has knobs");
            // A field the definition does not write is at its default, and
            // says so.
            let (label, unit, v, (lo, hi)) = match knob {
                Knob::Field(f) => match literal_of(m, f) {
                    Some(at) => (f.label.to_string(), f.unit(), m.fields[at].1, f.bounds()),
                    None => (format!("{}  default", f.label), f.unit(), f.default(), f.bounds()),
                },
                Knob::Angle => match &m.grain {
                    Some(GrainSource::Linear { angle: Some((v, _)), .. }) => ("GRAIN ANGLE".to_string(), "deg", *v, GRAIN_ANGLE),
                    Some(GrainSource::Linear { .. }) => ("GRAIN ANGLE".to_string(), "deg", 0.0, GRAIN_ANGLE),
                    _ => ("GRAIN ANGLE  default".to_string(), "deg", 0.0, GRAIN_ANGLE),
                },
            };
            sliders.push(Slider {
                label,
                unit: unit.to_string(),
                lo,
                hi,
                literal: false,
                at: ((v - lo) / (hi - lo)).clamp(0.0, 1.0),
            });
        }
        // A switch of the words a field could be, and which it is: what is
        // written, or its default where nothing is. A field written as
        // something else has none.
        let listed = |prop: Prop, is: Option<&str>| {
            let all = words(prop);
            let is = is.or_else(|| source.filter(|m| !written(m, prop.name())).map(|_| default_word(prop)));
            match is {
                Some(is) => (all.iter().map(|w| w.to_string()).collect(), all.iter().position(|w| *w == is)),
                None => (Vec::new(), None),
            }
        };
        let (textures, texture) = listed(Prop::Texture, source.and_then(|m| m.texture.as_ref()).map(|s| &*s.text));
        let (grains, grain) = listed(
            Prop::Grain,
            source.and_then(|m| m.grain.as_ref()).map(|g| match g {
                GrainSource::Radial(_) => "radial",
                GrainSource::Linear { .. } => "linear",
            }),
        );
        View {
            title: format!("{}  {}", p.element.to_uppercase(), f.at.place()),
            finish: true,
            colour,
            hex: format!("#{r:02x}{g:02x}{b:02x}"),
            albedo,
            lch,
            readout,
            emission,
            material,
            sliders,
            textures,
            texture,
            grains,
            grain,
            ..common
        }
    }
}

/// The property `prop` names of `pick`, unless that is the finish.
fn property<'a>(pick: &'a Pick, prop: Option<&Arc<str>>) -> Option<&'a Property> {
    let name = prop?;
    Some(pick.props.iter().find(|p| p.name == *name).expect("a property shown is one the element was given"))
}

/// The tree the page shows of `pick`, and the literal it prefers there: the
/// finish's and its albedo's, or another property's; nothing of an element
/// that drew no finish and was given nothing.
fn shown<'a>(pick: &'a Pick, prop: Option<&Arc<str>>) -> Option<(&'a Tree, Option<&'a Site>)> {
    match property(pick, prop) {
        Some(p) => Some((&p.tree, None)),
        None => pick.finish.as_ref().map(|f| (&f.tree, f.albedo.as_ref())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A material written `text`, where `insert` says, as a page holds it
    /// before any field is read.
    fn holding(text: &str, at: std::ops::Range<usize>, before: &str, after: &str) -> (MaterialSource, Insertion) {
        let site = |r: std::ops::Range<usize>| Site {
            file: Arc::from("doc.fui"),
            start: r.start as u32,
            end: r.end as u32,
            line: 1,
            text: Arc::from(&text[r]),
        };
        let m = MaterialSource {
            name: Arc::from("m"),
            at: site(0..1),
            fields: Vec::new(),
            texture: None,
            grain: None,
            written: Vec::new(),
            insert: Insertion { at: site(at.clone()), before: Arc::from(before), after: Arc::from(after) },
        };
        let insert = m.insert.clone();
        (m, insert)
    }

    /// `edit` made to `text`.
    fn made(text: &str, edit: &SourceEdit) -> String {
        edit.apply(text).expect("the edit is where it says")
    }

    /// Fields written one after another at the insertion, before any scene
    /// says where they are, are each where the page says, and each can be
    /// rewritten there: in a record with none, and after its last field.
    #[test]
    fn fields_written_where_a_material_takes_them_are_held_where_they_land() {
        let mut text = "m = {}".to_string();
        let (mut m, mut insert) = holding(&text, 4..6, "{ ", " }");
        for (name, value) in [("sheen", "0.3"), ("texture", "noise"), ("grain", "linear(10deg)")] {
            let edit = insert.edit(name, value);
            text = made(&text, &edit);
            insert = inserted(&mut m, insert, &edit).expect("the page's own field");
        }
        assert_eq!(text, "m = { sheen = 0.3, texture = noise, grain = linear(10deg) }");
        let (_, v, sheen) = &m.fields[0];
        assert_eq!((*v, &*sheen.text, &text[sheen.start as usize..sheen.end as usize]), (0.3, "0.3", "0.3"));
        let texture = m.texture.as_ref().unwrap();
        assert_eq!(&text[texture.start as usize..texture.end as usize], "noise");
        let Some(GrainSource::Linear { angle: Some((a, angle)), .. }) = &m.grain else { panic!("{:?}", m.grain) };
        assert_eq!((*a, &text[angle.start as usize..angle.end as usize]), (10.0, "10deg"));
        assert_eq!(m.written, ["sheen", "texture", "grain"].map(Arc::from));

        // The written field rewritten, which moves the insertion after it.
        let edit = sheen.edit("0.75");
        text = made(&text, &edit);
        let insert = inserted(&mut m, insert, &edit).expect("an edit before it");
        text = made(&text, &insert.edit("sheen_roughness", "0.2"));
        assert_eq!(text, "m = { sheen = 0.75, texture = noise, grain = linear(10deg), sheen_roughness = 0.2 }");
    }

    /// A field written on a line of its own below the last, and the next
    /// below it.
    #[test]
    fn fields_written_on_lines_of_their_own_follow_each_other() {
        let mut text = "m = {\n    roughness = 0.4\n  }".to_string();
        let end = text.find("0.4").unwrap() + 3;
        let (mut m, mut insert) = holding(&text, end..end, "\n    ", "");
        for (name, value) in [("sheen", "0.3"), ("metallic", "1")] {
            let edit = insert.edit(name, value);
            text = made(&text, &edit);
            insert = inserted(&mut m, insert, &edit).expect("the page's own field");
        }
        assert_eq!(text, "m = {\n    roughness = 0.4\n    sheen = 0.3\n    metallic = 1\n  }");
        assert_eq!(m.fields.iter().map(|(_, v, s)| (*v, s.line)).collect::<Vec<_>>(), [(0.3, 2), (1.0, 3)]);
    }

    /// An edit across the insertion, or another written there, leaves the
    /// page none until a scene says where.
    #[test]
    fn an_edit_across_an_insertion_leaves_none() {
        let text = "m = { roughness = 0.4 }";
        let end = text.find("0.4").unwrap() + 3;
        let (mut m, insert) = holding(text, end..end, ", ", "");
        let across = SourceEdit { file: Arc::from("doc.fui"), start: 6, end: 23, was: Arc::from(&text[6..23]), now: "x".into() };
        assert_eq!(inserted(&mut m, insert.clone(), &across), None);
        let other = insert.at.edit(" // a note");
        assert_eq!(inserted(&mut m, insert.clone(), &other), None);
        assert!(m.written.is_empty() && m.fields.is_empty());
        // One that ends where it is moves it.
        let before = SourceEdit { file: Arc::from("doc.fui"), start: 18, end: 21, was: Arc::from("0.4"), now: "0.45".into() };
        let moved = inserted(&mut m, insert, &before).expect("moved");
        assert_eq!((moved.at.start, moved.at.end), (end as u32 + 1, end as u32 + 1));
    }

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
}
