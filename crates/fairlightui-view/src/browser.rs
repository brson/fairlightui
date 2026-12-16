//! The viewer's browser: the viewed scene's elements as a tree on the left of
//! the window, and what the selected one was written as.
//!
//! The state and the document that draws it, together, because the state is
//! only ever read by the document: unlike the sidebar's rig, nothing else in
//! the viewer depends on what is open or selected. `browser.fui` is a view of
//! it; a click there is read back as which control it was and applied here.
//!
//! What it shows is the [`Outline`] the viewed document attaches to its scene
//! while the browser is open, which costs what the finish page's sources do:
//! every element built every frame. Collapsed, it asks for nothing.
//!
//! The lists are virtual: only the lines in view are written into the
//! document, from where each list is scrolled to, so a scene of thousands of
//! elements costs a screenful. How many lines are in view is read back from
//! where the document laid the lists out, so the layout is the document's
//! alone.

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
use fairlightui_lang::{Model, Scheme, Value};

use crate::layout::{Dock, Edge};
use crate::panel::{self, PanelDoc, Refresh, record, text};

/// How tall a tree line and an info line are, in the document's units:
/// `tree_row_h` and `line_h` in `browser.fui`.
const TREE_LINE: f32 = 16.0;
const INFO_LINE: f32 = 14.0;

/// How many lines a wheel notch scrolls.
const NOTCH_LINES: f32 = 3.0;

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

/// One line of the tree, as the document draws it.
#[derive(Clone, PartialEq, Debug)]
struct Row {
    depth: u32,
    /// 0 with nothing under it, 1 closed, 2 open.
    open: u8,
    label: Arc<str>,
    note: String,
    selected: bool,
}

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

/// What a property was made from, beneath it: each part as written,
/// indented by how deep it is, with what it came to, and each literal with
/// where it is written. A part reached twice is shown once.
fn made_of(out: &mut Vec<Line>, d: &Derived) {
    fn walk<'a>(out: &mut Vec<Line>, d: &'a Derived, depth: usize, seen: &mut Vec<*const Derived>, left: &mut usize, cut: &mut usize) {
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

/// How many lines of each list fit, and how long each list is, in the
/// document's units, as its last build laid them out.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Room {
    tree: usize,
    info: usize,
    tree_h: f32,
    info_h: f32,
}

impl Default for Room {
    fn default() -> Self {
        Room { tree: 8, info: 8, tree_h: 8.0 * TREE_LINE, info_h: 8.0 * INFO_LINE }
    }
}

/// Everything the browser's scene is built from, so two equal ones build the
/// same scene, and a frame that changes none of it draws the last.
#[derive(Clone, PartialEq, Debug)]
struct Shown {
    window: LogicalSize,
    unit: ScaleFactor,
    ui: f32,
    pointer: (Option<Id>, Vec<Id>),
    scheme: Scheme,
    width: f32,
    collapsed: bool,
    split: f32,
    picking: bool,
    rows: Vec<Row>,
    tree: (usize, usize, usize),
    lines: Vec<Line>,
    info: (usize, usize, usize),
    title: String,
    place: String,
    room: Room,
}

pub struct Browser {
    /// Folded away to the switch that opens it, which is how it starts.
    pub collapsed: bool,
    /// How wide it is, in its own units, from [`NARROWEST`] to [`WIDEST`]
    /// times that.
    pub width: f32,
    /// The info panel's share of the height the two panels split.
    pub split: f32,
    /// Whether a click on the scene selects what is under it.
    pub picking: bool,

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
    /// The first line of each list in view.
    tree_first: usize,
    info_first: usize,
    room: Room,
    /// Which element each tree line in view is.
    in_view: Vec<u32>,
    /// A selection to bring into view once the tree is made again.
    reveal: bool,

    panel: PanelDoc,
    /// What the router has under the pointer and what it holds down.
    pointer: (Option<Id>, Vec<Id>),
    /// The last scene built, what it was built from, and how it docks.
    built: Option<(Shown, Arc<Scene>, Dock)>,
}

impl Browser {
    pub fn open() -> Result<Browser, String> {
        Ok(Browser {
            collapsed: true,
            width: NARROWEST,
            split: 0.5,
            picking: true,
            sources: None,
            drawn: HashMap::new(),
            children: Vec::new(),
            open_at_first: Vec::new(),
            toggled: HashMap::new(),
            selected: None,
            flat: Vec::new(),
            stale: true,
            tree_first: 0,
            info_first: 0,
            room: Room::default(),
            in_view: Vec::new(),
            reveal: false,
            panel: PanelDoc::open("browser", path())?,
            pointer: (None, Vec::new()),
            built: None,
        })
    }

    /// Reload the document if it has been saved since, keeping the one it
    /// had if the new one will not load. Returns what to say about it, if
    /// anything.
    pub fn refresh(&mut self) -> Option<String> {
        match self.panel.refresh() {
            Refresh::Unchanged => None,
            Refresh::Refused(said) => Some(said),
            Refresh::Reloaded(said) => {
                self.built = None;
                Some(said)
            }
        }
    }

    /// Whether a file the document was read from has been saved since it
    /// was last looked at.
    pub fn saved(&self) -> bool {
        self.panel.saved()
    }

    /// Draw in `scheme`, as the scene beside it is.
    pub fn scheme(&mut self, scheme: Scheme) -> Result<(), String> {
        self.panel.scheme(scheme)
    }

    /// Whether the whole browser is drawn, rather than the switch that opens
    /// it; which is when it wants the scene's outline.
    pub fn is_open(&self) -> bool {
        !self.collapsed
    }

    /// Whether a click on the scene selects what is under it.
    pub fn is_picking(&self) -> bool {
        self.is_open() && self.picking
    }

    /// Logical pixels it takes from the window's left at UI scale `ui`, which
    /// is none while collapsed.
    pub fn panel_w(&self, ui: f32) -> f32 {
        if self.is_open() { self.width * panel::scale(ui) } else { 0.0 }
    }

    /// The narrowest and widest it is, in its own units.
    pub fn widths() -> (f32, f32) {
        (NARROWEST, NARROWEST * WIDEST)
    }

    /// Take the outline of the scene just built, if it has one.
    pub fn observe(&mut self, scene: &Scene) {
        let Some(sources) = scene.sources.as_ref() else { return };
        if self.sources.as_ref().is_some_and(|s| Arc::ptr_eq(s, sources)) {
            return;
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
    pub fn selected(&self) -> Option<usize> {
        let (key, name) = self.selected.as_ref()?;
        self.outline()?.find(*key, name)
    }

    /// The selected element as a frame knows it, by its own box's key and
    /// its name, if anything is selected.
    pub fn selected_ident(&self) -> Option<Ident> {
        self.selected.clone()
    }

    /// Select element `i` of the outline.
    pub fn select(&mut self, i: usize) {
        self.selected = self.ident(i);
        self.info_first = 0;
    }

    fn is_open_at(&self, i: usize) -> bool {
        self.ident(i).and_then(|id| self.toggled.get(&id).copied()).unwrap_or(self.open_at_first[i])
    }

    /// Open every element element `i` is inside, so it has a line.
    fn reveal_at(&mut self, i: usize) {
        let Some(o) = self.outline() else { return };
        let above: Vec<usize> = o.ancestry(i).skip(1).collect();
        for j in above {
            if let Some(id) = self.ident(j) {
                self.toggled.insert(id, true);
            }
        }
        self.stale = true;
        self.reveal = true;
    }

    /// Select the innermost element under `at`, in the scene's units (see
    /// [`element_at`]), and bring it into view. Returns whether anything
    /// was; where nothing was, the selection is let go of.
    pub fn pick(&mut self, scene: &Scene, at: Point) -> bool {
        let i = self.outline().and_then(|o| element_at(o, &scene.display, at));
        let Some(i) = i else {
            self.selected = None;
            return false;
        };
        self.select(i);
        self.reveal_at(i);
        true
    }

    /// The selected element's box, in the scene's units.
    pub fn mark(&self) -> Option<Rect> {
        let i = self.selected()?;
        self.outline()?.written[i].rect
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
        if self.reveal {
            self.reveal = false;
            if let Some(sel) = self.selected()
                && let Some(at) = self.flat.iter().position(|(i, _)| *i as usize == sel)
                && (at < self.tree_first || at >= self.tree_first + self.room.tree)
            {
                self.tree_first = at.saturating_sub(self.room.tree / 2);
            }
        }
    }

    /// The tree's lines in view, and which elements they are.
    fn rows(&mut self) -> Vec<Row> {
        self.flatten();
        self.tree_first = self.tree_first.min(self.flat.len().saturating_sub(self.room.tree));
        let sel = self.selected();
        let Some(o) = self.outline() else { return Vec::new() };
        let mut in_view = Vec::new();
        let rows = self.flat[self.tree_first..(self.tree_first + self.room.tree).min(self.flat.len())]
            .iter()
            .map(|&(i, depth)| {
                in_view.push(i);
                let w = &o.written[i as usize];
                let open = match (self.children[i as usize].is_empty(), self.is_open_at(i as usize)) {
                    (true, _) => 0,
                    (false, false) => 1,
                    (false, true) => 2,
                };
                Row { depth, open, label: w.name.clone(), note: note(o, w), selected: sel == Some(i as usize) }
            })
            .collect();
        self.in_view = in_view;
        rows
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

    /// What the info panel says of the selected element, line by line.
    pub fn info(&self) -> Vec<Line> {
        self.lines().2
    }

    /// The browser for a `window` this big, at `unit` device pixels per
    /// logical one and `ui` times its size, and where it goes: at the
    /// window's left edge.
    ///
    /// The scene is in the document's own units and the fit is separate, as
    /// the sidebar's is, for the router. Built again only when something it
    /// shows has changed; when a list turns out to hold more or fewer lines
    /// than it was given, it is built once more with that many.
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
        for _ in 0..2 {
            let shown = self.shown(window, unit, ui);
            if self.built.as_ref().is_some_and(|(was, ..)| *was == shown) {
                break;
            }
            let scene = self.build(&shown, metrics);
            let room = measure(&scene);
            self.built = Some((shown, Arc::new(scene), dock));
            match room {
                Some(room) if room != self.room => self.room = room,
                _ => break,
            }
        }
        let (_, scene, dock) = self.built.as_ref().expect("just built");
        (&**scene, dock.fit(window, unit))
    }

    /// The scene last built, for routing a gesture to the controls that
    /// were drawn, and how it docks. `None` before the first.
    pub fn last(&self) -> Option<(&Arc<Scene>, Dock)> {
        self.built.as_ref().map(|(_, scene, dock)| (scene, *dock))
    }

    /// Whether [`scene`](Self::scene) would build a scene other than the
    /// last, for a host that builds only when something changed.
    pub fn stale(&mut self, window: LogicalSize, unit: ScaleFactor, ui: f32) -> bool {
        let shown = self.shown(window, unit, ui);
        self.built.as_ref().is_none_or(|(was, ..)| *was != shown)
    }

    fn shown(&mut self, window: LogicalSize, unit: ScaleFactor, ui: f32) -> Shown {
        let open = self.is_open();
        let rows = if open { self.rows() } else { Vec::new() };
        let (title, place, all) = if open { self.lines() } else { Default::default() };
        let room = self.room;
        self.info_first = self.info_first.min(all.len().saturating_sub(room.info));
        let lines = all.iter().skip(self.info_first).take(room.info).cloned().collect();
        Shown {
            window,
            unit,
            ui,
            pointer: self.pointer.clone(),
            scheme: self.panel.doc.scheme(),
            width: self.width,
            collapsed: self.collapsed,
            split: self.split,
            picking: self.picking,
            rows,
            tree: (self.tree_first, self.flat.len(), room.tree),
            lines,
            info: (self.info_first, all.len(), room.info),
            title,
            place,
            room,
        }
    }

    fn build(&mut self, s: &Shown, metrics: &mut dyn TextMeasure) -> Scene {
        let m = &mut self.panel.doc.model;
        m.set("h", Value::num(s.window.h / panel::scale(s.ui)));
        m.set("w", Value::num(s.width));
        let (lo, hi) = Browser::widths();
        m.set("edge", Value::num((s.width - lo) / (hi - lo)));
        m.set("edge_travel", Value::num(hi - lo));
        m.set("collapsed", Value::Bool(s.collapsed));
        m.set("split", Value::num(s.split));
        m.set("picking", Value::Bool(s.picking));
        let rows = s.rows.iter().map(|r| {
            record(&[
                ("depth", Value::num(r.depth as f32)),
                ("open", Value::num(r.open as f32)),
                ("label", text(&r.label)),
                ("note", text(&r.note)),
                ("selected", Value::Bool(r.selected)),
            ])
        });
        m.set("rows", Value::List(rows.collect()));
        write_scroll(m, "tree", s.tree, s.room.tree_h);
        write_scroll(m, "info", s.info, s.room.info_h);
        let lines = s.lines.iter().map(|l| {
            record(&[
                ("heading", Value::Bool(l.heading)),
                ("name", text(&l.name)),
                ("value", text(&l.value)),
                ("note", text(&l.note)),
            ])
        });
        m.set("lines", Value::List(lines.collect()));
        m.set("title", text(&s.title));
        m.set("place", text(&s.place));
        let doc = &mut self.panel.doc;
        doc.pointer(s.pointer.0, &s.pointer.1);
        doc.scene(0.0, metrics).unwrap_or_else(|e| panic!("{e}"))
    }

    /// The control the router has under the pointer and the ones it holds
    /// down, so a held switch sinks.
    pub fn pointer(&mut self, hover: Option<Id>, pressed: Vec<Id>) {
        self.pointer = (hover, pressed);
    }

    /// Apply a gesture on the document. Returns whether it was one of the
    /// browser's.
    ///
    /// A control is told apart by the slot it is bound to and the payload it
    /// writes, which is what the document's last frame recorded.
    pub fn apply(&mut self, action: Action) -> bool {
        let id = match action {
            Action::Activate { id } | Action::SetValue { id, .. } => id,
            _ => return false,
        };
        let Some(b) = self.panel.doc.binding_of(id) else { return false };
        if let Action::SetValue { normalized, .. } = action {
            match b.slot.as_str() {
                "tree_top" => self.tree_first = first_of(normalized, self.flat.len(), self.room.tree),
                "info_top" => {
                    let total = self.lines().2.len();
                    self.info_first = first_of(normalized, total, self.room.info);
                }
                "edge" => {
                    let (lo, hi) = Browser::widths();
                    self.width = lo + normalized.clamp(0.0, 1.0) * (hi - lo);
                }
                "split" => self.split = normalized.clamp(0.15, 0.85),
                slot => panic!("`browser.fui` drags a control bound to `{slot}`, which nothing answers"),
            }
            return true;
        }
        let index = || b.payload.as_ref().and_then(|v| v.as_num()).map(|n| n as usize);
        match b.slot.as_str() {
            "collapsed" => self.collapsed = b.payload.as_ref().and_then(|v| v.as_bool()).expect("a switch writes a bool"),
            "picking" => self.picking = !self.picking,
            "sel" => {
                if let Some(&i) = index().and_then(|r| self.in_view.get(r)) {
                    self.select(i as usize);
                }
            }
            "toggle" => {
                if let Some(&i) = index().and_then(|r| self.in_view.get(r))
                    && let Some(id) = self.ident(i as usize)
                {
                    let open = self.is_open_at(i as usize);
                    self.toggled.insert(id, !open);
                    self.stale = true;
                }
            }
            slot => panic!("`browser.fui` binds a control to `{slot}`, which nothing answers"),
        }
        true
    }
}

/// How many lines each list of a built browser holds, from where its lists
/// were laid out; `None` while collapsed, when there are none.
fn measure(scene: &Scene) -> Option<Room> {
    let h = |label: &str| {
        scene.display.semantics.iter().find(|e| e.semantics.label.as_deref() == Some(label)).map(|e| e.rect.h)
    };
    let (tree_h, info_h) = (h("TREE")?, h("INFO")?);
    Some(Room {
        tree: (tree_h / TREE_LINE).floor().max(1.0) as usize,
        info: (info_h / INFO_LINE).floor().max(1.0) as usize,
        tree_h,
        info_h,
    })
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

/// Write a list's scrollbar into the model's slots named for it: where it
/// is, how much of the list is in view, how long its track is, and how far a
/// wheel notch moves it. `first`, `total` and `room` are lines: the first in
/// view, how many there are, and how many fit.
fn write_scroll(m: &mut Model, name: &str, (first, total, room): (usize, usize, usize), track: f32) {
    let max = total.saturating_sub(room);
    let shown = if total == 0 { 1.0 } else { (room as f32 / total as f32).min(1.0) };
    let wheel = if max == 0 { 0.0 } else { (NOTCH_LINES / max as f32).min(1.0) };
    m.set(&format!("{name}_top"), Value::num(top(first, total, room)));
    m.set(&format!("{name}_shown"), Value::num(shown));
    m.set(&format!("{name}_track"), Value::num(track));
    m.set(&format!("{name}_wheel"), Value::num(wheel));
}

/// Where a list's scrollbar is, 1 at the top, for its first line in view.
fn top(first: usize, total: usize, room: usize) -> f32 {
    let max = total.saturating_sub(room);
    if max == 0 { 1.0 } else { 1.0 - first as f32 / max as f32 }
}

/// The first line in view for a scrollbar at `top`.
fn first_of(top: f32, total: usize, room: usize) -> usize {
    let max = total.saturating_sub(room);
    ((1.0 - top.clamp(0.0, 1.0)) * max as f32).round() as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scrollbar_position_and_the_first_line_are_inverses() {
        for (total, room) in [(100usize, 10), (11, 10), (3, 8)] {
            for first in 0..=total.saturating_sub(room) {
                assert_eq!(first_of(top(first, total, room), total, room), first, "{first} of {total} in {room}");
            }
        }
        // A list that fits is at the top, and stays there.
        assert_eq!(top(0, 3, 8), 1.0);
        assert_eq!(first_of(0.0, 3, 8), 0);
        // Past either end is that end.
        assert_eq!(first_of(-1.0, 100, 10), 90);
        assert_eq!(first_of(2.0, 100, 10), 0);
    }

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
