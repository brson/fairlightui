//! An app's scene in a window, with the sidebar and the browser beside it
//! when there is an inspector.
//!
//! The app builds its scenes on a thread of its own, behind a [`Front`]; the
//! window's thread routes input to it and draws what it last built. With an
//! inspector there are three scenes in the window -- the app's, the
//! sidebar's and the browser's -- each with its own router, and the only
//! decision that adds is which one an event is for.

mod keys;
mod monitor;
mod present;
mod route;
mod stats;

use std::sync::Arc;

use fairlightui_core::fit::Fit;
use fairlightui_core::geom::{Point, Size};
use fairlightui_core::hit::hit_test;
use fairlightui_core::interact::{Button, Event, EventKind, KeyPress, Modifiers, Pointer};
use fairlightui_core::node::Id;
use fairlightui_core::scene::Scene;
use fairlightui_core::semantics::Cursor;
use fairlightui_core::window::{DevicePoint, DeviceRect, DeviceSize, LogicalRect, LogicalSize, ScaleFactor};
use fairlightui_gpu::View;
use fairlightui_host::{Front, Held, Pane};
use fairlightui_text::Shaper;
use web_time::Instant;
use winit::application::ApplicationHandler;
use winit::event::{KeyEvent, MouseScrollDelta, StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{CursorIcon, Theme, Window, WindowId};

use crate::browser::Browser;
use crate::inspector::{Command, Inspector};
use crate::picker::Picker;
use crate::rig::RigFlags;
use crate::sidebar::{Intent, Sidebar};
use crate::{App, Args, Placement, Scheme};

use keys::Shortcut;
use monitor::Opening;
use present::{Layer, State};
use route::{PANELS, Target, route};
use stats::{Stages, Startup};

/// What the app's thread wakes the event loop with: a scene is ready.
pub struct Built;

/// How long a frame drawn just after a finish slider moved is held for the
/// scene with that edit in it, so the scene changes in the frame the slider
/// does rather than one behind it.
///
/// A frame at 60 Hz: an edit is a write and a reparse, which is a few
/// milliseconds unoptimised, and a document slower than this is drawn as it
/// was until the scene comes. The frame is held, not waited for: the event
/// loop goes on taking input, and the build thread's wake draws it.
const EDIT_PATIENCE: std::time::Duration = std::time::Duration::from_millis(16);

/// Run the app `make` makes in a window, building its scenes on a thread of
/// its own, with the panels around it if there is an `inspector`.
pub fn run<A: App + 'static>(
    args: Args,
    make: impl FnOnce() -> A + Send + 'static,
    inspector: Option<Inspector>,
    rig_flags: RigFlags,
) {
    let event_loop = EventLoop::<Built>::with_user_event().build().expect("event loop");
    event_loop.set_control_flow(ControlFlow::Wait);
    let proxy = event_loop.create_proxy();
    let start = Instant::now();
    // A scene that fills the window is laid out in what `--size` asks for
    // until the window opens and says again.
    let window = args.window();
    let mut front = Front::spawn(
        move || {
            let mut app = make();
            if let Some(window) = window {
                app.window(Some(window));
            }
            app
        },
        start,
        args.scheme.unwrap_or_default(),
        // Closed is the window going, and with it the need for frames.
        move || {
            let _ = proxy.send_event(Built);
        },
        |notice| eprint!("{notice}"),
    );
    // Opened while the app builds its first scene rather than after it.
    let panels = inspector.map(Panels::open);
    // The first scene decides how big the window opens.
    front.wait();
    let mut host = Host {
        args,
        front,
        panels,
        rig_flags,
        state: None,
        start,
        cursor: DevicePoint::ZERO,
        mods: Modifiers::default(),
        over: Target::default(),
        held: Held::new(),
        panning: false,
        system: None,
        sources: false,
        scene_fit: Fit::IDENTITY,
        cursor_icon: CursorIcon::Default,
        min_window: None,
        startup: Some(Startup::new()),
        stages: Stages::new(),
        drawn: 0,
        held_until: None,
    };
    event_loop.run_app(&mut host).expect("run");
}

/// The viewer's furniture around the scene, which is there whole or not at
/// all: the sidebar and its state, the browser, and the finish page's picker.
struct Panels {
    inspector: Inspector,
    sidebar: Sidebar,
    /// The router, animator and glyphs for the sidebar's own scene.
    ///
    /// A pane of its own rather than a second display list through the
    /// app's, because a router's hover and grab belong to one scene and the
    /// scenes are genuinely separate.
    sidebar_pane: Pane,
    browser: Browser,
    browser_pane: Pane,
    /// The surface picked on the finish page, and what it was made of.
    picker: Picker,
    /// What the panels measure their text with. Their own, because the
    /// app's is on the app's thread.
    metrics: Shaper,
}

impl Panels {
    /// The panels around an inspector, exiting if a panel's document will
    /// not load, since the viewer is not itself without them.
    fn open(inspector: Inspector) -> Panels {
        let or_exit = |e: String| -> ! {
            eprintln!("{e}");
            std::process::exit(1);
        };
        Panels {
            inspector,
            sidebar: Sidebar::open().unwrap_or_else(|e| or_exit(e)),
            sidebar_pane: Pane::new(),
            browser: Browser::open().unwrap_or_else(|e| or_exit(e)),
            browser_pane: Pane::new(),
            picker: Picker::default(),
            metrics: fairlightui_text::bundled::shaper(),
        }
    }

    /// A panel's router, and the scene it last built and where that is.
    fn part(&self, panel: Target) -> (&Pane, Option<(&Scene, Fit)>) {
        match panel {
            Target::Sidebar => (&self.sidebar_pane, self.sidebar.last()),
            Target::Browser => (&self.browser_pane, self.browser.last()),
            Target::Scene => panic!("the scene is not a panel"),
        }
    }

    fn part_mut(&mut self, panel: Target) -> (&mut Pane, Option<(&Scene, Fit)>) {
        match panel {
            Target::Sidebar => (&mut self.sidebar_pane, self.sidebar.last()),
            Target::Browser => (&mut self.browser_pane, self.browser.last()),
            Target::Scene => panic!("the scene is not a panel"),
        }
    }

    /// The panel with a control under `pos`, in the window's pixels.
    fn hit(&self, pos: DevicePoint) -> Option<Target> {
        PANELS.into_iter().find(|&p| {
            self.part(p).1.is_some_and(|(scene, fit)| hit_test(&scene.display, fit.unpoint(pos)).is_some())
        })
    }

    /// The panel holding a control the pointer grabbed.
    fn grab(&self) -> Option<Target> {
        PANELS.into_iter().find(|&p| self.part(p).0.ui.active().is_some())
    }

    /// What the routers have hovered and held, to tell when it moves.
    fn pointers(&self) -> [(Option<Id>, Vec<Id>); 2] {
        PANELS.map(|p| self.part(p).0.pointer())
    }

    /// The cursor of the control under the pointer in `panel`.
    fn cursor(&self, panel: Target) -> Cursor {
        let (pane, last) = self.part(panel);
        last.map_or(Cursor::Arrow, |(scene, _)| pane.ui.cursor(&scene.display))
    }

    /// Whether a click on the scene picks what is under it, for the finish
    /// page or the browser, rather than reaching the scene's controls.
    fn picking(&self) -> bool {
        self.inspector.is_picking() || self.browser.is_picking()
    }

    /// Whether the app has to say where its elements and finishes were
    /// written, which costs every element built every frame.
    fn wants_sources(&self) -> bool {
        self.inspector.mode == crate::inspector::Mode::Finish || self.browser.is_open()
    }

    /// Give the canvas what the browser leaves of the window's left.
    fn dock(&mut self) {
        self.inspector.left = self.browser.panel_w(self.inspector.ui);
    }

    fn moving(&self) -> bool {
        self.sidebar_pane.moving() || self.browser_pane.moving()
    }

    /// Take what the newest scene says of the pick and the outline.
    fn observe(&mut self, scene: &Scene) {
        self.picker.observe(scene);
        self.browser.observe(scene);
    }

    /// Pick what was drawn at `at`, in the scene's units, for whichever of
    /// the finish page and the browser is picking.
    fn pick(&mut self, scene: &Scene, at: Point) {
        if self.inspector.is_picking() {
            self.picker.pick(scene, at);
        }
        if self.browser.is_picking() {
            self.browser.pick(scene, at);
        }
    }

    /// Do what a gesture on the sidebar asks: a command to the inspector, or
    /// a finish slider's edit to the app.
    fn apply(&mut self, intent: Intent, natural: Size, canvas: LogicalRect, front: &mut Front) {
        match intent {
            Intent::Inspector(command) => {
                if let Some(line) = self.inspector.apply(command, natural, canvas) {
                    print!("{line}");
                }
            }
            Intent::Finish { slider, normalized } => {
                if let Some(edit) = self.picker.set(slider, normalized) {
                    front.rewrite(edit);
                }
            }
        }
    }

    /// Build the panels' scenes for a `logical` window, if anything they
    /// show has changed, with the scene drawn at `scene_fit`.
    ///
    /// Laid out in logical pixels and drawn at the display's scale, which is
    /// the whole of what a fit is -- so a 248-pixel sidebar is 248 logical
    /// pixels on any display rather than half that on a 2x one.
    fn build(&mut self, logical: LogicalSize, unit: ScaleFactor, scene_fit: Fit) {
        if let Some(line) = self.sidebar.refresh() {
            eprint!("{line}");
            self.sidebar_pane.animator.snap_next();
        }
        if let Some(line) = self.browser.refresh() {
            eprint!("{line}");
            self.browser_pane.animator.snap_next();
        }
        // So a held switch sinks.
        let (hover, pressed) = self.sidebar_pane.pointer();
        self.sidebar.pointer(hover, pressed);
        let (hover, pressed) = self.browser_pane.pointer();
        self.browser.pointer(hover, pressed);

        let finish = self.picker.view();
        let (_, fit) = self.sidebar.scene(&self.inspector, &finish, logical, unit, &mut self.metrics);
        self.sidebar_pane.ui.set_fit(fit);
        // The browser marks where the selected element is drawn, so it is
        // built once the scene is placed.
        let (_, fit) = self.browser.scene(logical, unit, self.inspector.ui, scene_fit, &mut self.metrics);
        self.browser_pane.ui.set_fit(fit);
    }

    /// Each panel's scene as it is drawn at `t`, to draw over the app's.
    fn layers(&mut self, t: f64) -> Vec<Layer<'_>> {
        let Panels { sidebar, sidebar_pane, browser, browser_pane, .. } = self;
        [(sidebar.last(), sidebar_pane), (browser.last(), browser_pane)]
            .into_iter()
            .filter_map(|(last, pane)| {
                let (scene, fit) = last?;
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

struct Host {
    args: Args,
    /// The app, on a thread of its own, and what routes input to it and
    /// draws its scenes here.
    front: Front,
    /// The sidebar and the browser, when there is an inspector.
    ///
    /// Their absence is the viewer as it was: the whole window is the scene
    /// and resizing rescales it.
    panels: Option<Panels>,
    /// What `--layers` and `--rig` asked for.
    ///
    /// Only read where there are no panels: an inspector seeded from these
    /// answers for itself from then on, and has to, or a slider would be
    /// fighting a flag every frame.
    rig_flags: RigFlags,
    state: Option<State>,
    start: Instant,
    /// Where the pointer is, as winit reports it.
    cursor: DevicePoint,
    mods: Modifiers,
    /// Which scene the pointer was last over, so the one it left can be told
    /// when it crosses.
    over: Target,
    /// The mouse buttons down, so a drag goes on when the pointer leaves the
    /// window.
    held: Held,
    /// Whether a middle-button drag is panning the canvas.
    ///
    /// The pan is the canvas's, so it is here rather than in any router: no
    /// node declared it and no hit test finds it.
    panning: bool,
    /// What the window system last asked for, kept so that choosing SYSTEM
    /// again has something to go back to.
    system: Option<Theme>,
    /// Whether the app has been asked to say where its elements and
    /// finishes were written.
    sources: bool,
    /// Where the scene was last drawn: its display list's units to the
    /// window's physical pixels, for picking.
    scene_fit: Fit,
    /// The cursor last shown, so it is set only when it changes.
    cursor_icon: CursorIcon,
    /// The smallest the window was last allowed to be.
    min_window: Option<LogicalSize>,
    /// How long each step to the first frame took, until it is shown.
    startup: Option<Startup>,
    /// Where the frames' time went since it was last said; see
    /// `Args::timing`.
    stages: Stages,
    /// Frames presented, for `--frames`.
    drawn: u32,
    /// Until when frames are held for the scene with an edit in it; see
    /// [`EDIT_PATIENCE`].
    held_until: Option<Instant>,
}

/// The window in logical pixels, and how many device pixels each is.
///
/// The space the panels are laid out in and the cursor is reasoned about in.
/// Winit reports the cursor in device pixels, so everything the panels are
/// asked about the pointer has to come back through `unit`.
fn logical(state: &State) -> (LogicalSize, ScaleFactor) {
    let unit = ScaleFactor(state.window.scale_factor() as f32);
    (DeviceSize::from_whole(state.swapchain.size()).to_logical(unit), unit)
}

/// The size the scene is designed at, which every fit is relative to and the
/// window opens at: the scene's own, as last built, so a document saved at a
/// new size is fitted at it.
fn natural(front: &Front) -> Size {
    front.scene().expect("built before the window opened").display.viewport
}

/// Whether `event` may change what the window shows: a press, a wheel, a
/// key, a resize, a display or a scheme.
///
/// The frame is drawn once however many of them arrive before it. A pointer
/// moving is not here: it is the commonest event and usually changes
/// nothing, so it asks for itself. Nor is the rest -- raw axis motion, focus,
/// IME -- which X11 sends alongside every movement of the pointer.
fn changes_the_picture(event: &WindowEvent) -> bool {
    matches!(
        event,
        WindowEvent::MouseInput { .. }
            | WindowEvent::MouseWheel { .. }
            | WindowEvent::CursorLeft { .. }
            | WindowEvent::KeyboardInput { .. }
            | WindowEvent::Resized(_)
            | WindowEvent::ScaleFactorChanged { .. }
            | WindowEvent::Moved(_)
            | WindowEvent::ThemeChanged(_)
    )
}

impl Host {
    fn redraw_later(&self) {
        if let Some(state) = &self.state {
            state.window.request_redraw();
        }
    }

    /// Take note of what the window system asks for, and draw in it unless
    /// something said otherwise.
    fn follow(&mut self, theme: Option<Theme>) {
        self.system = theme;
        self.choose_scheme();
    }

    /// Tell the scene and the panels which scheme is in force: the sidebar's
    /// choice where there is one, which `--scheme` seeded, and otherwise the
    /// flag; failing both, the window system's. A system that says nothing
    /// gets the default.
    ///
    /// Called after anything that may have changed it. Saying the same
    /// scheme again costs nothing, since a document that is already in it
    /// does nothing.
    fn choose_scheme(&mut self) {
        let chosen = match &self.panels {
            Some(p) => p.inspector.scheme,
            None => self.args.scheme,
        };
        let scheme = chosen.unwrap_or(match self.system {
            Some(Theme::Light) => Scheme::Light,
            Some(Theme::Dark) => Scheme::Dark,
            None => Scheme::default(),
        });
        self.front.scheme(scheme);
        if let Some(p) = self.panels.as_mut() {
            if let Err(e) = p.sidebar.scheme(scheme) {
                eprintln!("sidebar: will not draw {scheme}\n{e}");
            }
            if let Err(e) = p.browser.scheme(scheme) {
                eprintln!("browser: will not draw {scheme}\n{e}");
            }
        }
    }

    /// One pointer event: route it, then apply whatever the user asked for,
    /// and show the cursor of what it is over.
    ///
    /// This is the whole loop. The toolkit decides *what was asked*; the app
    /// decides *what that means*.
    ///
    /// Returns whether it changed anything a scene is built from: an intent
    /// applied, or what is hovered or held. A pointer that moves over a
    /// control it was already over changes neither.
    fn input(&mut self, kind: EventKind) -> bool {
        let before = self.panels.as_ref().map(Panels::pointers);
        let changed = self.route(kind);
        self.show_cursor();
        changed || self.panels.as_ref().map(Panels::pointers) != before
    }

    /// Route one pointer event to the scene it is for, returning whether an
    /// intent came of it or the scene's hover or press moved.
    fn route(&mut self, kind: EventKind) -> bool {
        let Some(state) = self.state.as_ref() else { return false };
        let ev = Event {
            kind,
            pos: self.cursor,
            mods: self.mods,
            time: self.start.elapsed().as_secs_f64(),
            pointer: Pointer::MOUSE,
        };
        let (logical, unit) = logical(state);
        let to = match &self.panels {
            None => Target::Scene,
            Some(p) => {
                let grab = p.grab().or_else(|| self.front.pane.ui.active().map(|_| Target::Scene));
                route(p.inspector.canvas(logical), ev.pos.to_logical(unit), p.hit(ev.pos), grab)
            }
        };

        // Tell the side losing the pointer, or its hover stays lit on a
        // control the pointer left. `Ui::leave` also cancels a grab, which is
        // another reason the grab is asked first: a side holding one is never
        // the side losing the pointer.
        let mut changed = false;
        if to != self.over {
            let leave = Event { kind: EventKind::PointerLeave, ..ev };
            match self.over {
                Target::Scene => changed |= self.front.input(leave).redraw,
                panel => {
                    let (pane, last) = self.panels.as_mut().expect("routed to a panel").part_mut(panel);
                    if let Some((scene, _)) = last {
                        pane.ui.event(leave, &scene.display);
                    }
                }
            }
            self.over = to;
        }

        let picking = self.panels.as_ref().is_some_and(Panels::picking);
        match to {
            Target::Scene if picking && kind == EventKind::PointerDown(Button::Left) => {
                if let (Some(scene), Some(p)) = (self.front.scene(), self.panels.as_mut()) {
                    p.pick(scene, self.scene_fit.unpoint(ev.pos));
                    changed = true;
                }
            }
            Target::Scene => changed |= self.front.input(ev).redraw,
            Target::Browser => {
                let p = self.panels.as_mut().expect("routed to a panel");
                let Some((scene, _)) = p.browser.last() else { return changed };
                let actions = p.browser_pane.ui.event(ev, &scene.display);
                changed |= !actions.is_empty();
                for action in actions {
                    p.browser.apply(action);
                }
                p.dock();
            }
            Target::Sidebar => {
                let natural = natural(&self.front);
                let p = self.panels.as_mut().expect("routed to a panel");
                let Some((scene, _)) = p.sidebar.last() else { return changed };
                let actions = p.sidebar_pane.ui.event(ev, &scene.display);
                changed |= !actions.is_empty();
                let canvas = p.inspector.canvas(logical);
                let intents: Vec<Intent> = actions.into_iter().filter_map(|a| p.sidebar.intent(a)).collect();
                for intent in intents {
                    p.apply(intent, natural, canvas, &mut self.front);
                }
                self.choose_scheme();
            }
        }
        changed
    }

    /// Show the cursor of whatever the pointer was last routed to: a
    /// control's own, or a crosshair over the scene where a click picks.
    fn show_cursor(&mut self) {
        let Some(state) = self.state.as_ref() else { return };
        let icon = match (self.over, &self.panels) {
            (Target::Scene, Some(p)) if p.picking() => CursorIcon::Crosshair,
            (Target::Scene, _) => {
                let cursor = self.front.scene().map_or(Cursor::Arrow, |s| self.front.pane.ui.cursor(&s.display));
                keys::cursor_icon(cursor)
            }
            (panel, p) => keys::cursor_icon(p.as_ref().expect("routed to a panel").cursor(panel)),
        };
        if self.cursor_icon != icon {
            self.cursor_icon = icon;
            state.window.set_cursor(icon);
        }
    }

    fn cursor_moved(&mut self, to: DevicePoint) {
        let was = std::mem::replace(&mut self.cursor, to);
        // A pan is the canvas moving rather than a control being driven, so
        // it does not go through a router at all.
        if self.panning {
            let natural = natural(&self.front);
            if let (Some(state), Some(p)) = (self.state.as_ref(), self.panels.as_mut()) {
                let (logical, unit) = logical(state);
                let canvas = p.inspector.canvas(logical);
                p.inspector.pan_by(was.to_logical(unit), to.to_logical(unit), natural, canvas);
            }
            self.redraw_later();
            return;
        }
        if self.input(EventKind::PointerMove) {
            self.redraw_later();
        }
    }

    fn mouse_input(&mut self, button: Button, pressed: bool) {
        let left_outside = if pressed {
            self.held.press(button);
            false
        } else {
            self.held.release(button)
        };
        self.press_or_release(button, pressed);
        if left_outside {
            self.input(EventKind::PointerLeave);
        }
    }

    fn press_or_release(&mut self, button: Button, pressed: bool) {
        // The middle button pans the canvas -- but only when there is nothing
        // to cancel, since abandoning a drag with another button is the
        // convention `Ui` implements and the one a user reaches for to get
        // out of a gesture.
        if button == Button::Middle
            && let (Some(state), Some(p)) = (self.state.as_ref(), self.panels.as_ref())
        {
            if pressed && p.grab().is_none() && self.front.pane.ui.active().is_none() {
                let (logical, unit) = logical(state);
                if p.inspector.canvas(logical).contains(self.cursor.to_logical(unit)) {
                    self.panning = true;
                    return;
                }
            }
            if !pressed && std::mem::take(&mut self.panning) {
                return;
            }
        }
        self.input(if pressed { EventKind::PointerDown(button) } else { EventKind::PointerUp(button) });
    }

    fn wheel(&mut self, delta: MouseScrollDelta) {
        let (dx, dy) = keys::notches(delta);
        if self.mods.ctrl && self.zoom_gesture(dy) {
            return;
        }
        self.input(EventKind::Scroll { dx, dy });
    }

    /// A wheel notch over the canvas with ctrl held: zoom, not nudge.
    ///
    /// Ctrl because it is the convention everywhere else and because it
    /// steals nothing -- the router passes modifiers through and no control
    /// reads ctrl. Returns whether the notch was spent here.
    fn zoom_gesture(&mut self, dy: f32) -> bool {
        let (Some(state), Some(p)) = (self.state.as_ref(), self.panels.as_mut()) else { return false };
        let (logical, unit) = logical(state);
        if dy == 0.0 || !p.inspector.canvas(logical).contains(self.cursor.to_logical(unit)) {
            return false;
        }
        p.inspector.zoom_step(dy > 0.0);
        true
    }

    fn keyboard(&mut self, event_loop: &ActiveEventLoop, event: &KeyEvent) {
        if !event.state.is_pressed() {
            return;
        }
        // A field with the keyboard has every key, Escape and Tab and the
        // viewer's letters included.
        if self.front.typing() {
            if self.typed(event) {
                self.redraw_later();
            }
            return;
        }
        match keys::shortcut(&event.logical_key) {
            Some(Shortcut::Exit) => event_loop.exit(),
            Some(Shortcut::HeightView) => {
                self.args.view = match self.args.view {
                    View::Lit => View::Height,
                    View::Height => View::Lit,
                }
            }
            Some(Shortcut::Browser) => {
                if let Some(p) = self.panels.as_mut() {
                    p.browser.collapsed = !p.browser.collapsed;
                    p.dock();
                }
            }
            Some(Shortcut::Inspector(command)) => self.command(command),
            None => {}
        }
    }

    /// A key for the text field that has the keyboard, and what it types,
    /// and whether either changed anything.
    ///
    /// What a key types is the text winit says it does. With Ctrl held it is
    /// a shortcut and types nothing, whatever a platform reports for it.
    fn typed(&mut self, event: &KeyEvent) -> bool {
        let mut changed =
            keys::key_name(&event.logical_key).is_some_and(|key| self.front.key(KeyPress { key, mods: self.mods }));
        if !self.mods.ctrl
            && let Some(text) = &event.text
        {
            changed |= self.front.text(text);
        }
        changed
    }

    /// One of the sidebar's commands, reached from the keyboard.
    fn command(&mut self, command: Command) {
        let (Some(state), Some(p)) = (self.state.as_ref(), self.panels.as_mut()) else { return };
        let (logical, _) = logical(state);
        let canvas = p.inspector.canvas(logical);
        p.apply(Intent::Inspector(command), natural(&self.front), canvas, &mut self.front);
        self.choose_scheme();
    }

    /// Draw a frame: the app's newest scene, placed, and the panels over it.
    ///
    /// The app's scene was built on its own thread; the panels' are built
    /// here if something they show has changed. A transition on its way
    /// draws again without building anything.
    fn redraw(&mut self, event_loop: &ActiveEventLoop) {
        let Some(state) = self.state.as_mut() else { return };
        let t = self.start.elapsed().as_secs_f64();
        let target = DeviceSize::from_whole(state.swapchain.size());
        let (logical, unit) = logical(state);
        if let Some(p) = self.panels.as_mut() {
            p.dock();
        }

        // What a scene that fills the window is laid out in: the canvas
        // between the panels, or the whole window.
        let area = self.panels.as_ref().map_or(logical, |p| p.inspector.canvas(logical).size());
        self.front.window(area.as_scene());
        let sources = self.panels.as_ref().is_some_and(Panels::wants_sources);
        if sources != self.sources {
            self.sources = sources;
            self.front.sources(sources);
        }
        if let Some(took) = self.front.take() {
            self.stages.build += took;
            self.stages.built += 1;
            if let (Some(scene), Some(p)) = (self.front.scene(), self.panels.as_mut()) {
                p.observe(scene);
            }
        }
        if self.front.editing() {
            let now = Instant::now();
            let until = *self.held_until.get_or_insert(now + EDIT_PATIENCE);
            if now < until {
                event_loop.set_control_flow(ControlFlow::WaitUntil(until));
                return;
            }
        }
        self.held_until = None;
        event_loop.set_control_flow(ControlFlow::Wait);

        // Where the scene lands is the inspector's business when there is
        // one: it holds the zoom and the pan, and knows how much of the
        // window is canvas. Without one this is the fit the viewer always
        // had, window-sized and centred.
        let natural = natural(&self.front);
        let lighting = self.front.scene().expect("built before the window opened").lighting;
        let (fit, area, lighting, pixels) = match self.panels.as_mut() {
            Some(p) => {
                let insp = &mut p.inspector;
                // A wider sidebar needs a wider window to leave a canvas
                // beside it.
                let min = insp.min_window();
                if self.min_window != Some(min) {
                    self.min_window = Some(min);
                    let (w, h) = min.whole();
                    state.window.set_min_inner_size(Some(winit::dpi::LogicalSize::new(w, h)));
                }
                insp.unit = unit;
                insp.observe(lighting);
                let canvas = insp.canvas(logical);
                // Every frame: a zoom-out or a resize moves the limit, so
                // clamping only on a drag would leave a scene flung off an
                // edge it was legal before.
                insp.clamp_pan(natural, canvas);
                (insp.fit(natural, canvas, unit), canvas.to_device(unit), insp.lighting(), insp.pixels)
            }
            None => (
                Fit::contain(natural, target),
                DeviceRect::from_size(target),
                self.rig_flags.applied(lighting),
                self.args.pixels,
            ),
        };
        let place = Placement::new(natural, fit, area, pixels);
        self.scene_fit = place.fit;

        let building = Instant::now();
        if let Some(p) = self.panels.as_mut() {
            p.build(logical, unit, place.fit);
        }
        self.stages.panels += building.elapsed();

        // Hit-testing reads the lists as built, which is where things are
        // going; this is only where they are drawn.
        let animating = Instant::now();
        let (scene, pane) = self.front.drawing();
        let scene = scene.expect("built before the window opened");
        pane.ui.set_fit(place.fit);
        let drawn = Layer {
            list: pane.shown(&scene.display, t),
            materials: &scene.materials,
            lighting,
            fit: place.drawn,
            glyphs: &mut pane.glyphs,
        };
        let overlays = self.panels.as_mut().map_or_else(Vec::new, |p| p.layers(t));
        self.stages.animate += animating.elapsed();
        let composed = state.compose(self.args.gamma, self.args.view, drawn, &place, overlays, &mut self.stages);

        // Shown after the first try whether or not it drew: a swapchain with
        // nothing to hand over would otherwise keep the window hidden for
        // good.
        if !state.shown {
            state.window.set_visible(true);
            state.shown = true;
        }
        if !composed {
            return;
        }
        self.stages.frames += 1;
        if let Some(mut startup) = self.startup.take() {
            startup.mark("first frame");
            println!("{}", startup.report());
        }
        if self.args.timing && self.stages.due() {
            print!("{}", self.stages.report(state.renderer.take_timing()));
        }
        self.drawn += 1;
        if self.args.frames.is_some_and(|n| self.drawn >= n) {
            event_loop.exit();
            return;
        }
        // `--frames` counts frames, so it draws them back to back whatever
        // the scene would rather, and builds for each.
        if self.args.frames.is_some() {
            self.front.again();
            state.window.request_redraw();
        }
        // A transition on its way draws again without building: the scene
        // it is moving towards is the one already built. Anything the app
        // asked for comes from its thread.
        if self.front.pane.moving() || self.panels.as_ref().is_some_and(Panels::moving) {
            state.window.request_redraw();
        }
    }
}

impl ApplicationHandler<Built> for Host {
    /// Release the graphics stack while winit's connection is still live.
    ///
    /// Belt and braces, not the fix: [`State`]'s field order is what stops
    /// the crash, and this was measured to be neither necessary nor
    /// sufficient on its own. Kept because it makes the teardown point
    /// explicit rather than incidental to where `run` returns.
    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        self.state = None;
    }

    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.state.is_some() {
            return;
        }
        // The scene decides its own half and the panels add their furniture,
        // so a scene still opens at the size it was designed for whether or
        // not there are controls beside it.
        let scene = LogicalSize::from_whole(self.args.target(natural(&self.front)));
        let size = self.panels.as_ref().map_or(scene, |p| p.inspector.window(scene));
        let (w, h) = size.whole();
        // Hidden until the first frame is drawn into it, which is the better
        // part of half a second on Windows: an empty window that long reads
        // as a hang. Wayland cannot hide one, and has no need: a window
        // appears there with its first frame anyway.
        let mut attrs = Window::default_attributes()
            .with_visible(false)
            .with_title(self.front.title().to_string())
            .with_inner_size(winit::dpi::LogicalSize::new(w, h));
        if let Some(p) = &self.panels {
            // Otherwise the sidebar can be dragged into a shape it was not
            // laid out for, and the clip on its body is all that stops the
            // page spilling over the canvas.
            let (mw, mh) = p.inspector.min_window().whole();
            attrs = attrs.with_min_inner_size(winit::dpi::LogicalSize::new(mw, mh));
        }
        if let Some(spec) = self.args.display.as_deref() {
            match monitor::opening(event_loop, spec, size) {
                Opening::Listed => {
                    event_loop.exit();
                    return;
                }
                Opening::At(at) => attrs = attrs.with_position(at),
                Opening::Anywhere => {}
            }
        }
        let mut startup = self.startup.take().expect("starting");
        startup.mark("event loop");
        let window = Arc::new(event_loop.create_window(attrs).expect("create window"));
        self.follow(window.theme());
        startup.mark("window");
        self.state = Some(State::open(window, self.args.sdr, self.args.timing, &mut startup));
        self.startup = Some(startup);
        // Drawn now rather than asked for: Windows sends no paint to a window
        // that is not visible, so a redraw requested would wait for a window
        // that waits for it.
        self.redraw(event_loop);
    }

    /// A frame held for an edit whose scene did not come in time: drawn
    /// without it.
    fn new_events(&mut self, _event_loop: &ActiveEventLoop, cause: StartCause) {
        if let StartCause::ResumeTimeReached { .. } = cause {
            self.redraw_later();
        }
    }

    /// A scene built on the app's thread, ready to draw.
    fn user_event(&mut self, _event_loop: &ActiveEventLoop, _built: Built) {
        self.redraw_later();
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        if self.state.is_none() {
            return;
        }
        if changes_the_picture(&event) {
            self.redraw_later();
        }
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::ThemeChanged(theme) => self.follow(Some(theme)),
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor_moved(DevicePoint::new(position.x as f32, position.y as f32))
            }
            WindowEvent::MouseInput { state, button, .. } => self.mouse_input(keys::button(button), state.is_pressed()),
            WindowEvent::MouseWheel { delta, .. } => self.wheel(delta),
            // A drag goes on outside the window, where winit still reports
            // its moves and its release; the leave waits for that.
            WindowEvent::CursorLeft { .. } => {
                if self.held.leave() {
                    self.input(EventKind::PointerLeave);
                }
            }
            WindowEvent::CursorEntered { .. } => self.held.enter(),
            // Whatever took the focus may have taken the pointer, and the
            // release with it, so a drag is abandoned rather than left held.
            WindowEvent::Focused(false) => {
                if self.held.blur() {
                    self.panning = false;
                    self.input(EventKind::PointerLeave);
                    self.redraw_later();
                }
            }
            WindowEvent::ModifiersChanged(m) => self.mods = keys::modifiers(m.state()),
            WindowEvent::KeyboardInput { event, .. } => self.keyboard(event_loop, &event),
            WindowEvent::Resized(size) => {
                let state = self.state.as_mut().expect("checked");
                state.swapchain.resize(size.width, size.height);
                state.refresh_display(self.args.sdr);
            }
            // Moving is how the window reaches a different display, and on
            // Windows it is also the only notice a Win32 program gets that
            // the HDR configuration may have changed. Neither event fires for
            // the brightness slider alone -- Microsoft's answer to that is to
            // poll `IDXGIFactory1::IsCurrent` every frame, which wgpu does
            // not expose. The slider moves rarely; the window moving between
            // a laptop panel and an external monitor does not.
            WindowEvent::Moved(_) | WindowEvent::ScaleFactorChanged { .. } => {
                self.state.as_mut().expect("checked").refresh_display(self.args.sdr);
            }
            WindowEvent::RedrawRequested => self.redraw(event_loop),
            _ => {}
        }
    }
}
