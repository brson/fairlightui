//! The viewer's sidebar, drawn by documents with Rust behind them.
//!
//! `inspector.fui` is the sidebar's frame, and its three pages are
//! components of their own: `rig_page.fui`, `finish_page.fui` and
//! `lighting_page.fui`. Behind the frame is a [`Frame`] and behind each page
//! a controller of its own, which write what the page shows and turn what
//! its controls write into what they ask for.
//!
//! What they show is not theirs. The rig is the [`Inspector`], which the
//! window keeps and tells the sidebar of; the finish page is a
//! [`Picker`](picker::Picker) and the lighting page a
//! [`LightingPage`](lighting_page::LightingPage), which hear the viewed scene
//! and each other's edits whether they are shown or not. So [`Sidebar`]
//! keeps those, shares them with the controllers, and has the controllers
//! write them out again whenever it changes them. What a gesture asks of the
//! window and of the viewed source comes back from [`Sidebar::apply`] as
//! [`Said`], an edit one page made having been told to the other.

use std::cell::{Ref, RefCell, RefMut};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

use fairlightui_core::display::DisplayList;
use fairlightui_core::fit::Fit;
use fairlightui_core::geom::{Point, Size};
use fairlightui_core::node::Id;
use fairlightui_core::scene::Scene;
use fairlightui_core::source::{Revision, SourceEdit};
use fairlightui_core::text::TextMeasure;
use fairlightui_core::ui::Action;
use fairlightui_core::window::{LogicalSize, ScaleFactor};
use fairlightui_lang::{Controller, Document, Hosted, Notice, Scheme, Scope, Value};

use crate::browser::Ident;
use crate::inspector::{Command, Inspector, Mode, Source, Tab};
use crate::layout::{Dock, Edge};
use crate::lighting_page::LightingPage;
use crate::literals::{Made, Slider};
use crate::panel::{self, record, text};
use crate::picker::Picker;
use crate::rig::{self, LAYERS, Layers, PARAMS, TINT};

/// Where the document is.
pub fn path() -> PathBuf {
    panel::path("inspector.fui")
}

/// The document's width and its shortest height, in its own units.
///
/// What the window is sized from, so it is asked of the document rather than
/// written down a second time here: evaluated once, with no height asked for,
/// which leaves the scene as tall as its contents need. Drawn as written,
/// with no Rust behind it, since the Rust asks this.
pub fn design() -> Size {
    static DESIGN: OnceLock<Size> = OnceLock::new();
    *DESIGN.get_or_init(|| {
        let doc = Document::open_in(panel::files().unwrap_or_else(|e| panic!("{e}")), path()).unwrap_or_else(|e| panic!("{e}"));
        let mut m = fairlightui_text::bundled::shaper();
        doc.scene(0.0, &mut m).unwrap_or_else(|e| panic!("{e}")).display.viewport
    })
}

/// What a gesture on the sidebar asks for.
#[derive(Clone, PartialEq, Debug)]
pub enum Said {
    /// Of the inspector, which the window keeps.
    Command(Command),
    /// Of the viewed source: an edit one of the pages made, a slider's
    /// gesture beginning, ending or abandoned, or an undo, a redo, a revert
    /// or a commit. Each page has been told of it already.
    Revise(Revision),
}

/// The pages that rewrite the viewed document.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Page {
    Finish,
    Lighting,
}

/// What a controller asks for, which the sidebar passes on.
enum Out {
    Command(Command),
    /// An edit `Page` made, which the other is told of.
    Edit(Page, SourceEdit),
    /// A revision both pages are told of.
    Revise(Revision),
}

/// What the sidebar shares with the controllers behind its documents.
struct Shared {
    insp: RefCell<Inspector>,
    picker: RefCell<Picker>,
    lighting: RefCell<LightingPage>,
    out: RefCell<Vec<Out>>,
}

impl Shared {
    fn ask(&self, out: Out) {
        self.out.borrow_mut().push(out);
    }

    /// A page's edit, and the step of its own that a switch's is.
    fn edited(&self, page: Page, edit: Option<SourceEdit>, closed: bool) {
        let Some(edit) = edit else { return };
        self.ask(Out::Edit(page, edit));
        if closed {
            self.ask(Out::Revise(Revision::Close));
        }
    }
}

/// A controller that writes what its document shows, which the sidebar
/// asks of it whenever it changes that.
trait Writes: Controller {
    fn write(&mut self, scope: &mut Scope<'_>);
}

fn int(scope: &Scope<'_>, name: &str) -> i64 {
    scope.get(name).as_int().expect("an int")
}

fn nums(scope: &Scope<'_>, name: &str) -> Vec<f32> {
    let Value::List(xs) = scope.get(name) else { panic!("`{name}` is a list") };
    xs.iter().map(|v| v.as_num().expect("a number")).collect()
}

/// Which of `now` differ from `was`, and what they are now.
fn moved(was: &[f32], now: &[f32]) -> Vec<(usize, f32)> {
    now.iter().enumerate().filter(|(i, v)| was.get(*i) != Some(v)).map(|(i, v)| (i, *v)).collect()
}

/// The momentary switch pressed, if one was, its slot set back so the next
/// press of the same is heard.
fn pressed(scope: &mut Scope<'_>) -> Option<String> {
    let Value::Str(name) = scope.get("act") else { panic!("`act` is a name") };
    let name = name.as_str().to_string();
    if name.is_empty() {
        return None;
    }
    scope.set("act", text(""));
    Some(name)
}

/// The Rust behind `inspector.fui` itself: folding it away, the mode, the
/// drafts, the scheme, the zoom and the width.
struct Frame {
    shared: Rc<Shared>,
    /// What the switches that toggle were, as last written or heard.
    collapsed: bool,
    pixels: bool,
}

impl Controller for Frame {
    fn start(&mut self, scope: &mut Scope<'_>) {
        self.write(scope);
    }

    fn changed(&mut self, scope: &mut Scope<'_>, slot: &str) {
        let shared = &self.shared;
        let command = match slot {
            "collapsed" | "pixels" => {
                let now = scope.get(slot).as_bool().expect("a bool");
                let was = if slot == "collapsed" { &mut self.collapsed } else { &mut self.pixels };
                if std::mem::replace(was, now) == now {
                    return;
                }
                if slot == "collapsed" { Command::Collapse } else { Command::Pixels }
            }
            "mode" => Command::Mode(match int(scope, "mode") {
                0 => Mode::Rig,
                1 => Mode::Finish,
                2 => Mode::Lighting,
                other => panic!("`inspector.fui` has a mode switch writing {other}, which nothing answers"),
            }),
            "scheme" => Command::Scheme(match int(scope, "scheme") {
                0 => None,
                1 => Some(Scheme::Light),
                2 => Some(Scheme::Dark),
                other => panic!("`inspector.fui` has a scheme switch writing {other}, which nothing answers"),
            }),
            "edge" => Command::Edge(scope.get("edge").as_num().expect("a number")),
            "act" => {
                let Some(name) = pressed(scope) else { return };
                if let Some(revision) = revision(&name) {
                    return shared.ask(Out::Revise(revision));
                }
                momentary(&name)
            }
            _ => return,
        };
        shared.ask(Out::Command(command));
    }
}

impl Writes for Frame {
    fn write(&mut self, scope: &mut Scope<'_>) {
        let insp = self.shared.insp.borrow();
        scope.set("w", Value::num(insp.width));
        scope.set("edge", Value::num(Inspector::edge(insp.width)));
        scope.set("collapsed", Value::Bool(insp.collapsed));
        scope.set("pixels", Value::Bool(insp.pixels));
        (self.collapsed, self.pixels) = (insp.collapsed, insp.pixels);
        let mode = match insp.mode {
            Mode::Rig => 0,
            Mode::Finish => 1,
            Mode::Lighting => 2,
        };
        scope.set("mode", Value::int(mode));
        // The drafts are the app's, which both pages say alike.
        let drafted = match insp.mode {
            Mode::Lighting => self.shared.lighting.borrow().view().drafted,
            Mode::Rig | Mode::Finish => self.shared.picker.borrow().view().drafted,
        };
        scope.set("drafted", text(&drafted));
        scope.set("zoom", text(&format!("{:.0}%", insp.zoom * 100.0)));
        let scheme = match insp.scheme {
            None => 0,
            Some(Scheme::Light) => 1,
            Some(Scheme::Dark) => 2,
        };
        scope.set("scheme", Value::int(scheme));
    }
}

/// The Rust behind `rig_page.fui`: the viewer's rig, and the commands its
/// controls ask of the window.
struct RigPage {
    shared: Rc<Shared>,
    /// What the toggles and the sliders were, as last written or heard.
    layers: Vec<f32>,
    vals: Vec<f32>,
}

impl Controller for RigPage {
    fn start(&mut self, scope: &mut Scope<'_>) {
        self.write(scope);
    }

    fn changed(&mut self, scope: &mut Scope<'_>, slot: &str) {
        let commands: Vec<Command> = match slot {
            "source" => vec![Command::Source(if int(scope, "source") == 0 { Source::Scene } else { Source::Viewer })],
            "tab" => {
                let i = int(scope, "tab") as usize;
                vec![Command::Tab(*Tab::ALL.get(i).unwrap_or_else(|| panic!("`rig_page.fui` has a tab {i}")))]
            }
            "layers" => {
                let Value::List(xs) = scope.get("layers") else { panic!("`layers` is a list") };
                let now: Vec<f32> = xs.iter().map(|v| if v.as_bool().expect("a bool") { 1.0 } else { 0.0 }).collect();
                let toggled = moved(&self.layers, &now);
                self.layers = now;
                toggled.into_iter().map(|(i, _)| Command::Layer(i)).collect()
            }
            "vals" => {
                let now = nums(scope, "vals");
                let slid = moved(&self.vals, &now);
                self.vals = now;
                slid.into_iter()
                    .map(|(i, v)| if i < PARAMS.len() { Command::Param(i, v) } else { Command::Tint(i - PARAMS.len(), v) })
                    .collect()
            }
            "act" => match pressed(scope) {
                Some(name) => vec![momentary(&name)],
                None => return,
            },
            _ => return,
        };
        for command in commands {
            self.shared.ask(Out::Command(command));
        }
    }
}

impl Writes for RigPage {
    /// The tables, which do not change, and the rig.
    ///
    /// The tables are the names of the tabs and the layers, and the rig
    /// sliders, [`PARAMS`] then [`TINT`], so a slider's index past the first
    /// is the second's.
    fn write(&mut self, scope: &mut Scope<'_>) {
        scope.set("tabs", Value::List(Tab::ALL.iter().map(|t| text(t.name())).collect()));
        scope.set("layer_names", Value::List(LAYERS.iter().map(|l| text(l.label)).collect()));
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
        scope.set("params", Value::List(params.collect()));

        let insp = self.shared.insp.borrow();
        scope.set("tab", Value::int(insp.tab.index() as i64));
        scope.set("source", Value::int(if insp.source == Source::Viewer { 1 } else { 0 }));
        scope.set("layers", Value::List(insp.layers.iter().map(|on| Value::Bool(*on)).collect()));
        self.layers = insp.layers.iter().map(|on| if *on { 1.0 } else { 0.0 }).collect();
        self.vals = PARAMS
            .iter()
            .map(|p| p.normalized(&insp.rig))
            .chain((0..TINT.len()).map(|i| rig::tint_normalized(i, &insp.rig, insp.hue)))
            .collect();
        scope.set("vals", Value::List(self.vals.iter().map(|v| Value::num(*v)).collect()));
        let key = rig::key_color_shown(&insp.rig);
        scope.set("key_color", Value::colour(key));
        scope.set("key_hex", text(&rig::hex(key)));
        scope.set("caption", text(&caption(&insp.layers)));
    }
}

/// A slider's gesture, which is one step of the edits it makes: begun and
/// ended, or abandoned.
fn gesture(shared: &Shared, action: Action) {
    match action {
        Action::Begin { .. } | Action::End { .. } => shared.ask(Out::Revise(Revision::Close)),
        Action::Cancel { .. } => shared.ask(Out::Revise(Revision::Abandon)),
        _ => {}
    }
}

/// The lines of what a finish or a field was made of.
fn made(lines: &[Made]) -> Value {
    let lines = lines.iter().map(|l| {
        // A literal is labelled as it is written now, which a drag moves
        // before the scene that shows the tree again arrives.
        let leaf = l.leaf.map_or(-1, |i| i as i64);
        record(&[
            ("depth", Value::num(l.depth as f32)),
            ("written", text(&l.written)),
            ("note", text(&l.note)),
            ("leaf", Value::int(leaf)),
        ])
    });
    Value::List(lines.collect())
}

fn vals(sliders: &[Slider]) -> Vec<f32> {
    sliders.iter().map(|s| s.at).collect()
}

fn list(xs: &[f32]) -> Value {
    Value::List(xs.iter().map(|v| Value::num(*v)).collect())
}

/// The Rust behind `finish_page.fui`: the viewer's [`Picker`], and the
/// edits its sliders and switches make.
struct FinishPage {
    shared: Rc<Shared>,
    /// What the sliders were, as last written or heard.
    vals: Vec<f32>,
}

impl Controller for FinishPage {
    fn start(&mut self, scope: &mut Scope<'_>) {
        self.write(scope);
    }

    fn apply(&mut self, _: &mut Scope<'_>, action: Action) {
        gesture(&self.shared, action);
    }

    fn changed(&mut self, scope: &mut Scope<'_>, slot: &str) {
        let shared = &self.shared;
        let mut picker = shared.picker.borrow_mut();
        match slot {
            "vals" => {
                let now = nums(scope, "vals");
                for (i, v) in moved(&self.vals, &now) {
                    shared.edited(Page::Finish, picker.set(i, v), false);
                }
                self.vals = now;
            }
            "leaf" => picker.choose_literal(int(scope, "leaf") as usize),
            "prop" => picker.choose_prop(int(scope, "prop") as usize),
            // A switch is a gesture of its own, one step to undo.
            "mat" => shared.edited(Page::Finish, picker.name_material(int(scope, "mat") as usize), true),
            "flag" => shared.edited(Page::Finish, picker.flag(int(scope, "flag") == 1), true),
            _ => {}
        }
    }
}

impl Writes for FinishPage {
    fn write(&mut self, scope: &mut Scope<'_>) {
        let f = self.shared.picker.borrow().view();
        scope.set("title", text(&f.title));
        scope.set("picked", Value::Bool(f.picked));
        scope.set("finish", Value::Bool(f.finish));
        scope.set("colour", Value::colour(f.colour));
        scope.set("hex", text(&f.hex));
        scope.set("albedo", text(&f.albedo));
        scope.set("lch", text(&f.lch));
        scope.set("readout", text(&f.readout));
        scope.set("emission", text(&f.emission));
        scope.set("material", text(&f.material));
        let params = f.sliders.iter().map(|s| {
            record(&[
                ("label", text(&s.label)),
                ("unit", text(&s.unit)),
                ("lo", Value::num(s.lo)),
                ("hi", Value::num(s.hi)),
                ("literal", Value::Bool(s.literal)),
            ])
        });
        scope.set("params", Value::List(params.collect()));
        self.vals = vals(&f.sliders);
        scope.set("vals", list(&self.vals));
        scope.set("made", made(&f.made));
        scope.set("leaf", Value::int(f.chosen.map_or(-1, |i| i as i64)));
        scope.set("flag", Value::int(f.flag.map_or(-1, i64::from)));
        scope.set("mats", Value::List(f.names.iter().map(|n| text(n)).collect()));
        scope.set("mat", Value::int(f.named.map_or(-1, |i| i as i64)));
        let props = f.props.iter().map(|p| record(&[("name", text(&p.name)), ("value", text(&p.value))]));
        scope.set("props", Value::List(props.collect()));
        scope.set("prop", Value::int(f.prop as i64));
    }
}

/// The Rust behind `lighting_page.fui`: the viewer's [`LightingPage`], and
/// the edits its sliders and switches make.
struct LightingControl {
    shared: Rc<Shared>,
    /// What the sliders were, as last written or heard.
    vals: Vec<f32>,
}

impl Controller for LightingControl {
    fn start(&mut self, scope: &mut Scope<'_>) {
        self.write(scope);
    }

    fn apply(&mut self, _: &mut Scope<'_>, action: Action) {
        gesture(&self.shared, action);
    }

    fn changed(&mut self, scope: &mut Scope<'_>, slot: &str) {
        let shared = &self.shared;
        let mut page = shared.lighting.borrow_mut();
        match slot {
            "vals" => {
                let now = nums(scope, "vals");
                for (i, v) in moved(&self.vals, &now) {
                    shared.edited(Page::Lighting, page.set(i, v), false);
                }
                self.vals = now;
            }
            "field" => page.choose_field(int(scope, "field") as usize),
            "leaf" => page.choose_literal(int(scope, "leaf") as usize),
            "flag" => shared.edited(Page::Lighting, page.flag(int(scope, "flag") == 1), true),
            "act" => match pressed(scope).as_deref() {
                Some("override") => shared.edited(Page::Lighting, page.override_here(), true),
                Some(other) => panic!("`lighting_page.fui` names a momentary switch `{other}` that nothing answers"),
                None => {}
            },
            _ => {}
        }
    }
}

impl Writes for LightingControl {
    fn write(&mut self, scope: &mut Scope<'_>) {
        let l = self.shared.lighting.borrow().view();
        scope.set("title", text(&l.title));
        let fields = l.fields.iter().map(|f| {
            let value = match f.written {
                true => f.value.clone(),
                false => format!("{}  prelude", f.value),
            };
            record(&[("name", text(&f.name)), ("value", text(&value))])
        });
        scope.set("fields", Value::List(fields.collect()));
        scope.set("field", Value::int(l.field.map_or(-1, |i| i as i64)));
        scope.set("written", Value::Bool(l.written));
        scope.set("from", text(&l.from));
        scope.set("made", made(&l.made));
        scope.set("leaf", Value::int(l.chosen.map_or(-1, |i| i as i64)));
        scope.set("flag", Value::int(l.flag.map_or(-1, i64::from)));
        let params = l.sliders.iter().map(|s| {
            record(&[("label", text(&s.label)), ("unit", text(&s.unit)), ("lo", Value::num(s.lo)), ("hi", Value::num(s.hi))])
        });
        scope.set("params", Value::List(params.collect()));
        self.vals = vals(&l.sliders);
        scope.set("vals", list(&self.vals));
    }
}

/// The sidebar: its documents and the Rust behind them, what they show, and
/// the scene last built, for a host that docks it against the window's
/// right edge.
pub struct Sidebar {
    hosted: Hosted,
    shared: Rc<Shared>,
    /// What the router has under the pointer and what it holds down.
    pointer: (Option<Id>, Vec<Id>),
    /// The last scene built, what it was built from, and how it docks.
    built: Option<(Built, Arc<Scene>, Dock)>,
}

/// Everything the sidebar's scene is built from but its model, so two equal
/// ones, with no change to the model between, build the same scene.
#[derive(Clone, PartialEq, Debug)]
struct Built {
    window: LogicalSize,
    unit: ScaleFactor,
    pointer: (Option<Id>, Vec<Id>),
    scheme: Scheme,
    generation: u64,
    changes: u64,
    shown: bool,
    ui: f32,
    panel_w: f32,
    sidebar_w: f32,
}

impl Sidebar {
    /// The sidebar, showing the default [`Inspector`] and pages with
    /// nothing picked.
    pub fn open() -> Result<Sidebar, String> {
        let shared = Rc::new(Shared {
            insp: RefCell::new(Inspector::default()),
            picker: RefCell::new(Picker::default()),
            lighting: RefCell::new(LightingPage::default()),
            out: RefCell::new(Vec::new()),
        });
        let mut hosted = Hosted::new(Document::open_in(panel::files()?, path())?);
        let s = shared.clone();
        hosted.control(panel::path("rig_page.fui"), move |_| {
            Box::new(RigPage { shared: s.clone(), layers: Vec::new(), vals: Vec::new() })
        });
        let s = shared.clone();
        hosted.control(panel::path("finish_page.fui"), move |_| Box::new(FinishPage { shared: s.clone(), vals: Vec::new() }));
        let s = shared.clone();
        hosted.control(panel::path("lighting_page.fui"), move |_| {
            Box::new(LightingControl { shared: s.clone(), vals: Vec::new() })
        });
        let s = shared.clone();
        hosted.control_root(move |_| Box::new(Frame { shared: s.clone(), collapsed: false, pixels: false }));
        Ok(Sidebar { hosted, shared, pointer: (None, Vec::new()), built: None })
    }

    /// Have each controller made so far write what it shows again, after
    /// what it shows was changed from outside it.
    ///
    /// A page not yet drawn has no controller, and writes what it shows when
    /// it is first drawn.
    fn sync(&mut self) {
        fn write<T: Writes>(hosted: &mut Hosted, path: &str) {
            if hosted.controller::<T>(path).is_some() {
                // Stopped by a panic in an edit to its document, it writes
                // nothing until the next reload.
                hosted.tell::<T, _>(path, |c, scope| c.write(scope));
            }
        }
        write::<Frame>(&mut self.hosted, "");
        write::<RigPage>(&mut self.hosted, "rig");
        write::<FinishPage>(&mut self.hosted, "finish");
        write::<LightingControl>(&mut self.hosted, "lighting");
    }

    /// Show `insp`: the rig, and everything else of the viewer's the sidebar
    /// shows; and the pages as they are now, after a change from
    /// [`picker_mut`](Self::picker_mut).
    pub fn inspect(&mut self, insp: &Inspector) {
        *self.shared.insp.borrow_mut() = insp.clone();
        self.sync();
    }

    /// The inspector shown.
    pub fn inspector(&self) -> Ref<'_, Inspector> {
        self.shared.insp.borrow()
    }

    /// The finish page's picker.
    pub fn picker(&self) -> Ref<'_, Picker> {
        self.shared.picker.borrow()
    }

    /// The finish page's picker, to be changed from outside the sidebar, as
    /// a test of the picker itself does: the page shows what changed once
    /// the sidebar is next told something, as by [`inspect`](Self::inspect).
    pub fn picker_mut(&mut self) -> RefMut<'_, Picker> {
        self.shared.picker.borrow_mut()
    }

    /// The lighting page.
    pub fn lighting(&self) -> Ref<'_, LightingPage> {
        self.shared.lighting.borrow()
    }

    /// Take the newest scene of the viewed app, which both pages that
    /// rewrite it read what they show from.
    pub fn observe(&mut self, scene: &Scene) {
        self.shared.picker.borrow_mut().observe(scene);
        self.shared.lighting.borrow_mut().observe(scene);
        self.sync();
    }

    /// Pick for the finish page what is under `p` in `scene`, in its units.
    pub fn pick(&mut self, scene: &Scene, p: Point) {
        self.shared.picker.borrow_mut().pick(scene, p);
        self.sync();
    }

    /// Pick for the finish page the element `picked` names in `scene`, or
    /// nothing.
    pub fn choose(&mut self, scene: &Scene, picked: Option<Ident>) {
        self.shared.picker.borrow_mut().choose(scene, picked);
        self.sync();
    }

    /// Apply a gesture on the documents, and say what it asks of the window
    /// and of the viewed source.
    pub fn apply(&mut self, action: Action) -> Vec<Said> {
        self.hosted.apply(action);
        let outs = std::mem::take(&mut *self.shared.out.borrow_mut());
        let mut said = Vec::new();
        for out in outs {
            match out {
                Out::Command(command) => said.push(Said::Command(command)),
                Out::Edit(page, edit) => {
                    let revision = Revision::Edit(edit);
                    match page {
                        Page::Finish => self.shared.lighting.borrow_mut().revised(&revision),
                        Page::Lighting => self.shared.picker.borrow_mut().revised(&revision),
                    }
                    said.push(Said::Revise(revision));
                }
                Out::Revise(revision) => {
                    self.shared.picker.borrow_mut().revised(&revision);
                    self.shared.lighting.borrow_mut().revised(&revision);
                    said.push(Said::Revise(revision));
                }
            }
        }
        self.sync();
        said
    }

    /// Reload the documents if one has been saved since, keeping what they
    /// had if the new ones will not load.
    pub fn refresh(&mut self) {
        self.hosted.reload_if_changed(|_, _| {});
    }

    /// How many times the documents have been reloaded.
    pub fn generation(&self) -> u64 {
        self.hosted.generation()
    }

    /// What the sidebar has to say: reloads, and frames that failed.
    pub fn take_notices(&mut self) -> Vec<Notice> {
        self.hosted.take_notices()
    }

    /// Whether a file the documents were read from has been saved since it
    /// was last looked at.
    pub fn saved(&self) -> bool {
        self.hosted.changed()
    }

    /// Draw in `scheme`, as the scene beside it is.
    pub fn scheme(&mut self, scheme: Scheme) {
        self.hosted.set_scheme(scheme);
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
    /// pans the canvas leave the sidebar's documents unevaluated.
    pub fn scene(&mut self, window: LogicalSize, unit: ScaleFactor, metrics: &mut dyn TextMeasure) -> (&Scene, Fit) {
        let built = self.built(window, unit);
        if self.built.as_ref().is_none_or(|(was, ..)| *was != built) {
            let (scene, dock) = self.build(&built, metrics);
            self.built = Some((built, Arc::new(scene), dock));
        }
        let (_, scene, dock) = self.built.as_ref().expect("just built");
        (&**scene, dock.fit(window, unit))
    }

    /// Whether [`scene`](Self::scene) would build a scene other than the
    /// last, for a host that builds only when something changed.
    pub fn stale(&self, window: LogicalSize, unit: ScaleFactor) -> bool {
        let built = self.built(window, unit);
        self.built.as_ref().is_none_or(|(was, ..)| *was != built)
    }

    fn built(&self, window: LogicalSize, unit: ScaleFactor) -> Built {
        let insp = self.shared.insp.borrow();
        Built {
            window,
            unit,
            pointer: self.pointer.clone(),
            scheme: self.hosted.doc.scheme(),
            generation: self.hosted.generation(),
            changes: self.hosted.changes(),
            shown: insp.shown,
            ui: insp.ui,
            panel_w: insp.panel_w(),
            sidebar_w: insp.sidebar_w(),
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
    fn build(&mut self, built: &Built, metrics: &mut dyn TextMeasure) -> (Scene, Dock) {
        if !built.shown {
            let doc = &self.hosted.doc;
            let empty = DisplayList { viewport: built.window.as_scene(), ..Default::default() };
            let dock = Dock { edge: Edge::Right, scale: 1.0, across: 0.0, takes: 0.0 };
            return (Scene::new(empty, doc.materials().clone(), *doc.lighting()), dock);
        }
        self.hosted.doc.model.set("h", Value::num(built.window.h / panel::scale(built.ui)));
        self.hosted.doc.pointer(built.pointer.0, &built.pointer.1);
        let s = self.hosted.frame(0.0, metrics);
        let dock = Dock { edge: Edge::Right, scale: panel::scale(built.ui), across: built.panel_w, takes: built.sidebar_w };
        (s, dock)
    }

    /// The control the router has under the pointer and the ones it holds
    /// down, so a held switch sinks.
    pub fn pointer(&mut self, hover: Option<Id>, pressed: Vec<Id>) {
        self.pointer = (hover, pressed);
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
        let doc = fairlightui_lang::Document::open_in(panel::files().unwrap(), panel::path("rig_page.fui"))
            .unwrap_or_else(|e| panic!("{e}"));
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
    fn every_momentary_switch_in_the_documents_is_answered() {
        // Each name the documents write into `act`, found in their source,
        // so a switch added there without a command here fails now rather
        // than when it is clicked.
        let mut names = 0;
        for file in ["inspector.fui", "rig_page.fui", "lighting_page.fui", "finish_page.fui"] {
            let src = panel::files().unwrap().read_to_string(&panel::path(file)).unwrap();
            for line in src.lines().filter(|l| l.contains("slot = model.act")) {
                let (_, after) = line.split_once("value = \"").expect("a momentary switch writes a name");
                let name = after.split('"').next().unwrap();
                if name != "override" && revision(name).is_none() {
                    momentary(name);
                }
                names += 1;
            }
        }
        assert!(names >= 13, "found only {names} momentary switches");
    }

    #[test]
    fn a_slider_moved_is_told_apart_from_those_that_were_not() {
        assert_eq!(moved(&[0.1, 0.2, 0.3], &[0.1, 0.25, 0.3]), [(1, 0.25)]);
        assert_eq!(moved(&[], &[0.5]), [(0, 0.5)]);
        assert!(moved(&[0.5], &[0.5]).is_empty());
    }
}
