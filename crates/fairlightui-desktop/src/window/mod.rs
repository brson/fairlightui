//! An app's scene in a window, with chrome around it when the host was
//! dressed with any.
//!
//! The app builds its scenes on a thread of its own, behind a [`Front`]; the
//! window's thread routes input to it and draws what it last built. Chrome
//! -- a viewer's panels -- is apps of its own, on threads of their own:
//! [`Layers`](fairlightui_host::layers::Layers) over the app's scene, which
//! the window places as their scenes anchor, draws bottom first, and routes
//! the pointer to from the top down, without knowing which is which. What
//! they are, and where the scene goes among them, is the
//! [`Chrome`]'s business.

mod keys;
mod monitor;
mod present;
mod stats;

use std::sync::Arc;

use fairlightui_core::fit::Fit;
use fairlightui_core::geom::Size;
use fairlightui_core::interact::{Button, Event, EventKind, KeyPress, Modifiers, Pointer};
use fairlightui_core::semantics::Cursor;
use fairlightui_core::window::{DevicePoint, DeviceRect, DeviceSize, LogicalSize, ScaleFactor};
use fairlightui_gpu::View;
use fairlightui_host::hold::Hold;
use fairlightui_host::layers::{Target, route};
use fairlightui_host::{Front, Held, Link};
use web_time::Instant;
use winit::application::ApplicationHandler;
use winit::event::{KeyEvent, MouseScrollDelta, StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{CursorIcon, Theme, Window, WindowId};

use crate::{App, Args, Placement, Scheme};

use keys::Shortcut;
use monitor::Opening;
use crate::{Dress, Dressing};
use fairlightui_core::lighting::Lighting;
use fairlightui_host::chrome::Chrome;
use fairlightui_host::layers::Drawing;
use present::State;
use stats::{Stages, Startup};

/// What the app's thread and the chrome's wake the event loop with: a scene
/// is ready.
pub struct Built;


/// Run the app `make` makes in a window, building its scenes on a thread of
/// its own, dressed with `dress`.
pub fn run<A: App + 'static>(args: Args, make: impl FnOnce(Link) -> A + Send + 'static, mut dress: Dress) {
    let event_loop = EventLoop::<Built>::with_user_event().build().expect("event loop");
    event_loop.set_control_flow(ControlFlow::Wait);
    let proxy = event_loop.create_proxy();
    let start = Instant::now();
    // A scene that fills the window is laid out in what `--size` asks for
    // until the window opens and says again.
    let window = args.window();
    let text_scale = args.window_text_scale();
    let wake_chrome = {
        let proxy = proxy.clone();
        move || {
            let _ = proxy.send_event(Built);
        }
    };
    let mut front = Front::spawn(
        move |link| {
            let mut app = make(link);
            if let Some(window) = window {
                app.window(Some(window));
            }
            app
        },
        start,
        args.scheme.unwrap_or_default(),
        text_scale,
        // Closed is the window going, and with it the need for frames.
        move || {
            let _ = proxy.send_event(Built);
        },
        |notice| eprint!("{notice}"),
    );
    // Made while the app builds its first scene rather than after it.
    let chrome = dress.chrome.take().map(|make| {
        make(Dressing {
            viewed: &mut front,
            start,
            scheme: args.scheme.unwrap_or_default(),
            text_scale,
            wake: Box::new(wake_chrome),
        })
    });
    // The first scene decides how big the window opens.
    front.wait();
    let mut host = Host {
        args,
        front,
        chrome,
        relight: dress.relight,
        state: None,
        start,
        cursor: DevicePoint::ZERO,
        mods: Modifiers::default(),
        over: None,
        held: Held::new(),
        panning: false,
        system: None,
        sources: false,
        cursor_icon: CursorIcon::Default,
        min_window: None,
        startup: Some(Startup::new()),
        stages: Stages::new(),
        drawn: 0,
        hold: Hold::default(),
        answering: false,
        text_scale,
    };
    event_loop.run_app(&mut host).expect("run");
}

struct Host {
    args: Args,
    /// The app, on a thread of its own, and what routes input to it and
    /// draws its scenes here.
    front: Front,
    /// What the host draws around the app's scene, which places it, when it
    /// was dressed with any.
    ///
    /// Without it the whole window is the scene and resizing rescales it.
    chrome: Option<Box<dyn Chrome>>,
    /// What the scene is lit by, from its own, where there is no chrome to
    /// say.
    ///
    /// Only read where there is no chrome, which answers for itself, and
    /// has to, or its controls would be fighting this every frame.
    relight: Option<Box<dyn Fn(Lighting) -> Lighting>>,
    state: Option<State>,
    start: Instant,
    /// Where the pointer is, as winit reports it.
    cursor: DevicePoint,
    mods: Modifiers,
    /// Which scene the pointer was last over, so the one it left can be told
    /// when it crosses.
    over: Option<Target>,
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
    /// What a frame is held for, the app's scene or a layer's; see
    /// [`Host::hold`].
    hold: Hold<Target>,
    /// The chrome was asked for something since the last frame, so the
    /// frame shows its answer.
    answering: bool,
    /// The reader's text scale, as the flags or the system say: what the
    /// app is drawn at unless the chrome says otherwise.
    text_scale: f32,
}

/// The window in logical pixels, and how many device pixels each is.
///
/// The space the chrome is laid out in and the cursor is reasoned about in.
/// Winit reports the cursor in device pixels, so everything the chrome is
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

    /// Tell the scene and the chrome which scheme is in force: the chrome's
    /// choice where there is chrome, and otherwise the flag; failing either,
    /// the window system's.
    ///
    /// A system that says nothing gets the default.
    ///
    /// Called after anything that may have changed it. Saying the same
    /// scheme again costs nothing, since a document that is already in it
    /// does nothing.
    fn choose_scheme(&mut self) {
        let chosen = match &self.chrome {
            Some(c) => c.scheme(),
            None => self.args.scheme,
        };
        let scheme = chosen.unwrap_or(match self.system {
            Some(Theme::Light) => Scheme::Light,
            Some(Theme::Dark) => Scheme::Dark,
            None => Scheme::default(),
        });
        self.front.scheme(scheme);
        if let Some(c) = self.chrome.as_mut() {
            c.set_scheme(scheme);
        }
    }

    /// Tell the scene the text scale in force: the chrome's choice where it
    /// made one, and otherwise the host's.
    ///
    /// Called after anything that may have changed it; the same one again
    /// is not sent.
    fn choose_text_scale(&mut self) {
        let chosen = self.chrome.as_ref().and_then(|c| c.text_scale());
        self.front.text_scale(chosen.unwrap_or(self.text_scale));
    }

    /// Ask the system for its text size again, unless the flags fixed one:
    /// the reader may have changed it while another window had the focus,
    /// which is when it is changed, in the system's settings.
    ///
    /// Asked on the focus rather than told by each system's own notice of
    /// a change, which every system has a different way of sending.
    fn follow_text_scale(&mut self) {
        if self.args.text_scale.is_some() {
            return;
        }
        let said = crate::system::text_scale().unwrap_or(1.0);
        if said == self.text_scale {
            return;
        }
        self.text_scale = said;
        if let Some(c) = self.chrome.as_mut() {
            c.set_host_text_scale(said);
        }
        self.choose_text_scale();
        self.redraw_later();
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
        let changed = self.route(kind);
        self.show_cursor();
        changed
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
        let to = match &self.chrome {
            None => Some(Target::Scene),
            Some(c) => {
                let layers = c.layers();
                let grab = layers.grab().map(Target::Layer);
                let grab = grab.or_else(|| self.front.pane.ui.active().map(|_| Target::Scene));
                let at = ev.pos.to_logical(unit);
                route(layers.canvas(logical), at, layers.hit(ev.pos), grab, layers.strip(at))
            }
        };

        // Tell the side losing the pointer, or its hover stays lit on a
        // control the pointer left. `Ui::leave` also cancels a grab, which is
        // another reason the grab is asked first: a side holding one is never
        // the side losing the pointer.
        let mut changed = false;
        if to != self.over {
            let leave = Event { kind: EventKind::PointerLeave, ..ev };
            if let Some(over) = self.over {
                changed |= self.target(over).input(leave).redraw;
            }
            self.over = to;
        }
        let Some(to) = to else { return changed };

        // A press on one scene lets the keyboard go on every other, as a
        // press on one control lets it go on the others in one scene.
        if let EventKind::PointerDown(_) = kind {
            if to != Target::Scene {
                changed |= self.front.let_go_of_keyboard();
            }
            if let Some(c) = &mut self.chrome {
                for (i, front) in c.layers_mut().fronts_mut() {
                    if to != Target::Layer(i) {
                        changed |= front.let_go_of_keyboard();
                    }
                }
            }
        }

        // A click on a scene another app is taking the clicks of is that
        // app's, and the scene's router never sees it.
        let front = self.target(to);
        if kind == EventKind::PointerDown(Button::Left) && front.captured() {
            front.click(ev.pos);
            return true;
        }
        changed |= front.input(ev).redraw;
        changed
    }

    /// The front of the scene `to` is.
    fn target_ref(&self, to: Target) -> &Front {
        match to {
            Target::Scene => &self.front,
            Target::Layer(i) => self.chrome.as_ref().expect("routed to a layer").layers().front(i),
        }
    }

    /// The front of the scene `to` is.
    fn target(&mut self, to: Target) -> &mut Front {
        match to {
            Target::Scene => &mut self.front,
            Target::Layer(i) => self.chrome.as_mut().expect("routed to a layer").layers_mut().front_mut(i),
        }
    }

    /// Show the cursor of whatever the pointer was last routed to: a
    /// control's own, or a crosshair over the scene where a click picks.
    fn show_cursor(&mut self) {
        let Some(state) = self.state.as_ref() else { return };
        let icon = match self.over {
            None => CursorIcon::Default,
            Some(to) if self.target_ref(to).captured() => CursorIcon::Crosshair,
            Some(to) => {
                let front = self.target_ref(to);
                let cursor = front.scene().map_or(Cursor::Arrow, |s| front.pane.ui.cursor(&s.display));
                keys::cursor_icon(cursor)
            }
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
            if let (Some(state), Some(c)) = (self.state.as_ref(), self.chrome.as_mut()) {
                let (logical, unit) = logical(state);
                c.pan(was.to_logical(unit), to.to_logical(unit), natural, logical);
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
            && let (Some(state), Some(c)) = (self.state.as_ref(), self.chrome.as_ref())
        {
            if pressed && c.layers().grab().is_none() && self.front.pane.ui.active().is_none() {
                let (logical, unit) = logical(state);
                if c.layers().canvas(logical).contains(self.cursor.to_logical(unit)) {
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
        let (Some(state), Some(c)) = (self.state.as_ref(), self.chrome.as_mut()) else { return false };
        let (logical, unit) = logical(state);
        if dy == 0.0 || !c.layers().canvas(logical).contains(self.cursor.to_logical(unit)) {
            return false;
        }
        c.zoom(dy > 0.0);
        true
    }

    fn keyboard(&mut self, event_loop: &ActiveEventLoop, event: &KeyEvent) {
        if !event.state.is_pressed() {
            return;
        }
        // A field with the keyboard has every key, Escape and Tab and the
        // viewer's letters included, whether it is the scene's or a layer's.
        let typing = match &self.chrome {
            _ if self.front.typing() => Some(Target::Scene),
            Some(c) => c.layers().typing().map(Target::Layer),
            None => None,
        };
        if let Some(to) = typing {
            if self.typed(to, event) {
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
            None => self.chrome_key(event),
        }
    }

    /// A key that is not the host's, offered to the chrome.
    fn chrome_key(&mut self, event: &KeyEvent) {
        let (Some(state), Some(c)) = (self.state.as_ref(), self.chrome.as_mut()) else { return };
        let Some(key) = keys::key_name(&event.logical_key) else { return };
        let (logical, _) = logical(state);
        if c.key(KeyPress { key, mods: self.mods }, natural(&self.front), logical) {
            self.choose_scheme();
            self.choose_text_scale();
        }
    }

    /// A key for the text field that has the keyboard, in the scene `to`
    /// is, and what it types,
    /// and whether either changed anything.
    ///
    /// What a key types is the text winit says it does. With Ctrl held it is
    /// a shortcut and types nothing, whatever a platform reports for it.
    fn typed(&mut self, to: Target, event: &KeyEvent) -> bool {
        let mods = self.mods;
        let front = self.target(to);
        let mut changed = keys::key_name(&event.logical_key).is_some_and(|key| front.key(KeyPress { key, mods }));
        if !mods.ctrl
            && let Some(text) = &event.text
        {
            changed |= front.text(text);
        }
        changed
    }

    /// Take the chrome's newest scenes, and do what it was asked.
    fn take_chrome(&mut self) {
        let (Some(state), Some(c)) = (self.state.as_ref(), self.chrome.as_mut()) else { return };
        let (logical, _) = logical(state);
        if c.take(natural(&self.front), logical) {
            self.answering = true;
            self.choose_scheme();
            self.choose_text_scale();
        }
    }

    /// Whether to hold this frame for a scene that answers something one
    /// scene asked of another -- the app's with a finish slider's edit in
    /// it, the chrome's with what it was asked -- which is drawn
    /// when every fence is reached or at
    /// [`PATIENCE`](fairlightui_host::hold::PATIENCE), whichever is first.
    ///
    /// The first frame is not held but waits for the chrome, since it shows
    /// the window, and a wake would not come until the window was shown.
    /// Nothing else holds a frame: a pan, a key or a resize draws the chrome
    /// as last published.
    fn hold(&mut self, event_loop: &ActiveEventLoop, first: bool) -> bool {
        if first {
            if let Some(c) = self.chrome.as_mut() {
                c.settle();
            }
            return false;
        }
        self.hold.asked(Target::Scene, &mut self.front);
        if let Some(c) = self.chrome.as_mut() {
            for (i, front) in c.layers_mut().fronts_mut() {
                self.hold.asked(Target::Layer(i), front);
            }
        }
        let (front, chrome) = (&self.front, &self.chrome);
        let reached = |to, fence| match to {
            Target::Scene => front.reached(fence),
            Target::Layer(i) => chrome.as_ref().expect("held for a layer").layers().front(i).reached(fence),
        };
        match self.hold.until(Instant::now(), reached) {
            Some(until) => {
                event_loop.set_control_flow(ControlFlow::WaitUntil(until));
                true
            }
            None => {
                event_loop.set_control_flow(ControlFlow::Wait);
                false
            }
        }
    }

    /// Draw a frame: the app's newest scene, placed, and the chrome over it.
    ///
    /// The app's scene and the chrome's were built on threads of their own.
    /// A transition on its way draws again without building anything.
    fn redraw(&mut self, event_loop: &ActiveEventLoop) {
        self.take_chrome();
        let Some(state) = self.state.as_mut() else { return };
        state.resized(self.args.sdr);
        let state = &*state;
        let first = !state.shown;
        let t = self.start.elapsed().as_secs_f64();
        let target = DeviceSize::from_whole(state.swapchain.size());
        let (logical, unit) = logical(state);
        if let Some(c) = self.chrome.as_mut() {
            c.layers_mut().lay_out(logical, unit);
        }

        // What a scene that fills the window is laid out in: the canvas
        // the chrome leaves, or the whole window.
        let area = self.chrome.as_ref().map_or(logical, |c| c.layers().canvas(logical).size());
        self.front.window(area.as_scene());
        let sources = self.chrome.as_ref().is_some_and(|c| c.sources());
        if sources != self.sources {
            self.sources = sources;
            self.front.sources(sources);
        }
        if let Some(took) = self.front.take() {
            self.stages.build += took;
            self.stages.built += 1;
        }

        // Where the scene lands is the chrome's business when there is
        // chrome: it holds the zoom and the pan, and knows how much of the
        // window is canvas. Without it this is the fit the viewer always had,
        // window-sized and centred.
        let natural = natural(&self.front);
        let lighting = self.front.scene().expect("built before the window opened").lighting;
        let (fit, area, lighting, pixels) = match self.chrome.as_mut() {
            Some(c) => {
                // Wider chrome needs a wider window to leave a canvas beside
                // it: a panel opened in a window too small for it grows the
                // window, since a minimum only hinted is not kept by every
                // window system.
                let min = c.min_window();
                if self.min_window != Some(min) {
                    self.min_window = Some(min);
                    let (w, h) = min.whole();
                    state.window.set_min_inner_size(Some(winit::dpi::LogicalSize::new(w, h)));
                    if logical.w < w as f32 || logical.h < h as f32 {
                        let grown = winit::dpi::LogicalSize::new(logical.w.max(w as f32), logical.h.max(h as f32));
                        let _ = state.window.request_inner_size(grown);
                    }
                }
                let placed = c.place(natural, logical, unit, lighting);
                (placed.fit, c.layers().canvas(logical).to_device(unit), placed.lighting, placed.pixels)
            }
            None => (
                Fit::contain(natural, target),
                DeviceRect::from_size(target),
                self.relight.as_ref().map_or(lighting, |f| f(lighting)),
                self.args.pixels,
            ),
        };
        let place = Placement::new(natural, fit, area, pixels);

        if let Some(c) = self.chrome.as_mut() {
            c.placed(unit, place.fit);
            if std::mem::take(&mut self.answering) {
                let (to, fence) = c.answered();
                self.hold.fence(to, fence);
            }
        }
        if self.hold(event_loop, first) {
            return;
        }
        let state = self.state.as_mut().expect("checked");

        // Hit-testing reads the lists as built, which is where things are
        // going; this is only where they are drawn.
        let animating = Instant::now();
        let (scene, pane) = self.front.drawing();
        let scene = scene.expect("built before the window opened");
        pane.ui.set_fit(place.fit);
        let drawn = Drawing {
            list: pane.shown(&scene.display, t),
            materials: &scene.materials,
            lighting,
            fit: place.drawn,
            glyphs: &mut pane.glyphs,
        };
        let overlays = self.chrome.as_mut().map_or_else(Vec::new, |c| c.layers_mut().drawings(t));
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
        if self.front.pane.moving() || self.chrome.as_ref().is_some_and(|c| c.layers().moving()) {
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
        // The scene decides its own half and the chrome adds its furniture,
        // so a scene still opens at the size it was designed for whether or
        // not there are controls beside it.
        let scene = LogicalSize::from_whole(self.args.target(natural(&self.front)));
        let size = self.chrome.as_ref().map_or(scene, |c| c.window(scene));
        let (w, h) = size.whole();
        // Hidden until the first frame is drawn into it, which is the better
        // part of half a second on Windows: an empty window that long reads
        // as a hang. Wayland cannot hide one, and has no need: a window
        // appears there with its first frame anyway.
        let mut attrs = Window::default_attributes()
            .with_visible(false)
            .with_title(self.front.title().to_string())
            .with_inner_size(winit::dpi::LogicalSize::new(w, h));
        if let Some(c) = &self.chrome {
            // Otherwise the chrome can be dragged into a shape it was not
            // laid out for.
            let (mw, mh) = c.min_window().whole();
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
        self.state = Some(State::open(event_loop, window, self.args.sdr, self.args.timing, &mut startup));
        self.startup = Some(startup);
        // Drawn now rather than asked for: Windows sends no paint to a window
        // that is not visible, so a redraw requested would wait for a window
        // that waits for it.
        self.redraw(event_loop);
    }

    /// A frame held for a scene that did not come in time: drawn without
    /// it.
    fn new_events(&mut self, _event_loop: &ActiveEventLoop, cause: StartCause) {
        if let StartCause::ResumeTimeReached { .. } = cause {
            self.redraw_later();
        }
    }

    /// A scene built on the app's thread or the chrome's, ready to draw.
    ///
    /// The chrome's is taken now rather than at the frame, so what one of
    /// its gestures asked for is done as soon as it can be.
    fn user_event(&mut self, _event_loop: &ActiveEventLoop, _built: Built) {
        self.take_chrome();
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
            WindowEvent::Focused(true) => self.follow_text_scale(),
            WindowEvent::Focused(false) => {
                if self.held.blur() {
                    self.panning = false;
                    self.input(EventKind::PointerLeave);
                    self.redraw_later();
                }
            }
            WindowEvent::ModifiersChanged(m) => self.mods = keys::modifiers(m.state()),
            WindowEvent::KeyboardInput { event, .. } => self.keyboard(event_loop, &event),
            WindowEvent::Resized(size) => self.state.as_mut().expect("checked").resize(size.width, size.height),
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
