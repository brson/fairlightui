//! The sidebar, the browser and the browser's mark: three apps beside the
//! one the viewer shows, each on a [`Front`] of its own like any app.
//!
//! Each is a thin [`App`] over its document: [`SidebarApp`] with the finish
//! page's [`Picker`], [`BrowserApp`], and [`MarkApp`]. They use nothing an
//! app could not: they are told what they show by [`App::message`], ask the
//! window for things by [`App::outbox`], say where they go by
//! [`App::anchor`] -- the sidebar and the browser docked against an edge,
//! the mark over the canvas in the viewed scene's units -- and reload their
//! documents when saved by [`App::next_frame`] and [`App::wake`], as a
//! document app does.
//!
//! What one has for another goes between them directly, by the capabilities
//! the window grants each when it makes them: the sidebar and the browser
//! [watch](Front::watch) the viewed app's scenes, the sidebar holds a
//! [`Rewriter`] for the viewed app's source, which the finish page's sliders
//! edit, and the browser a [`Link`] to the mark, which it tells the
//! selection. Neither an edit nor the selection passes through the window's
//! thread, and each asks for the frame to be held until it is answered.
//!
//! The finish page and the browser pick by taking the viewed scene's clicks,
//! by a [`Capture`] the window grants each, which each turns on while it is
//! picking.
//!
//! The window's thread keeps the [`Inspector`], which places the scene every
//! frame and which the pan, the zoom and the keys change directly, and tells
//! the sidebar of it, the browser of the UI scale and the mark of the zoom. No frame waits
//! for the panels but the first, which settles on scenes built from
//! everything they were told before it, and those a panel or the window
//! asked to be answered.

use std::cell::{Cell, RefCell};
use std::sync::Arc;

use web_time::Instant;

use fairlightui_core::fit::Fit;
use fairlightui_core::geom::{Rect, Size};
use fairlightui_core::node::Id;
use fairlightui_core::scene::Scene;
use fairlightui_core::text::TextMeasure;
use fairlightui_core::ui::Action;
use fairlightui_core::window::{LogicalRect, LogicalSize, ScaleFactor};
use fairlightui_host::layout::{self, Anchor};
use fairlightui_host::{App, Capture, Fence, Clicked, Front, Link, Message, NextFrame, Notice, RELOAD_POLL, Rewriter, Watched};
use fairlightui_lang::Scheme;

use crate::browser::Browser;
use crate::inspector::{Command, Inspector, Mode};
use crate::mark::Mark;
use crate::picker::Picker;
use crate::sidebar::{Intent, Sidebar};

use fairlightui_host::layers::{Layer, Layers, Target};

/// What the window tells the sidebar.
enum ToSidebar {
    /// The inspector the sidebar is a view of, whenever it changes.
    Inspector(Box<Inspector>),
    /// The right to take the clicks on the viewed scene, which the finish
    /// page picks with while it is open.
    Capture(Capture),
}

/// What the window tells the browser.
enum ToBrowser {
    /// The UI scale, whenever it changes.
    Ui(f32),
    /// The right to take the clicks on the viewed scene, which the browser
    /// picks with while it is open and picking.
    Capture(Capture),
    Toggle,
}

/// What the browser tells the window, whenever any of it changes.
#[derive(Clone, Copy, Default, PartialEq)]
struct Browsed {
    open: bool,
}

/// What the window tells the mark.
enum ToMark {
    Rect(Option<Rect>),
    /// How many of the viewed scene's units make a logical pixel where the
    /// canvas draws it.
    Zoomed(f32),
}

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

/// The sidebar and the finish page's picker.
struct SidebarApp {
    sidebar: RefCell<Sidebar>,
    picker: Picker,
    inspector: Inspector,
    window: LogicalSize,
    /// The viewed app's newest scene.
    scene: Option<Arc<Scene>>,
    /// The right to edit the viewed app's source.
    rewriter: Rewriter,
    /// The right to take the clicks on the viewed scene, once granted.
    capture: Option<Capture>,
    outbox: Vec<Message>,
    reloads: Reloads,
}

impl SidebarApp {
    fn stale(&self) -> bool {
        self.sidebar.borrow().stale(&self.inspector, &self.picker.view(), self.window, ScaleFactor::ONE)
    }

    /// Take the viewed scene's clicks while the finish page is open.
    fn capture(&self) {
        if let Some(capture) = &self.capture {
            capture.take(self.inspector.is_picking());
        }
    }
}

impl App for SidebarApp {
    fn scene(&self, _t: f64, metrics: &mut dyn TextMeasure) -> Scene {
        let mut sidebar = self.sidebar.borrow_mut();
        self.reloads.reloaded(sidebar.refresh());
        sidebar.scene(&self.inspector, &self.picker.view(), self.window, ScaleFactor::ONE, metrics).0.clone()
    }

    fn apply(&mut self, action: Action) {
        let Some(intent) = self.sidebar.get_mut().intent(action) else { return };
        match intent {
            Intent::Inspector(command) => self.outbox.push(Box::new(command)),
            Intent::Finish { slider, normalized } => {
                if let Some(edit) = self.picker.set(slider, normalized) {
                    self.rewriter.rewrite(edit);
                }
            }
        }
    }

    fn pointer(&mut self, hover: Option<Id>, pressed: &[Id]) {
        self.sidebar.get_mut().pointer(hover, pressed.to_vec());
    }

    fn scheme(&mut self, scheme: Scheme) {
        if let Err(e) = self.sidebar.get_mut().scheme(scheme) {
            self.reloads.refused("sidebar", scheme, e);
        }
    }

    fn window(&mut self, window: Option<Size>) {
        self.window = told(window);
    }

    fn title(&self) -> &str {
        "sidebar"
    }

    fn next_frame(&self, _t: f64) -> NextFrame {
        NextFrame::After(RELOAD_POLL)
    }

    fn wake(&self) -> bool {
        self.sidebar.borrow().saved()
    }

    fn generation(&self) -> u64 {
        self.reloads.generation.get()
    }

    fn notices(&self) -> Vec<Notice> {
        self.reloads.take()
    }

    fn message(&mut self, message: Message) -> bool {
        let message = match message.downcast::<Watched>() {
            Ok(watched) => {
                self.picker.observe(&watched.0);
                self.scene = Some(watched.0);
                return self.stale();
            }
            Err(message) => message,
        };
        let message = match message.downcast::<Clicked>() {
            Ok(clicked) => {
                let scene = self.scene.as_ref().expect("a click on a scene it watched");
                self.picker.pick(scene, clicked.0);
                return self.stale();
            }
            Err(message) => message,
        };
        match *message.downcast::<ToSidebar>().expect("a message for the sidebar") {
            ToSidebar::Inspector(inspector) => self.inspector = *inspector,
            ToSidebar::Capture(capture) => self.capture = Some(capture),
        }
        self.capture();
        self.stale()
    }

    fn outbox(&mut self) -> Vec<Message> {
        std::mem::take(&mut self.outbox)
    }

    fn anchor(&self) -> Anchor {
        Anchor::Dock(self.sidebar.borrow().last().expect("asked after it built").1)
    }
}

/// The browser: the viewed scene's elements as a tree.
struct BrowserApp {
    browser: RefCell<Browser>,
    ui: f32,
    window: LogicalSize,
    /// The viewed app's newest scene.
    scene: Option<Arc<Scene>>,
    /// What the window was last told of it.
    told: Option<Browsed>,
    /// The right to tell the mark the selection, and what it was last told.
    mark: Link,
    marked: Option<Option<Rect>>,
    /// The right to take the clicks on the viewed scene, once granted.
    capture: Option<Capture>,
    reloads: Reloads,
}

impl BrowserApp {
    /// Pass on what changed of the browser to those who see it: tell the
    /// mark the selection if it has changed, asking for the frame to be held
    /// until the mark shows it, and take the viewed scene's clicks while
    /// picking.
    fn changed(&mut self) {
        let browser = self.browser.get_mut();
        if let Some(capture) = &self.capture {
            capture.take(browser.is_picking());
        }
        let rect = browser.mark().filter(|_| browser.is_open());
        if self.marked != Some(rect) {
            self.marked = Some(rect);
            self.mark.ask(Box::new(ToMark::Rect(rect)));
        }
    }
}

impl App for BrowserApp {
    fn scene(&self, _t: f64, metrics: &mut dyn TextMeasure) -> Scene {
        let mut browser = self.browser.borrow_mut();
        self.reloads.reloaded(browser.refresh());
        browser.scene(self.window, ScaleFactor::ONE, self.ui, metrics).0.clone()
    }

    fn apply(&mut self, action: Action) {
        self.browser.get_mut().apply(action);
        self.changed();
    }

    fn pointer(&mut self, hover: Option<Id>, pressed: &[Id]) {
        self.browser.get_mut().pointer(hover, pressed.to_vec());
    }

    fn scheme(&mut self, scheme: Scheme) {
        if let Err(e) = self.browser.get_mut().scheme(scheme) {
            self.reloads.refused("browser", scheme, e);
        }
    }

    fn window(&mut self, window: Option<Size>) {
        self.window = told(window);
    }

    fn title(&self) -> &str {
        "browser"
    }

    fn next_frame(&self, _t: f64) -> NextFrame {
        NextFrame::After(RELOAD_POLL)
    }

    fn wake(&self) -> bool {
        self.browser.borrow().saved()
    }

    fn generation(&self) -> u64 {
        self.reloads.generation.get()
    }

    fn notices(&self) -> Vec<Notice> {
        self.reloads.take()
    }

    fn message(&mut self, message: Message) -> bool {
        let browser = self.browser.get_mut();
        let message = match message.downcast::<Watched>() {
            Ok(watched) => {
                browser.observe(&watched.0);
                self.scene = Some(watched.0);
                None
            }
            Err(message) => Some(message),
        };
        let message = message.and_then(|message| match message.downcast::<Clicked>() {
            Ok(clicked) => {
                let scene = self.scene.as_ref().expect("a click on a scene it watched");
                browser.pick(scene, clicked.0);
                None
            }
            Err(message) => Some(message),
        });
        if let Some(message) = message {
            match *message.downcast::<ToBrowser>().expect("a message for the browser") {
                ToBrowser::Ui(ui) => self.ui = ui,
                ToBrowser::Capture(capture) => self.capture = Some(capture),
                ToBrowser::Toggle => browser.collapsed = !browser.collapsed,
            }
        }
        self.changed();
        let browser = self.browser.get_mut();
        browser.stale(self.window, ScaleFactor::ONE, self.ui)
    }

    fn outbox(&mut self) -> Vec<Message> {
        let browser = self.browser.get_mut();
        let now = Browsed { open: browser.is_open() };
        if self.told == Some(now) {
            return Vec::new();
        }
        self.told = Some(now);
        vec![Box::new(now)]
    }

    fn anchor(&self) -> Anchor {
        Anchor::Dock(self.browser.borrow().last().expect("asked after it built").1)
    }
}

/// The browser's selection, outlined over the viewed scene.
struct MarkApp {
    mark: RefCell<Mark>,
    reloads: Reloads,
}

impl App for MarkApp {
    fn scene(&self, _t: f64, metrics: &mut dyn TextMeasure) -> Scene {
        let mut mark = self.mark.borrow_mut();
        self.reloads.reloaded(mark.refresh());
        mark.scene(metrics)
    }

    fn scheme(&mut self, scheme: Scheme) {
        if let Err(e) = self.mark.get_mut().scheme(scheme) {
            self.reloads.refused("mark", scheme, e);
        }
    }

    fn title(&self) -> &str {
        "mark"
    }

    fn next_frame(&self, _t: f64) -> NextFrame {
        NextFrame::After(RELOAD_POLL)
    }

    fn wake(&self) -> bool {
        self.mark.borrow().saved()
    }

    fn generation(&self) -> u64 {
        self.reloads.generation.get()
    }

    fn notices(&self) -> Vec<Notice> {
        self.reloads.take()
    }

    fn message(&mut self, message: Message) -> bool {
        let mark = self.mark.get_mut();
        match *message.downcast::<ToMark>().expect("a message for the mark") {
            ToMark::Rect(rect) => mark.rect = rect,
            ToMark::Zoomed(px) => mark.px = px,
        }
        true
    }
}


/// The viewer's panels as layers, and the inspector they are a view of.
///
/// Which layer is which is known here and nowhere else: the window draws,
/// places and routes to them as it would any layers.
pub struct Panels {
    pub inspector: Inspector,
    pub layers: Layers,
    sidebar: usize,
    browser: usize,
    browsed: Browsed,
    /// What each was last told.
    told: Option<Inspector>,
    ui: Option<f32>,
    zoomed: Option<f32>,
    mark: usize,
}

impl Panels {
    /// Start the three apps, each on a thread of its own, drawing in
    /// `scheme` and counting time from `start`, and return once their
    /// documents have opened, or say why one did not.
    ///
    /// The sidebar and the browser are granted the `viewed` app's scenes,
    /// and the sidebar the right to edit its source.
    ///
    /// `wake` is called on their threads whenever there is something to
    /// take, and must ask the window system for a frame.
    pub fn spawn(
        inspector: Inspector,
        viewed: &mut Front,
        start: Instant,
        scheme: Scheme,
        wake: impl Fn() + Clone + Send + 'static,
    ) -> Result<Panels, String> {
        let say = |notice: &Notice| eprint!("{notice}");
        let mark = Front::try_spawn(
            || Ok(MarkApp { mark: RefCell::new(Mark::open()?), reloads: Reloads::default() }),
            start,
            scheme,
            wake.clone(),
            say,
        )?;
        let rewriter = viewed.rewriter();
        let mut sidebar = Front::try_spawn(
            {
                let inspector = inspector.clone();
                move || {
                    Ok(SidebarApp {
                        sidebar: RefCell::new(Sidebar::open()?),
                        picker: Picker::default(),
                        inspector,
                        window: LogicalSize::new(0.0, 0.0),
                        scene: None,
                        rewriter,
                        capture: None,
                        outbox: Vec::new(),
                        reloads: Reloads::default(),
                    })
                }
            },
            start,
            scheme,
            wake.clone(),
            say,
        )?;
        let ui = inspector.ui;
        let to_mark = mark.link();
        let mut browser = Front::try_spawn(
            move || {
                Ok(BrowserApp {
                    browser: RefCell::new(Browser::open()?),
                    ui,
                    window: LogicalSize::new(0.0, 0.0),
                    scene: None,
                    told: None,
                    mark: to_mark,
                    marked: None,
                    capture: None,
                    reloads: Reloads::default(),
                })
            },
            start,
            scheme,
            wake,
            say,
        )?;
        viewed.watch(sidebar.link());
        viewed.watch(browser.link());
        // Granted once the holders are running, since a capture is granted
        // for the link it sends the clicks by.
        let capture = viewed.capture(sidebar.link());
        sidebar.message(Box::new(ToSidebar::Capture(capture)));
        let capture = viewed.capture(browser.link());
        browser.message(Box::new(ToBrowser::Capture(capture)));
        // Drawn bottom first: the mark under the panels, so they cover it
        // where they overlap the canvas.
        let mut layers = Layers::new();
        let mark = layers.push(Layer { front: mark, input: false, sized: false });
        let sidebar = layers.push(Layer { front: sidebar, input: true, sized: true });
        let browser = layers.push(Layer { front: browser, input: true, sized: true });
        Ok(Panels {
            told: Some(inspector.clone()),
            ui: Some(ui),
            inspector,
            layers,
            sidebar,
            browser,
            mark,
            browsed: Browsed::default(),
            zoomed: None,
        })
    }

    /// Take the layers' newest scenes, and the commands the sidebar asked
    /// of the window since last time.
    pub fn take(&mut self) -> Vec<Command> {
        self.layers.take();
        self.heard()
    }

    /// Wait for each layer's scene built from everything it has been told,
    /// and take them.
    ///
    /// For the first frame, which shows the window and so cannot be held
    /// for a wake that would only come once it is shown.
    pub fn settle(&mut self) -> Vec<Command> {
        self.layers.settle();
        self.heard()
    }

    /// What the sidebar and the browser have said since last time: the
    /// sidebar's commands, which are returned, and whether the browser is
    /// open; and the browser's width given to the inspector, which sizes the
    /// window with it.
    fn heard(&mut self) -> Vec<Command> {
        let commands = self.layers.front_mut(self.sidebar).outbox();
        let commands = commands.into_iter().map(|m| *m.downcast::<Command>().expect("a command")).collect();
        for message in self.layers.front_mut(self.browser).outbox() {
            self.browsed = *message.downcast::<Browsed>().expect("what the browser shows");
        }
        self.inspector.left = self.layers.takes(layout::Edge::Left);
        commands
    }

    /// A fence the frame should be held for until the sidebar has answered
    /// everything it was sent: what the window did with its commands.
    pub fn answered(&mut self) -> (Target, Fence) {
        (Target::Layer(self.sidebar), self.layers.front_mut(self.sidebar).fence())
    }

    /// Tell the panels what they show of the window's thread, where it has
    /// changed: the inspector, the UI scale, and the zoom of the canvas,
    /// which draws the viewed scene at `canvas` with `unit` device pixels to
    /// each logical one.
    pub fn tell(&mut self, unit: ScaleFactor, canvas: Fit) {
        self.layers.follow(canvas);
        let zoomed = unit.get() / canvas.scale;
        if self.zoomed != Some(zoomed) {
            self.zoomed = Some(zoomed);
            self.layers.front_mut(self.mark).message(Box::new(ToMark::Zoomed(zoomed)));
        }
        if self.told.as_ref() != Some(&self.inspector) {
            self.told = Some(self.inspector.clone());
            let inspector = Box::new(self.inspector.clone());
            self.layers.front_mut(self.sidebar).message(Box::new(ToSidebar::Inspector(inspector)));
        }
        if self.ui != Some(self.inspector.ui) {
            self.ui = Some(self.inspector.ui);
            self.layers.front_mut(self.browser).message(Box::new(ToBrowser::Ui(self.inspector.ui)));
        }
    }

    /// Draw the panels in `scheme`, as the scene is.
    pub fn scheme(&mut self, scheme: Scheme) {
        for i in [self.mark, self.sidebar, self.browser] {
            self.layers.front_mut(i).scheme(scheme);
        }
    }

    pub fn toggle_browser(&mut self) {
        self.layers.front_mut(self.browser).message(Box::new(ToBrowser::Toggle));
    }

    /// Apply one command to the inspector, printing what it asks to be.
    pub fn command(&mut self, command: Command, natural: Size, canvas: LogicalRect) {
        if let Some(line) = self.inspector.apply(command, natural, canvas) {
            print!("{line}");
        }
    }

    /// Whether the app has to say where its elements and finishes were
    /// written, which costs every element built every frame.
    pub fn wants_sources(&self) -> bool {
        self.inspector.mode == Mode::Finish || self.browsed.open
    }
}
