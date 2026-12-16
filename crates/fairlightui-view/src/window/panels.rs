//! The viewer's overlay: the sidebar, the browser and the browser's mark,
//! drawn by one app beside the one the viewer shows, on a [`Front`] of its
//! own like any app.
//!
//! [`Overlay`] is one state -- the sidebar's document and the finish page's
//! [`Picker`], the [`Browser`], and the [`Mark`] -- drawn as three
//! [views](App::views), since its parts go to three places: the sidebar
//! docked against the window's right edge, the browser against its left,
//! and the mark over the canvas in the viewed scene's units, so it pans and
//! zooms with the scene in the frame the scene does. What one part shows of
//! another is a field, not a message, and the views built together are
//! published together.
//!
//! It uses nothing an app could not: it is told what it shows by
//! [`App::message`], asks the window for things by [`App::outbox`], and
//! reloads its documents when saved by [`App::next_frame`] and
//! [`App::wake`], as a document app does. What it has of the viewed app it
//! has by the capabilities the window grants it when it makes it: it
//! [watches](Front::watch) the viewed app's scenes, holds a [`Rewriter`] for
//! its source, which the finish page's sliders edit and its undo, redo,
//! revert and commit revise, and a [`Capture`] of
//! its clicks, which it takes while the finish page or the browser is
//! picking. An edit and a click each ask for the frame to be held until
//! they are answered.
//!
//! There is one selection: the browser's. A click on the scene selects
//! what is under it in the browser and picks it for the finish page, and a
//! line chosen in the tree is the finish page's pick too. The mark outlines
//! it while either is open.
//!
//! The window's thread keeps the [`Inspector`], which places the scene every
//! frame and which the pan, the zoom and the keys change directly, and tells
//! the overlay of it and of the zoom. No frame waits for the overlay but the
//! first, which settles on scenes built from everything it was told before
//! it, and those the overlay or the window asked to be answered.

use std::cell::{Cell, RefCell};
use std::sync::Arc;

use web_time::Instant;

use fairlightui_core::fit::Fit;
use fairlightui_core::geom::Size;
use fairlightui_core::node::Id;
use fairlightui_core::scene::Scene;
use fairlightui_core::source::{Revision, SourceEdit};
use fairlightui_core::text::TextMeasure;
use fairlightui_core::ui::Action;
use fairlightui_core::window::{LogicalRect, LogicalSize, ScaleFactor};
use fairlightui_host::layers::{Layer, Layers, Target};
use fairlightui_host::layout::{self, Anchor};
use fairlightui_host::{App, Capture, Clicked, Fence, Front, Message, NextFrame, Notice, RELOAD_POLL, Rewriter, Watched};
use fairlightui_lang::Scheme;

use crate::browser::Browser;
use crate::inspector::{Command, Inspector, Mode};
use crate::mark::Mark;
use crate::lighting_page::LightingPage;
use crate::picker::Picker;
use crate::sidebar::{Intent, Pages, Sidebar};

/// The overlay's views, in the order they are drawn: the mark under the
/// panels, so they cover it where they overlap the canvas.
const MARK: usize = 0;
const SIDEBAR: usize = 1;
const BROWSER: usize = 2;

/// What the window tells the overlay.
enum ToOverlay {
    /// The inspector the sidebar is a view of, whenever it changes.
    Inspector(Box<Inspector>),
    /// How many of the viewed scene's units make a logical pixel where the
    /// canvas draws it, whenever it changes.
    Zoomed(f32),
    ToggleBrowser,
    /// The right to take the clicks on the viewed scene, which the finish
    /// page and the browser pick with.
    Capture(Capture),
}

/// What the overlay tells the window: whether the browser is open, whenever
/// that changes.
#[derive(Clone, Copy, PartialEq)]
struct Browsed(bool);

/// What reloading a panel's document has come to: how many times it has,
/// which the host snaps the animator for, and what to say about it.
#[derive(Default)]
struct Reloads {
    generation: Cell<u64>,
    said: RefCell<Vec<Notice>>,
}

impl Reloads {
    fn reloaded(&self, said: Option<String>) {
        if let Some(said) = said {
            self.generation.set(self.generation.get() + 1);
            self.said.borrow_mut().push(Notice::Note(said));
        }
    }

    /// What a document hosted with its controllers said, and whether it
    /// was reloaded.
    fn heard(&self, reloaded: bool, said: Vec<Notice>) {
        if reloaded {
            self.generation.set(self.generation.get() + 1);
        }
        self.said.borrow_mut().extend(said);
    }

    fn refused(&self, name: &str, scheme: Scheme, e: String) {
        self.said.borrow_mut().push(Notice::Fault(format!("{name}: will not draw {scheme}\n{e}\n")));
    }

    fn take(&self) -> Vec<Notice> {
        std::mem::take(&mut *self.said.borrow_mut())
    }
}

/// The window's size as an app is told it, in logical pixels.
fn told(window: Option<Size>) -> LogicalSize {
    let w = window.expect("a panel is told a window");
    LogicalSize::new(w.w, w.h)
}

/// The sidebar with the finish page's picker and the lighting page, the
/// browser, and the mark.
struct Overlay {
    sidebar: RefCell<Sidebar>,
    picker: Picker,
    lighting: LightingPage,
    browser: RefCell<Browser>,
    mark: RefCell<Mark>,
    inspector: Inspector,
    window: LogicalSize,
    /// The viewed app's newest scene.
    scene: Option<Arc<Scene>>,
    /// The right to edit the viewed app's source.
    rewriter: Rewriter,
    /// The right to take the clicks on the viewed scene, once granted.
    capture: Option<Capture>,
    outbox: Vec<Message>,
    /// Whether the window was last told the browser is open.
    browsed: Option<Browsed>,
    reloads: Reloads,
}

impl Overlay {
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

    /// What the pages that rewrite the document show.
    fn pages(&self) -> Pages {
        Pages { finish: self.picker.view(), lighting: self.lighting.view() }
    }

    /// Send an edit the finish page made, which the lighting page is told
    /// of, as a revision it did not make.
    fn finish_edit(&mut self, edit: SourceEdit) {
        let revision = Revision::Edit(edit);
        self.lighting.revised(&revision);
        self.rewriter.revise(revision);
    }

    /// Send an edit the lighting page made, which the finish page is told
    /// of.
    fn lighting_edit(&mut self, edit: SourceEdit) {
        let revision = Revision::Edit(edit);
        self.picker.revised(&revision);
        self.rewriter.revise(revision);
    }

    /// Close the gesture a switch is: one step to undo.
    fn close(&mut self) {
        self.picker.revised(&Revision::Close);
        self.lighting.revised(&Revision::Close);
        self.rewriter.revise(Revision::Close);
    }

    /// A click on the viewed scene, at `at` in its units, which selects
    /// what is under it in both the browser and the finish page, whichever
    /// is picking.
    fn clicked(&mut self, at: fairlightui_core::geom::Point) {
        let scene = self.scene.as_ref().expect("a click on a scene it watched");
        self.picker.pick(scene, at);
        self.browser.get_mut().pick(scene, at);
    }
}

impl App for Overlay {
    fn scene(&self, _t: f64, _metrics: &mut dyn TextMeasure) -> Scene {
        unreachable!("the overlay is drawn by view")
    }

    fn views(&self) -> usize {
        3
    }

    /// Each part's scene, which each keeps until what it shows changes.
    fn view_scene(&self, view: usize, _t: f64, metrics: &mut dyn TextMeasure) -> Arc<Scene> {
        match view {
            MARK => {
                let mut mark = self.mark.borrow_mut();
                self.reloads.reloaded(mark.refresh());
                mark.scene(metrics)
            }
            SIDEBAR => {
                let mut sidebar = self.sidebar.borrow_mut();
                self.reloads.reloaded(sidebar.refresh());
                sidebar.scene(&self.inspector, &self.pages(), self.window, ScaleFactor::ONE, metrics);
                sidebar.last().expect("just built").0.clone()
            }
            BROWSER => {
                let mut browser = self.browser.borrow_mut();
                let generation = browser.generation();
                browser.refresh();
                browser.scene(self.window, ScaleFactor::ONE, self.inspector.ui, metrics);
                self.reloads.heard(browser.generation() != generation, browser.take_notices());
                browser.last().expect("just built").0.clone()
            }
            _ => unreachable!("three views"),
        }
    }

    fn view_apply(&mut self, view: usize, action: Action) {
        match view {
            SIDEBAR => match self.sidebar.get_mut().intent(action) {
                Some(Intent::Inspector(command)) => self.outbox.push(Box::new(command)),
                Some(Intent::Finish { slider, normalized }) => {
                    if let Some(edit) = self.picker.set(slider, normalized) {
                        self.finish_edit(edit);
                    }
                }
                Some(Intent::Literal(leaf)) => self.picker.choose_literal(leaf),
                Some(Intent::Prop(i)) => self.picker.choose_prop(i),
                // A switch is a gesture of its own, one step to undo.
                Some(Intent::Material(i)) => {
                    if let Some(edit) = self.picker.name_material(i) {
                        self.finish_edit(edit);
                        self.close();
                    }
                }
                Some(Intent::Flag(on)) => {
                    if let Some(edit) = self.picker.flag(on) {
                        self.finish_edit(edit);
                        self.close();
                    }
                }
                Some(Intent::Field(i)) => self.lighting.choose_field(i),
                Some(Intent::RigLiteral(leaf)) => self.lighting.choose_literal(leaf),
                Some(Intent::Rig { slider, normalized }) => {
                    if let Some(edit) = self.lighting.set(slider, normalized) {
                        self.lighting_edit(edit);
                    }
                }
                Some(Intent::RigFlag(on)) => {
                    if let Some(edit) = self.lighting.flag(on) {
                        self.lighting_edit(edit);
                        self.close();
                    }
                }
                Some(Intent::Override) => {
                    if let Some(edit) = self.lighting.override_here() {
                        self.lighting_edit(edit);
                        self.close();
                    }
                }
                Some(Intent::Revise(revision)) => {
                    self.picker.revised(&revision);
                    self.lighting.revised(&revision);
                    self.rewriter.revise(revision);
                }
                None => {}
            },
            BROWSER => {
                let browser = self.browser.get_mut();
                let was = browser.selected_ident();
                browser.apply(action);
                // A line chosen in the tree is the finish page's pick too.
                let now = browser.selected_ident();
                if now != was
                    && let Some(scene) = &self.scene
                {
                    self.picker.choose(scene, now);
                }
            }
            _ => unreachable!("the mark takes no input"),
        }
        self.changed();
    }

    fn view_pointer(&mut self, view: usize, hover: Option<Id>, pressed: &[Id]) {
        match view {
            MARK => {}
            SIDEBAR => self.sidebar.get_mut().pointer(hover, pressed.to_vec()),
            BROWSER => self.browser.get_mut().pointer(hover, pressed.to_vec()),
            _ => unreachable!("three views"),
        }
    }

    fn view_anchor(&self, view: usize) -> Anchor {
        match view {
            MARK => Anchor::Canvas,
            SIDEBAR => Anchor::Dock(self.sidebar.borrow().last().expect("asked after it built").1),
            BROWSER => Anchor::Dock(self.browser.borrow().last().expect("asked after it built").1),
            _ => unreachable!("three views"),
        }
    }

    fn scheme(&mut self, scheme: Scheme) {
        if let Err(e) = self.sidebar.get_mut().scheme(scheme) {
            self.reloads.refused("sidebar", scheme, e);
        }
        // Said with what it says when it is next drawn.
        self.browser.get_mut().scheme(scheme);
        if let Err(e) = self.mark.get_mut().scheme(scheme) {
            self.reloads.refused("mark", scheme, e);
        }
    }

    fn window(&mut self, window: Option<Size>) {
        self.window = told(window);
    }

    fn title(&self) -> &str {
        "overlay"
    }

    fn next_frame(&self, _t: f64) -> NextFrame {
        NextFrame::After(RELOAD_POLL)
    }

    fn wake(&self) -> bool {
        self.sidebar.borrow().saved() || self.browser.borrow().saved() || self.mark.borrow().saved()
    }

    fn generation(&self) -> u64 {
        self.reloads.generation.get()
    }

    fn notices(&self) -> Vec<Notice> {
        self.reloads.take()
    }

    /// Every message but the inspector may change what a part shows, and
    /// each view's scene is kept if it does not. The inspector changes with
    /// every frame of a pan, which only the sidebar might show, so it asks
    /// for the views only when the sidebar would change.
    fn message(&mut self, message: Message) -> bool {
        let message = match message.downcast::<Watched>() {
            Ok(watched) => {
                self.picker.observe(&watched.0);
                self.lighting.observe(&watched.0);
                self.browser.get_mut().observe(&watched.0);
                self.scene = Some(watched.0);
                self.changed();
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
                let pages = self.pages();
                let shown = self.sidebar.get_mut().stale(&inspector, &pages, self.window, ScaleFactor::ONE)
                    || inspector.ui != self.inspector.ui
                    || inspector.is_picking() != self.inspector.is_picking();
                self.inspector = *inspector;
                self.changed();
                return shown;
            }
            ToOverlay::Zoomed(px) => self.mark.get_mut().px = px,
            ToOverlay::ToggleBrowser => {
                let browser = self.browser.get_mut();
                browser.set_open(!browser.is_open());
            }
            ToOverlay::Capture(capture) => self.capture = Some(capture),
        }
        self.changed();
        true
    }

    fn outbox(&mut self) -> Vec<Message> {
        let now = Browsed(self.browser.get_mut().is_open());
        if self.browsed != Some(now) {
            self.browsed = Some(now);
            self.outbox.push(Box::new(now));
        }
        std::mem::take(&mut self.outbox)
    }
}

/// The viewer's overlay as layers, and the inspector it is a view of.
///
/// Which layer is which is known here and nowhere else: the window draws,
/// places and routes to them as it would any layers.
pub struct Panels {
    pub inspector: Inspector,
    pub layers: Layers,
    /// The layer of the sidebar's view, through which the overlay is told
    /// things; any of its views would do.
    sidebar: usize,
    browsed: bool,
    /// What the overlay was last told.
    told: Option<Inspector>,
    zoomed: Option<f32>,
}

impl Panels {
    /// Start the overlay on a thread of its own, drawing in `scheme` and
    /// counting time from `start`, and return once its documents have
    /// opened, or say why one did not.
    ///
    /// It is granted the `viewed` app's scenes and clicks, and the right to
    /// edit its source.
    ///
    /// `wake` is called on its thread whenever there is something to take,
    /// and must ask the window system for a frame.
    pub fn spawn(
        inspector: Inspector,
        viewed: &mut Front,
        start: Instant,
        scheme: Scheme,
        wake: impl Fn() + Send + 'static,
    ) -> Result<Panels, String> {
        let rewriter = viewed.rewriter();
        let fronts = Front::try_spawn_views(
            {
                let inspector = inspector.clone();
                move || {
                    Ok(Overlay {
                        sidebar: RefCell::new(Sidebar::open()?),
                        picker: Picker::default(),
                        lighting: LightingPage::default(),
                        browser: RefCell::new(Browser::open()?),
                        mark: RefCell::new(Mark::open()?),
                        inspector,
                        window: LogicalSize::new(0.0, 0.0),
                        scene: None,
                        rewriter,
                        capture: None,
                        outbox: Vec::new(),
                        browsed: None,
                        reloads: Reloads::default(),
                    })
                }
            },
            start,
            scheme,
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
            browsed: false,
            zoomed: None,
        })
    }

    fn overlay(&mut self) -> &mut Front {
        self.layers.front_mut(self.sidebar)
    }

    /// Take the overlay's newest scenes, and the commands the sidebar asked
    /// of the window since last time.
    pub fn take(&mut self) -> Vec<Command> {
        self.layers.take();
        self.heard()
    }

    /// Wait for the overlay's scenes built from everything it has been told,
    /// and take them.
    ///
    /// For the first frame, which shows the window and so cannot be held
    /// for a wake that would only come once it is shown.
    pub fn settle(&mut self) -> Vec<Command> {
        self.layers.settle();
        self.heard()
    }

    /// What the overlay has said since last time: the sidebar's commands,
    /// which are returned, and whether the browser is open; and the
    /// browser's width given to the inspector, which sizes the window with
    /// it.
    fn heard(&mut self) -> Vec<Command> {
        let mut commands = Vec::new();
        for message in self.overlay().outbox() {
            match message.downcast::<Command>() {
                Ok(command) => commands.push(*command),
                Err(message) => {
                    self.browsed = message.downcast::<Browsed>().expect("a command or what the browser shows").0;
                }
            }
        }
        self.inspector.left = self.layers.takes(layout::Edge::Left);
        commands
    }

    /// A fence the frame should be held for until the overlay has answered
    /// everything it was sent: what the window did with its commands.
    pub fn answered(&mut self) -> (Target, Fence) {
        (Target::Layer(self.sidebar), self.overlay().fence())
    }

    /// Tell the overlay what it shows of the window's thread, where it has
    /// changed: the inspector, and the zoom of the canvas, which draws the
    /// viewed scene at `canvas` with `unit` device pixels to each logical
    /// one.
    pub fn tell(&mut self, unit: ScaleFactor, canvas: Fit) {
        self.layers.follow(canvas);
        let zoomed = unit.get() / canvas.scale;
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

    /// Draw the overlay in `scheme`, as the scene is.
    pub fn scheme(&mut self, scheme: Scheme) {
        self.overlay().scheme(scheme);
    }

    pub fn toggle_browser(&mut self) {
        self.overlay().message(Box::new(ToOverlay::ToggleBrowser));
    }

    /// Apply one command to the inspector, printing what it asks to be.
    pub fn command(&mut self, command: Command, natural: Size, canvas: LogicalRect) {
        if let Some(line) = self.inspector.apply(command, natural, canvas) {
            print!("{line}");
        }
    }

    /// Whether the app has to say where its elements, its finishes and its
    /// rig were written, which costs every element built every frame.
    pub fn wants_sources(&self) -> bool {
        matches!(self.inspector.mode, Mode::Finish | Mode::Lighting) || self.browsed
    }
}
