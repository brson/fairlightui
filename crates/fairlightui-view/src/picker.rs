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
use fairlightui_core::scene::Scene;
use fairlightui_core::source::{Derived, Drafted, MaterialSource, Revision, Site, SourceEdit};
use fairlightui_lang::literal::{self, Literal, placed};
use fairlightui_lang::schema::{self, Prop, Want};
use fairlightui_lang::unit::Unit;

use crate::literals::{Chooser, Line, Made, Slider, Tree, lab, listed, own_slider, solve_edit, solved, step};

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
        let spec = schema::MATERIAL.iter().find(|p| p.name == self.prop);
        spec.unwrap_or_else(|| panic!("`{}` is a material field", self.name()))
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

    /// The unit the slider shows.
    pub fn unit(&self) -> &'static str {
        match self.spec().want {
            Want::Length => "px",
            _ => self.shown,
        }
    }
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
    /// The picked element's properties, its finish first, each a switch.
    pub props: Vec<Line>,
    /// Which of `props` the page shows: the finish, at 0, or another, whose
    /// tree and sliders are shown in the finish's place.
    pub prop: usize,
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
    /// What the finish was made of.
    tree: Tree,
    /// Every other property the element was given, as written.
    props: Vec<Property>,
}

/// One property of the picked element but its finish.
#[derive(Clone, Debug)]
struct Property {
    name: Arc<str>,
    derived: Arc<Derived>,
    tree: Tree,
    /// Where it is usefully moved, where it is one number and its place says.
    span: Option<(f32, f32)>,
}

impl Pick {
    /// Every literal held, moved by `edit`.
    fn after(&mut self, edit: &SourceEdit) {
        self.at = self.at.after(edit);
        for s in [&mut self.albedo, &mut self.emission].into_iter().flatten() {
            *s = s.after(edit);
        }
        self.tree.after(edit);
        for p in &mut self.props {
            p.tree.after(edit);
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
}

#[derive(Default)]
pub struct Picker {
    key: Option<Key>,
    pick: Option<Pick>,
    /// Which literal of what is shown the first sliders rewrite: the one
    /// asked for, or else, of the finish, the albedo's.
    chooser: Chooser,
    /// The property shown in the finish's place, by name; the finish while
    /// `None`.
    prop: Option<Arc<str>>,
    /// How many revisions have been sent, by this page or another.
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
        self.prop = None;
        self.chooser.forget();
        self.observe(scene);
    }

    /// Choose the literal the first sliders rewrite, by its index in the
    /// lines' [`Made::leaf`].
    pub fn choose_literal(&mut self, leaf: usize) {
        let Some(pick) = &self.pick else { return };
        let (tree, prefer) = shown(pick, self.prop.as_ref());
        self.chooser.ask(tree, leaf);
        self.chooser.follow(tree, prefer);
    }

    /// Show property `i` of [`View::props`] in the finish's place: the
    /// finish itself at 0.
    pub fn choose_prop(&mut self, i: usize) {
        let Some(pick) = &self.pick else { return };
        self.prop = i.checked_sub(1).map(|i| pick.props[i].name.clone());
        self.chooser.forget();
        let (tree, prefer) = shown(pick, self.prop.as_ref());
        self.chooser.follow(tree, prefer);
    }

    /// A revision this page did not make was sent: an edit by another
    /// page, which moves what is held, or a step of a gesture, an undo, a
    /// redo, a revert or a commit, after which what is picked is read again
    /// from the scene built after it.
    pub fn revised(&mut self, revision: &Revision) {
        if let Revision::Edit(edit) = revision {
            self.moved(edit);
        }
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
        // What each literal is written for, of every use the document shows:
        // a literal named elsewhere too is held to those places as well.
        let (placed, spans) = (placed(o), literal::spans(o));
        let tree = derived.map(|d| Tree::of(&d, false, o, &placed, &spans, element)).unwrap_or_default();
        let props = element
            .map(|w| {
                let written = &o.written[w];
                written
                    .props
                    .iter()
                    .filter(|f| &*f.name != "finish")
                    .filter_map(|f| {
                        let derived = f.derived.clone()?;
                        let tree = Tree::of(&derived, true, o, &placed, &spans, element);
                        Some(Property { name: f.name.clone(), derived, tree, span: literal::field_span(written, f) })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let pick = Pick {
            element: made.element.clone(),
            at: made.at.clone(),
            finish,
            albedo: made.albedo.clone(),
            emission: made.emission.clone(),
            material,
            tree,
            props,
        };
        // A property no longer written is not shown.
        if self.prop.as_ref().is_some_and(|n| !pick.props.iter().any(|p| p.name == *n)) {
            self.prop = None;
        }
        let (tree, prefer) = shown(&pick, self.prop.as_ref());
        self.chooser.follow(tree, prefer);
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
                    let (site, span) = solved(&prop.derived, &prop.tree, &self.chooser, prop.span)
                        .expect("a property has a slider of its own only when it is solved for");
                    solve_edit(&prop.derived, &site, span, normalized)?
                }
            };
            self.sent(&edit);
            return Some(edit);
        }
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
        self.sent(&edit);
        Some(edit)
    }

    /// The chosen literal, a boolean, set to `on`: the edit, if it changes
    /// what is written, for the app to draft.
    pub fn flag(&mut self, on: bool) -> Option<SourceEdit> {
        let pick = self.pick.as_ref()?;
        let (tree, prefer) = shown(pick, self.prop.as_ref());
        let edit = self.chooser.flag(tree, prefer, on)?;
        self.sent(&edit);
        Some(edit)
    }

    /// The chosen part, a material's name, named `i`th of [`View::names`]
    /// instead: the edit, if it changes what is written, for the app to
    /// draft.
    pub fn name_material(&mut self, i: usize) -> Option<SourceEdit> {
        let pick = self.pick.as_ref()?;
        let (tree, prefer) = shown(pick, self.prop.as_ref());
        let edit = self.chooser.name(tree, prefer, i)?;
        self.sent(&edit);
        Some(edit)
    }

    /// An edit the page made, sent.
    fn sent(&mut self, edit: &SourceEdit) {
        self.moved(edit);
        self.sent += 1;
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
        let drafted = drafted(self.drafted);
        let Some(p) = &self.pick else {
            let title = match self.key {
                Some(_) => "nothing there was given a finish; pick another".into(),
                None => "click a surface in the scene to pick it".into(),
            };
            return View { title, drafted, ..View::default() };
        };
        let (tree, prefer) = shown(p, self.prop.as_ref());
        let shown = self.chooser.shown(tree, prefer);
        let mut sliders = shown.sliders;
        let prop = property(p, self.prop.as_ref());
        let finish = Line { name: "finish".into(), value: p.at.text.to_string(), written: true };
        let props = std::iter::once(finish)
            .chain(p.props.iter().map(|q| Line { name: q.name.to_string(), value: listed(&q.derived), written: true }))
            .collect();
        let at = prop.map_or(0, |q| 1 + p.props.iter().position(|r| r.name == q.name).expect("shown"));
        if let Some(q) = prop {
            if let Some((_, span)) = solved(&q.derived, &q.tree, &self.chooser, q.span) {
                sliders.push(own_slider(&q.name, &q.derived, span));
            }
        }
        let colour = p.finish.solid();
        let [r, g, b, _] = colour.to_srgb8();
        let lab = lab(colour);
        let albedo = match (&p.albedo, p.finish.albedo) {
            (Some(s), _) => format!("ALBEDO {}  {}", s.text, s.place()),
            (None, Brush::Linear { .. }) => "ALBEDO a gradient, which is not edited here".into(),
            (None, Brush::Solid(_)) if p.tree.leaves.is_empty() => "ALBEDO made by the host, of no literal".into(),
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
        // A material's sliders are the finish's, and not another property's.
        for (at, f) in p.fields().into_iter().filter(|_| prop.is_none()) {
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
            made: tree.made.clone(),
            chosen: shown.chosen,
            sliders,
            flag: shown.flag,
            names: shown.names,
            named: shown.named,
            props,
            prop: at,
        }
    }
}

/// The property `prop` names of `pick`, unless that is the finish.
fn property<'a>(pick: &'a Pick, prop: Option<&Arc<str>>) -> Option<&'a Property> {
    let name = prop?;
    Some(pick.props.iter().find(|p| p.name == *name).expect("a property shown is one the element was given"))
}

/// The tree the page shows of `pick`, and the literal it prefers there: the
/// finish's and its albedo's, or another property's.
fn shown<'a>(pick: &'a Pick, prop: Option<&Arc<str>>) -> (&'a Tree, Option<&'a Site>) {
    match property(pick, prop) {
        Some(p) => (&p.tree, None),
        None => (&pick.tree, pick.albedo.as_ref()),
    }
}

/// What a page says of the app's drafts.
pub fn drafted(d: Drafted) -> String {
    match d.uncommitted {
        0 => "nothing uncommitted".into(),
        1 => "1 uncommitted step".into(),
        n => format!("{n} uncommitted steps"),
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
}
