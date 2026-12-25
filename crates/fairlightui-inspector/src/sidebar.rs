//! The viewer's sidebar, drawn by documents with Rust behind them.
//!
//! `inspector.fui` is the sidebar's frame, and its three pages are
//! components of their own: `rig_page.fui`, `element_page.fui` and
//! `lighting_page.fui`. Behind the frame is a `Frame` and behind each page
//! a controller of its own, which write what the page shows and turn what
//! its controls write into what they ask for. The top bar, `topbar.fui`,
//! is another document with a `Bar` behind it, drawn as a view of its own
//! against the window's top: what the viewer does whichever page is shown,
//! the drafts, the zoom and the scheme. It is kept here, since its undo,
//! redo, revert and commit are told to both pages as theirs are.
//!
//! What they show is not theirs. The rig is the [`Inspector`], which the
//! window keeps and tells the sidebar of; the element page is a [`Picker`]
//! and the lighting page a [`LightingPage`], which hear the viewed scene and
//! every edit sent whether they are shown or not, though the lighting page
//! reads what a scene says of the rig only once it is shown, since that is
//! slow; and the drafts, which the top bar shows, are where the newest
//! scene says. So [`Sidebar`] keeps those, shares them with the
//! controllers, and has the controllers write them out again whenever it
//! changes them. What a gesture asks of the window and of the viewed source
//! comes back from [`Sidebar::apply`] as [`Said`], both pages having been
//! moved by any edit in it.
//!
//! Whoever sends the revisions counts them, and is the one to say, as each
//! scene is shown to the pages, how many had been sent: a scene built before
//! the last of them arrived says nothing of where anything is now.

use std::cell::{Cell, Ref, RefCell, RefMut};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use fairlightui_core::fit::Fit;
use fairlightui_core::geom::{Point, Size};
use fairlightui_core::node::Id;
use fairlightui_core::scene::Scene;
use fairlightui_core::source::{Drafted, Revision, SourceEdit};
use fairlightui_core::text::TextMeasure;
use fairlightui_core::ui::Action;
use fairlightui_core::window::{LogicalSize, ScaleFactor};
use fairlightui_host::document::DocumentView;
use fairlightui_lang::{BoundTo, Controller, Document, Hosted, Scheme, Scope, Value};

use crate::browser::Ident;
use crate::inspector::{Command, Inspector, Mode};
use fairlightui_host::layout::{Dock, Edge, Taken};
use crate::lighting_page::LightingPage;
use crate::literals::{Made, Slider};
use crate::panel::{self, record, text};
use crate::picker::Picker;
use crate::rig::{LAYERS, Layers};

/// Where the document is.
pub fn path() -> PathBuf {
    panel::path("inspector.fui")
}

/// The document's width and its shortest height, in its own units, at
/// text scale `text`: both grow with its type.
///
/// What the window is sized from, so it is asked of the document rather than
/// written down a second time here: evaluated once for each text scale, with
/// no height asked for, which leaves the scene as tall as its contents need.
/// Drawn as written, with no Rust behind it, since the Rust asks this.
pub fn design(text: f32) -> Size {
    static DESIGNS: Designs = Designs::new(Vec::new());
    designed_at(&DESIGNS, path, text)
}

/// Where the top bar's document is.
pub fn bar_path() -> PathBuf {
    panel::path("topbar.fui")
}

/// The top bar's narrowest width and its height open, in its own units, at
/// text scale `text`.
///
/// Asked of the document, as [`design`] is.
pub fn bar_design(text: f32) -> Size {
    static DESIGNS: Designs = Designs::new(Vec::new());
    designed_at(&DESIGNS, bar_path, text)
}

/// A document's sizes, by the text scale they were drawn at.
type Designs = Mutex<Vec<(f32, Size)>>;

/// The size the document at `path()` draws itself at text scale `text`,
/// from `designs` once it has been drawn at it.
fn designed_at(designs: &Designs, path: fn() -> PathBuf, text: f32) -> Size {
    let mut designs = designs.lock().expect("no panic while it was held");
    if let Some((_, size)) = designs.iter().find(|(k, _)| *k == text) {
        return *size;
    }
    let size = designed(path(), text);
    designs.push((text, size));
    size
}

/// The size the document at `path` draws itself, drawn alone.
fn designed(path: PathBuf, text: f32) -> Size {
    let mut doc = Document::open_in(panel::files().unwrap_or_else(|e| panic!("{e}")), path).unwrap_or_else(|e| panic!("{e}"));
    doc.set_text_scale(text);
    let mut m = fairlightui_text::bundled::shaper();
    doc.scene(0.0, &mut m).unwrap_or_else(|e| panic!("{e}")).display.viewport
}

/// The modes, as `inspector.fui`'s mode switch writes them.
const MODES: [Mode; 3] = [Mode::Rig, Mode::Element, Mode::Lighting];

/// The schemes, as `topbar.fui`'s scheme switch writes them: the window
/// system's first.
const SCHEMES: [Option<Scheme>; 3] = [None, Some(Scheme::Light), Some(Scheme::Dark)];

/// What a switch in the document `file` wrote, of `table`.
fn written<T: Copy>(table: &[T], b: &BoundTo, file: &str) -> T {
    let n = num(b);
    *usize::try_from(n)
        .ok()
        .and_then(|i| table.get(i))
        .unwrap_or_else(|| panic!("`{file}` has a {} switch writing {n}, which nothing answers", b.slot))
}

/// Where `value` is in `table`, as a switch writes it.
fn index_of<T: PartialEq>(table: &[T], value: &T) -> Value {
    Value::int(table.iter().position(|t| t == value).expect("every value is in its table") as i64)
}

/// What a gesture on the sidebar or the top bar asks for.
#[derive(Clone, PartialEq, Debug)]
pub enum Said {
    /// Of the inspector, which the window keeps.
    Command(Command),
    /// Of the viewed source: an edit one of the pages made, a slider's gesture
    /// beginning, ending or abandoned, an undo, a redo, a revert or a
    /// commit, or the files beneath the drafts shown or not.
    ///
    /// Both pages have been moved by it already.
    Revise(Revision),
}

/// What the sidebar shares with the controllers behind its documents.
struct Shared {
    insp: RefCell<Inspector>,
    picker: RefCell<Picker>,
    lighting: RefCell<LightingPage>,
    out: RefCell<Vec<Said>>,
    /// Whether the viewed app was last asked to show the files beneath its
    /// drafts, which any other revision shows again.
    disk: Cell<bool>,
    /// Where the viewed app's drafts stood, as of the newest scene built
    /// after everything sent.
    drafted: Cell<Drafted>,
}

impl Shared {
    fn ask(&self, said: Said) {
        self.out.borrow_mut().push(said);
    }

    fn command(&self, command: Command) {
        self.ask(Said::Command(command));
    }

    fn revise(&self, revision: Revision) {
        self.ask(Said::Revise(revision));
    }

    /// A page's edit, and the step of its own that a switch's is.
    fn edited(&self, edit: Option<SourceEdit>, closed: bool) {
        let Some(edit) = edit else { return };
        self.revise(Revision::Edit(edit));
        if closed {
            self.revise(Revision::Close);
        }
    }
}

/// A controller that writes what its document shows, which the sidebar
/// asks of it whenever it changes that.
trait Writes: Controller {
    fn write(&mut self, scope: &mut Scope<'_>);
}

/// What the control an intent came from writes when pressed: a number.
fn num(b: &BoundTo) -> i64 {
    b.payload.as_ref().and_then(Value::as_num).unwrap_or_else(|| panic!("a switch on `{}` writes a number", b.slot)) as i64
}

/// The event the momentary switch an intent came from says, by name: each
/// carries nothing.
fn said(scope: &Scope<'_>, action: &Action) -> Option<String> {
    scope.says(action).map(|event| event.name.to_string())
}

/// The Rust behind `inspector.fui` itself: folding it away, the mode and
/// the width.
struct Frame {
    shared: Rc<Shared>,
}

impl Controller for Frame {
    fn start(&mut self, scope: &mut Scope<'_>) {
        self.write(scope);
    }

    fn apply(&mut self, scope: &mut Scope<'_>, action: Action) {
        let Some(b) = scope.bound(&action) else { return };
        let command = match (action, b.slot.as_str()) {
            (Action::SetValue { normalized, .. }, "edge") => Command::Edge(normalized),
            (Action::Activate { .. }, "collapsed") => Command::Collapse,
            (Action::Activate { .. }, "mode") => Command::Mode(written(&MODES, &b, "inspector.fui")),
            _ => return,
        };
        self.shared.command(command);
    }
}

impl Writes for Frame {
    fn write(&mut self, scope: &mut Scope<'_>) {
        let insp = self.shared.insp.borrow();
        scope.set("hidden", Value::Bool(!insp.shown));
        // What it takes, in its units drawn at the panel zoom; and the sash
        // where that is, which is further left than the width stored where
        // the zoom has widened the sidebar, so a drag starts from where the
        // edge is drawn.
        scope.set("w", Value::num(insp.panel_w() / insp.content_scale()));
        scope.set("edge", Value::num(Inspector::edge(insp.panel_w() / panel::scale(insp.ui))));
        scope.set("zoom", Value::num(insp.panel_zoom));
        scope.set("collapsed", Value::Bool(insp.collapsed));
        scope.set("mode", index_of(&MODES, &insp.mode));
    }
}

/// The Rust behind `topbar.fui`: folding it away, the drafts, the zoom and
/// the scheme.
struct Bar {
    shared: Rc<Shared>,
}

impl Controller for Bar {
    fn start(&mut self, scope: &mut Scope<'_>) {
        self.write(scope);
    }

    fn apply(&mut self, scope: &mut Scope<'_>, action: Action) {
        if let Some(name) = said(scope, &action) {
            return match revision(&name) {
                Some(revision) => self.shared.revise(revision),
                None => self.shared.command(momentary(&name)),
            };
        }
        let Some(b) = scope.bound(&action) else { return };
        let command = match (action, b.slot.as_str()) {
            (Action::Activate { .. }, "collapsed") => Command::CollapseBar,
            (Action::Activate { .. }, "pixels") => Command::Pixels,
            (Action::Activate { .. }, "disk") => return self.shared.revise(Revision::Compare(num(&b) == 1)),
            (Action::Activate { .. }, "scheme") => Command::Scheme(written(&SCHEMES, &b, "topbar.fui")),
            _ => return,
        };
        self.shared.command(command);
    }
}

impl Writes for Bar {
    fn write(&mut self, scope: &mut Scope<'_>) {
        let insp = self.shared.insp.borrow();
        scope.set("hidden", Value::Bool(!insp.shown));
        scope.set("collapsed", Value::Bool(insp.bar_collapsed));
        scope.set("pixels", Value::Bool(insp.pixels));
        scope.set("drafted", text(&drafted(self.shared.drafted.get())));
        scope.set("disk", Value::int(i64::from(self.shared.disk.get())));
        scope.set("zoom", text(&format!("{:.0}%", insp.zoom * 100.0)));
        scope.set("panel_zoom", text(&format!("{:.0}%", insp.panel_zoom * 100.0)));
        scope.set("panel_text", text(&format!("TEXT {:.0}%", insp.panel_text * 100.0)));
        scope.set("scene_text", text(&format!("SCENE {:.0}%", insp.scene_text * 100.0)));
        scope.set("scheme", index_of(&SCHEMES, &insp.scheme));
    }
}

/// The Rust behind `rig_page.fui`: the switches for the stages of the
/// viewer's rig.
struct RigPage {
    shared: Rc<Shared>,
}

impl Controller for RigPage {
    fn start(&mut self, scope: &mut Scope<'_>) {
        self.write(scope);
    }

    fn apply(&mut self, scope: &mut Scope<'_>, action: Action) {
        if let Some(name) = said(scope, &action) {
            return self.shared.command(momentary(&name));
        }
        let Some(b) = scope.bound(&action) else { return };
        if let (Action::Activate { .. }, "layers", Some(i)) = (action, b.slot.as_str(), b.index) {
            self.shared.command(Command::Layer(i));
        }
    }
}

impl Writes for RigPage {
    /// The names of the stages, which do not change, and which are on.
    fn write(&mut self, scope: &mut Scope<'_>) {
        scope.set("layer_names", Value::List(LAYERS.iter().map(|l| text(l.label)).collect()));
        let insp = self.shared.insp.borrow();
        scope.set("layers", Value::List(insp.layers.iter().map(|on| Value::Bool(*on)).collect()));
        scope.set("caption", text(&caption(&insp.layers)));
    }
}

/// A slider's gesture on a page that rewrites the document, which is one
/// step of the edits it makes: begun and ended, or abandoned.
fn gesture(shared: &Shared, action: &Action, b: &BoundTo) {
    if b.slot != "vals" {
        return;
    }
    match action {
        Action::Begin { .. } | Action::End { .. } => shared.revise(Revision::Close),
        Action::Cancel { .. } => shared.revise(Revision::Abandon),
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

fn vals(sliders: &[Slider]) -> Value {
    Value::List(sliders.iter().map(|s| Value::num(s.at)).collect())
}

/// The Rust behind `element_page.fui`: the viewer's [`Picker`], and the
/// edits its sliders and switches make.
struct ElementPage {
    shared: Rc<Shared>,
}

impl Controller for ElementPage {
    fn start(&mut self, scope: &mut Scope<'_>) {
        self.write(scope);
    }

    fn apply(&mut self, scope: &mut Scope<'_>, action: Action) {
        let Some(b) = scope.bound(&action) else { return };
        let shared = &self.shared;
        gesture(shared, &action, &b);
        let mut picker = shared.picker.borrow_mut();
        match (action, b.slot.as_str()) {
            (Action::SetValue { normalized, .. }, "vals") => {
                let i = b.index.expect("a slider of the list");
                shared.edited(picker.set(i, normalized), false);
            }
            (Action::Activate { .. }, "leaf") => picker.choose_literal(num(&b) as usize),
            (Action::Activate { .. }, "prop") => picker.choose_prop(num(&b) as usize),
            // A switch is a gesture of its own, one step to undo.
            (Action::Activate { .. }, "mat") => shared.edited(picker.name_material(num(&b) as usize), true),
            (Action::Activate { .. }, "texture") => shared.edited(picker.texture(num(&b) as usize), true),
            (Action::Activate { .. }, "grain") => shared.edited(picker.grain(num(&b) as usize), true),
            (Action::Activate { .. }, "flag") => shared.edited(picker.flag(num(&b) == 1), true),
            _ => {}
        }
    }
}

impl Writes for ElementPage {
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
        scope.set("vals", vals(&f.sliders));
        scope.set("made", made(&f.made));
        scope.set("leaf", Value::int(f.chosen.map_or(-1, |i| i as i64)));
        scope.set("flag", Value::int(f.flag.map_or(-1, i64::from)));
        scope.set("mats", Value::List(f.names.iter().map(|n| text(n)).collect()));
        scope.set("mat", Value::int(f.named.map_or(-1, |i| i as i64)));
        scope.set("textures", Value::List(f.textures.iter().map(|n| text(n)).collect()));
        scope.set("texture", Value::int(f.texture.map_or(-1, |i| i as i64)));
        scope.set("grains", Value::List(f.grains.iter().map(|n| text(n)).collect()));
        scope.set("grain", Value::int(f.grain.map_or(-1, |i| i as i64)));
        let props = f.props.iter().map(|p| record(&[("name", text(&p.name)), ("value", text(&p.value))]));
        scope.set("props", Value::List(props.collect()));
        scope.set("prop", Value::int(f.prop as i64));
    }
}

/// The Rust behind `lighting_page.fui`: the viewer's [`LightingPage`], and
/// the edits its sliders and switches make.
struct LightingControl {
    shared: Rc<Shared>,
}

impl Controller for LightingControl {
    fn start(&mut self, scope: &mut Scope<'_>) {
        self.write(scope);
    }

    fn apply(&mut self, scope: &mut Scope<'_>, action: Action) {
        let shared = &self.shared;
        if let Some(name) = said(scope, &action) {
            let mut page = shared.lighting.borrow_mut();
            return match name.as_str() {
                "override" => shared.edited(page.override_here(), true),
                other => panic!("`lighting_page.fui` names a momentary switch `{other}` that nothing answers"),
            };
        }
        let Some(b) = scope.bound(&action) else { return };
        gesture(shared, &action, &b);
        let mut page = shared.lighting.borrow_mut();
        match (action, b.slot.as_str()) {
            (Action::SetValue { normalized, .. }, "vals") => {
                let i = b.index.expect("a slider of the list");
                shared.edited(page.set(i, normalized), false);
            }
            (Action::Activate { .. }, "field") => page.choose_field(num(&b) as usize),
            (Action::Activate { .. }, "leaf") => page.choose_literal(num(&b) as usize),
            (Action::Activate { .. }, "flag") => shared.edited(page.flag(num(&b) == 1), true),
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
        scope.set("vals", vals(&l.sliders));
    }
}

/// The sidebar and the top bar: their documents and the Rust behind them,
/// what they show, and the scenes last built, for a host that docks the
/// sidebar against the window's right edge and the bar against its top.
pub struct Sidebar {
    view: DocumentView,
    bar: DocumentView,
    shared: Rc<Shared>,
    /// How the scenes last built dock, for the router.
    dock: Option<Dock>,
    bar_dock: Option<Dock>,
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
            disk: Cell::new(false),
            drafted: Cell::new(Drafted::default()),
        });
        let mut hosted = Hosted::new(Document::open_in(panel::files()?, path())?);
        let s = shared.clone();
        hosted.control(panel::path("rig_page.fui"), move |_| {
            Box::new(RigPage { shared: s.clone() })
        });
        let s = shared.clone();
        hosted.control(panel::path("element_page.fui"), move |_| Box::new(ElementPage { shared: s.clone() }));
        let s = shared.clone();
        hosted.control(panel::path("lighting_page.fui"), move |_| {
            Box::new(LightingControl { shared: s.clone() })
        });
        let s = shared.clone();
        hosted.control_root(move |_| Box::new(Frame { shared: s.clone() }));
        let mut bar = Hosted::new(Document::open_in(panel::files()?, bar_path())?);
        let s = shared.clone();
        bar.control_root(move |_| Box::new(Bar { shared: s.clone() }));
        Ok(Sidebar { view: DocumentView::new(hosted), bar: DocumentView::new(bar), shared, dock: None, bar_dock: None })
    }

    /// The sidebar's documents drawn, which reload themselves when saved, say
    /// what they have to, and keep their last scene.
    pub fn view(&mut self) -> &mut DocumentView {
        &mut self.view
    }

    /// The top bar's document drawn, as [`view`](Self::view) is.
    pub fn bar_view(&mut self) -> &mut DocumentView {
        &mut self.bar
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
        let shown = {
            let insp = self.shared.insp.borrow();
            insp.open() && insp.mode == Mode::Lighting
        };
        if shown {
            self.shared.lighting.borrow_mut().read();
        }
        let hosted = self.view.hosted_mut();
        write::<Frame>(hosted, "");
        write::<RigPage>(hosted, "rig");
        write::<ElementPage>(hosted, "element");
        write::<LightingControl>(hosted, "lighting");
        write::<Bar>(self.bar.hosted_mut(), "");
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

    /// The element page's picker.
    pub fn picker(&self) -> Ref<'_, Picker> {
        self.shared.picker.borrow()
    }

    /// The element page's picker, to be changed from outside the sidebar, as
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
    /// rewrite it read what they show from, and which says where the drafts
    /// stand, unless it was built before the last of the `sent` revisions
    /// arrived.
    pub fn observe(&mut self, scene: &Scene, sent: u64) {
        if let Some(sources) = scene.sources.as_ref()
            && sources.edits >= sent
        {
            self.shared.drafted.set(sources.drafted);
        }
        self.shared.picker.borrow_mut().observe(scene, sent);
        self.shared.lighting.borrow_mut().observe(scene, sent);
        self.sync();
    }

    /// A revision neither page made was sent, by the source panel: both
    /// move what they hold by an edit.
    pub fn revised(&mut self, revision: &Revision) {
        assert!(!matches!(revision, Revision::Compare(_)), "a comparison is the sidebar's own");
        self.moved(revision);
        self.sync();
    }

    /// Both pages moved by `revision`, which is sent, and the drafts shown
    /// again if it is not a comparison.
    fn moved(&self, revision: &Revision) {
        match revision {
            Revision::Compare(on) => self.shared.disk.set(*on),
            _ => {
                self.shared.disk.set(false);
                self.shared.picker.borrow_mut().revised(revision);
                self.shared.lighting.borrow_mut().revised(revision);
            }
        }
    }

    /// Pick for the element page what is under `p` in `scene`, in its units,
    /// as [`Picker::pick`] does.
    pub fn pick(&mut self, scene: &Scene, p: Point, sent: u64) {
        self.shared.picker.borrow_mut().pick(scene, p, sent);
        self.sync();
    }

    /// Pick for the element page the element `picked` names in `scene`, or
    /// nothing, as [`Picker::choose`] does.
    pub fn choose(&mut self, scene: &Scene, picked: Option<Ident>, sent: u64) {
        self.shared.picker.borrow_mut().choose(scene, picked, sent);
        self.sync();
    }

    /// What the top bar says of the viewed app's drafts.
    pub fn drafted(&self) -> String {
        drafted(self.shared.drafted.get())
    }

    /// Apply a gesture on the sidebar's documents, and say what it asks of
    /// the window and of the viewed source.
    pub fn apply(&mut self, action: Action) -> Vec<Said> {
        self.view.hosted_mut().apply(action);
        self.said()
    }

    /// Apply a gesture on the top bar, as [`apply`](Self::apply) does.
    pub fn apply_bar(&mut self, action: Action) -> Vec<Said> {
        self.bar.hosted_mut().apply(action);
        self.said()
    }

    /// Show the files beneath the viewed app's drafts, or the drafts again
    /// if they are shown, and say what that asks of the viewed source.
    pub fn compare(&mut self) -> Vec<Said> {
        self.shared.revise(Revision::Compare(!self.shared.disk.get()));
        self.said()
    }

    /// What the controllers asked for, both pages moved by its edits.
    fn said(&mut self) -> Vec<Said> {
        let said = std::mem::take(&mut *self.shared.out.borrow_mut());
        for s in &said {
            if let Said::Revise(revision) = s {
                self.moved(revision);
            }
        }
        self.sync();
        said
    }

    /// The sidebar for a `window` this big, at `unit` device pixels per
    /// logical one, lit and coloured as the prelude says rather than as the
    /// viewed scene does, and where it goes: at the window's right edge,
    /// across the panel's width whether or not it is folded, so the switch
    /// that opens it stays where the one that closed it was, and taking from
    /// the canvas only what it covers.
    ///
    /// The scene is in the document's own units and the fit is separate, as a
    /// scene's is, because that is what the router hit-tests with: handed a
    /// list already fitted, it finds the controls' regions where the document
    /// left them, since fitting moves what is drawn and not what is touched.
    /// Draw `scene.display.fitted(fit)`, and give the router the scene and the
    /// fit.
    ///
    /// Nothing is drawn when the sidebar is hidden, so the router finds
    /// nothing to hold.
    ///
    /// Built again only when something it shows has changed; otherwise this
    /// is the scene the last call built, which is what lets a frame that only
    /// pans the canvas leave the sidebar's documents unevaluated.
    pub fn scene(&mut self, window: LogicalSize, unit: ScaleFactor, metrics: &mut dyn TextMeasure) -> (Arc<Scene>, Fit) {
        let (scale, across, takes) = {
            let insp = self.shared.insp.borrow();
            (insp.content_scale(), insp.panel_w(), insp.sidebar_w())
        };
        let dock = Dock { edge: Edge::Right, scale, across, takes };
        self.dock = Some(dock);
        self.view.hosted_mut().doc.model.set("h", Value::num(window.h / scale));
        (self.view.scene(0.0, metrics), dock.fit(window, unit, Taken::default()))
    }

    /// The top bar for a `window` this big, at `unit` device pixels per
    /// logical one, between the browser, which takes `left` logical pixels
    /// of the window's left and is folded to its switch when it takes none,
    /// and the sidebar; and where it goes: against the window's top, across
    /// the height it was laid out to, taking from the canvas only what it
    /// covers.
    ///
    /// As [`scene`](Self::scene) is for the sidebar.
    pub fn bar_scene(&mut self, window: LogicalSize, unit: ScaleFactor, left: f32, metrics: &mut dyn TextMeasure) -> (Arc<Scene>, Fit) {
        let (scale, right, right_switch, open) = {
            let insp = self.shared.insp.borrow();
            (insp.content_scale(), insp.sidebar_w(), insp.shown && insp.collapsed, insp.bar_open())
        };
        let model = &mut self.bar.hosted_mut().doc.model;
        model.set("w", Value::num((window.w - left - right).max(0.0) / scale));
        model.set("left_switch", Value::Bool(left == 0.0));
        model.set("right_switch", Value::Bool(right_switch));
        let scene = self.bar.scene(0.0, metrics);
        let across = scene.display.viewport.h * scale;
        let dock = Dock { edge: Edge::Top, scale, across, takes: if open { across } else { 0.0 } };
        self.bar_dock = Some(dock);
        let taken = Taken { left, right, top: dock.takes };
        (scene, dock.fit(window, unit, taken))
    }

    /// Whether [`scene`](Self::scene) or [`bar_scene`](Self::bar_scene)
    /// would build a scene other than the last, for a window the size it was
    /// last built for.
    pub fn stale(&self) -> bool {
        self.view.stale() || self.bar.stale()
    }

    /// The scene last built, for routing a gesture to the controls that were
    /// drawn, and how it docks.
    ///
    /// `None` before the first.
    pub fn last(&self) -> Option<(&Arc<Scene>, Dock)> {
        Some((self.view.last()?, self.dock?))
    }

    /// The top bar's scene last built, as [`last`](Self::last) is the
    /// sidebar's.
    pub fn bar_last(&self) -> Option<(&Arc<Scene>, Dock)> {
        Some((self.bar.last()?, self.bar_dock?))
    }

    /// The control the router has under the pointer and the ones it holds
    /// down, so a held switch sinks.
    pub fn pointer(&mut self, hover: Option<Id>, pressed: &[Id]) {
        self.view.pointer(hover, pressed);
    }

    /// The same, for the top bar.
    pub fn bar_pointer(&mut self, hover: Option<Id>, pressed: &[Id]) {
        self.bar.pointer(hover, pressed);
    }
}

/// The revision the top bar's momentary switch that says `name` asks
/// for, if it is one of those.
fn revision(name: &str) -> Option<Revision> {
    Some(match name {
        "undo" => Revision::Undo,
        "redo" => Revision::Redo,
        "revert" => Revision::Revert,
        "commit" => Revision::Commit,
        _ => return None,
    })
}

/// What the top bar says of the viewed app's drafts.
fn drafted(d: Drafted) -> String {
    match (d.disk, d.uncommitted) {
        (false, 0) => "nothing uncommitted".into(),
        (false, 1) => "1 uncommitted step".into(),
        (false, n) => format!("{n} uncommitted steps"),
        (true, 0) => "as saved; nothing uncommitted".into(),
        (true, 1) => "as saved, without 1 uncommitted step".into(),
        (true, n) => format!("as saved, without {n} uncommitted steps"),
    }
}

/// What the momentary switch that says `name` does.
fn momentary(name: &str) -> Command {
    match name {
        "all" => Command::AllLayers(true),
        "none" => Command::AllLayers(false),
        "zoom_out" => Command::Zoom(false),
        "zoom_in" => Command::Zoom(true),
        "fit" => Command::ZoomFit,
        "one" => Command::ZoomOne,
        "panel_zoom_out" => Command::PanelZoom(false),
        "panel_zoom_in" => Command::PanelZoom(true),
        "panel_one" => Command::PanelZoomOne,
        "panel_text_down" => Command::PanelText(false),
        "panel_text_up" => Command::PanelText(true),
        "panel_text_one" => Command::PanelTextOne,
        "scene_text_down" => Command::SceneText(false),
        "scene_text_up" => Command::SceneText(true),
        "scene_text_one" => Command::SceneTextOne,
        other => panic!("the sidebar names a momentary switch `{other}` that nothing answers"),
    }
}

/// What the shading page says is missing, from the descriptions the table
/// already carries.
///
/// All off is not flat paint: with no key and no ambient there is no light at
/// all, and what is left is only what makes its own.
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
        assert_eq!(names("layer_names"), LAYERS.map(|l| l.label));
    }

    #[test]
    fn every_momentary_switch_in_the_documents_is_answered() {
        // Each event the documents declare, found in their source, so one
        // added there without a command here fails now rather than when it
        // is clicked. The language holds every switch to a declared event.
        let mut names = 0;
        for file in ["inspector.fui", "topbar.fui", "rig_page.fui", "lighting_page.fui", "element_page.fui"] {
            let src = panel::files().unwrap().read_to_string(&panel::path(file)).unwrap();
            for line in src.lines().filter(|l| l.starts_with("events {")) {
                let inside = line.trim_start_matches("events {").trim_end_matches('}');
                for name in inside.split(';').map(|e| e.trim().trim_end_matches("()")).filter(|e| !e.is_empty()) {
                    if name != "override" && revision(name).is_none() {
                        momentary(name);
                    }
                    names += 1;
                }
            }
        }
        assert!(names >= 11, "found only {names} events");
    }
}
