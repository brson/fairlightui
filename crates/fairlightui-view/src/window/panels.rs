//! The sidebar and the browser, built on a thread of their own.
//!
//! The panels are the viewer's own app beside the one it shows: two
//! documents, evaluated and laid out whenever something they show changes,
//! the browser's outline of the viewed scene, and the picker that turns the
//! finish page's sliders into edits. All of that is on the **panels'
//! thread**, which owns them.
//!
//! The window's thread keeps what has to answer at once: the [`Inspector`],
//! which places the scene every frame and which the pan, the zoom and the
//! keys change directly; a [`Pane`] for each panel, whose router hit-tests
//! the scene the panels' thread last published; and those scenes.
//!
//! Between them go messages one way -- what the panels are drawn from, the
//! gestures their routers produced, the app's newest scene, a pick -- and
//! the other way the panels' scenes and what their gestures asked of the
//! window: commands for the inspector and edits for the app. Each scene
//! comes with how it docks, and the window places it from that, at the
//! window's size that frame (see [`crate::layout`]). No frame waits for the
//! panels but the first: what changes in them shows a frame late, as an
//! app's content does.
//!
//! The documents are made on the panels' thread, since a document is not
//! `Send`.

use std::rc::Rc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::Duration;

use web_time::Instant;

use fairlightui_core::fit::Fit;
use fairlightui_core::geom::{Point, Size};
use fairlightui_core::hit::hit_test;
use fairlightui_core::node::Id;
use fairlightui_core::scene::Scene;
use fairlightui_core::semantics::Cursor;
use fairlightui_core::source::SourceEdit;
use fairlightui_core::ui::Action;
use fairlightui_core::window::{DevicePoint, LogicalRect, LogicalSize, ScaleFactor};
use fairlightui_host::Pane;
use fairlightui_lang::Scheme;

use crate::browser::Browser;
use crate::inspector::{Command, Inspector, Mode};
use crate::picker::Picker;
use crate::sidebar::{Intent, Sidebar};

use super::present::Layer;
use crate::layout::{Anchor, Dock};
use super::route::{PANELS, Target};

/// How often the panels' documents are looked at for a save.
const POLL: Duration = Duration::from_millis(250);

/// What the window owns that the panels are drawn from.
#[derive(Clone, PartialEq)]
struct Drawn {
    inspector: Inspector,
    window: LogicalSize,
    unit: ScaleFactor,
    /// What each panel's router has hovered and held, so a held switch
    /// sinks.
    sidebar: (Option<Id>, Vec<Id>),
    browser: (Option<Id>, Vec<Id>),
}

/// What the window's thread tells the panels' thread.
enum Msg {
    Drawn(Box<Drawn>),
    Scheme(Scheme),
    /// The app's newest scene, for the outline and the pick.
    Scene(Arc<Scene>),
    /// How many of the app's scene's units make a logical pixel where the
    /// canvas draws it, which is all the mark needs to know of the zoom.
    Zoomed(f32),
    /// A click on the scene at a point in its units, for the finish page if
    /// `finish` and the browser if it is picking.
    Pick { at: Point, finish: bool },
    Sidebar(Vec<Action>),
    Browser(Vec<Action>),
    ToggleBrowser,
}

/// What the browser's state means to the window.
#[derive(Clone, Copy, Default, PartialEq)]
struct Browsing {
    open: bool,
    picking: bool,
}

/// What the panels' thread publishes.
#[derive(Default)]
struct Out {
    /// How many messages had been heard when it was built.
    heard: u64,
    sidebar: Option<(Arc<Scene>, Dock)>,
    browser: Option<(Arc<Scene>, Dock)>,
    /// The browser's selection, outlined in the app's scene's units.
    mark: Option<Arc<Scene>>,
    /// Which of the sidebar and the browser were reloaded since the window
    /// last took them, so their animators snap.
    snap: [bool; 2],
    browsing: Browsing,
    commands: Vec<Command>,
    edits: Vec<SourceEdit>,
}

#[derive(Default)]
struct Slot {
    out: Out,
    /// Whether the documents opened, once they have been tried.
    opened: Option<Result<(), String>>,
    /// The panels' thread has stopped, which with the window still holding
    /// it is a panic.
    gone: bool,
}

#[derive(Default)]
struct Shared {
    slot: Mutex<Slot>,
    ready: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Slot> {
        self.slot.lock().expect("the panels' slot")
    }
}

/// Says the panels' thread has stopped when it does, however it does, so a
/// window waiting on it is not left waiting.
struct Leaving {
    shared: Arc<Shared>,
    wake: Rc<dyn Fn()>,
}

impl Drop for Leaving {
    fn drop(&mut self) {
        self.shared.slot.lock().unwrap_or_else(|e| e.into_inner()).gone = true;
        self.shared.ready.notify_all();
        (self.wake)();
    }
}

/// What gestures on the panels asked of the window since it last looked.
#[derive(Default)]
pub struct Asked {
    pub commands: Vec<Command>,
    pub edits: Vec<SourceEdit>,
}

impl Asked {
    pub fn is_empty(&self) -> bool {
        self.commands.is_empty() && self.edits.is_empty()
    }
}

/// The window's half of the panels.
pub struct Panels {
    pub inspector: Inspector,
    /// The router, animator and glyphs for the sidebar's scene.
    ///
    /// A pane of its own rather than a second display list through the
    /// app's, because a router's hover and grab belong to one scene and the
    /// scenes are genuinely separate.
    pub sidebar_pane: Pane,
    pub browser_pane: Pane,
    /// The mark's, which nothing routes to.
    mark_pane: Pane,
    sidebar: Option<(Arc<Scene>, Dock)>,
    browser: Option<(Arc<Scene>, Dock)>,
    mark: Option<Arc<Scene>>,
    browsing: Browsing,
    /// The window the panels were last placed in, in logical pixels, and
    /// device pixels to each.
    window: (LogicalSize, ScaleFactor),
    told: Option<Drawn>,
    zoomed: Option<f32>,
    scheme: Option<Scheme>,
    /// How many messages have been sent.
    sent: u64,
    to: Option<Sender<Msg>>,
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl Panels {
    /// Start the panels' thread and open their documents there, without
    /// waiting for them; see [`open`](Self::open).
    ///
    /// `wake` is called on the panels' thread whenever there is something
    /// to take, and must ask the window system for a frame.
    pub fn spawn(inspector: Inspector, wake: impl Fn() + Send + 'static) -> Panels {
        let shared = Arc::new(Shared::default());
        let (to, from) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("fairlightui panels".into())
            .spawn({
                let shared = shared.clone();
                move || {
                    let leaving = Leaving { shared: shared.clone(), wake: Rc::new(wake) };
                    let opened = Sidebar::open().and_then(|s| Ok((s, Browser::open()?)));
                    let back = match opened {
                        Ok((sidebar, browser)) => {
                            shared.lock().opened = Some(Ok(()));
                            Back::new(sidebar, browser, shared.clone(), leaving.wake.clone())
                        }
                        Err(e) => {
                            shared.lock().opened = Some(Err(e));
                            return;
                        }
                    };
                    shared.ready.notify_all();
                    back.serve(from);
                }
            })
            .expect("spawn the panels' thread");
        Panels {
            inspector,
            sidebar_pane: Pane::new(),
            browser_pane: Pane::new(),
            mark_pane: Pane::new(),
            sidebar: None,
            browser: None,
            mark: None,
            browsing: Browsing::default(),
            window: (LogicalSize::new(0.0, 0.0), ScaleFactor::ONE),
            told: None,
            zoomed: None,
            scheme: None,
            sent: 0,
            to: Some(to),
            shared,
            thread: Some(thread),
        }
    }

    /// Wait for the documents to open, and say why they did not.
    pub fn open(&mut self) -> Result<(), String> {
        let slot = self.shared.lock();
        let slot = self.shared.ready.wait_while(slot, |s| s.opened.is_none() && !s.gone).expect("the panels' slot");
        slot.opened.clone().expect("the panels' thread stopped before opening its documents")
    }

    /// Take the panels' newest scenes, and what was asked of the window
    /// since last time.
    pub fn take(&mut self) -> Asked {
        let mut slot = self.shared.lock();
        assert!(!slot.gone, "the panels' thread stopped");
        let out = &mut slot.out;
        self.sidebar = out.sidebar.clone();
        self.browser = out.browser.clone();
        self.mark = out.mark.clone();
        self.browsing = out.browsing;
        let snap = std::mem::take(&mut out.snap);
        let asked = Asked { commands: std::mem::take(&mut out.commands), edits: std::mem::take(&mut out.edits) };
        drop(slot);
        for (pane, snap) in [(&mut self.sidebar_pane, snap[0]), (&mut self.browser_pane, snap[1]), (&mut self.mark_pane, snap[1])] {
            if snap {
                pane.animator.snap_next();
            }
        }
        self.place();
        asked
    }

    /// Place the panels in a `window` this big, at `unit` device pixels per
    /// logical one, as the scenes they last published dock, and give the
    /// browser's width to the inspector, which sizes the window with it.
    pub fn lay_out(&mut self, window: LogicalSize, unit: ScaleFactor) {
        self.window = (window, unit);
        self.place();
    }

    fn place(&mut self) {
        let (window, unit) = self.window;
        for (pane, built) in [(&mut self.sidebar_pane, &self.sidebar), (&mut self.browser_pane, &self.browser)] {
            if let Some((_, dock)) = built {
                pane.ui.set_fit(dock.fit(window, unit));
            }
        }
        self.inspector.left = self.browser.as_ref().map_or(0.0, |(_, dock)| dock.takes);
    }

    /// What of a `window` this big the panels leave to the canvas, as they
    /// are drawn: by the scenes they last published, not by what the
    /// inspector has been told since.
    pub fn canvas(&self, window: LogicalSize) -> LogicalRect {
        crate::layout::canvas(window, [&self.sidebar, &self.browser].into_iter().flatten().map(|(_, dock)| *dock))
    }

    /// Wait until everything sent is in the scenes published, and take
    /// them.
    ///
    /// For the first frame, which shows the window and so cannot be held
    /// for a wake that would only come once it is shown.
    pub fn wait(&mut self) -> Asked {
        {
            let slot = self.shared.lock();
            let sent = self.sent;
            drop(self.shared.ready.wait_while(slot, |s| s.out.heard < sent && !s.gone).expect("the panels' slot"));
        }
        self.take()
    }

    fn send(&mut self, msg: Msg) {
        self.sent += 1;
        let to = self.to.as_ref().expect("sent to until dropped");
        // Gone is a panic on that thread, which the next take reports.
        let _ = to.send(msg);
    }

    /// Tell the panels the window they are in, if anything they are drawn
    /// from has changed: the window in logical pixels, `unit` device pixels
    /// to each, the canvas drawing the app's scene at `canvas`, and the
    /// inspector and the routers as they are now.
    pub fn tell(&mut self, window: LogicalSize, unit: ScaleFactor, canvas: Fit) {
        let zoomed = unit.get() / canvas.scale;
        if self.zoomed != Some(zoomed) {
            self.zoomed = Some(zoomed);
            self.send(Msg::Zoomed(zoomed));
        }
        let drawn = Drawn {
            inspector: self.inspector.clone(),
            window,
            unit,
            sidebar: self.sidebar_pane.pointer(),
            browser: self.browser_pane.pointer(),
        };
        if self.told.as_ref() != Some(&drawn) {
            self.told = Some(drawn.clone());
            self.send(Msg::Drawn(Box::new(drawn)));
        }
    }

    /// Draw the panels in `scheme`, as the scene is.
    pub fn scheme(&mut self, scheme: Scheme) {
        if self.scheme != Some(scheme) {
            self.scheme = Some(scheme);
            self.send(Msg::Scheme(scheme));
        }
    }

    /// Hand the panels the app's newest scene.
    pub fn observe(&mut self, scene: Arc<Scene>) {
        self.send(Msg::Scene(scene));
    }

    /// Pick what was drawn at `at`, in the scene's units, for whichever of
    /// the finish page and the browser is picking.
    pub fn pick(&mut self, at: Point) {
        let finish = self.inspector.is_picking();
        self.send(Msg::Pick { at, finish });
    }

    /// Gestures the sidebar's router or the browser's produced.
    pub fn acted(&mut self, panel: Target, actions: Vec<Action>) {
        if actions.is_empty() {
            return;
        }
        match panel {
            Target::Sidebar => self.send(Msg::Sidebar(actions)),
            Target::Browser => self.send(Msg::Browser(actions)),
            Target::Scene => panic!("the scene is not a panel"),
        }
    }

    pub fn toggle_browser(&mut self) {
        self.send(Msg::ToggleBrowser);
    }

    /// Apply one command to the inspector, printing what it asks to be.
    pub fn command(&mut self, command: Command, natural: Size, canvas: LogicalRect) {
        if let Some(line) = self.inspector.apply(command, natural, canvas) {
            print!("{line}");
        }
    }

    /// A panel's router, and the scene it last took and where that is.
    pub fn part(&self, panel: Target) -> (&Pane, Option<(&Scene, Fit)>) {
        let (window, unit) = self.window;
        match panel {
            Target::Sidebar => (&self.sidebar_pane, placed(&self.sidebar, window, unit)),
            Target::Browser => (&self.browser_pane, placed(&self.browser, window, unit)),
            Target::Scene => panic!("the scene is not a panel"),
        }
    }

    pub fn part_mut(&mut self, panel: Target) -> (&mut Pane, Option<(&Scene, Fit)>) {
        let (window, unit) = self.window;
        match panel {
            Target::Sidebar => (&mut self.sidebar_pane, placed(&self.sidebar, window, unit)),
            Target::Browser => (&mut self.browser_pane, placed(&self.browser, window, unit)),
            Target::Scene => panic!("the scene is not a panel"),
        }
    }

    /// The panel with a control under `pos`, in the window's pixels.
    pub fn hit(&self, pos: DevicePoint) -> Option<Target> {
        PANELS.into_iter().find(|&p| {
            self.part(p).1.is_some_and(|(scene, fit)| hit_test(&scene.display, fit.unpoint(pos)).is_some())
        })
    }

    /// The panel holding a control the pointer grabbed.
    pub fn grab(&self) -> Option<Target> {
        PANELS.into_iter().find(|&p| self.part(p).0.ui.active().is_some())
    }

    /// What the routers have hovered and held, to tell when it moves.
    pub fn pointers(&self) -> [(Option<Id>, Vec<Id>); 2] {
        PANELS.map(|p| self.part(p).0.pointer())
    }

    /// The cursor of the control under the pointer in `panel`.
    pub fn cursor(&self, panel: Target) -> Cursor {
        let (pane, last) = self.part(panel);
        last.map_or(Cursor::Arrow, |(scene, _)| pane.ui.cursor(&scene.display))
    }

    /// Whether a click on the scene picks what is under it, for the finish
    /// page or the browser, rather than reaching the scene's controls.
    pub fn picking(&self) -> bool {
        self.inspector.is_picking() || self.browsing.picking
    }

    /// Whether the app has to say where its elements and finishes were
    /// written, which costs every element built every frame.
    pub fn wants_sources(&self) -> bool {
        self.inspector.mode == Mode::Finish || self.browsing.open
    }

    pub fn moving(&self) -> bool {
        self.sidebar_pane.moving() || self.browser_pane.moving() || self.mark_pane.moving()
    }

    /// Each of the panels' scenes as it is drawn at `t`, to draw over the
    /// app's, which the canvas draws at `canvas`.
    ///
    /// The mark first, so the panels cover it where they overlap the canvas.
    pub fn layers(&mut self, t: f64, canvas: Fit) -> Vec<Layer<'_>> {
        let Panels { sidebar, sidebar_pane, browser, browser_pane, mark, mark_pane, window: (window, unit), .. } = self;
        let (window, unit) = (*window, *unit);
        let mark = mark.as_ref().map(|s| (s, Anchor::Canvas));
        let sidebar = sidebar.as_ref().map(|(s, d)| (s, Anchor::Dock(*d)));
        let browser = browser.as_ref().map(|(s, d)| (s, Anchor::Dock(*d)));
        [(mark, mark_pane), (sidebar, sidebar_pane), (browser, browser_pane)]
            .into_iter()
            .filter_map(|(last, pane)| {
                let (scene, anchor) = last?;
                Some(Layer {
                    list: pane.animator.present(&scene.display, t),
                    materials: &scene.materials,
                    lighting: scene.lighting,
                    fit: anchor.fit(window, unit, canvas),
                    glyphs: &mut pane.glyphs,
                })
            })
            .collect()
    }
}

impl Drop for Panels {
    /// Stop the panels' thread and wait for it, so its documents are dropped
    /// before whatever outlives the window.
    fn drop(&mut self) {
        self.to = None;
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
            && !std::thread::panicking()
        {
            panic!("the panels' thread panicked");
        }
    }
}

/// The panels' thread's half: the documents, the picker, and what they
/// measure their text with.
struct Back {
    sidebar: Sidebar,
    browser: Browser,
    picker: Picker,
    metrics: fairlightui_text::Shaper,
    /// What the window last said the panels are drawn from; nothing is built
    /// before it has.
    drawn: Option<Drawn>,
    /// The app's newest scene.
    scene: Option<Arc<Scene>>,
    /// What the window last said of the zoom; see [`Msg::Zoomed`].
    zoomed: Option<f32>,
    heard: u64,
    snap: [bool; 2],
    asked: Asked,
    /// What was built last.
    built: Built,
    shared: Arc<Shared>,
    wake: Rc<dyn Fn()>,
}

impl Back {
    fn new(sidebar: Sidebar, browser: Browser, shared: Arc<Shared>, wake: Rc<dyn Fn()>) -> Back {
        Back {
            sidebar,
            browser,
            picker: Picker::default(),
            metrics: fairlightui_text::bundled::shaper(),
            drawn: None,
            scene: None,
            zoomed: None,
            heard: 0,
            snap: [false; 2],
            asked: Asked::default(),
            built: Built::default(),
            shared,
            wake,
        }
    }

    /// Build whenever the window says something, and look for a save every
    /// [`POLL`], until the window's half is dropped.
    fn serve(mut self, from: Receiver<Msg>) {
        let mut polled = Instant::now();
        loop {
            match from.recv_timeout(POLL) {
                Ok(msg) => {
                    self.hear(msg);
                    while let Ok(msg) = from.try_recv() {
                        self.hear(msg);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            if polled.elapsed() >= POLL {
                polled = Instant::now();
                self.refresh();
            }
            self.publish();
        }
    }

    fn hear(&mut self, msg: Msg) {
        self.heard += 1;
        match msg {
            Msg::Drawn(drawn) => {
                let (hover, pressed) = drawn.sidebar.clone();
                self.sidebar.pointer(hover, pressed);
                let (hover, pressed) = drawn.browser.clone();
                self.browser.pointer(hover, pressed);
                self.drawn = Some(*drawn);
            }
            Msg::Scheme(scheme) => {
                if let Err(e) = self.sidebar.scheme(scheme) {
                    eprintln!("sidebar: will not draw {scheme}\n{e}");
                }
                if let Err(e) = self.browser.scheme(scheme) {
                    eprintln!("browser: will not draw {scheme}\n{e}");
                }
            }
            Msg::Scene(scene) => {
                self.picker.observe(&scene);
                self.browser.observe(&scene);
                self.scene = Some(scene);
            }
            Msg::Zoomed(px) => self.zoomed = Some(px),
            Msg::Pick { at, finish } => {
                let scene = self.scene.as_ref().expect("a pick on a scene the window drew");
                if finish {
                    self.picker.pick(scene, at);
                }
                if self.browser.is_picking() {
                    self.browser.pick(scene, at);
                }
            }
            Msg::Sidebar(actions) => {
                for intent in actions.into_iter().filter_map(|a| self.sidebar.intent(a)) {
                    match intent {
                        Intent::Inspector(command) => self.asked.commands.push(command),
                        Intent::Finish { slider, normalized } => {
                            if let Some(edit) = self.picker.set(slider, normalized) {
                                self.asked.edits.push(edit);
                            }
                        }
                    }
                }
            }
            Msg::Browser(actions) => {
                for action in actions {
                    self.browser.apply(action);
                }
            }
            Msg::ToggleBrowser => self.browser.collapsed = !self.browser.collapsed,
        }
    }

    /// Reload either document if it has been saved since.
    fn refresh(&mut self) {
        if let Some(line) = self.sidebar.refresh() {
            eprint!("{line}");
            self.snap[0] = true;
        }
        if let Some(line) = self.browser.refresh() {
            eprint!("{line}");
            self.snap[1] = true;
        }
    }

    /// Build the scenes, if anything they show has changed, and say whether
    /// they did.
    fn build(&mut self) -> bool {
        let Some(d) = self.drawn.as_ref() else { return false };
        let finish = self.picker.view();
        self.sidebar.scene(&d.inspector, &finish, d.window, d.unit, &mut self.metrics);
        self.browser.scene(d.window, d.unit, d.inspector.ui, &mut self.metrics);
        let zoomed = self.zoomed.expect("told with the first of what the panels are drawn from");
        let built = Built {
            sidebar: self.sidebar.last().map(|(s, f)| (s.clone(), f)),
            browser: self.browser.last().map(|(s, f)| (s.clone(), f)),
            mark: self.browser.mark_scene(zoomed, &mut self.metrics).cloned(),
            browsing: Browsing {
                open: self.browser.is_open(),
                picking: self.browser.is_picking(),
            },
        };
        let fresh = !built.same(&self.built);
        self.built = built;
        fresh
    }

    /// Publish the scenes and what was asked of the window, and wake the
    /// window if any of it is new.
    fn publish(&mut self) {
        let fresh = self.build() || !self.asked.is_empty() || self.snap.iter().any(|s| *s);
        let mut slot = self.shared.lock();
        let out = &mut slot.out;
        out.heard = self.heard;
        out.sidebar = self.built.sidebar.clone();
        out.browser = self.built.browser.clone();
        out.mark = self.built.mark.clone();
        out.browsing = self.built.browsing;
        for (o, s) in out.snap.iter_mut().zip(std::mem::take(&mut self.snap)) {
            *o |= s;
        }
        let asked = std::mem::take(&mut self.asked);
        out.commands.extend(asked.commands);
        out.edits.extend(asked.edits);
        drop(slot);
        self.shared.ready.notify_all();
        if fresh {
            (self.wake)();
        }
    }
}

/// A panel's scene and where it is drawn in a `window` this big, at `unit`
/// device pixels per logical one.
fn placed(built: &Option<(Arc<Scene>, Dock)>, window: LogicalSize, unit: ScaleFactor) -> Option<(&Scene, Fit)> {
    built.as_ref().map(|(s, d)| (&**s, d.fit(window, unit)))
}

/// The panels' scenes as last built.
#[derive(Default)]
struct Built {
    sidebar: Option<(Arc<Scene>, Dock)>,
    browser: Option<(Arc<Scene>, Dock)>,
    mark: Option<Arc<Scene>>,
    browsing: Browsing,
}

impl Built {
    /// Whether these are the scenes `other` holds, rather than equal ones.
    fn same(&self, other: &Built) -> bool {
        let same = |a: &Option<(Arc<Scene>, Dock)>, b: &Option<(Arc<Scene>, Dock)>| match (a, b) {
            (Some((a, fa)), Some((b, fb))) => Arc::ptr_eq(a, b) && fa == fb,
            (None, None) => true,
            _ => false,
        };
        let mark = match (&self.mark, &other.mark) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (a, b) => a.is_none() && b.is_none(),
        };
        same(&self.sidebar, &other.sidebar)
            && same(&self.browser, &other.browser)
            && mark
            && self.browsing == other.browsing
    }
}
