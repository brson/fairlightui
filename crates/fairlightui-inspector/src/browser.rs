//! The viewer's browser: the viewed scene's elements as a tree on the left of
//! the window, and what the selected one was written as.
//!
//! `browser.fui` draws it, and the Rust behind it is a [`Tree`] behind the
//! document itself and a [`ScrollList`] behind each of its two lists. The
//! tree keeps what the viewed scene was built from, what is open and what is
//! selected, which the viewer tells it of, and writes the lines of each list
//! in view; each list keeps where it is scrolled to and reads how many lines
//! fit from where the document laid it out, so the layout is the document's
//! alone. Only the lines in view are written, so a scene of thousands of
//! elements costs a screenful. What is open, how wide it is and where the
//! sash between the lists is are the document's own slots, which its
//! controls write and [`Browser`] reads.
//!
//! What it shows is the [`Outline`] the viewed document attaches to its scene
//! while the browser is open, which costs what the finish page's sources do:
//! every element built every frame. Collapsed, it asks for nothing.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use fairlightui_core::display::Cmd;
use fairlightui_core::finish::Finish;
use fairlightui_core::fit::Fit;
use fairlightui_core::geom::{Point, Rect};
use fairlightui_core::hit::element_at;
use fairlightui_core::node::{Id, Key};
use fairlightui_core::scene::Scene;
use fairlightui_core::source::{Derived, How};
use fairlightui_core::source::{Outline, Sources, Written};
use fairlightui_core::text::{Str, TextMeasure};
use fairlightui_core::ui::Action;
use fairlightui_core::window::{LogicalSize, ScaleFactor};
use fairlightui_lang::literal;
use fairlightui_lang::{Controller, Document, Hosted, Notice, Scheme, Scope, Value};

use fairlightui_host::layout::{Dock, Edge};
use crate::panel::{self, record, text};
use crate::scroll_list::{self, ScrollList};

/// How much wider than its narrowest the browser can be dragged.
pub const WIDEST: f32 = 2.5;

/// Its narrowest, in its own units: `min_w` in `browser.fui`.
pub const NARROWEST: f32 = 224.0;

/// Where the document is.
pub fn path() -> PathBuf {
    panel::path("browser.fui")
}

/// An element as it is known from one frame to the next: the key of its own
/// box and its name. See [`Outline::find`].
pub type Ident = (Key, Arc<str>);

/// One line about the selected element.
#[derive(Clone, PartialEq, Debug)]
pub struct Line {
    pub heading: bool,
    pub name: String,
    pub value: String,
    pub note: String,
}

impl Line {
    fn heading(name: &str) -> Line {
        Line { heading: true, name: name.into(), value: String::new(), note: String::new() }
    }

    fn field(name: impl Into<String>, value: impl Into<String>, note: impl Into<String>) -> Line {
        Line { heading: false, name: name.into(), value: value.into(), note: note.into() }
    }
}

/// The most lines one property's derivation takes, past which the rest is
/// counted rather than shown.
const MADE_OF: usize = 16;

/// What a property was made from, beneath it: each part as written, indented
/// by how deep it is, with what it came to, and each literal with where it is
/// written.
///
/// A part reached twice is shown once.
fn made_of(out: &mut Vec<Line>, d: &Derived) {
    fn walk(out: &mut Vec<Line>, d: &Derived, depth: usize, seen: &mut Vec<*const Derived>, left: &mut usize, cut: &mut usize) {
        for part in &d.parts {
            if *left == 0 {
                *cut += 1;
                continue;
            }
            *left -= 1;
            let indent = "  ".repeat(depth);
            let kind = match &part.how {
                How::Literal(_) => "literal",
                How::Material { .. } => "material",
                How::Name => "name",
                How::Op(_) | How::Call(_) | How::Made => "of",
                How::List => "list",
                How::Tuple => "tuple",
                How::Record(_) => "record",
                How::Defs(_) => "definitions",
                How::Chosen => "element",
                How::Decided => "if",
                How::Input => "input",
            };
            let ptr = Arc::as_ptr(part);
            if seen.contains(&ptr) {
                out.push(Line::field(format!("{indent}{kind}"), &*part.written, "as above"));
                continue;
            }
            seen.push(ptr);
            let note = match &part.how {
                How::Literal(site) | How::Material { at: site, .. } => site.place(),
                _ if part.value == part.written => String::new(),
                _ => crate::literals::rounded(&part.value),
            };
            out.push(Line::field(format!("{indent}{kind}"), &*part.written, note));
            walk(out, part, depth + 1, seen, left, cut);
        }
    }
    let (mut left, mut cut) = (MADE_OF, 0);
    walk(out, d, 1, &mut Vec::new(), &mut left, &mut cut);
    if cut > 0 {
        out.push(Line::field("  ...", "", format!("{cut} more parts")));
    }
}

/// What the browser keeps of the viewed scene, behind the document itself:
/// what it was built from, what is open and what is selected; and the lines
/// of each list in view, which it writes from where the lists are scrolled
/// to and how many lines fit, as `scroll_list.fui` says.
#[derive(Default)]
pub struct Tree {
    sources: Option<Arc<Sources>>,
    /// The finish each node of the scene drew its surface or its glyphs in,
    /// and the name of its material.
    drawn: HashMap<Key, (Finish, Str)>,
    /// Each element's children, by index into the outline.
    children: Vec<Vec<u32>>,
    /// Whether each element is open until it is toggled: all are but the
    /// instances of components, whose insides are the component's, unless
    /// the caller gave one elements of its own to hold.
    open_at_first: Vec<bool>,
    /// Elements opened or closed by hand.
    toggled: HashMap<Ident, bool>,
    selected: Option<Ident>,
    /// The tree as it is open: each line's element and depth.
    flat: Vec<(u32, u32)>,
    /// Whether `flat` needs making again.
    stale: bool,
    /// Which element each tree line in view is.
    in_view: Vec<u32>,
    /// A selection to bring into view once the tree is made again.
    reveal: bool,
}

impl Controller for Tree {
    fn start(&mut self, scope: &mut Scope<'_>) {
        self.stale = true;
        self.write(scope);
    }

    /// A line pressed, or its chevron.
    fn apply(&mut self, scope: &mut Scope<'_>, action: Action) {
        let Some(b) = scope.bound(&action) else { return };
        if b.slot != "sel" && b.slot != "toggle" {
            return;
        }
        let line = b.payload.as_ref().and_then(Value::as_num).expect("a line writes its index") as usize;
        // A line of a tree written since the frame it was pressed in may be
        // gone.
        let Some(&i) = self.in_view.get(line) else { return };
        let i = i as usize;
        if b.slot == "sel" {
            self.select(scope, i);
        } else {
            let id = self.ident(i).expect("a line in view is of the outline");
            let open = self.is_open_at(i);
            self.toggled.insert(id, !open);
            self.stale = true;
        }
        self.write(scope);
    }

    /// A list scrolled or laid out again, or the split dragged.
    fn changed(&mut self, scope: &mut Scope<'_>, slot: &str) {
        match slot {
            "split" => {
                let split = scope.get("split").as_num().expect("a number");
                scope.set("split", Value::num(split.clamp(0.15, 0.85)));
            }
            "tree_first" | "tree_room" | "info_first" | "info_room" => self.write(scope),
            _ => {}
        }
    }
}

impl Tree {
    /// Take the outline of the scene just built, if it has one, and say
    /// whether it is another than the one it has.
    fn observe(&mut self, scene: &Scene) -> bool {
        let Some(sources) = scene.sources.as_ref() else { return false };
        if self.sources.as_ref().is_some_and(|s| Arc::ptr_eq(s, sources)) {
            return false;
        }
        let outline = &sources.outline;
        let mut children = vec![Vec::new(); outline.written.len()];
        for (i, w) in outline.written.iter().enumerate() {
            if let Some(p) = w.parent {
                children[p as usize].push(i as u32);
            }
        }
        let mut open: Vec<bool> = outline.written.iter().map(|w| w.component.is_none() || w.parent.is_none()).collect();
        for (i, w) in outline.written.iter().enumerate() {
            for j in outline.ancestry(i).skip(1) {
                let a = &outline.written[j];
                if a.component.is_some() && a.file == w.file {
                    open[j] = true;
                }
            }
        }
        self.open_at_first = open;
        self.children = children;
        self.drawn.clear();
        for c in &scene.display.cmds {
            if let Cmd::Rect { key, finish, .. } | Cmd::Text { key, finish, .. } = c {
                self.drawn.entry(*key).or_insert_with(|| (*finish, scene.materials.get(finish.material).name.clone()));
            }
        }
        self.sources = Some(sources.clone());
        self.stale = true;
        true
    }

    fn outline(&self) -> Option<&Outline> {
        self.sources.as_deref().map(|s| &s.outline)
    }

    fn ident(&self, i: usize) -> Option<Ident> {
        let o = self.outline()?;
        let w = &o.written[i];
        Some((o.key(w)?, w.name.clone()))
    }

    /// The selected element, by its index into the outline, if it is still
    /// in the scene.
    fn selected(&self) -> Option<usize> {
        let (key, name) = self.selected.as_ref()?;
        self.outline()?.find(*key, name)
    }

    /// Select element `i` of the outline, and show what it says from the
    /// top.
    fn select(&mut self, scope: &mut Scope<'_>, i: usize) {
        self.selected = self.ident(i);
        scope.set("info_first", Value::int(0));
    }

    fn is_open_at(&self, i: usize) -> bool {
        self.ident(i).and_then(|id| self.toggled.get(&id).copied()).unwrap_or(self.open_at_first[i])
    }

    /// Select the innermost element under `at`, in the scene's units (see
    /// [`element_at`]), opening everything it is inside so it has a line, and
    /// bringing that into view.
    ///
    /// Returns whether anything was; where nothing was, the selection is let
    /// go of.
    fn pick(&mut self, scope: &mut Scope<'_>, scene: &Scene, at: Point) -> bool {
        let i = self.outline().and_then(|o| element_at(o, &scene.display, at));
        let Some(i) = i else {
            self.selected = None;
            return false;
        };
        self.select(scope, i);
        let above: Vec<usize> = self.outline().expect("picked from it").ancestry(i).skip(1).collect();
        for j in above {
            if let Some(id) = self.ident(j) {
                self.toggled.insert(id, true);
            }
        }
        self.stale = true;
        self.reveal = true;
        true
    }

    fn flatten(&mut self) {
        if !self.stale {
            return;
        }
        self.stale = false;
        self.flat.clear();
        let Some(o) = self.outline() else { return };
        let mut stack: Vec<(u32, u32)> = o
            .written
            .iter()
            .enumerate()
            .filter(|(_, w)| w.parent.is_none())
            .map(|(i, _)| (i as u32, 0))
            .rev()
            .collect();
        let mut flat = Vec::new();
        while let Some((i, depth)) = stack.pop() {
            flat.push((i, depth));
            if self.is_open_at(i as usize) {
                stack.extend(self.children[i as usize].iter().rev().map(|&c| (c, depth + 1)));
            }
        }
        self.flat = flat;
    }

    /// Write the lines of both lists in view, from where each is scrolled
    /// to, and what is selected.
    fn write(&mut self, scope: &mut Scope<'_>) {
        let int = |scope: &Scope<'_>, name: &str| -> usize {
            usize::try_from(scope.get(name).as_int().expect("an int")).expect("not below none")
        };
        self.flatten();
        let room = int(scope, "tree_room");
        let mut first = int(scope, "tree_first").min(self.flat.len().saturating_sub(room));
        if std::mem::take(&mut self.reveal)
            && let Some(sel) = self.selected()
            && let Some(at) = self.flat.iter().position(|(i, _)| *i as usize == sel)
            && (at < first || at >= first + room)
        {
            first = at.saturating_sub(room / 2).min(self.flat.len().saturating_sub(room));
        }
        if first != int(scope, "tree_first") {
            scope.set("tree_first", Value::int(first as i64));
        }
        let sel = self.selected();
        let mut in_view = Vec::new();
        let mut rows = Vec::new();
        if let Some(o) = self.outline() {
            for &(i, depth) in &self.flat[first..(first + room).min(self.flat.len())] {
                in_view.push(i);
                let w = &o.written[i as usize];
                let open = match (self.children[i as usize].is_empty(), self.is_open_at(i as usize)) {
                    (true, _) => 0,
                    (false, false) => 1,
                    (false, true) => 2,
                };
                rows.push(record(&[
                    ("depth", Value::num(depth as f32)),
                    ("open", Value::num(open as f32)),
                    ("label", text(&w.name)),
                    ("note", text(&note(o, w))),
                    ("selected", Value::Bool(sel == Some(i as usize))),
                ]));
            }
        }
        self.in_view = in_view;
        scope.set("rows", Value::List(rows.into()));
        scope.set("tree_count", Value::int(self.flat.len() as i64));

        let (title, place, all) = self.lines();
        let room = int(scope, "info_room");
        let first = int(scope, "info_first").min(all.len().saturating_sub(room));
        let lines = all.iter().skip(first).take(room).map(|l| {
            record(&[
                ("heading", Value::Bool(l.heading)),
                ("name", text(&l.name)),
                ("value", text(&l.value)),
                ("note", text(&l.note)),
            ])
        });
        scope.set("lines", Value::List(lines.collect::<Vec<_>>().into()));
        scope.set("info_count", Value::int(all.len() as i64));
        scope.set("title", text(&title));
        scope.set("place", text(&place));
    }

    /// What the info panel says of the selected element, all of it.
    fn lines(&self) -> (String, String, Vec<Line>) {
        let (Some(i), Some(sources)) = (self.selected(), self.sources.as_deref()) else {
            let say = if self.sources.is_some() {
                "click an element in the tree or the scene"
            } else {
                "waiting for the scene to say what it was built from"
            };
            return (say.into(), String::new(), Vec::new());
        };
        let o = &sources.outline;
        let w = &o.written[i];
        let mut out = vec![Line::heading("ELEMENT")];
        if let Some(c) = &w.component {
            out.push(Line::field("component", file_name(c), ""));
        }
        if let Some(id) = &w.id {
            out.push(Line::field("id", id.to_string(), ""));
        }
        if let Some(r) = w.rect {
            out.push(Line::field("box", format!("{} x {}", num(r.w), num(r.h)), format!("at {}, {}", num(r.x), num(r.y))));
        }
        out.push(Line::field("inside", w.parent.map_or("nothing".into(), |p| o.written[p as usize].name.to_string()), ""));
        let n = self.children[i].len();
        if n > 0 {
            out.push(Line::field("holds", format!("{n}"), if n == 1 { "element" } else { "elements" }));
        }
        let group = |out: &mut Vec<Line>, name: &str, fields: &[fairlightui_core::source::Field]| {
            if fields.is_empty() {
                return;
            }
            out.push(Line::heading(name));
            for f in fields {
                match f.derived.as_deref() {
                    // Written as a literal: where.
                    Some(Derived { how: How::Literal(site), .. }) => out.push(Line::field(&*f.name, &*f.written, site.place())),
                    Some(d) => {
                        out.push(Line::field(&*f.name, &*f.written, &*f.value));
                        made_of(out, d);
                    }
                    None => out.push(Line::field(&*f.name, &*f.written, &*f.value)),
                }
            }
        };
        group(&mut out, "PROPS", &w.props);
        if !w.slots.is_empty() {
            out.push(Line::heading("SLOTS"));
            for f in &w.slots {
                out.push(Line::field(&*f.name, &*f.value, if f.written.is_empty() { String::new() } else { format!("in {}", f.written) }));
            }
        }
        group(&mut out, "LETS", &w.lets);

        // The finish its own box wears, and what that is made of.
        if let Some(key) = o.key(w) {
            if let Some(p) = sources.get(key) {
                out.push(Line::heading("FINISH"));
                out.push(Line::field("written", p.at.text.to_string(), p.at.place()));
                if let Some(a) = &p.albedo {
                    out.push(Line::field("albedo", a.text.to_string(), a.place()));
                }
                if let Some(e) = &p.emission {
                    out.push(Line::field("emission", e.text.to_string(), e.place()));
                }
            }
            if let Some((f, material)) = self.drawn.get(&key) {
                if !out.iter().any(|l| l.heading && l.name == "FINISH") {
                    out.push(Line::heading("FINISH"));
                }
                let [r, g, b, _] = f.solid().to_srgb8();
                out.push(Line::field("drawn", format!("#{r:02x}{g:02x}{b:02x}"), ""));
                // The material as the element's finish names it.
                let finish = w.props.iter().find(|f| &*f.name == "finish").and_then(|f| f.derived.as_deref());
                if let Some(m) = finish.and_then(|d| literal::material(d, material)) {
                    out.push(Line::heading("MATERIAL"));
                    out.push(Line::field("name", m.name.to_string(), m.at.place()));
                    for (name, v, _) in &m.fields {
                        out.push(Line::field(name.to_string(), num(*v), ""));
                    }
                }
            }
        }
        (w.name.to_string(), w.place(), out)
    }

}

/// The browser: its document and the Rust behind it, and the scene last
/// built from them, for a host that docks it against the window's left
/// edge.
pub struct Browser {
    hosted: Hosted,
    /// What the router has under the pointer and what it holds down.
    pointer: (Option<Id>, Vec<Id>),
    /// How many times something has been told to the browser that may change
    /// what it shows.
    told: u64,
    /// The last scene built, what it was built from, and how it docks.
    built: Option<(Shown, Arc<Scene>, Dock)>,
}

/// Everything the browser's scene is built from, besides what it was told,
/// so two equal ones build the same scene.
#[derive(Clone, PartialEq, Debug)]
struct Shown {
    window: LogicalSize,
    unit: ScaleFactor,
    ui: f32,
    pointer: (Option<Id>, Vec<Id>),
    scheme: Scheme,
    generation: u64,
    told: u64,
}

impl Browser {
    /// The browser, collapsed to the switch that opens it.
    pub fn open() -> Result<Browser, String> {
        let mut hosted = Hosted::new(Document::open_in(panel::files()?, path())?);
        hosted.control(scroll_list::path(), |_| Box::new(ScrollList));
        hosted.control_root(|_| Box::new(Tree::default()));
        hosted.doc.model.set("collapsed", Value::Bool(true));
        Ok(Browser { hosted, pointer: (None, Vec::new()), told: 0, built: None })
    }

    /// Reload the document if it has been saved since, keeping the one it
    /// had if the new one will not load, and where the browser was left:
    /// open or not, how wide, and where it is scrolled to.
    pub fn refresh(&mut self) {
        self.hosted.reload_if_changed(|old, new| new.model.carry(&old.model));
    }

    /// How many times the document has been reloaded.
    pub fn generation(&self) -> u64 {
        self.hosted.generation()
    }

    /// What the browser has to say: reloads, and frames that failed.
    pub fn take_notices(&mut self) -> Vec<Notice> {
        self.hosted.take_notices()
    }

    /// Whether a file the document was read from has been saved since it
    /// was last looked at.
    pub fn saved(&self) -> bool {
        self.hosted.changed()
    }

    /// Draw in `scheme`, as the scene beside it is.
    pub fn scheme(&mut self, scheme: Scheme) {
        self.hosted.set_scheme(scheme);
    }

    fn model(&self, name: &str) -> &Value {
        self.hosted.doc.model.get(name).unwrap_or_else(|| panic!("`browser.fui` has a slot `{name}`"))
    }

    /// Whether the whole browser is drawn, rather than the switch that opens
    /// it; which is when it wants the scene's outline.
    pub fn is_open(&self) -> bool {
        !self.model("collapsed").as_bool().expect("a bool")
    }

    /// Open the browser, or fold it to its switch.
    pub fn set_open(&mut self, open: bool) {
        self.hosted.doc.model.set("collapsed", Value::Bool(!open));
        self.told += 1;
    }

    /// Whether a click on the scene selects what is under it.
    pub fn is_picking(&self) -> bool {
        self.is_open() && self.model("picking").as_bool().expect("a bool")
    }

    /// How wide it is, in its own units.
    pub fn width(&self) -> f32 {
        let (lo, hi) = Browser::widths();
        lo + self.model("edge").as_num().expect("a number") * (hi - lo)
    }

    /// The info panel's share of the height the two panels split.
    pub fn split(&self) -> f32 {
        self.model("split").as_num().expect("a number")
    }

    /// Logical pixels it takes from the window's left at UI scale `ui`, which
    /// is none while collapsed.
    pub fn panel_w(&self, ui: f32) -> f32 {
        if self.is_open() { self.width() * panel::scale(ui) } else { 0.0 }
    }

    /// The narrowest and widest it is, in its own units.
    pub fn widths() -> (f32, f32) {
        (NARROWEST, NARROWEST * WIDEST)
    }

    fn tree(&self) -> &Tree {
        self.hosted.controller::<Tree>("").expect("made when the browser opened")
    }

    /// Tell the tree something, which may change what the browser shows.
    fn tell<R: Default>(&mut self, f: impl FnOnce(&mut Tree, &mut Scope<'_>) -> R) -> R {
        self.told += 1;
        // Stopped by a panic in an edit to the document, it hears nothing
        // until the next reload, and the rest of the viewer goes on.
        self.hosted.tell::<Tree, R>("", f).unwrap_or_default()
    }

    /// Take the outline of the scene just built, if it has one.
    pub fn observe(&mut self, scene: &Scene) {
        let Some(sources) = scene.sources.as_ref() else { return };
        if self.tree().sources.as_ref().is_some_and(|s| Arc::ptr_eq(s, sources)) {
            return;
        }
        self.tell(|t, scope| {
            t.observe(scene);
            t.write(scope);
        });
    }

    /// The selected element, by its index into the outline, if it is still
    /// in the scene.
    pub fn selected(&self) -> Option<usize> {
        self.tree().selected()
    }

    /// The selected element as a frame knows it, by its own box's key and
    /// its name, if anything is selected.
    pub fn selected_ident(&self) -> Option<Ident> {
        self.tree().selected.clone()
    }

    /// Select element `i` of the outline.
    pub fn select(&mut self, i: usize) {
        self.tell(|t, scope| {
            t.select(scope, i);
            t.write(scope);
        });
    }

    /// Select the innermost element under `at`, in the scene's units (see
    /// [`element_at`]), and bring it into view.
    ///
    /// Returns whether anything was; where nothing was, the selection is let
    /// go of.
    pub fn pick(&mut self, scene: &Scene, at: Point) -> bool {
        self.tell(|t, scope| {
            let picked = t.pick(scope, scene, at);
            t.write(scope);
            picked
        })
    }

    /// The selected element's box, in the scene's units.
    pub fn mark(&self) -> Option<Rect> {
        let t = self.tree();
        t.outline()?.written[t.selected()?].rect
    }

    /// What the info panel says of the selected element, line by line.
    pub fn info(&self) -> Vec<Line> {
        self.tree().lines().2
    }

    /// The browser for a `window` this big, at `unit` device pixels per
    /// logical one and `ui` times its size, and where it goes: at the
    /// window's left edge.
    ///
    /// The scene is in the document's own units and the fit is separate, as
    /// the sidebar's is, for the router. Built again only when something it
    /// shows has changed.
    pub fn scene(
        &mut self,
        window: LogicalSize,
        unit: ScaleFactor,
        ui: f32,
        metrics: &mut dyn TextMeasure,
    ) -> (&Scene, Fit) {
        // Against the window's left edge, taking from the canvas what it
        // covers, which is nothing while it is folded to its switch.
        let w = self.panel_w(ui);
        let dock = Dock { edge: Edge::Left, scale: panel::scale(ui), across: w, takes: w };
        let shown = self.shown(window, unit, ui);
        if self.built.as_ref().is_none_or(|(was, ..)| *was != shown) {
            self.hosted.doc.model.set("h", Value::num(window.h / panel::scale(ui)));
            self.hosted.doc.pointer(self.pointer.0, &self.pointer.1);
            let scene = self.hosted.frame(0.0, metrics);
            self.built = Some((shown, Arc::new(scene), dock));
        }
        let (_, scene, dock) = self.built.as_ref().expect("just built");
        (&**scene, dock.fit(window, unit))
    }

    /// The scene last built, for routing a gesture to the controls that were
    /// drawn, and how it docks.
    ///
    /// `None` before the first.
    pub fn last(&self) -> Option<(&Arc<Scene>, Dock)> {
        self.built.as_ref().map(|(_, scene, dock)| (scene, *dock))
    }

    /// Whether [`scene`](Self::scene) would build a scene other than the
    /// last, for a host that builds only when something changed.
    pub fn stale(&self, window: LogicalSize, unit: ScaleFactor, ui: f32) -> bool {
        let shown = self.shown(window, unit, ui);
        self.built.as_ref().is_none_or(|(was, ..)| *was != shown)
    }

    fn shown(&self, window: LogicalSize, unit: ScaleFactor, ui: f32) -> Shown {
        Shown {
            window,
            unit,
            ui,
            pointer: self.pointer.clone(),
            scheme: self.hosted.doc.scheme(),
            generation: self.hosted.generation(),
            told: self.told,
        }
    }

    /// The control the router has under the pointer and the ones it holds
    /// down, so a held switch sinks.
    pub fn pointer(&mut self, hover: Option<Id>, pressed: Vec<Id>) {
        self.pointer = (hover, pressed);
    }

    /// Apply a gesture on the document.
    pub fn apply(&mut self, action: Action) {
        self.hosted.apply(action);
        self.told += 1;
    }
}

/// A tree line's note: its id, and where it is written when that is not
/// where the element it is inside is written.
fn note(o: &Outline, w: &Written) -> String {
    let mut s = String::new();
    if let Some(id) = &w.id {
        s.push('#');
        s.push_str(id.rsplit('/').next().unwrap_or(id));
        s.push(' ');
    }
    let same_file = w.parent.is_some_and(|p| o.written[p as usize].file == w.file);
    if same_file {
        s.push_str(&format!(":{}", w.line));
    } else {
        s.push_str(&w.place());
    }
    s
}

fn file_name(path: &str) -> String {
    path.rsplit(['/', '\\']).next().unwrap_or(path).to_string()
}

fn num(v: f32) -> String {
    let r = (v * 10.0).round() / 10.0;
    if r.fract() == 0.0 { format!("{}", r as i64) } else { format!("{r:.1}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_is_shown_to_a_tenth_and_whole_without_a_point() {
        assert_eq!(num(12.0), "12");
        assert_eq!(num(12.04), "12");
        assert_eq!(num(12.25), "12.3");
        assert_eq!(num(-0.5), "-0.5");
    }

    #[test]
    fn a_file_name_is_the_last_part_of_either_kind_of_path() {
        assert_eq!(file_name("uilib/knob.fui"), "knob.fui");
        assert_eq!(file_name(r"C:\uilib\knob.fui"), "knob.fui");
        assert_eq!(file_name("knob.fui"), "knob.fui");
    }
}
