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
//! The window's thread keeps the [`Inspector`], which places the scene every
//! frame and which the pan, the zoom and the keys change directly; tells the
//! sidebar of it, the browser of the UI scale and the mark of the zoom; and
//! routes a pick on the canvas to whichever panel is picking. No frame waits
//! for the panels but the first, which settles on scenes built from
//! everything they were told before it, and those a panel or the window
//! asked to be answered.

use std::cell::{Cell, RefCell};
use std::sync::Arc;

use web_time::Instant;

use fairlightui_core::fit::Fit;
use fairlightui_core::geom::{Point, Rect, Size};
use fairlightui_core::hit::hit_test;
use fairlightui_core::node::Id;
use fairlightui_core::scene::Scene;
use fairlightui_core::semantics::Cursor;
use fairlightui_core::text::TextMeasure;
use fairlightui_core::ui::Action;
use fairlightui_core::window::{DevicePoint, LogicalRect, LogicalSize, ScaleFactor};
use fairlightui_host::layout::{self, Anchor};
use fairlightui_host::{App, Fence, Front, Link, Message, NextFrame, Notice, RELOAD_POLL, Rewriter, Watched};
use fairlightui_lang::Scheme;

use crate::browser::Browser;
use crate::inspector::{Command, Inspector, Mode};
use crate::mark::Mark;
use crate::picker::Picker;
use crate::sidebar::{Intent, Sidebar};

use super::present::Layer;
use super::route::{PANELS, Target};

/// What the window tells the sidebar.
enum ToSidebar {
    /// The inspector the sidebar is a view of, whenever it changes.
    Inspector(Box<Inspector>),
    /// A click on the viewed scene, at a point in its units, while the
    /// finish page is picking.
    Pick(Point),
}

/// What the window tells the browser.
enum ToBrowser {
    /// The UI scale, whenever it changes.
    Ui(f32),
    /// A click on the viewed scene, at a point in its units, while the
    /// browser is picking.
    Pick(Point),
    Toggle,
}

/// What the browser tells the window, whenever any of it changes.
#[derive(Clone, Copy, Default, PartialEq)]
struct Browsed {
    open: bool,
    /// Whether a click on the scene picks for it.
    picking: bool,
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
    outbox: Vec<Message>,
    reloads: Reloads,
}

impl SidebarApp {
    fn stale(&self) -> bool {
        self.sidebar.borrow().stale(&self.inspector, &self.picker.view(), self.window, ScaleFactor::ONE)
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
        match *message.downcast::<ToSidebar>().expect("a message for the sidebar") {
            ToSidebar::Inspector(inspector) => self.inspector = *inspector,
            ToSidebar::Pick(at) => {
                let scene = self.scene.as_ref().expect("a pick on a scene the window drew");
                self.picker.pick(scene, at);
            }
        }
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
    reloads: Reloads,
}

impl BrowserApp {
    /// Tell the mark the selection if it has changed, asking for the frame
    /// to be held until the mark shows it.
    fn tell_mark(&mut self) {
        let browser = self.browser.get_mut();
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
        self.tell_mark();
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
        match message.downcast::<Watched>() {
            Ok(watched) => {
                browser.observe(&watched.0);
                self.scene = Some(watched.0);
            }
            Err(message) => match *message.downcast::<ToBrowser>().expect("a message for the browser") {
                ToBrowser::Ui(ui) => self.ui = ui,
                ToBrowser::Pick(at) => {
                    let scene = self.scene.as_ref().expect("a pick on a scene the window drew");
                    browser.pick(scene, at);
                }
                ToBrowser::Toggle => browser.collapsed = !browser.collapsed,
            },
        }
        self.tell_mark();
        let browser = self.browser.get_mut();
        browser.stale(self.window, ScaleFactor::ONE, self.ui)
    }

    fn outbox(&mut self) -> Vec<Message> {
        let browser = self.browser.get_mut();
        let now = Browsed { open: browser.is_open(), picking: browser.is_picking() };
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


/// The window's side of the panels: their fronts, and the inspector.
pub struct Panels {
    pub inspector: Inspector,
    sidebar: Front,
    browser: Front,
    mark: Front,
    browsed: Browsed,
    /// What a frame is held for of the panels: a fence in what was sent to
    /// one of the three, by the window or another app, that the frame should
    /// show the answer to, by its index in [`fronts`](Self::fronts).
    fences: Vec<(usize, Fence)>,
    /// The window the panels were last placed in, in logical pixels, and
    /// device pixels to each.
    window: (LogicalSize, ScaleFactor),
    /// What each was last told.
    told: Option<Inspector>,
    ui: Option<f32>,
    zoomed: Option<f32>,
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
        let sidebar = Front::try_spawn(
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
        let browser = Front::try_spawn(
            move || {
                Ok(BrowserApp {
                    browser: RefCell::new(Browser::open()?),
                    ui,
                    window: LogicalSize::new(0.0, 0.0),
                    scene: None,
                    told: None,
                    mark: to_mark,
                    marked: None,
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
        Ok(Panels {
            told: Some(inspector.clone()),
            ui: Some(ui),
            inspector,
            sidebar,
            browser,
            mark,
            browsed: Browsed::default(),
            fences: Vec::new(),
            window: (LogicalSize::new(0.0, 0.0), ScaleFactor::ONE),
            zoomed: None,
        })
    }

    fn fronts(&mut self) -> [&mut Front; 3] {
        [&mut self.mark, &mut self.sidebar, &mut self.browser]
    }

    /// Take the panels' newest scenes, and the commands the sidebar asked
    /// of the window since last time.
    pub fn take(&mut self) -> Vec<Command> {
        for front in self.fronts() {
            front.take();
        }
        let commands = self.sidebar.outbox();
        let commands = commands.into_iter().map(|m| *m.downcast::<Command>().expect("a command"));
        let commands = commands.collect();
        for message in self.browser.outbox() {
            self.browsed = *message.downcast::<Browsed>().expect("what the browser shows");
        }
        self.place();
        commands
    }

    /// Hold the frame until `panel` has answered everything it was sent.
    pub fn fence(&mut self, panel: Target) {
        let i = match panel {
            Target::Sidebar => 1,
            Target::Browser => 2,
            Target::Scene => panic!("the scene is not a panel"),
        };
        let fence = self.fronts()[i].fence();
        self.fences.push((i, fence));
    }

    /// Whether a frame drawn now would show a panel before it answered
    /// something it was asked to: by the window, or by another app with
    /// [`Link::ask`].
    pub fn unanswered(&mut self) -> bool {
        let mut fences = std::mem::take(&mut self.fences);
        let mut fronts = self.fronts();
        for (i, front) in fronts.iter_mut().enumerate() {
            fences.extend(front.asked().map(|fence| (i, fence)));
        }
        let fences: Vec<_> = fences.into_iter().filter(|&(i, f)| !fronts[i].reached(f)).collect();
        self.fences = fences;
        !self.fences.is_empty()
    }

    /// Give up on what [`unanswered`](Self::unanswered) was waiting for.
    pub fn release(&mut self) {
        self.fences.clear();
    }

    /// Wait for each panel's scene built from everything it has been told,
    /// and take them.
    ///
    /// For the first frame, which shows the window and so cannot be held
    /// for a wake that would only come once it is shown.
    pub fn settle(&mut self) -> Vec<Command> {
        for front in self.fronts() {
            front.settle();
        }
        self.take()
    }

    /// Place the panels in a `window` this big, at `unit` device pixels per
    /// logical one, as their scenes dock, and tell them its size.
    pub fn lay_out(&mut self, window: LogicalSize, unit: ScaleFactor) {
        self.window = (window, unit);
        for front in [&mut self.sidebar, &mut self.browser] {
            front.window(Size::new(window.w, window.h));
        }
        self.place();
    }

    /// Give each panel's router where its scene is, and the inspector the
    /// browser's width, which it sizes the window with.
    fn place(&mut self) {
        let (window, unit) = self.window;
        for front in [&mut self.sidebar, &mut self.browser] {
            if let Anchor::Dock(dock) = front.anchor() {
                front.pane.ui.set_fit(dock.fit(window, unit));
            }
        }
        self.inspector.left = match self.browser.anchor() {
            Anchor::Dock(dock) => dock.takes,
            Anchor::Canvas => 0.0,
        };
    }

    /// What of a `window` this big the panels leave to the canvas, as they
    /// are drawn: by the scenes they last published, not by what the
    /// inspector has been told since.
    pub fn canvas(&self, window: LogicalSize) -> LogicalRect {
        let docks = [&self.sidebar, &self.browser].into_iter().filter_map(|f| match f.anchor() {
            Anchor::Dock(dock) => Some(dock),
            Anchor::Canvas => None,
        });
        layout::canvas(window, docks)
    }

    /// Tell the panels what they show of the window's thread, where it has
    /// changed: the inspector, the UI scale, and the zoom of the canvas,
    /// which draws the viewed scene at `canvas` with `unit` device pixels to
    /// each logical one.
    pub fn tell(&mut self, unit: ScaleFactor, canvas: Fit) {
        let zoomed = unit.get() / canvas.scale;
        if self.zoomed != Some(zoomed) {
            self.zoomed = Some(zoomed);
            self.mark.message(Box::new(ToMark::Zoomed(zoomed)));
        }
        if self.told.as_ref() != Some(&self.inspector) {
            self.told = Some(self.inspector.clone());
            self.sidebar.message(Box::new(ToSidebar::Inspector(Box::new(self.inspector.clone()))));
        }
        if self.ui != Some(self.inspector.ui) {
            self.ui = Some(self.inspector.ui);
            self.browser.message(Box::new(ToBrowser::Ui(self.inspector.ui)));
        }
    }

    /// Draw the panels in `scheme`, as the scene is.
    pub fn scheme(&mut self, scheme: Scheme) {
        for front in self.fronts() {
            front.scheme(scheme);
        }
    }

    /// Pick what was drawn at `at`, in the scene's units, for whichever of
    /// the finish page and the browser is picking.
    pub fn pick(&mut self, at: Point) {
        if self.inspector.is_picking() {
            self.sidebar.message(Box::new(ToSidebar::Pick(at)));
        }
        if self.browsed.picking {
            self.browser.message(Box::new(ToBrowser::Pick(at)));
        }
    }

    pub fn toggle_browser(&mut self) {
        self.browser.message(Box::new(ToBrowser::Toggle));
    }

    /// Apply one command to the inspector, printing what it asks to be.
    pub fn command(&mut self, command: Command, natural: Size, canvas: LogicalRect) {
        if let Some(line) = self.inspector.apply(command, natural, canvas) {
            print!("{line}");
        }
    }

    pub fn front(&self, panel: Target) -> &Front {
        match panel {
            Target::Sidebar => &self.sidebar,
            Target::Browser => &self.browser,
            Target::Scene => panic!("the scene is not a panel"),
        }
    }

    pub fn front_mut(&mut self, panel: Target) -> &mut Front {
        match panel {
            Target::Sidebar => &mut self.sidebar,
            Target::Browser => &mut self.browser,
            Target::Scene => panic!("the scene is not a panel"),
        }
    }

    /// The panel with a control under `pos`, in the window's pixels.
    pub fn hit(&self, pos: DevicePoint) -> Option<Target> {
        let (window, unit) = self.window;
        PANELS.into_iter().find(|&p| {
            let front = self.front(p);
            let (Some(scene), Anchor::Dock(dock)) = (front.scene(), front.anchor()) else { return false };
            hit_test(&scene.display, dock.fit(window, unit).unpoint(pos)).is_some()
        })
    }

    /// The panel holding a control the pointer grabbed.
    pub fn grab(&self) -> Option<Target> {
        PANELS.into_iter().find(|&p| self.front(p).pane.ui.active().is_some())
    }

    /// The cursor of the control under the pointer in `panel`.
    pub fn cursor(&self, panel: Target) -> Cursor {
        let front = self.front(panel);
        front.scene().map_or(Cursor::Arrow, |scene| front.pane.ui.cursor(&scene.display))
    }

    /// Whether a click on the scene picks what is under it, for the finish
    /// page or the browser, rather than reaching the scene's controls.
    pub fn picking(&self) -> bool {
        self.inspector.is_picking() || self.browsed.picking
    }

    /// Whether the app has to say where its elements and finishes were
    /// written, which costs every element built every frame.
    pub fn wants_sources(&self) -> bool {
        self.inspector.mode == Mode::Finish || self.browsed.open
    }

    pub fn moving(&self) -> bool {
        [&self.mark, &self.sidebar, &self.browser].iter().any(|f| f.pane.moving())
    }

    /// Each panel's scene as it is drawn at `t`, to draw over the viewed
    /// app's, which the canvas draws at `canvas`.
    ///
    /// The mark first, so the panels cover it where they overlap the canvas.
    pub fn layers(&mut self, t: f64, canvas: Fit) -> Vec<Layer<'_>> {
        let (window, unit) = self.window;
        self.fronts()
            .into_iter()
            .filter_map(|front| {
                let fit = front.anchor().fit(window, unit, canvas);
                let (scene, pane) = front.drawing();
                let scene = scene?;
                Some(Layer {
                    list: pane.animator.present(&scene.display, t),
                    materials: &scene.materials,
                    lighting: scene.lighting,
                    fit,
                    glyphs: &mut pane.glyphs,
                })
            })
            .collect()
    }
}
