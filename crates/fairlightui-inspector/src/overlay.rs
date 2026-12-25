//! The viewer's overlay: the sidebar, the top bar, the browser, the source
//! and the browser's mark, drawn by one app beside the one the viewer
//! shows, on a [`Front`] of its own like any app.
//!
//! `Overlay` is one state -- the [`Sidebar`] with its pages and the top
//! bar, the [`Browser`], the [`Source`] and the [`Mark`] -- drawn as five
//! [views](App::views), since its parts go to five places: the sidebar
//! docked against the window's right edge, the browser or the source in
//! its place against its left, the top bar against its top between them,
//! which keep the window's whole height, and the mark over the canvas in
//! the viewed scene's units, so it pans and zooms with the scene in the
//! frame the scene does. What one part shows of another is a field, not a
//! message, and the views built together are published together.
//!
//! It uses nothing an app could not: it is told what it shows by
//! [`App::message`], asks the window for things by [`App::outbox`], and
//! reloads its documents when saved by [`App::next_frame`] and
//! [`App::wake`], as a document app does. What it has of the viewed app it
//! has by the capabilities the window grants it when it makes it: it
//! [watches](Front::watch) the viewed app's scenes, holds a [`Rewriter`] for
//! its source, which the pages' sliders and the source panel edit and the
//! top bar's undo, redo, revert and commit revise, and a [`Capture`] of its
//! clicks, which it takes while the element page or the browser is picking.
//! A slider's edit and a click each ask for the frame to be held until they
//! are answered; what is typed in the source does not.
//!
//! Every revision goes to the viewed app by the overlay, which counts them,
//! and each part that holds where something is written is given that count
//! with every scene: one built before the last revision arrived says
//! nothing of where anything is now. Each edit, whichever part made it,
//! moves what the pages hold before it is sent.
//!
//! There is one selection: the browser's. A click on the scene selects
//! what is under it in the browser and picks it for the element page, and a
//! line chosen in the tree is the element page's pick too. The mark outlines
//! it while either is open.
//!
//! [`Panels`] is the overlay as the host holds it: the host's
//! [`Chrome`], which the host's thread keeps with the [`Inspector`]. The
//! inspector places the scene every frame, the pan, the zoom and the keys
//! change it directly, and the overlay is told of it and of the zoom. No
//! frame waits for the overlay but the first, which settles on scenes built
//! from everything it was told before it, and those the overlay or the
//! window asked to be answered.

use std::cell::RefCell;
use std::sync::Arc;

use web_time::Instant;

use fairlightui_core::fit::Fit;
use fairlightui_core::geom::Size;
use fairlightui_core::interact::{KeyName, KeyPress};
use fairlightui_core::lighting::Lighting;
use fairlightui_core::node::Id;
use fairlightui_core::scene::Scene;
use fairlightui_core::source::Revision;
use fairlightui_core::text::TextMeasure;
use fairlightui_core::edit::TextEdit;
use fairlightui_core::ui::Action;
use fairlightui_core::window::{LogicalPoint, LogicalSize, ScaleFactor};
use fairlightui_host::chrome::{Chrome, Placed};
use fairlightui_host::layers::{Layer, Layers, Target};
use fairlightui_host::layout::{self, Anchor};
use fairlightui_host::document::DocumentView;
use fairlightui_host::{App, Capture, Clicked, Fence, Front, Link, Message, NextFrame, Notice, Rewriter, Watched};
use fairlightui_lang::Scheme;

use crate::browser::Browser;
use crate::inspector::{Command, Inspector, Mode};
use crate::mark::Mark;
use crate::sidebar::{Said, Sidebar};
use crate::source::{Coloured, Source};

/// The overlay's views, in the order they are drawn: the mark under the
/// panels, so they cover it where they overlap the canvas, and the top bar
/// under the sidebars.
const MARK: usize = 0;
const BAR: usize = 1;
const SIDEBAR: usize = 2;
const BROWSER: usize = 3;
/// In the browser's place, which it takes while it is open.
const SOURCE: usize = 4;

/// What the window tells the overlay.
enum ToOverlay {
    /// The inspector the sidebar is a view of, whenever it changes.
    Inspector(Box<Inspector>),
    /// How many of the viewed scene's units make a logical pixel where the
    /// canvas draws it, whenever it changes.
    Zoomed(f32),
    ToggleBrowser,
    /// Open the document's file to edit, in the browser's place, or close it.
    ToggleSource,
    /// Show the files beneath the viewed app's drafts, or the drafts again.
    ToggleCompare,
    /// The right to take the clicks on the viewed scene, which the finish
    /// page and the browser pick with.
    Capture(Capture),
}

/// What the overlay tells the window whenever it changes: whether a panel
/// is open that wants the viewed scene to say where everything in it is
/// written, the browser or the source, as the finish and lighting pages
/// do, which the window knows of itself.
#[derive(Clone, Copy, PartialEq)]
struct WantsSources(bool);

/// The sooner of two asks for a frame.
fn sooner(a: NextFrame, b: NextFrame) -> NextFrame {
    match (a, b) {
        (NextFrame::Now, _) | (_, NextFrame::Now) => NextFrame::Now,
        (NextFrame::After(x), NextFrame::After(y)) => NextFrame::After(x.min(y)),
        (NextFrame::After(x), NextFrame::Idle) | (NextFrame::Idle, NextFrame::After(x)) => NextFrame::After(x),
        (NextFrame::Idle, NextFrame::Idle) => NextFrame::Idle,
    }
}

/// The window's size as an app is told it, in logical pixels.
fn told(window: Option<Size>) -> LogicalSize {
    let w = window.expect("a panel is told a window");
    LogicalSize::new(w.w, w.h)
}

/// The sidebar with the element page's picker and the lighting page, the
/// browser, and the mark.
struct Overlay {
    sidebar: RefCell<Sidebar>,
    browser: RefCell<Browser>,
    source: RefCell<Source>,
    mark: RefCell<Mark>,
    inspector: Inspector,
    window: LogicalSize,
    /// The viewed app's newest scene.
    scene: Option<Arc<Scene>>,
    /// The right to edit the viewed app's source.
    rewriter: Rewriter,
    /// How many revisions have been sent by it, comparisons aside, which
    /// the app counts alike: a scene that says it had been asked for fewer
    /// was built before the last arrived, and says nothing of where
    /// anything is now.
    sent: u64,
    /// The right to take the clicks on the viewed scene, once granted.
    capture: Option<Capture>,
    outbox: Vec<Message>,
    /// What the window was last told.
    wants_sources: Option<WantsSources>,
}

impl Overlay {
    /// Open the overlay's documents, showing `inspector`, with the right to
    /// edit the viewed app's source; or say why one did not open.
    ///
    /// The rest of what it has of the viewed app comes as messages: its
    /// scenes, the right to take its clicks, and the clicks. `link` is its
    /// own, by which the source's colours come back to it.
    fn open(inspector: Inspector, rewriter: Rewriter, link: Link) -> Result<Overlay, String> {
        let mut sidebar = Sidebar::open()?;
        sidebar.inspect(&inspector);
        let o = Overlay {
            sidebar: RefCell::new(sidebar),
            browser: RefCell::new(Browser::open()?),
            source: RefCell::new(Source::new(link)),
            mark: RefCell::new(Mark::open()?),
            inspector,
            window: LogicalSize::new(0.0, 0.0),
            scene: None,
            rewriter,
            sent: 0,
            capture: None,
            outbox: Vec::new(),
            wants_sources: None,
        };
        o.read_at(o.inspector.text_scale());
        Ok(o)
    }

    /// Have every panel's document read `text_scale` as `scale`.
    fn read_at(&self, scale: f32) {
        self.each(|view| view.hosted_mut().set_text_scale(scale));
    }

    /// Pass on what changed to the parts that show it: the browser's
    /// selection to the mark, and whether anything is picking to the
    /// capture.
    fn changed(&mut self) {
        let browser = self.browser.get_mut();
        if let Some(capture) = &self.capture {
            capture.take(self.inspector.is_picking() || browser.is_picking());
        }
        let shown = browser.is_open() || self.inspector.is_picking();
        self.mark.get_mut().rect = browser.mark().filter(|_| shown);
    }

    /// What the sidebar asked of the window and of the viewed source.
    ///
    /// Its revisions each hold the window's frame until the viewed app has
    /// drawn them, so a slider's knob and the scene move together.
    fn said(&mut self, said: Vec<Said>) {
        for said in said {
            match said {
                Said::Command(command) => self.outbox.push(Box::new(command)),
                Said::Revise(revision) => self.send(revision, true),
            }
        }
    }

    /// Send `revision` to the viewed app, holding the window's frame for its
    /// answer with `hold`, and count it.
    fn send(&mut self, revision: Revision, hold: bool) {
        if !matches!(revision, Revision::Compare(_)) {
            self.sent += 1;
        }
        match hold {
            true => self.rewriter.revise(revision),
            false => self.rewriter.send(revision),
        }
    }

    /// A click on the viewed scene, at `at` in its units, which selects
    /// what is under it in both the browser and the element page, whichever
    /// is picking.
    fn clicked(&mut self, at: fairlightui_core::geom::Point) {
        let scene = self.scene.as_ref().expect("a click on a scene it watched");
        self.sidebar.get_mut().pick(scene, at, self.sent);
        self.browser.get_mut().pick(scene, at);
    }
}

impl Overlay {
    /// Do `f` to each part's document, reloading it first if it was saved.
    fn each(&self, mut f: impl FnMut(&mut DocumentView)) {
        {
            let mut sidebar = self.sidebar.borrow_mut();
            f(sidebar.view());
            f(sidebar.bar_view());
        }
        f(self.browser.borrow_mut().view());
        f(self.mark.borrow_mut().view());
    }
}

impl App for Overlay {
    fn scene(&self, _t: f64, _metrics: &mut dyn TextMeasure) -> Scene {
        unreachable!("the overlay is drawn by view")
    }

    fn views(&self) -> usize {
        5
    }

    /// Each part's scene, which each keeps until what it shows changes.
    fn view_scene(&self, view: usize, _t: f64, metrics: &mut dyn TextMeasure) -> Arc<Scene> {
        match view {
            MARK => self.mark.borrow_mut().scene(metrics),
            BAR => {
                let (ui, zoom, text) = (self.inspector.ui, self.inspector.panel_zoom, self.inspector.text_scale());
                let left = self.browser.borrow().panel_w(ui, zoom, text) + self.source.borrow().panel_w(ui);
                self.sidebar.borrow_mut().bar_scene(self.window, ScaleFactor::ONE, left, metrics).0
            }
            SIDEBAR => self.sidebar.borrow_mut().scene(self.window, ScaleFactor::ONE, metrics).0,
            BROWSER => {
                let (ui, zoom, text) = (self.inspector.ui, self.inspector.panel_zoom, self.inspector.text_scale());
                self.browser.borrow_mut().scene(self.window, ScaleFactor::ONE, ui, zoom, text, metrics).0
            }
            SOURCE => {
                let (ui, zoom, text) = (self.inspector.ui, self.inspector.panel_zoom, self.inspector.text_scale());
                self.source.borrow_mut().scene(self.window, ui, zoom, text, metrics)
            }
            _ => unreachable!("five views"),
        }
    }

    fn view_apply(&mut self, view: usize, action: Action) {
        match view {
            SIDEBAR => {
                let said = self.sidebar.get_mut().apply(action);
                self.said(said);
            }
            BAR => {
                let said = self.sidebar.get_mut().apply_bar(action);
                self.said(said);
            }
            BROWSER => {
                let browser = self.browser.get_mut();
                let was = browser.selected_ident();
                browser.apply(action);
                // A line chosen in the tree is the element page's pick too.
                let now = browser.selected_ident();
                if now != was
                    && let Some(scene) = &self.scene
                {
                    self.sidebar.get_mut().choose(scene, now, self.sent);
                }
            }
            // What is typed is drawn in the panel at once, and the scene
            // follows when it is built: no frame is held for it. The pages
            // move the literals they hold by it, as by each other's edits.
            SOURCE => {
                for revision in self.source.get_mut().apply(action) {
                    self.sidebar.get_mut().revised(&revision);
                    self.send(revision, false);
                }
            }
            _ => unreachable!("the mark takes no input"),
        }
        self.changed();
    }

    fn view_pointer(&mut self, view: usize, hover: Option<Id>, pressed: &[Id]) {
        match view {
            MARK => {}
            BAR => self.sidebar.get_mut().bar_pointer(hover, pressed),
            SIDEBAR => self.sidebar.get_mut().pointer(hover, pressed),
            BROWSER => self.browser.get_mut().pointer(hover, pressed),
            SOURCE => {}
            _ => unreachable!("five views"),
        }
    }

    /// Told whenever the keyboard moves in a view, which in the source is
    /// a press on its text taking the keys: no panel draws a text field of
    /// its own, so there is never a field's edit to show.
    fn view_focus(&mut self, _view: usize, focused: Option<(Id, &TextEdit)>) {
        assert!(focused.is_none(), "a text field in a panel, which none draws");
    }

    fn view_anchor(&self, view: usize) -> Anchor {
        match view {
            MARK => Anchor::Canvas,
            BAR => Anchor::Dock(self.sidebar.borrow().bar_last().expect("asked after it built").1),
            SIDEBAR => Anchor::Dock(self.sidebar.borrow().last().expect("asked after it built").1),
            BROWSER => Anchor::Dock(self.browser.borrow().last().expect("asked after it built").1),
            SOURCE => Anchor::Dock(self.source.borrow().last().expect("asked after it built").1),
            _ => unreachable!("five views"),
        }
    }

    /// Each document, which says so if it will not draw in `scheme`.
    fn scheme(&mut self, scheme: Scheme) {
        self.each(|view| view.hosted_mut().set_scheme(scheme));
    }

    /// Nothing: the panels' text scale is the [`Inspector`]'s, which the
    /// window's thread sizes the panels by and sends with the rest of it,
    /// seeded from the host's by [`Panels::spawn`].
    fn text_scale(&mut self, _scale: f32) {}

    fn window(&mut self, window: Option<Size>) {
        self.window = told(window);
    }

    fn title(&self) -> &str {
        "overlay"
    }

    /// The soonest any document asks for one: to look for a save, while
    /// one is read from files that can be.
    fn next_frame(&self, _t: f64) -> NextFrame {
        let mut next = NextFrame::Idle;
        self.each(|view| next = sooner(next, view.next_frame()));
        next
    }

    fn wake(&self) -> bool {
        let mut saved = false;
        self.each(|view| saved |= view.wake());
        saved
    }

    /// Up by one with each reload of any of the documents.
    fn generation(&self) -> u64 {
        let mut generation = 0;
        self.each(|view| generation += view.hosted().generation());
        generation
    }

    /// What the documents have to say: reloads, and frames that failed.
    fn notices(&self) -> Vec<Notice> {
        let mut said = Vec::new();
        self.each(|view| said.extend(view.hosted_mut().take_notices()));
        said
    }

    /// Every message but the inspector may change what a part shows, and each
    /// view's scene is kept if it does not.
    ///
    /// The inspector changes with every frame of a pan, which only the sidebar
    /// might show, so it asks for the views only when the sidebar would
    /// change.
    fn message(&mut self, message: Message) -> bool {
        let message = match message.downcast::<Watched>() {
            Ok(watched) => {
                self.sidebar.get_mut().observe(&watched.0, self.sent);
                self.browser.get_mut().observe(&watched.0);
                self.source.get_mut().observe(&watched.0, self.sent);
                self.scene = Some(watched.0);
                self.changed();
                return true;
            }
            Err(message) => message,
        };
        let message = match message.downcast::<Coloured>() {
            Ok(coloured) => {
                self.source.get_mut().colour(*coloured);
                return true;
            }
            Err(message) => message,
        };
        let message = match message.downcast::<Clicked>() {
            Ok(clicked) => {
                self.clicked(clicked.0);
                self.changed();
                return true;
            }
            Err(message) => message,
        };
        match *message.downcast::<ToOverlay>().expect("a message for the overlay") {
            ToOverlay::Inspector(inspector) => {
                let sidebar = self.sidebar.get_mut();
                sidebar.inspect(&inspector);
                if inspector.text_scale() != self.inspector.text_scale() {
                    self.read_at(inspector.text_scale());
                }
                let sidebar = self.sidebar.get_mut();
                let shown = sidebar.stale()
                    || inspector.ui != self.inspector.ui
                    || inspector.panel_zoom != self.inspector.panel_zoom
                    || inspector.text_scale() != self.inspector.text_scale()
                    || inspector.is_picking() != self.inspector.is_picking();
                self.inspector = *inspector;
                self.changed();
                return shown;
            }
            ToOverlay::Zoomed(px) => self.mark.get_mut().px = px,
            ToOverlay::ToggleBrowser => {
                let browser = self.browser.get_mut();
                let open = !browser.is_open();
                browser.set_open(open);
                if open {
                    self.source.get_mut().set_open(false);
                }
            }
            ToOverlay::ToggleSource => {
                let source = self.source.get_mut();
                let open = !source.is_open();
                source.set_open(open);
                if open {
                    self.browser.get_mut().set_open(false);
                }
            }
            ToOverlay::ToggleCompare => {
                let said = self.sidebar.get_mut().compare();
                self.said(said);
            }
            ToOverlay::Capture(capture) => self.capture = Some(capture),
        }
        self.changed();
        true
    }

    fn outbox(&mut self) -> Vec<Message> {
        let now = WantsSources(self.browser.get_mut().is_open() || self.source.get_mut().is_open());
        if self.wants_sources != Some(now) {
            self.wants_sources = Some(now);
            self.outbox.push(Box::new(now));
        }
        std::mem::take(&mut self.outbox)
    }
}

/// The viewer's overlay as layers, and the inspector it shows: the chrome a
/// viewer draws around the scene.
///
/// Which layer is which is known here and nowhere else: the host draws,
/// places and routes to them as it would any layers.
pub struct Panels {
    inspector: Inspector,
    layers: Layers,
    /// The layer of the sidebar's view, through which the overlay is told
    /// things; any of its views would do.
    sidebar: usize,
    /// Whether the overlay last said a panel wants the scene's sources.
    wants_sources: bool,
    /// What the overlay was last told.
    told: Option<Inspector>,
    zoomed: Option<f32>,
}

/// What a key pressed means to the inspector, while no text field has the
/// keyboard.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Keyed {
    Command(Command),
    /// Open the browser, or fold it away.
    Browser,
    /// Open the document's file to edit, or close it.
    Source,
    /// Show the files beneath the viewed app's drafts, or the drafts again.
    Compare,
}

/// What `key` means to the inspector, if it means anything.
///
/// Letters are the same either case.
pub fn keyed(key: KeyPress) -> Option<Keyed> {
    let c = match key.key {
        KeyName::Char(c) => c.to_ascii_lowercase(),
        _ => return None,
    };
    // The panels' zoom is the canvas's keys held with Ctrl, as an editor's
    // or a browser's is.
    let panels = match c {
        '-' | '_' => Some(Command::PanelZoom(false)),
        '=' | '+' => Some(Command::PanelZoom(true)),
        '0' => Some(Command::PanelZoomOne),
        _ => None,
    };
    if key.mods.ctrl
        && let Some(command) = panels
    {
        return Some(Keyed::Command(command));
    }
    let command = match c {
        'b' => return Some(Keyed::Browser),
        'e' => return Some(Keyed::Source),
        'd' => return Some(Keyed::Compare),
        '-' | '_' => Command::Zoom(false),
        '=' | '+' => Command::Zoom(true),
        '0' => Command::ZoomFit,
        '1' => Command::ZoomOne,
        'n' => Command::Pixels,
        'p' => Command::PrintRig,
        't' => Command::NextScheme,
        // Hiding the sidebar gives the whole window to the scene, which is
        // what a screenshot of the design wants.
        's' => Command::Hide,
        'f' => Command::NextMode,
        _ => return None,
    };
    Some(Keyed::Command(command))
}

impl Panels {
    /// Start the overlay showing `inspector` on a thread of its own, drawing
    /// in `scheme` at `text_scale` and counting time from `start`, and return once its
    /// documents have opened, or say why one did not.
    ///
    /// It is granted the `viewed` app's scenes and clicks, and the right to
    /// edit its source.
    ///
    /// The panels and the scene start at the host's `text_scale`, which
    /// becomes the inspector's `host_text`.
    ///
    /// `wake` is called on its thread whenever there is something to take,
    /// and must ask the window system for a frame.
    pub fn spawn(
        mut inspector: Inspector,
        viewed: &mut Front,
        start: Instant,
        scheme: Scheme,
        text_scale: f32,
        wake: impl Fn() + Send + 'static,
    ) -> Result<Panels, String> {
        inspector.host_text = text_scale;
        let rewriter = viewed.rewriter();
        let fronts = Front::try_spawn_views(
            {
                let inspector = inspector.clone();
                move |link| Overlay::open(inspector, rewriter, link)
            },
            start,
            scheme,
            text_scale,
            wake,
            |notice: &Notice| eprint!("{notice}"),
        )?;
        let mut layers = Layers::new();
        let mut sidebar = None;
        for (view, mut front) in fronts.into_iter().enumerate() {
            if view == SIDEBAR {
                viewed.watch(front.link());
                // Granted once the overlay is running, since a capture is
                // granted for the link it sends the clicks by.
                let capture = viewed.capture(front.link());
                front.message(Box::new(ToOverlay::Capture(capture)));
            }
            let docked = view != MARK;
            let i = layers.push(Layer { front, input: docked, sized: docked });
            if view == SIDEBAR {
                sidebar = Some(i);
            }
        }
        Ok(Panels {
            told: Some(inspector.clone()),
            inspector,
            layers,
            sidebar: sidebar.expect("a sidebar view"),
            wants_sources: false,
            zoomed: None,
        })
    }

    /// The inspector, as the window's thread keeps it.
    pub fn inspector(&self) -> &Inspector {
        &self.inspector
    }

    fn overlay(&mut self) -> &mut Front {
        self.layers.front_mut(self.sidebar)
    }

    /// What the overlay has said since last time: the sidebar's commands,
    /// which are returned, and whether a panel wants the scene's sources;
    /// and what the panels on the left take given to the inspector, which
    /// sizes the window with it.
    fn heard(&mut self) -> Vec<Command> {
        let mut commands = Vec::new();
        for message in self.overlay().outbox() {
            match message.downcast::<Command>() {
                Ok(command) => commands.push(*command),
                Err(message) => {
                    self.wants_sources = message.downcast::<WantsSources>().expect("a command or what a panel wants").0;
                }
            }
        }
        self.inspector.left = self.layers.takes(layout::Edge::Left);
        commands
    }

    /// Apply one command to the inspector, printing what it asks to be.
    fn command(&mut self, command: Command, natural: Size, window: LogicalSize) {
        let canvas = self.layers.canvas(window);
        if let Some(line) = self.inspector.apply(command, natural, canvas) {
            print!("{line}");
        }
    }
}

impl Chrome for Panels {
    fn layers(&self) -> &Layers {
        &self.layers
    }

    fn layers_mut(&mut self) -> &mut Layers {
        &mut self.layers
    }

    fn window(&self, scene: LogicalSize) -> LogicalSize {
        self.inspector.window(scene)
    }

    fn min_window(&self) -> LogicalSize {
        self.inspector.min_window()
    }

    /// Where the inspector's zoom and pan put the scene in the canvas, lit
    /// by the rig it shows.
    fn place(&mut self, natural: Size, window: LogicalSize, unit: ScaleFactor, lighting: Lighting) -> Placed {
        let canvas = self.layers.canvas(window);
        let insp = &mut self.inspector;
        insp.unit = unit;
        insp.observe(lighting);
        // Every frame: a zoom-out or a resize moves the limit, so clamping
        // only on a drag would leave a scene flung off an edge it was legal
        // before.
        insp.clamp_pan(natural, canvas);
        Placed { fit: insp.fit(natural, canvas, unit), lighting: insp.lighting(), pixels: insp.pixels }
    }

    /// Tell the overlay what it shows of the window's thread, where it has
    /// changed: the inspector, and the zoom of the canvas, which draws the
    /// viewed scene with `fit` at `unit` device pixels to each logical one.
    fn placed(&mut self, unit: ScaleFactor, fit: Fit) {
        self.layers.follow(fit);
        let zoomed = unit.get() / fit.scale;
        if self.zoomed != Some(zoomed) {
            self.zoomed = Some(zoomed);
            self.overlay().message(Box::new(ToOverlay::Zoomed(zoomed)));
        }
        if self.told.as_ref() != Some(&self.inspector) {
            self.told = Some(self.inspector.clone());
            let inspector = Box::new(self.inspector.clone());
            self.overlay().message(Box::new(ToOverlay::Inspector(inspector)));
        }
    }

    fn pan(&mut self, from: LogicalPoint, to: LogicalPoint, natural: Size, window: LogicalSize) {
        let canvas = self.layers.canvas(window);
        self.inspector.pan_by(from, to, natural, canvas);
    }

    fn zoom(&mut self, up: bool) {
        self.inspector.zoom_step(up);
    }

    fn key(&mut self, key: KeyPress, natural: Size, window: LogicalSize) -> bool {
        match keyed(key) {
            Some(Keyed::Command(command)) => self.command(command, natural, window),
            Some(Keyed::Browser) => self.overlay().message(Box::new(ToOverlay::ToggleBrowser)),
            Some(Keyed::Source) => self.overlay().message(Box::new(ToOverlay::ToggleSource)),
            Some(Keyed::Compare) => self.overlay().message(Box::new(ToOverlay::ToggleCompare)),
            None => return false,
        }
        true
    }

    fn scheme(&self) -> Option<Scheme> {
        self.inspector.scheme
    }

    fn set_scheme(&mut self, scheme: Scheme) {
        self.overlay().scheme(scheme);
    }

    /// The scene's, as the top bar sets it.
    fn text_scale(&self) -> Option<f32> {
        Some(self.inspector.scene_text_scale())
    }

    /// The panels' and the scene's are shares of it, and the overlay is
    /// told with the rest of the inspector.
    fn set_host_text_scale(&mut self, scale: f32) {
        self.inspector.host_text = scale;
    }

    fn sources(&self) -> bool {
        matches!(self.inspector.mode, Mode::Element | Mode::Lighting) || self.wants_sources
    }

    fn take(&mut self, natural: Size, window: LogicalSize) -> bool {
        self.layers.take();
        let commands = self.heard();
        let asked = !commands.is_empty();
        for command in commands {
            self.command(command, natural, window);
        }
        asked
    }

    fn settle(&mut self) {
        self.layers.settle();
        let commands = self.heard();
        assert!(commands.is_empty(), "a gesture on the panels before they were drawn");
    }

    /// The sidebar's layer, and a fence it reaches once the overlay has
    /// answered everything it was sent: what the window did with its
    /// commands.
    fn answered(&mut self) -> (Target, Fence) {
        (Target::Layer(self.sidebar), self.overlay().fence())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fairlightui_core::interact::Modifiers;
    use fairlightui_host::document::DocumentApp;
    use fairlightui_lang::{Document, Hosted};
    use fairlightui_text::bundled;
    use std::path::PathBuf;

    fn compressor() -> PathBuf {
        PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../fairlightui-lang/examples/compressor.fui"))
    }

    /// The viewed app, which the overlay is granted the right to edit and
    /// whose clicks it may take, and a scene of it that says where
    /// everything in it was written, as the window watches one for the
    /// overlay.
    fn viewed() -> (Front, Arc<Scene>) {
        let path = compressor();
        let front = Front::spawn(move |_| DocumentApp::open(&path).unwrap_or_else(|e| panic!("{e}")), Instant::now(), Scheme::Dark, 1.0, || {}, |_| {});
        let mut hosted = Hosted::new(Document::open(compressor()).unwrap_or_else(|e| panic!("{e}")));
        hosted.set_sources(true);
        (front, Arc::new(hosted.frame(0.0, &mut bundled::shaper())))
    }

    /// The overlay as the window makes it, granted `viewed`'s clicks, told
    /// its window and shown `scene`, with the sidebar and the top bar open,
    /// and the element page when `element`.
    fn overlay(viewed: &mut Front, scene: &Arc<Scene>, element: bool) -> Overlay {
        let mode = if element { Mode::Element } else { Mode::Rig };
        let inspector = Inspector { mode, collapsed: false, bar_collapsed: false, ..Inspector::default() };
        let mut o = Overlay::open(inspector, viewed.rewriter(), Link::unheard()).unwrap_or_else(|e| panic!("{e}"));
        o.window(Some(Size::new(1200.0, 700.0)));
        o.message(Box::new(ToOverlay::Capture(viewed.capture(viewed.link()))));
        o.message(Box::new(Watched(scene.clone())));
        o
    }

    /// The middle of the scene's first element written `name`, in its units.
    fn centre(scene: &Scene, name: &str) -> fairlightui_core::geom::Point {
        let o = &scene.sources.as_deref().expect("sources").outline;
        o.written.iter().find(|w| &*w.name == name).and_then(|w| w.rect).expect("drawn").center()
    }

    /// Whether the overlay told the window a panel wants the scene's
    /// sources, if it told it anything since last asked, and the commands
    /// it asked for.
    fn heard(o: &mut Overlay) -> (Option<bool>, Vec<Command>) {
        let (mut wants, mut commands) = (None, Vec::new());
        for message in o.outbox() {
            match message.downcast::<Command>() {
                Ok(c) => commands.push(*c),
                Err(m) => wants = Some(m.downcast::<WantsSources>().expect("a command or what a panel wants").0),
            }
        }
        (wants, commands)
    }

    /// The control labelled `label` in view `view`, built as the host
    /// builds it before routing to it.
    fn control(o: &Overlay, view: usize, label: &str) -> Id {
        let scene = o.view_scene(view, 0.0, &mut bundled::shaper());
        let e = scene.display.semantics.iter().find(|e| e.semantics.label.as_deref() == Some(label));
        e.and_then(|e| e.id).unwrap_or_else(|| panic!("no control labelled {label}"))
    }

    #[test]
    fn a_click_on_the_scene_picks_in_the_browser_and_the_element_page_alike() {
        let (mut viewed, scene) = viewed();
        let mut o = overlay(&mut viewed, &scene, true);
        o.message(Box::new(ToOverlay::ToggleBrowser));
        o.message(Box::new(Clicked(centre(&scene, "lib_knob"))));
        let browsed = o.browser.get_mut().selected_ident();
        assert!(browsed.is_some(), "the browser selected nothing");
        assert_eq!(o.sidebar.get_mut().picker().picked(), browsed.as_ref(), "the element page picked what the browser selected");
        // And the mark outlines it, the browser being open.
        assert_eq!(o.mark.get_mut().rect, o.browser.get_mut().mark());
    }

    /// The panels with something picked on each page of the sidebar and in
    /// the browser, at a reader's larger text: nothing taller than its box,
    /// or wider without eliding.
    #[test]
    fn no_panel_spills_its_text_at_a_larger_text_scale() {
        use fairlightui_test::Audit;
        let mut spilt = Vec::new();
        for text in [1.0, 1.3, 2.0] {
            for mode in [Mode::Rig, Mode::Element, Mode::Lighting] {
                let (mut viewed, scene) = viewed();
                let mut o = overlay(&mut viewed, &scene, mode == Mode::Element);
                o.window(Some(Size::new(1600.0, 900.0)));
                let told = Inspector { mode, panel_text: text, ..o.inspector.clone() };
                o.message(Box::new(ToOverlay::Inspector(Box::new(told))));
                o.message(Box::new(ToOverlay::ToggleBrowser));
                o.message(Box::new(Clicked(centre(&scene, "lib_knob"))));
                let mut m = bundled::shaper();
                for (view, name) in [(BAR, "the top bar"), (SIDEBAR, "the sidebar"), (BROWSER, "the browser")] {
                    let drawn = o.view_scene(view, 0.0, &mut m);
                    for f in Audit::spills(&drawn.display, &mut m) {
                        spilt.push(format!("{name}, {mode:?}, at {text}: {f}"));
                    }
                }
            }
        }
        assert!(spilt.is_empty(), "{}", spilt.join("\n"));
    }

    #[test]
    fn a_line_chosen_in_the_tree_is_the_element_pages_pick() {
        let (mut viewed, scene) = viewed();
        let mut o = overlay(&mut viewed, &scene, true);
        o.message(Box::new(ToOverlay::ToggleBrowser));
        let line = control(&o, BROWSER, "lib_knob");
        o.view_apply(BROWSER, Action::Activate { id: line });
        let chosen = o.browser.get_mut().selected_ident().expect("the line selected");
        assert_eq!(&*chosen.1, "lib_knob");
        assert_eq!(o.sidebar.get_mut().picker().picked(), Some(&chosen));
    }

    #[test]
    fn whether_the_browser_is_open_reaches_the_window_once_each_change() {
        let (mut viewed, scene) = viewed();
        let mut o = overlay(&mut viewed, &scene, false);
        assert_eq!(heard(&mut o).0, Some(false), "told once at first");
        assert_eq!(heard(&mut o).0, None, "and not again until it changes");
        o.message(Box::new(ToOverlay::ToggleBrowser));
        assert_eq!(heard(&mut o).0, Some(true));
        // Folded by its own switch, as the user does.
        let hide = control(&o, BROWSER, "HIDE BROWSER");
        o.view_apply(BROWSER, Action::Activate { id: hide });
        assert_eq!(heard(&mut o).0, Some(false));
    }

    #[test]
    fn the_viewed_apps_clicks_are_taken_while_anything_is_picking() {
        let (mut viewed, scene) = viewed();
        let mut o = overlay(&mut viewed, &scene, false);
        assert!(!viewed.captured(), "nothing picks with the browser folded and the rig page shown");
        o.message(Box::new(ToOverlay::ToggleBrowser));
        assert!(viewed.captured(), "the open browser picks");
        o.message(Box::new(ToOverlay::ToggleBrowser));
        assert!(!viewed.captured());
        let element = Inspector { mode: Mode::Element, ..o.inspector.clone() };
        o.message(Box::new(ToOverlay::Inspector(Box::new(element))));
        assert!(viewed.captured(), "the element page picks");
    }

    #[test]
    fn a_panel_switch_asks_the_window_for_its_command() {
        let (mut viewed, scene) = viewed();
        let mut o = overlay(&mut viewed, &scene, false);
        heard(&mut o);
        let fit = control(&o, BAR, "FIT");
        o.view_apply(BAR, Action::Activate { id: fit });
        assert_eq!(heard(&mut o), (None, vec![Command::ZoomFit]));
        let none = control(&o, SIDEBAR, "NONE");
        o.view_apply(SIDEBAR, Action::Activate { id: none });
        assert_eq!(heard(&mut o), (None, vec![Command::AllLayers(false)]));
        let hide = control(&o, BAR, "HIDE TOOLBAR");
        o.view_apply(BAR, Action::Activate { id: hide });
        assert_eq!(heard(&mut o), (None, vec![Command::CollapseBar]));
    }

    #[test]
    fn the_top_bar_spans_what_the_sidebars_leave_and_makes_room_for_their_switches() {
        let (mut viewed, scene) = viewed();
        let mut o = overlay(&mut viewed, &scene, false);
        // Wide enough for the bar between both sidebars open.
        o.window(Some(Size::new(1600.0, 700.0)));
        let ui = o.inspector.ui;
        let bar = |o: &Overlay| {
            let scene = o.view_scene(BAR, 0.0, &mut bundled::shaper());
            let dock = o.sidebar.borrow().bar_last().expect("built").1;
            (scene.display.viewport.w * dock.scale, dock)
        };
        let (w, dock) = bar(&o);
        assert_eq!(dock.edge, layout::Edge::Top);
        assert_eq!(dock.takes, dock.across, "open, it takes the top of the canvas");
        assert!((w - (1600.0 - o.inspector.sidebar_w())).abs() < 0.01, "{w}");
        // The browser opened narrows it from the left.
        o.message(Box::new(ToOverlay::ToggleBrowser));
        let browser = o.browser.borrow().panel_w(ui, o.inspector.panel_zoom, o.inspector.text_scale());
        assert!(browser > 0.0);
        let (w, _) = bar(&o);
        assert!((w - (1600.0 - browser - o.inspector.sidebar_w())).abs() < 0.01, "{w}");
        // Folded, it is the one switch in the middle, over the canvas.
        let folded = Inspector { bar_collapsed: true, ..o.inspector.clone() };
        o.message(Box::new(ToOverlay::Inspector(Box::new(folded))));
        let scene = o.view_scene(BAR, 0.0, &mut bundled::shaper());
        let dock = o.sidebar.borrow().bar_last().expect("built").1;
        assert_eq!(dock.takes, 0.0);
        let e = scene.display.semantics.iter().find(|e| e.semantics.label.as_deref() == Some("SHOW TOOLBAR")).expect("its switch");
        let middle = scene.display.viewport.w / 2.0;
        assert!((e.rect.center().x - middle).abs() < 0.5, "{} is not the middle, {middle}", e.rect.center().x);
    }

    #[test]
    fn the_panel_zoom_draws_every_panel_smaller_in_the_room_it_takes() {
        let (mut viewed, scene) = viewed();
        let mut o = overlay(&mut viewed, &scene, false);
        o.window(Some(Size::new(1600.0, 700.0)));
        let docks = |o: &mut Overlay| {
            let views = [BAR, SIDEBAR, BROWSER, SOURCE];
            for v in views {
                o.view_scene(v, 0.0, &mut bundled::shaper());
            }
            views.map(|v| match o.view_anchor(v) {
                Anchor::Dock(d) => d,
                Anchor::Canvas => panic!("docked"),
            })
        };
        let zoom = |o: &mut Overlay, panel_zoom| {
            let zoomed = Inspector { panel_zoom, ..o.inspector.clone() };
            o.message(Box::new(ToOverlay::Inspector(Box::new(zoomed))));
        };
        // The browser open, and then the editor in its place.
        o.message(Box::new(ToOverlay::ToggleBrowser));
        let browser = docks(&mut o);
        zoom(&mut o, 0.8);
        let browser_small = docks(&mut o);
        o.message(Box::new(ToOverlay::ToggleSource));
        let source_small = docks(&mut o);
        zoom(&mut o, 1.0);
        let source = docks(&mut o);
        assert!(source[3].takes > 0.0 && source_small[3].takes > 0.0, "the editor was open");

        for (one, small) in [(browser, browser_small), (source, source_small)] {
            for (a, b) in one.iter().zip(&small) {
                assert!((b.scale - a.scale * 0.8).abs() < 1e-4, "{a:?} against {b:?}");
            }
            // The sidebar keeps its room; the bar is as tall as what is in
            // it.
            assert_eq!(small[1].takes, one[1].takes);
            assert!((small[0].takes - one[0].takes * 0.8).abs() < 1e-3);
        }
        assert!(browser[2].takes > 0.0);
        assert_eq!(browser_small[2].takes, browser[2].takes, "the browser keeps its room");
        assert_eq!(source_small[3].takes, source[3].takes, "the editor keeps its room");
    }

    #[test]
    fn at_a_larger_text_scale_the_panels_take_what_the_inspector_sizes_the_window_by() {
        // The window's thread sizes the canvas and the window from the
        // documents' designs at the text scale; the panels are laid out
        // from the documents themselves. The two must agree, or the bar
        // covers the top of the scene.
        let (mut viewed, scene) = viewed();
        let mut o = overlay(&mut viewed, &scene, false);
        o.window(Some(Size::new(1600.0, 900.0)));
        let mut widths = Vec::new();
        for text in [1.0, 1.3, 2.0] {
            let told = Inspector { panel_text: text, ..o.inspector.clone() };
            o.message(Box::new(ToOverlay::Inspector(Box::new(told))));
            let mut m = bundled::shaper();
            o.view_scene(BAR, 0.0, &mut m);
            o.view_scene(SIDEBAR, 0.0, &mut m);
            let dock = |v| match o.view_anchor(v) {
                Anchor::Dock(d) => d,
                Anchor::Canvas => panic!("docked"),
            };
            assert!((dock(BAR).takes - o.inspector.top()).abs() < 0.01, "at {text}: {:?} against {}", dock(BAR), o.inspector.top());
            assert_eq!(dock(SIDEBAR).takes, o.inspector.sidebar_w(), "at {text}");
            widths.push(o.inspector.sidebar_w());
        }
        assert!(widths[0] < widths[1] && widths[1] < widths[2], "the narrowest sidebar widens with its words: {widths:?}");
    }

    #[test]
    fn the_source_takes_the_browsers_place_and_shows_the_viewed_file() {
        let (mut viewed, scene) = viewed();
        let mut o = overlay(&mut viewed, &scene, false);
        o.message(Box::new(ToOverlay::ToggleBrowser));
        assert_eq!(heard(&mut o).0, Some(true));
        o.message(Box::new(ToOverlay::ToggleSource));
        assert!(!o.browser.get_mut().is_open() && o.source.get_mut().is_open());
        // Still one of the two open, which wants the scene's sources.
        assert_eq!(heard(&mut o).0, None);
        let drawn = o.view_scene(SOURCE, 0.0, &mut bundled::shaper());
        assert!(!drawn.display.cmds.is_empty());
        assert_eq!(o.source.get_mut().text(), Some(std::fs::read_to_string(compressor()).unwrap()));
        let Anchor::Dock(dock) = o.view_anchor(SOURCE) else { panic!("docked") };
        assert_eq!((dock.edge, dock.takes > 0.0), (layout::Edge::Left, true));

        // The browser opened again closes it.
        o.message(Box::new(ToOverlay::ToggleBrowser));
        assert!(o.browser.get_mut().is_open() && !o.source.get_mut().is_open());
        o.message(Box::new(ToOverlay::ToggleBrowser));
        assert_eq!(heard(&mut o).0, Some(false));
    }

    /// Every revision the overlay sends is counted, whichever part made it,
    /// and a scene from before the last arrived is not taken as the drafts.
    #[test]
    fn what_any_part_sends_is_counted_and_an_older_scene_is_behind_it() {
        let (mut viewed, scene) = viewed();
        let mut o = overlay(&mut viewed, &scene, false);
        o.message(Box::new(ToOverlay::ToggleSource));
        o.view_scene(SOURCE, 0.0, &mut bundled::shaper());
        let text = o.source.get_mut().text().expect("the file");
        let id = o.source.get_mut().view().expect("a view").text_id();
        o.view_apply(SOURCE, Action::Type { id, text: "x".into() });
        let typed = o.sent;
        assert!(typed > 0);
        // A comparison is not counted by the app, nor here.
        o.message(Box::new(ToOverlay::ToggleCompare));
        assert_eq!(o.sent, typed);
        // The scene from before the typing, seen again: the panel keeps
        // what was typed.
        o.message(Box::new(Watched(scene.clone())));
        assert_eq!(o.source.get_mut().text(), Some(format!("x{text}")));
    }

    /// The host's text scale is where the panels and the scene start, and
    /// each is a share of it from then on.
    #[test]
    fn the_panels_and_the_scene_take_their_text_scales_from_the_hosts() {
        let (mut viewed, _) = viewed();
        let inspector = Inspector { collapsed: false, ..Inspector::default() };
        let mut panels = Panels::spawn(inspector, &mut viewed, Instant::now(), Scheme::Dark, 1.25, || {}).unwrap_or_else(|e| panic!("{e}"));
        let window = LogicalSize::new(1200.0, 700.0);
        let natural = Size::new(600.0, 400.0);
        assert_eq!((panels.inspector().text_scale(), panels.text_scale()), (1.25, Some(1.25)));
        panels.command(Command::SceneText(true), natural, window);
        assert_eq!(panels.text_scale(), Some(1.25 * 1.15));
        assert_eq!(panels.inspector().text_scale(), 1.25, "the panels' is their own");
        panels.command(Command::PanelText(false), natural, window);
        assert_eq!(panels.inspector().text_scale(), 1.25 * 0.85);
        panels.command(Command::SceneTextOne, natural, window);
        assert_eq!(panels.text_scale(), Some(1.25));
        // The reader chose another size: both shares are of it.
        panels.set_host_text_scale(1.5);
        assert_eq!(panels.text_scale(), Some(1.5));
        assert_eq!(panels.inspector().text_scale(), 1.5 * 0.85);
    }

    /// Through the host, as the window drives it: the source opened by its
    /// key, and a click in its text, which gives it the keys.
    #[test]
    fn a_click_in_the_source_through_the_host_gives_it_the_keys() {
        use fairlightui_core::interact::Event;
        use fairlightui_core::window::DevicePoint;
        let (mut viewed, _) = viewed();
        let inspector = Inspector { collapsed: false, ..Inspector::default() };
        let mut panels = Panels::spawn(inspector, &mut viewed, Instant::now(), Scheme::Dark, 1.0, || {}).unwrap_or_else(|e| panic!("{e}"));
        let window = LogicalSize::new(1200.0, 700.0);
        panels.layers_mut().lay_out(window, ScaleFactor::ONE);
        panels.settle();
        assert!(panels.key(KeyPress::new(KeyName::Char('e')), Size::new(600.0, 400.0), window));
        panels.settle();
        // As the window does: the viewed app asked to say where everything
        // is written, its scene watched by the overlay.
        assert!(panels.sources());
        viewed.sources(true);
        viewed.settle();
        panels.settle();
        panels.layers_mut().lay_out(window, ScaleFactor::ONE);
        panels.settle();

        let source = panels.layers_mut().front_mut(SOURCE);
        let text = source.scene().expect("drawn").display.semantics.iter().find(|e| e.semantics.actions.contains(fairlightui_core::semantics::Actions::KEYS)).expect("the text").rect;
        let at = DevicePoint::new(text.x + 40.0, text.y + 30.0);
        source.input(Event::down(at, 0.0));
        source.input(Event::up(at, 0.05));
        assert!(source.typing());
        panels.settle();
        assert!(panels.layers().typing() == Some(SOURCE));
    }

    fn press(key: KeyName) -> Option<Keyed> {
        keyed(KeyPress { key, mods: Modifiers::default() })
    }

    #[test]
    fn the_inspectors_keys_are_its_commands_and_the_browser() {
        assert_eq!(press(KeyName::Char('S')), Some(Keyed::Command(Command::Hide)));
        assert_eq!(press(KeyName::Char('+')), Some(Keyed::Command(Command::Zoom(true))));
        let ctrl = |c| keyed(KeyPress { key: KeyName::Char(c), mods: Modifiers { ctrl: true, ..Modifiers::default() } });
        assert_eq!(ctrl('='), Some(Keyed::Command(Command::PanelZoom(true))));
        assert_eq!(ctrl('-'), Some(Keyed::Command(Command::PanelZoom(false))));
        assert_eq!(ctrl('0'), Some(Keyed::Command(Command::PanelZoomOne)));
        assert_eq!(press(KeyName::Char('b')), Some(Keyed::Browser));
        assert_eq!(press(KeyName::Char('D')), Some(Keyed::Compare));
        assert_eq!(press(KeyName::Char('e')), Some(Keyed::Source));
        // The host's own keys are not the inspector's.
        assert_eq!(press(KeyName::Escape), None);
        assert_eq!(press(KeyName::Char('h')), None);
    }
}
