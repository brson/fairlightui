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
use fairlightui_core::node::Id;
use fairlightui_core::text::{Str, TextMeasure};
use fairlightui_core::ui::Action;
use fairlightui_io::Scene;
use fairlightui_lang::{Document, Scheme, Value};

use crate::inspector::{
    self, Inspector, LAYERS, PARAMS, Source, Tab, layer_id, param_id, tab_id,
};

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
}

impl Sidebar {
    pub fn open() -> Result<Sidebar, String> {
        let doc = Document::open(path())?;
        let stamp = doc.stamp();
        let mut s = Sidebar { doc, stamp, reported: None };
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

    /// The table of rig fields, which does not change.
    fn write_params(&mut self) {
        let params: Vec<Value> = PARAMS
            .iter()
            .map(|p| {
                let tab = Tab::ALL.iter().position(|t| *t == p.tab).expect("a tab");
                record(&[
                    ("label", Value::Str(Str::from(p.label))),
                    ("unit", Value::Str(Str::from(p.unit))),
                    ("lo", Value::num(p.min)),
                    ("hi", Value::num(p.max)),
                    ("tab", Value::num(tab as f32)),
                ])
            })
            .collect();
        self.doc.model.set("params", Value::List(params.into()));
    }

    /// Write what `insp` shows into the document, for a sidebar `h` logical
    /// pixels tall.
    fn write(&mut self, insp: &Inspector, h: f32) {
        let m = &mut self.doc.model;
        m.set("h", Value::num(h / (SCALE * insp.ui)));
        let tab = Tab::ALL.iter().position(|t| *t == insp.tab).expect("a tab");
        m.set("tab", Value::num(tab as f32));
        m.set("source", Value::num(if insp.source == Source::Viewer { 1.0 } else { 0.0 }));
        let layers: Vec<Value> = insp.layers.iter().map(|on| Value::Bool(*on)).collect();
        m.set("layers", Value::List(layers.into()));
        let vals: Vec<Value> = PARAMS.iter().map(|p| Value::num(p.normalized(&insp.rig))).collect();
        m.set("vals", Value::List(vals.into()));
        m.set("caption", Value::Str(Str::from(caption(&insp.layers))));
        m.set("zoom", Value::Str(Str::from(format!("{:.0}%", insp.zoom * 100.0))));
        m.set("pixels", Value::Bool(insp.pixels));
        let scheme = match insp.scheme {
            None => 0.0,
            Some(Scheme::Light) => 1.0,
            Some(Scheme::Dark) => 2.0,
        };
        m.set("scheme", Value::num(scheme));
    }

    /// The sidebar for a `window` logical pixels big, lit and coloured as the
    /// prelude says rather than as the viewed scene does, and where it goes:
    /// at the window's right edge, in the window's logical pixels.
    ///
    /// The scene is in the document's own units and the fit is separate, as a
    /// scene's is, because that is what the router hit-tests with: handed a
    /// list already fitted, it finds the controls' regions where the document
    /// left them, since fitting moves what is drawn and not what is touched.
    /// Draw `scene.display.fitted(fit)`, and give the router the scene and the
    /// fit.
    ///
    /// Empty when the sidebar is hidden, so the router finds nothing to hold.
    pub fn scene(&mut self, insp: &Inspector, window: Size, metrics: &mut dyn TextMeasure) -> (Scene, Fit) {
        if !insp.shown {
            let empty = fairlightui_core::display::DisplayList { viewport: window, ..Default::default() };
            return (Scene::new(empty, self.doc.materials().clone(), *self.doc.lighting()), Fit::IDENTITY);
        }
        self.write(insp, window.h);
        let s = self.doc.scene(0.0, metrics).unwrap_or_else(|e| panic!("{e}"));
        let fit = Fit { scale: SCALE * insp.ui, dx: window.w - insp.sidebar_w(), dy: 0.0 };
        (s, fit)
    }

    /// The control the router has under the pointer and the one it holds
    /// down, so a held switch sinks.
    pub fn pointer(&self, hover: Option<Id>, pressed: Option<Id>) {
        self.doc.pointer(hover, pressed);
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
                ("vals", Some(i)) => Some(Action::SetValue { id: param_id(i), normalized }),
                _ => None,
            };
        }
        let to = match (b.slot.as_str(), b.index, &b.payload) {
            ("tab", _, Some(v)) => tab_id(v.as_num()? as usize),
            ("source", _, Some(v)) if v.as_num()? == 0.0 => inspector::SOURCE_SCENE,
            ("source", _, Some(_)) => inspector::SOURCE_VIEWER,
            ("layers", Some(i), _) => layer_id(i),
            ("pixels", _, _) => inspector::PIXELS,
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
