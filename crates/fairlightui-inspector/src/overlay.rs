//! The viewer's overlay: the sidebar, the browser and the browser's mark,
//! drawn by one app beside the one the viewer shows, on a [`Front`] of its
//! own like any app.
//!
//! `Overlay` is one state -- the [`Sidebar`] with its pages, the
//! [`Browser`], and the [`Mark`] -- drawn as three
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
//! [`Panels`] is the overlay as the host holds it: the host's
//! [`Chrome`], which the host's thread keeps with the [`Inspector`]. The
//! inspector places the scene every frame, the pan, the zoom and the keys
//! change it directly, and the overlay is told of it and of the zoom. No frame waits for the overlay but the
//! first, which settles on scenes built from everything it was told before
//! it, and those the overlay or the window asked to be answered.

use std::cell::{Cell, RefCell};
use std::sync::Arc;

use web_time::Instant;

use fairlightui_core::fit::Fit;
use fairlightui_core::geom::Size;
use fairlightui_core::interact::{KeyName, KeyPress};
use fairlightui_core::lighting::Lighting;
use fairlightui_core::node::Id;
use fairlightui_core::scene::Scene;
use fairlightui_core::text::TextMeasure;
use fairlightui_core::ui::Action;
use fairlightui_core::window::{LogicalPoint, LogicalSize, ScaleFactor};
use fairlightui_host::chrome::{Chrome, Placed};
use fairlightui_host::layers::{Layer, Layers, Target};
use fairlightui_host::layout::{self, Anchor};
use fairlightui_host::{App, Capture, Clicked, Fence, Front, Message, NextFrame, Notice, RELOAD_POLL, Rewriter, Watched};
use fairlightui_lang::Scheme;

use crate::browser::Browser;
use crate::inspector::{Command, Inspector, Mode};
use crate::mark::Mark;
use crate::sidebar::{Said, Sidebar};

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

/// What the panels' documents have come to: how many times one has been
/// reloaded, which the host snaps the animator for, and what they have to
/// say.
#[derive(Default)]
struct Reloads {
    generation: Cell<u64>,
    said: RefCell<Vec<Notice>>,
}

impl Reloads {
    /// What a panel's document said, and whether it was reloaded.
    fn heard(&self, reloaded: bool, said: Vec<Notice>) {
        if reloaded {
            self.generation.set(self.generation.get() + 1);
        }
        self.said.borrow_mut().extend(said);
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

    /// What the sidebar asked of the window and of the viewed source.
    fn said(&mut self, said: Vec<Said>) {
        for said in said {
            match said {
                Said::Command(command) => self.outbox.push(Box::new(command)),
                Said::Revise(revision) => self.rewriter.revise(revision),
            }
        }
    }

    /// A click on the viewed scene, at `at` in its units, which selects
    /// what is under it in both the browser and the finish page, whichever
    /// is picking.
    fn clicked(&mut self, at: fairlightui_core::geom::Point) {
        let scene = self.scene.as_ref().expect("a click on a scene it watched");
        self.sidebar.get_mut().pick(scene, at);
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
                let generation = mark.generation();
                mark.refresh();
                let scene = mark.scene(metrics);
                self.reloads.heard(mark.generation() != generation, mark.take_notices());
                scene
            }
            SIDEBAR => {
                let mut sidebar = self.sidebar.borrow_mut();
                let generation = sidebar.generation();
                sidebar.refresh();
                sidebar.scene(self.window, ScaleFactor::ONE, metrics);
                self.reloads.heard(sidebar.generation() != generation, sidebar.take_notices());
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
            SIDEBAR => {
                let said = self.sidebar.get_mut().apply(action);
                self.said(said);
            }
            BROWSER => {
                let browser = self.browser.get_mut();
                let was = browser.selected_ident();
                browser.apply(action);
                // A line chosen in the tree is the finish page's pick too.
                let now = browser.selected_ident();
                if now != was
                    && let Some(scene) = &self.scene
                {
                    self.sidebar.get_mut().choose(scene, now);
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
        // A document that will not draw in it says so when it is next
        // drawn.
        self.sidebar.get_mut().scheme(scheme);
        self.browser.get_mut().scheme(scheme);
        self.mark.get_mut().scheme(scheme);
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

    /// Every message but the inspector may change what a part shows, and each
    /// view's scene is kept if it does not.
    ///
    /// The inspector changes with every frame of a pan, which only the sidebar
    /// might show, so it asks for the views only when the sidebar would
    /// change.
    fn message(&mut self, message: Message) -> bool {
        let message = match message.downcast::<Watched>() {
            Ok(watched) => {
                self.sidebar.get_mut().observe(&watched.0);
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
                let sidebar = self.sidebar.get_mut();
                sidebar.inspect(&inspector);
                let shown = sidebar.stale(self.window, ScaleFactor::ONE)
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
    browsed: bool,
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
}

/// What `key` means to the inspector, if it means anything.
///
/// Letters are the same either case.
pub fn keyed(key: KeyPress) -> Option<Keyed> {
    let c = match key.key {
        KeyName::Tab => return Some(Keyed::Command(Command::NextTab)),
        KeyName::Char(c) => c.to_ascii_lowercase(),
        _ => return None,
    };
    let command = match c {
        'b' => return Some(Keyed::Browser),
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
    /// in `scheme` and counting time from `start`, and return once its
    /// documents have opened, or say why one did not.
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
                        sidebar: RefCell::new({
                            let mut sidebar = Sidebar::open()?;
                            sidebar.inspect(&inspector);
                            sidebar
                        }),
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

    /// The inspector, as the window's thread keeps it.
    pub fn inspector(&self) -> &Inspector {
        &self.inspector
    }

    fn overlay(&mut self) -> &mut Front {
        self.layers.front_mut(self.sidebar)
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

    fn sources(&self) -> bool {
        matches!(self.inspector.mode, Mode::Finish | Mode::Lighting) || self.browsed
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

    fn press(key: KeyName) -> Option<Keyed> {
        keyed(KeyPress { key, mods: Modifiers::default() })
    }

    #[test]
    fn the_inspectors_keys_are_its_commands_and_the_browser() {
        assert_eq!(press(KeyName::Tab), Some(Keyed::Command(Command::NextTab)));
        assert_eq!(press(KeyName::Char('S')), Some(Keyed::Command(Command::Hide)));
        assert_eq!(press(KeyName::Char('+')), Some(Keyed::Command(Command::Zoom(true))));
        assert_eq!(press(KeyName::Char('b')), Some(Keyed::Browser));
        // The host's own keys are not the inspector's.
        assert_eq!(press(KeyName::Escape), None);
        assert_eq!(press(KeyName::Char('h')), None);
    }
}
