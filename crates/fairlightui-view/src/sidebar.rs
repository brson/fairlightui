//! The viewer's sidebar, drawn by a document.
//!
//! `inspector.fui` is a view of [`Inspector`], the finish page's
//! [`picker::View`] and the lighting page's [`lighting_page::View`], and
//! nothing more. Before each frame its model is written from them; a gesture
//! on it is read back as which control it was, by the slot the control is
//! bound to, and turned into an [`Intent`] -- a [`Command`] for the
//! inspector, or a slider or a switch for one of the pages. The document
//! decides nothing, and what it would have stored is overwritten on the next
//! frame.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use fairlightui_core::display::DisplayList;
use fairlightui_core::fit::Fit;
use fairlightui_core::geom::Size;
use fairlightui_core::lighting::Lighting;
use fairlightui_core::node::Id;
use fairlightui_core::scene::Scene;
use fairlightui_core::source::Revision;
use fairlightui_core::text::TextMeasure;
use fairlightui_core::ui::Action;
use fairlightui_core::window::{LogicalSize, ScaleFactor};
use fairlightui_lang::{Scheme, Value};

use crate::inspector::{Command, Inspector, Mode, Source, Tab};
use crate::layout::{Dock, Edge};
use crate::panel::{self, PanelDoc, Refresh, record, text};
use crate::literals::{Made, Slider};
use crate::{lighting_page, picker};
use crate::rig::{self, LAYERS, Layers, PARAMS, TINT};

/// Where the document is.
pub fn path() -> PathBuf {
    panel::path("inspector.fui")
}

/// The document's width and its shortest height, in its own units.
///
/// What the window is sized from, so it is asked of the document rather than
/// written down a second time here: evaluated once, with no height asked for,
/// which leaves the scene as tall as its contents need.
pub fn design() -> Size {
    static DESIGN: OnceLock<Size> = OnceLock::new();
    *DESIGN.get_or_init(|| {
        let s = Sidebar::open().unwrap_or_else(|e| panic!("{e}"));
        let mut m = fairlightui_text::bundled::shaper();
        s.panel.doc.scene(0.0, &mut m).unwrap_or_else(|e| panic!("{e}")).display.viewport
    })
}

/// What a gesture on the sidebar asks for.
#[derive(Clone, PartialEq, Debug)]
pub enum Intent {
    Inspector(Command),
    /// Slider `slider` of the finish page, which the picker answers, moved
    /// to `normalized`.
    Finish { slider: usize, normalized: f32 },
    /// The literal of the finish's tree the page's first sliders rewrite,
    /// chosen.
    Literal(usize),
    /// The chosen literal, a boolean, set.
    Flag(bool),
    /// The finish's material named by this of the page's names instead.
    Material(usize),
    /// The picked element's property shown in the finish's place, by its
    /// index in the finish page's list, the finish itself at 0.
    Prop(usize),
    /// A revision of the viewed source that is not an edit: a slider's
    /// gesture beginning, ending or abandoned on a page that rewrites the
    /// document, or its undo, redo, revert and commit.
    Revise(Revision),
    /// The field of the rig the lighting page shows, chosen.
    Field(usize),
    /// The literal of the chosen field's tree the lighting page's sliders
    /// rewrite, chosen.
    RigLiteral(usize),
    /// Slider `slider` of the lighting page moved to `normalized`.
    Rig { slider: usize, normalized: f32 },
    /// The lighting page's chosen literal, a boolean, set.
    RigFlag(bool),
    /// The lighting page's chosen field, which the document does not write,
    /// written into its `lighting` block.
    Override,
}

/// What the pages that rewrite the document show, which the sidebar draws
/// beside the inspector's own.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Pages {
    pub finish: picker::View,
    pub lighting: lighting_page::View,
}

pub struct Sidebar {
    panel: PanelDoc,
    /// What the router has under the pointer and what it holds down.
    pointer: (Option<Id>, Vec<Id>),
    /// The last scene built, what it was built from, and how it docks.
    built: Option<(Shown, Arc<Scene>, Dock)>,
}

/// Everything the sidebar's scene is built from.
///
/// The document reads nothing else -- not the clock, not the scene beside it
/// -- so two equal ones build the same scene, and a frame that changes none
/// of this draws the one already built. [`Sidebar::write`] reads only this,
/// so a field written into the document cannot be left out of the
/// comparison.
///
/// Not the inspector itself, because most of a frame's changes to that --
/// the pan, the browser's width -- do not change the sidebar.
#[derive(Clone, PartialEq, Debug)]
struct Shown {
    window: LogicalSize,
    unit: ScaleFactor,
    pointer: (Option<Id>, Vec<Id>),
    scheme: Scheme,
    shown: bool,
    collapsed: bool,
    ui: f32,
    width: f32,
    mode: Mode,
    pages: Pages,
    tab: Tab,
    source: Source,
    rig: Lighting,
    hue: f32,
    layers: Layers,
    zoom: f32,
    pixels: bool,
    choice: Option<Scheme>,
}

impl Sidebar {
    pub fn open() -> Result<Sidebar, String> {
        let mut s = Sidebar { panel: PanelDoc::open("sidebar", path())?, pointer: (None, Vec::new()), built: None };
        s.write_tables();
        Ok(s)
    }

    /// Reload the document if it has been saved since, keeping the one it
    /// had if the new one will not load. Returns what to say about it, if
    /// anything.
    pub fn refresh(&mut self) -> Option<String> {
        match self.panel.refresh() {
            Refresh::Unchanged => None,
            Refresh::Refused(said) => Some(said),
            Refresh::Reloaded(said) => {
                self.write_tables();
                self.built = None;
                Some(said)
            }
        }
    }

    /// Draw in `scheme`, as the scene beside it is.
    pub fn scheme(&mut self, scheme: Scheme) -> Result<(), String> {
        self.panel.scheme(scheme)
    }

    /// Whether a file the document was read from has been saved since it
    /// was last looked at.
    pub fn saved(&self) -> bool {
        self.panel.saved()
    }

    /// What does not change: the names of the tabs and the layers, and the
    /// table of rig sliders, [`PARAMS`] then [`TINT`], so a slider's index
    /// past the first is the second's.
    fn write_tables(&mut self) {
        let m = &mut self.panel.doc.model;
        m.set("tabs", Value::List(Tab::ALL.iter().map(|t| text(t.name())).collect()));
        m.set("layer_names", Value::List(LAYERS.iter().map(|l| text(l.label)).collect()));
        let slider = |label: &str, unit: &str, lo: f32, hi: f32, tab: Tab| {
            record(&[
                ("label", text(label)),
                ("unit", text(unit)),
                ("lo", Value::num(lo)),
                ("hi", Value::num(hi)),
                ("tab", Value::num(tab.index() as f32)),
            ])
        };
        let params = PARAMS
            .iter()
            .map(|p| {
                let (lo, hi) = p.span();
                slider(p.label, p.unit, lo, hi, p.tab)
            })
            .chain(TINT.iter().map(|t| slider(t.label, t.unit, 0.0, t.max, Tab::KeyColour)));
        m.set("params", Value::List(params.collect()));
    }

    /// Write what the sidebar shows into the document.
    fn write(&mut self, s: &Shown) {
        let m = &mut self.panel.doc.model;
        m.set("h", Value::num(s.window.h / panel::scale(s.ui)));
        m.set("w", Value::num(s.width));
        m.set("collapsed", Value::Bool(s.collapsed));
        let (lo, hi) = Inspector::widths();
        m.set("edge", Value::num(Inspector::edge(s.width)));
        m.set("edge_travel", Value::num(hi - lo));
        let mode = match s.mode {
            Mode::Rig => 0,
            Mode::Finish => 1,
            Mode::Lighting => 2,
        };
        m.set("mode", Value::int(mode));
        let made = |lines: &[Made]| {
            let lines = lines.iter().map(|l| {
                // A literal is labelled as it is written now, which a drag
                // moves before the scene that shows the tree again arrives.
                let leaf = l.leaf.map_or(-1, |i| i as i64);
                record(&[
                    ("depth", Value::num(l.depth as f32)),
                    ("written", text(&l.written)),
                    ("note", text(&l.note)),
                    ("leaf", Value::int(leaf)),
                ])
            });
            Value::List(lines.collect())
        };
        let vals = |sliders: &[Slider]| Value::List(sliders.iter().map(|s| Value::num(s.at)).collect());

        let f = &s.pages.finish;
        m.set("f_title", text(&f.title));
        m.set("f_picked", Value::Bool(f.picked));
        m.set("f_finish", Value::Bool(f.finish));
        m.set("f_colour", Value::colour(f.colour));
        m.set("f_hex", text(&f.hex));
        m.set("f_albedo", text(&f.albedo));
        m.set("f_lch", text(&f.lch));
        m.set("f_readout", text(&f.readout));
        m.set("f_emission", text(&f.emission));
        m.set("f_material", text(&f.material));
        // The drafts are the app's, which both pages say alike.
        let drafted = match s.mode {
            Mode::Lighting => &s.pages.lighting.drafted,
            Mode::Rig | Mode::Finish => &f.drafted,
        };
        m.set("f_drafted", text(drafted));
        let params = f.sliders.iter().map(|s| {
            record(&[
                ("label", text(&s.label)),
                ("unit", text(&s.unit)),
                ("lo", Value::num(s.lo)),
                ("hi", Value::num(s.hi)),
                ("literal", Value::Bool(s.literal)),
            ])
        });
        m.set("f_params", Value::List(params.collect()));
        m.set("f_vals", vals(&f.sliders));
        m.set("f_made", made(&f.made));
        m.set("f_leaf", Value::int(f.chosen.map_or(-1, |i| i as i64)));
        m.set("f_flag", Value::int(f.flag.map_or(-1, i64::from)));
        m.set("f_mats", Value::List(f.names.iter().map(|n| text(n)).collect()));
        m.set("f_mat", Value::int(f.named.map_or(-1, |i| i as i64)));
        let props = f.props.iter().map(|p| record(&[("name", text(&p.name)), ("value", text(&p.value))]));
        m.set("f_props", Value::List(props.collect()));
        m.set("f_prop", Value::int(f.prop as i64));

        let l = &s.pages.lighting;
        m.set("l_title", text(&l.title));
        let fields = l.fields.iter().map(|f| {
            let value = match f.written {
                true => f.value.clone(),
                false => format!("{}  prelude", f.value),
            };
            record(&[("name", text(&f.name)), ("value", text(&value))])
        });
        m.set("l_fields", Value::List(fields.collect()));
        m.set("l_field", Value::int(l.field.map_or(-1, |i| i as i64)));
        m.set("l_written", Value::Bool(l.written));
        m.set("l_from", text(&l.from));
        m.set("l_made", made(&l.made));
        m.set("l_leaf", Value::int(l.chosen.map_or(-1, |i| i as i64)));
        m.set("l_flag", Value::int(l.flag.map_or(-1, i64::from)));
        let params = l.sliders.iter().map(|s| {
            record(&[("label", text(&s.label)), ("unit", text(&s.unit)), ("lo", Value::num(s.lo)), ("hi", Value::num(s.hi))])
        });
        m.set("l_params", Value::List(params.collect()));
        m.set("l_vals", vals(&l.sliders));

        m.set("tab", Value::int(s.tab.index() as i64));
        m.set("source", Value::int(if s.source == Source::Viewer { 1 } else { 0 }));
        m.set("layers", Value::List(s.layers.iter().map(|on| Value::Bool(*on)).collect()));
        let vals = PARAMS
            .iter()
            .map(|p| p.normalized(&s.rig))
            .chain((0..TINT.len()).map(|i| rig::tint_normalized(i, &s.rig, s.hue)));
        m.set("vals", Value::List(vals.map(Value::num).collect()));
        let key = rig::key_color_shown(&s.rig);
        m.set("key_color", Value::colour(key));
        m.set("key_hex", text(&rig::hex(key)));
        m.set("caption", text(&caption(&s.layers)));
        m.set("zoom", text(&format!("{:.0}%", s.zoom * 100.0)));
        m.set("pixels", Value::Bool(s.pixels));
        let scheme = match s.choice {
            None => 0,
            Some(Scheme::Light) => 1,
            Some(Scheme::Dark) => 2,
        };
        m.set("scheme", Value::int(scheme));
    }

    /// The sidebar for a `window` this big, at `unit` device pixels per
    /// logical one, lit and coloured as the prelude says rather than as the
    /// viewed scene does, and where it goes: at the window's right edge.
    ///
    /// The scene is in the document's own units and the fit is separate, as a
    /// scene's is, because that is what the router hit-tests with: handed a
    /// list already fitted, it finds the controls' regions where the document
    /// left them, since fitting moves what is drawn and not what is touched.
    /// Draw `scene.display.fitted(fit)`, and give the router the scene and the
    /// fit.
    ///
    /// Empty when the sidebar is hidden, so the router finds nothing to hold.
    ///
    /// Built again only when something it shows has changed; otherwise this
    /// is the scene the last call built, which is what lets a frame that only
    /// pans the canvas leave the sidebar's document unevaluated.
    pub fn scene(
        &mut self,
        insp: &Inspector,
        pages: &Pages,
        window: LogicalSize,
        unit: ScaleFactor,
        metrics: &mut dyn TextMeasure,
    ) -> (&Scene, Fit) {
        let shown = self.shown(insp, pages, window, unit);
        if self.built.as_ref().is_none_or(|(was, ..)| *was != shown) {
            let (scene, dock) = self.build(&shown, insp, metrics);
            self.built = Some((shown, Arc::new(scene), dock));
        }
        let (_, scene, dock) = self.built.as_ref().expect("just built");
        (&**scene, dock.fit(window, unit))
    }

    /// Whether [`scene`](Self::scene) would build a scene other than the
    /// last, for a host that builds only when something changed.
    pub fn stale(&self, insp: &Inspector, pages: &Pages, window: LogicalSize, unit: ScaleFactor) -> bool {
        let shown = self.shown(insp, pages, window, unit);
        self.built.as_ref().is_none_or(|(was, ..)| *was != shown)
    }

    fn shown(&self, insp: &Inspector, pages: &Pages, window: LogicalSize, unit: ScaleFactor) -> Shown {
        Shown {
            window,
            unit,
            pointer: self.pointer.clone(),
            scheme: self.panel.doc.scheme(),
            shown: insp.shown,
            collapsed: insp.collapsed,
            ui: insp.ui,
            width: insp.width,
            mode: insp.mode,
            pages: pages.clone(),
            tab: insp.tab,
            source: insp.source,
            rig: insp.rig,
            hue: insp.hue,
            layers: insp.layers,
            zoom: insp.zoom,
            pixels: insp.pixels,
            choice: insp.scheme,
        }
    }

    /// The scene last built, for routing a gesture to the controls that were
    /// drawn, and how it docks. `None` before the first.
    pub fn last(&self) -> Option<(&Arc<Scene>, Dock)> {
        self.built.as_ref().map(|(_, scene, dock)| (scene, *dock))
    }

    /// The scene, and how it docks: against the window's right edge, across
    /// the panel's width whether or not it is folded, so the switch that
    /// opens it stays where the one that closed it was, and taking from the
    /// canvas only what it covers.
    fn build(&mut self, shown: &Shown, insp: &Inspector, metrics: &mut dyn TextMeasure) -> (Scene, Dock) {
        let doc = &self.panel.doc;
        if !shown.shown {
            let empty = DisplayList { viewport: shown.window.as_scene(), ..Default::default() };
            let dock = Dock { edge: Edge::Right, scale: 1.0, across: 0.0, takes: 0.0 };
            return (Scene::new(empty, doc.materials().clone(), *doc.lighting()), dock);
        }
        self.write(shown);
        let doc = &mut self.panel.doc;
        doc.pointer(shown.pointer.0, &shown.pointer.1);
        let s = doc.scene(0.0, metrics).unwrap_or_else(|e| panic!("{e}"));
        let dock = Dock { edge: Edge::Right, scale: panel::scale(shown.ui), across: insp.panel_w(), takes: insp.sidebar_w() };
        (s, dock)
    }

    /// The control the router has under the pointer and the ones it holds
    /// down, so a held switch sinks.
    pub fn pointer(&mut self, hover: Option<Id>, pressed: Vec<Id>) {
        self.pointer = (hover, pressed);
    }

    /// What a gesture on the document asks for, if anything.
    ///
    /// A control is told apart by the slot it is bound to and the payload or
    /// element it writes, which is what the document's last frame recorded.
    /// A binding nothing here answers is a mistake in `inspector.fui`, and
    /// panics rather than doing nothing when clicked.
    pub fn intent(&self, action: Action) -> Option<Intent> {
        let id = match action {
            Action::Activate { id } | Action::SetValue { id, .. } => id,
            // A finish slider's gesture is one step of the edits it makes.
            Action::Begin { id } | Action::End { id } | Action::Cancel { id } => {
                let b = self.panel.doc.binding_of(id)?;
                if b.slot != "f_vals" && b.slot != "l_vals" {
                    return None;
                }
                let cancel = matches!(action, Action::Cancel { .. });
                return Some(Intent::Revise(if cancel { Revision::Abandon } else { Revision::Close }));
            }
            _ => return None,
        };
        let b = self.panel.doc.binding_of(id)?;
        let num = || b.payload.as_ref().and_then(Value::as_num);
        let command = match (action, b.slot.as_str(), b.index) {
            (Action::SetValue { normalized, .. }, "vals", Some(i)) if i < PARAMS.len() => {
                Command::Param(i, normalized)
            }
            (Action::SetValue { normalized, .. }, "vals", Some(i)) => Command::Tint(i - PARAMS.len(), normalized),
            (Action::SetValue { normalized, .. }, "f_vals", Some(slider)) => {
                return Some(Intent::Finish { slider, normalized });
            }
            (Action::SetValue { normalized, .. }, "l_vals", Some(slider)) => {
                return Some(Intent::Rig { slider, normalized });
            }
            (Action::SetValue { normalized, .. }, "edge", _) => Command::Edge(normalized),
            (Action::SetValue { .. }, slot, _) => {
                panic!("`inspector.fui` drags a control bound to `{slot}`, which nothing answers")
            }
            (_, "tab", _) => {
                let i = num()? as usize;
                Command::Tab(*Tab::ALL.get(i).unwrap_or_else(|| panic!("`inspector.fui` has a tab {i}")))
            }
            (_, "f_leaf", _) => return Some(Intent::Literal(num()? as usize)),
            (_, "f_flag", _) => return Some(Intent::Flag(num()? == 1.0)),
            (_, "f_mat", _) => return Some(Intent::Material(num()? as usize)),
            (_, "f_prop", _) => return Some(Intent::Prop(num()? as usize)),
            (_, "l_field", _) => return Some(Intent::Field(num()? as usize)),
            (_, "l_leaf", _) => return Some(Intent::RigLiteral(num()? as usize)),
            (_, "l_flag", _) => return Some(Intent::RigFlag(num()? == 1.0)),
            (_, "mode", _) => Command::Mode(match num()? as usize {
                0 => Mode::Rig,
                1 => Mode::Finish,
                2 => Mode::Lighting,
                other => panic!("`inspector.fui` has a mode switch writing {other}, which nothing answers"),
            }),
            (_, "source", _) => Command::Source(if num()? == 0.0 { Source::Scene } else { Source::Viewer }),
            (_, "layers", Some(i)) => Command::Layer(i),
            (_, "pixels", _) => Command::Pixels,
            (_, "collapsed", _) => Command::Collapse,
            (_, "scheme", _) => Command::Scheme(match num()? as usize {
                0 => None,
                1 => Some(Scheme::Light),
                2 => Some(Scheme::Dark),
                other => panic!("`inspector.fui` has a scheme switch writing {other}, which nothing answers"),
            }),
            (_, "act", _) => match b.payload.as_ref() {
                Some(Value::Str(name)) if name.as_str() == "override" => return Some(Intent::Override),
                Some(Value::Str(name)) => match revision(name.as_str()) {
                    Some(revision) => return Some(Intent::Revise(revision)),
                    None => momentary(name.as_str()),
                },
                other => panic!("`inspector.fui` has a momentary switch writing {other:?}, not a name"),
            },
            (_, slot, _) => panic!("`inspector.fui` binds a control to `{slot}`, which nothing answers"),
        };
        Some(Intent::Inspector(command))
    }
}

/// The revision the finish page's momentary switch that writes `name` into
/// `act` asks for, if it is one of those.
fn revision(name: &str) -> Option<Revision> {
    Some(match name {
        "undo" => Revision::Undo,
        "redo" => Revision::Redo,
        "revert" => Revision::Revert,
        "commit" => Revision::Commit,
        _ => return None,
    })
}

/// What the momentary switch that writes `name` into `act` does.
fn momentary(name: &str) -> Command {
    match name {
        "all" => Command::AllLayers(true),
        "none" => Command::AllLayers(false),
        "normalize" => Command::Normalize,
        "zoom_out" => Command::Zoom(false),
        "zoom_in" => Command::Zoom(true),
        "fit" => Command::ZoomFit,
        "one" => Command::ZoomOne,
        "reset" => Command::ResetRig,
        "print" => Command::PrintRig,
        other => panic!("`inspector.fui` names a momentary switch `{other}` that nothing answers"),
    }
}

/// What the shading page says is missing, from the descriptions the table
/// already carries. All off is not flat paint: with no key and no ambient
/// there is no light at all, and what is left is only what makes its own.
fn caption(layers: &Layers) -> String {
    let off: Vec<usize> = (0..LAYERS.len()).filter(|i| !layers[*i]).collect();
    match off.as_slice() {
        [] => "switch a layer off to see what it was doing".into(),
        [i] => format!("without {}", LAYERS[*i].what),
        _ if off.len() == LAYERS.len() => "no light at all; only what makes its own".into(),
        _ => format!("{} layers off", off.len()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_caption_says_what_is_missing() {
        let mut layers = [true; LAYERS.len()];
        assert_eq!(caption(&layers), "switch a layer off to see what it was doing");
        layers[5] = false;
        assert_eq!(caption(&layers), "without glow past diffuse white");
        layers[0] = false;
        assert_eq!(caption(&layers), "2 layers off");
        assert_eq!(caption(&[false; LAYERS.len()]), "no light at all; only what makes its own");
    }

    #[test]
    fn the_tables_are_written_from_rust_and_the_document_agrees_with_them() {
        // The document carries defaults for being opened alone. They are the
        // same names, or the sidebar looks different before its first frame.
        let doc = fairlightui_lang::Document::open_in(panel::files().unwrap(), path()).unwrap_or_else(|e| panic!("{e}"));
        let names = |slot: &str| -> Vec<String> {
            let Some(Value::List(xs)) = doc.model.get(slot) else { panic!("no list `{slot}`") };
            xs.iter()
                .map(|v| match v {
                    Value::Str(s) => s.as_str().to_string(),
                    other => panic!("{other:?} in `{slot}`"),
                })
                .collect()
        };
        assert_eq!(names("tabs"), Tab::ALL.map(|t| t.name()));
        assert_eq!(names("layer_names"), LAYERS.map(|l| l.label));
    }

    #[test]
    fn every_momentary_switch_in_the_document_is_answered() {
        // Each name the document writes into `act`, found in its source, so
        // a switch added there without a command here fails now rather than
        // when it is clicked.
        let src = panel::files().unwrap().read_to_string(&path()).unwrap();
        let mut names = 0;
        for line in src.lines().filter(|l| l.contains("slot = model.act")) {
            let (_, after) = line.split_once("value = \"").expect("a momentary switch writes a name");
            let name = after.split('"').next().unwrap();
            if name != "override" && revision(name).is_none() {
                momentary(name);
            }
            names += 1;
        }
        assert!(names >= 9, "found only {names} momentary switches");
    }
}
