//! The viewer's sidebar, drawn by a document.
//!
//! `inspector.fui` is a view of [`Inspector`] and nothing more. Before each
//! frame its model is written from the inspector's state; a click on it is
//! read back as which control it was and turned into the [`Action`] the
//! inspector already answers, so [`Inspector::apply`] is the controller and
//! the document decides nothing. What the document would have stored is
//! overwritten on the next frame.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::SystemTime;

use fairlightui_core::fit::Fit;
use fairlightui_core::geom::Size;
use fairlightui_core::window::{LogicalPoint, LogicalSize, ScaleFactor};
use fairlightui_core::node::Id;
use fairlightui_core::text::{Str, TextMeasure};
use fairlightui_core::ui::Action;
use fairlightui_core::scene::Scene;
use fairlightui_lang::{Document, Scheme, Value};

use fairlightui_core::lighting::Lighting;

use crate::inspector::{
    self, Inspector, LAYERS, Mode, PARAMS, Source, TINT, Tab, finish_id, key_color_shown, layer_id, param_id,
    tab_id, tint_id, tint_normalized,
};
use crate::picker;

/// How much larger than its own units the document is drawn at a UI scale of
/// one.
///
/// The uilib controls are written against a seven-pixel label and the
/// sidebar's labels are ten, so the document is written at seven tenths of
/// its size on screen and drawn up to it, `--ui-scale` on top.
pub const SCALE: f32 = 10.0 / 7.0;

/// Where the document is: beside this file, in the source tree.
pub fn path() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/src/inspector.fui"))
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
        s.doc.scene(0.0, &mut m).unwrap_or_else(|e| panic!("{e}")).display.viewport
    })
}

pub struct Sidebar {
    doc: Document,
    stamp: Vec<Option<SystemTime>>,
    /// The last complaint about an edit that would not load, so it is said
    /// once rather than every frame.
    reported: Option<String>,
    /// What the router has under the pointer and what it holds down.
    pointer: (Option<Id>, Vec<Id>),
    /// The last scene built, what it was built from, and where it goes.
    built: Option<(Shown, Scene, Fit)>,
}

/// Everything the sidebar's scene is built from.
///
/// The document reads nothing else -- not the clock, not the scene beside it
/// -- so two equal ones build the same scene, and a frame that changes none
/// of this draws the one already built. [`Sidebar::write`] reads only this,
/// so a field written into the document cannot be left out of the
/// comparison.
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
    finish: picker::View,
    tab: Tab,
    source: Source,
    rig: Lighting,
    hue: f32,
    layers: [bool; LAYERS.len()],
    zoom: f32,
    pixels: bool,
    choice: Option<Scheme>,
}

impl Sidebar {
    pub fn open() -> Result<Sidebar, String> {
        let doc = Document::open(path())?;
        let stamp = doc.stamp();
        let mut s = Sidebar { doc, stamp, reported: None, pointer: (None, Vec::new()), built: None };
        s.write_params();
        Ok(s)
    }

    /// Reload the document if any file it was read from has been saved
    /// since, keeping the one it had if the new one will not load. Returns
    /// what to say about it, if anything.
    pub fn refresh(&mut self) -> Option<String> {
        if self.doc.stamp() == self.stamp {
            return None;
        }
        self.stamp = self.doc.stamp();
        match Sidebar::open() {
            Ok(mut fresh) => {
                if let Err(e) = fresh.scheme(self.doc.scheme()) {
                    return Some(format!("sidebar: will not draw {}\n{e}\n", self.doc.scheme()));
                }
                *self = fresh;
                Some("sidebar: reloaded\n".into())
            }
            Err(e) if self.reported.as_ref() != Some(&e) => {
                self.reported = Some(e.clone());
                Some(format!("sidebar: changed, and will not load\n{e}\n"))
            }
            Err(_) => None,
        }
    }

    /// Draw in `scheme`, as the scene beside it is.
    pub fn scheme(&mut self, scheme: Scheme) -> Result<(), String> {
        self.doc.set_scheme(scheme)
    }

    /// The table of rig sliders, which does not change: [`PARAMS`], then
    /// [`TINT`], so a slider's index past the first is the second's.
    fn write_params(&mut self) {
        let slider = |label: &'static str, unit: &'static str, lo: f32, hi: f32, tab: Tab| {
            let tab = Tab::ALL.iter().position(|t| *t == tab).expect("a tab");
            record(&[
                ("label", Value::Str(Str::from(label))),
                ("unit", Value::Str(Str::from(unit))),
                ("lo", Value::num(lo)),
                ("hi", Value::num(hi)),
                ("tab", Value::num(tab as f32)),
            ])
        };
        let params: Vec<Value> = PARAMS
            .iter()
            .map(|p| slider(p.label, p.unit, p.min, p.max, p.tab))
            .chain(TINT.iter().map(|(label, unit, hi)| slider(label, unit, 0.0, *hi, Tab::KeyColour)))
            .collect();
        self.doc.model.set("params", Value::List(params.into()));
    }

    /// Write what the sidebar shows into the document.
    fn write(&mut self, s: &Shown) {
        let m = &mut self.doc.model;
        m.set("h", Value::num(s.window.h / (SCALE * s.ui)));
        m.set("w", Value::num(s.width));
        m.set("collapsed", Value::Bool(s.collapsed));
        let (lo, hi) = Inspector::widths();
        m.set("edge", Value::num(Inspector::edge(s.width)));
        m.set("edge_travel", Value::num(hi - lo));
        m.set("mode", Value::num(if s.mode == Mode::Finish { 1.0 } else { 0.0 }));
        let f = &s.finish;
        let text = |t: &str| Value::Str(Str::from(t.to_string()));
        m.set("f_title", text(&f.title));
        m.set("f_picked", Value::Bool(f.picked));
        m.set("f_colour", Value::colour(f.colour));
        m.set("f_hex", text(&f.hex));
        m.set("f_albedo", text(&f.albedo));
        m.set("f_lch", text(&f.lch));
        m.set("f_readout", text(&f.readout));
        m.set("f_emission", text(&f.emission));
        m.set("f_material", text(&f.material));
        let params = f.sliders.iter().map(|(label, unit, lo, hi, albedo, _)| {
            record(&[
                ("label", text(label)),
                ("unit", Value::Str(Str::from(*unit))),
                ("lo", Value::num(*lo)),
                ("hi", Value::num(*hi)),
                ("albedo", Value::Bool(*albedo)),
            ])
        });
        m.set("f_params", Value::List(params.collect()));
        m.set("f_vals", Value::List(f.sliders.iter().map(|s| Value::num(s.5)).collect()));
        let tab = Tab::ALL.iter().position(|t| *t == s.tab).expect("a tab");
        m.set("tab", Value::num(tab as f32));
        m.set("source", Value::num(if s.source == Source::Viewer { 1.0 } else { 0.0 }));
        let layers: Vec<Value> = s.layers.iter().map(|on| Value::Bool(*on)).collect();
        m.set("layers", Value::List(layers.into()));
        let vals: Vec<Value> = PARAMS
            .iter()
            .map(|p| Value::num(p.normalized(&s.rig)))
            .chain((0..TINT.len()).map(|i| Value::num(tint_normalized(i, &s.rig, s.hue))))
            .collect();
        m.set("vals", Value::List(vals.into()));
        let key = key_color_shown(&s.rig);
        let [r, g, b, _] = key.to_srgb8();
        m.set("key_color", Value::colour(key));
        m.set("key_hex", Value::Str(Str::from(format!("#{r:02x}{g:02x}{b:02x}"))));
        m.set("caption", Value::Str(Str::from(caption(&s.layers))));
        m.set("zoom", Value::Str(Str::from(format!("{:.0}%", s.zoom * 100.0))));
        m.set("pixels", Value::Bool(s.pixels));
        let scheme = match s.choice {
            None => 0.0,
            Some(Scheme::Light) => 1.0,
            Some(Scheme::Dark) => 2.0,
        };
        m.set("scheme", Value::num(scheme));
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
        finish: &picker::View,
        window: LogicalSize,
        unit: ScaleFactor,
        metrics: &mut dyn TextMeasure,
    ) -> (&Scene, Fit) {
        let shown = Shown {
            window,
            unit,
            pointer: self.pointer.clone(),
            scheme: self.doc.scheme(),
            shown: insp.shown,
            collapsed: insp.collapsed,
            ui: insp.ui,
            width: insp.width,
            mode: insp.mode,
            finish: finish.clone(),
            tab: insp.tab,
            source: insp.source,
            rig: insp.rig,
            hue: insp.hue,
            layers: insp.layers,
            zoom: insp.zoom,
            pixels: insp.pixels,
            choice: insp.scheme,
        };
        if self.built.as_ref().is_none_or(|(was, ..)| *was != shown) {
            let (scene, fit) = self.build(&shown, insp.panel_w(), metrics);
            self.built = Some((shown, scene, fit));
        }
        let (_, scene, fit) = self.built.as_ref().expect("just built");
        (scene, *fit)
    }

    /// The scene last built, for routing a gesture to the controls that were
    /// drawn. `None` before the first.
    pub fn last(&self) -> Option<(&Scene, Fit)> {
        self.built.as_ref().map(|(_, scene, fit)| (scene, *fit))
    }

    fn build(&mut self, shown: &Shown, panel_w: f32, metrics: &mut dyn TextMeasure) -> (Scene, Fit) {
        if !shown.shown {
            let empty = fairlightui_core::display::DisplayList { viewport: shown.window.as_scene(), ..Default::default() };
            return (Scene::new(empty, self.doc.materials().clone(), *self.doc.lighting()), Fit::IDENTITY);
        }
        self.write(shown);
        self.doc.pointer(shown.pointer.0, &shown.pointer.1);
        let s = self.doc.scene(0.0, metrics).unwrap_or_else(|e| panic!("{e}"));
        // Its place in the window's logical pixels, then those in device
        // pixels.
        let at = LogicalPoint::new(shown.window.w - panel_w, 0.0).to_device(shown.unit);
        let fit = Fit { scale: SCALE * shown.ui * shown.unit.get(), dx: at.x, dy: at.y };
        (s, fit)
    }

    /// The control the router has under the pointer and the ones it holds
    /// down, so a held switch sinks.
    pub fn pointer(&mut self, hover: Option<Id>, pressed: Vec<Id>) {
        self.pointer = (hover, pressed);
    }

    /// What a gesture on the document means to the inspector, if anything.
    ///
    /// A control is told apart by the slot it is bound to and the payload or
    /// element it writes, which is what the document's last frame recorded.
    pub fn intent(&self, action: Action) -> Option<Action> {
        let id = match action {
            Action::Activate { id } | Action::SetValue { id, .. } => id,
            _ => return None,
        };
        let b = self.doc.binding_of(id)?;
        if let Action::SetValue { normalized, .. } = action {
            return match (b.slot.as_str(), b.index) {
                ("vals", Some(i)) if i < PARAMS.len() => Some(Action::SetValue { id: param_id(i), normalized }),
                ("vals", Some(i)) => Some(Action::SetValue { id: tint_id(i - PARAMS.len()), normalized }),
                ("f_vals", Some(i)) => Some(Action::SetValue { id: finish_id(i), normalized }),
                ("edge", _) => Some(Action::SetValue { id: inspector::EDGE, normalized }),
                _ => None,
            };
        }
        let to = match (b.slot.as_str(), b.index, &b.payload) {
            ("tab", _, Some(v)) => tab_id(v.as_num()? as usize),
            ("mode", _, Some(v)) if v.as_num()? == 0.0 => inspector::MODE_RIG,
            ("mode", _, Some(_)) => inspector::MODE_FINISH,
            ("source", _, Some(v)) if v.as_num()? == 0.0 => inspector::SOURCE_SCENE,
            ("source", _, Some(_)) => inspector::SOURCE_VIEWER,
            ("layers", Some(i), _) => layer_id(i),
            ("pixels", _, _) => inspector::PIXELS,
            ("collapsed", _, _) => inspector::COLLAPSE,
            ("scheme", _, Some(v)) => match v.as_num()? as usize {
                0 => inspector::SCHEME_SYSTEM,
                1 => inspector::SCHEME_LIGHT,
                2 => inspector::SCHEME_DARK,
                other => panic!("`inspector.fui` has a scheme switch writing {other}, which nothing answers"),
            },
            ("act", _, Some(Value::Str(name))) => match name.as_str() {
                "all" => inspector::ALL_ON,
                "none" => inspector::ALL_OFF,
                "normalize" => inspector::NORMALIZE,
                "zoom_out" => inspector::ZOOM_OUT,
                "zoom_in" => inspector::ZOOM_IN,
                "fit" => inspector::ZOOM_FIT,
                "one" => inspector::ZOOM_ONE,
                "reset" => inspector::RESET_RIG,
                "print" => inspector::PRINT_RIG,
                other => panic!("`inspector.fui` names a momentary switch `{other}` that nothing answers"),
            },
            (slot, ..) => panic!("`inspector.fui` binds a control to `{slot}`, which nothing answers"),
        };
        Some(Action::Activate { id: to })
    }
}

/// What the shading page says is missing, from the descriptions the table
/// already carries. All off is not flat paint: with no key and no ambient
/// there is no light at all, and what is left is only what makes its own.
fn caption(layers: &[bool; LAYERS.len()]) -> String {
    let off: Vec<usize> = (0..LAYERS.len()).filter(|i| !layers[*i]).collect();
    match off.as_slice() {
        [] => "switch a layer off to see what it was doing".into(),
        [i] => format!("without {}", LAYERS[*i].1),
        _ if off.len() == LAYERS.len() => "no light at all; only what makes its own".into(),
        _ => format!("{} layers off", off.len()),
    }
}

fn record(fields: &[(&str, Value)]) -> Value {
    let fields: Vec<(String, Value)> = fields.iter().map(|(k, v)| (k.to_string(), v.clone())).collect();
    Value::Record(Arc::from(fields))
}
