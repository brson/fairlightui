//! An app on a thread of its own: its scenes built there, drawn here.
//!
//! [`Editor`](crate::Editor) does everything on one thread, so a scene that
//! takes 15 ms to build is a 15 ms frame, and a transition or a scroll in
//! flight stops for it. A [`Front`] is the same editor cut in two along the
//! line the toolkit already draws between building and composing:
//!
//! - The **build thread** owns the [`App`] and the shaper it measures with.
//!   It applies intents, tells the app the pointer, focus, scheme and window,
//!   evaluates and lays out a scene when something it is built from changed,
//!   and keeps the app's own timers: [`App::next_frame`], and [`App::wake`]
//!   when one comes due.
//! - The **frame thread** -- the window's, where its events arrive -- owns
//!   the [`Pane`]: the router, which hit-tests the scene last built and
//!   scrolls without building; the animator, which springs towards it; and
//!   the glyphs. It draws and presents.
//!
//! Between them go messages one way and finished scenes the other. A scene
//! is published to a slot that holds one, and the build thread builds no
//! other until the frame thread has taken it, so a scene asking to be built
//! every frame is built once a frame, each while the one before it is drawn.
//! The build thread says a scene is ready through the host's `wake`, which
//! asks the window system for a frame.
//!
//! The app is made on the build thread, by a closure the host hands over,
//! since a document is not `Send`.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::rc::Rc;
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use web_time::Instant;

use fairlightui_core::edit::TextEdit;
use fairlightui_core::fit::Fit;
use fairlightui_core::geom::Size;
use fairlightui_core::interact::{Event, KeyPress};
use fairlightui_core::node::{Edges, Id};
use fairlightui_core::source::SourceEdit;
use fairlightui_core::ui::{Action, Clipboard, LocalClipboard};
use fairlightui_gpu::{Renderer, Target};

use crate::{App, Built, Notice, Pane, Scene, Scheme, seen};

/// The frame thread's half of an app built on a thread of its own.
///
/// Fed input like an [`Editor`](crate::Editor), told the scheme, window and
/// insets like one, and asked to [`take`](Self::take) the newest scene
/// before each frame. Dropping it stops the build thread, and the app with
/// it.
pub struct Front {
    pub pane: Pane,
    /// Where cut and copied text goes and pasted text comes from. One of the
    /// front's own until a host gives it the system's.
    pub clipboard: Box<dyn Clipboard>,
    scene: Option<Arc<Scene>>,
    title: String,
    to: Option<Sender<Msg>>,
    shared: Arc<Shared>,
    told: Told,
    /// How many edits have been sent with [`rewrite`](Self::rewrite).
    rewrites: u64,
    /// How many of them the scene taken last was built after.
    drawn_rewrites: u64,
    thread: Option<JoinHandle<()>>,
}

/// What the build thread was last told, so as not to tell it again.
#[derive(Default)]
struct Told {
    pointer: (Option<Id>, Vec<Id>),
    edits: u64,
    scheme: Option<Scheme>,
    window: Option<Size>,
    inset: Edges,
}

/// What the frame thread tells the build thread.
enum Msg {
    Apply(Vec<Action>),
    Pointer((Option<Id>, Vec<Id>)),
    Focus(u64, Option<(Id, TextEdit)>),
    Scheme(Scheme),
    Window(Size),
    Inset(Edges),
    /// Build again, as a frame asked for now would.
    Again,
    /// Ask the app when it next wants a frame: something woke the window.
    Poll,
    /// The scene published was taken, so another can be built.
    Taken,
    Sources(bool),
    Rewrite(SourceEdit),
}

/// A scene built and not yet taken.
struct Fresh {
    scene: Arc<Scene>,
    /// Of a new generation, which the animator snaps to.
    snap: bool,
    /// How long it took to build.
    took: Duration,
    /// How many edits the app had been asked to make before it was built.
    rewrites: u64,
}

/// The slot a scene is published to.
#[derive(Default)]
struct Slot {
    fresh: Option<Fresh>,
    /// The build thread has stopped, which with the front still holding it
    /// is a panic.
    gone: bool,
}

#[derive(Default)]
struct Shared {
    slot: Mutex<Slot>,
    ready: Condvar,
}

impl Shared {
    fn lock(&self) -> std::sync::MutexGuard<'_, Slot> {
        self.slot.lock().expect("the scene slot")
    }
}

/// Says the build thread has stopped when it does, however it does, so a
/// frame thread waiting on a scene is not left waiting.
struct Leaving {
    shared: Arc<Shared>,
    wake: Rc<dyn Fn()>,
}

impl Drop for Leaving {
    fn drop(&mut self) {
        // Poisoned is a panic elsewhere holding the lock, which is no
        // reason not to say this one has stopped.
        self.shared.slot.lock().unwrap_or_else(|e| e.into_inner()).gone = true;
        self.shared.ready.notify_all();
        (self.wake)();
    }
}

/// What a front was told by an input event.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Routed {
    /// Anything changed: an intent, the hover or press, a scroll, a text
    /// field's focus or caret. A scene comes for all but the scroll.
    pub changed: bool,
    /// What is drawn changed without a scene being built, which is a
    /// scroll: the host should draw a frame for it now.
    pub redraw: bool,
}

impl Front {
    /// Start a thread for an app, make it there with `make`, and return once
    /// it is made, without waiting for a scene.
    ///
    /// `start` is the clock both threads count `t` from, and `scheme` the
    /// one the app is told before its first scene. `wake` is called on
    /// the build thread whenever a scene is ready to take, and must ask the
    /// window system for a frame; `say` hears each notice the app has, on
    /// the build thread, after each scene built and each change of scheme.
    pub fn spawn<A: App + 'static>(
        make: impl FnOnce() -> A + Send + 'static,
        start: Instant,
        scheme: Scheme,
        wake: impl Fn() + Send + 'static,
        say: impl Fn(&Notice) + Send + 'static,
    ) -> Front {
        let shared = Arc::new(Shared::default());
        let (to, from) = mpsc::channel();
        let (made, title) = mpsc::sync_channel(0);
        let thread = std::thread::Builder::new()
            .name("fairlightui build".into())
            .spawn({
                let shared = shared.clone();
                move || {
                    let _leaving = Leaving { shared: shared.clone(), wake: Rc::new(wake) };
                    let app = make();
                    made.send(app.title().to_string()).expect("the front waits for the title");
                    let mut back = Back::new(app, start, shared, _leaving.wake.clone(), Box::new(say));
                    back.hear(Msg::Scheme(scheme));
                    back.serve(from);
                }
            })
            .expect("spawn the build thread");
        let title = title.recv().expect("the app was not made");
        Front {
            pane: Pane::new(),
            clipboard: Box::new(LocalClipboard::default()),
            scene: None,
            title,
            to: Some(to),
            shared,
            told: Told { scheme: Some(scheme), ..Told::default() },
            rewrites: 0,
            drawn_rewrites: 0,
            thread: Some(thread),
        }
    }

    /// The app's title, as it was when it was made.
    pub fn title(&self) -> &str {
        &self.title
    }

    /// The scene taken last, once there is one.
    pub fn scene(&self) -> Option<&Scene> {
        self.scene.as_deref()
    }

    /// The scene taken last and the pane that draws it, apart, so the pane
    /// can draw the scene.
    pub fn drawing(&mut self) -> (Option<&Scene>, &mut Pane) {
        (self.scene.as_deref(), &mut self.pane)
    }

    /// Take the newest scene built, if there is one this front has not
    /// taken, and say how long it took to build.
    ///
    /// Before each frame. Taking it is what lets the build thread build the
    /// next, while this one is drawn.
    pub fn take(&mut self) -> Option<Duration> {
        let fresh = {
            let mut slot = self.shared.lock();
            assert!(!slot.gone || slot.fresh.is_some(), "the build thread stopped");
            slot.fresh.take()
        };
        fresh.map(|f| self.adopt(f))
    }

    /// Wait for a scene and take it, unless one has been taken already.
    ///
    /// For a host that cannot open its window before it knows the scene's
    /// size.
    pub fn wait(&mut self) -> Option<Duration> {
        if self.scene.is_some() {
            return self.take();
        }
        let fresh = {
            let slot = self.shared.lock();
            let mut slot = self
                .shared
                .ready
                .wait_while(slot, |s| s.fresh.is_none() && !s.gone)
                .expect("the scene slot");
            assert!(slot.fresh.is_some(), "the build thread stopped before its first scene");
            slot.fresh.take().expect("waited for")
        };
        Some(self.adopt(fresh))
    }

    /// Wait until `deadline` for a scene built after every edit sent with
    /// [`rewrite`](Self::rewrite), taking each scene published meanwhile,
    /// and say how many it took and how long they took to build together.
    ///
    /// For the frame drawn just after an edit, so that it shows the edit
    /// rather than leaving it to the frame after, a frame behind the control
    /// that made it. A scene slower to build than `deadline` allows is drawn
    /// when it comes, as any other is. Nothing is waited for when no edit is
    /// outstanding.
    pub fn take_edited(&mut self, deadline: Instant) -> (u32, Duration) {
        let mut took = self.take().map_or((0, Duration::ZERO), |d| (1, d));
        while self.drawn_rewrites < self.rewrites {
            let Some(wait) = deadline.checked_duration_since(Instant::now()) else { break };
            let fresh = {
                let slot = self.shared.lock();
                let (mut slot, _) = self
                    .shared
                    .ready
                    .wait_timeout_while(slot, wait, |s| s.fresh.is_none() && !s.gone)
                    .expect("the scene slot");
                slot.fresh.take()
            };
            // Timed out, or the build thread stopped, which the next take
            // reports.
            let Some(fresh) = fresh else { break };
            took.0 += 1;
            took.1 += self.adopt(fresh);
        }
        took
    }

    fn adopt(&mut self, fresh: Fresh) -> Duration {
        if fresh.snap {
            self.pane.animator.snap_next();
        }
        self.drawn_rewrites = fresh.rewrites;
        self.scene = Some(fresh.scene);
        self.send(Msg::Taken);
        fresh.took
    }

    /// Tell the app which scheme to draw in, if that is not what it was last
    /// told, and say whether it was.
    pub fn scheme(&mut self, scheme: Scheme) -> bool {
        if self.told.scheme == Some(scheme) {
            return false;
        }
        self.told.scheme = Some(scheme);
        self.send(Msg::Scheme(scheme));
        true
    }

    /// Tell the app the area the scene is drawn in, in the scene's pixels,
    /// if that is not what it was last told, and say whether it was.
    pub fn window(&mut self, window: Size) -> bool {
        if self.told.window == Some(window) {
            return false;
        }
        self.told.window = Some(window);
        self.send(Msg::Window(window));
        true
    }

    /// Tell the app the window's insets, in the scene's pixels, if they are
    /// not what it was last told, and say whether they were.
    pub fn inset(&mut self, inset: Edges) -> bool {
        if self.told.inset == inset {
            return false;
        }
        self.told.inset = inset;
        self.send(Msg::Inset(inset));
        true
    }

    /// Route one input event, and send the app whatever intents it produced
    /// and whatever it changed of the pointer and focus.
    pub fn input(&mut self, event: Event) -> Routed {
        // Nothing has been drawn, so there is nothing to hit. Not an error: a
        // pointer can be inside the window before the first frame.
        let Some(scene) = self.scene.as_ref() else { return Routed::default() };
        let before = seen(&self.pane.ui);
        let actions = self.pane.ui.event(event, &scene.display);
        let after = seen(&self.pane.ui);
        let acted = self.acted(actions);
        Routed { changed: acted || after != before, redraw: after.2 != before.2 }
    }

    /// A key pressed, for the text field that has the keyboard, and say
    /// whether it changed anything. What the key types comes to
    /// [`text`](Self::text).
    pub fn key(&mut self, press: KeyPress) -> bool {
        let Some(scene) = self.scene.as_ref() else { return false };
        let before = self.pane.ui.edits();
        let actions = self.pane.ui.key(press, &scene.display, &mut *self.clipboard);
        self.acted(actions) || self.pane.ui.edits() != before
    }

    /// Text typed into the field that has the keyboard, and say whether it
    /// changed anything.
    pub fn text(&mut self, text: &str) -> bool {
        let before = self.pane.ui.edits();
        let actions = self.pane.ui.text(text);
        self.acted(actions) || self.pane.ui.edits() != before
    }

    /// Whether a text field has the keyboard, so a host knows whether keys
    /// are the field's or its own.
    pub fn typing(&self) -> bool {
        self.pane.ui.focused().is_some()
    }

    /// Send `actions`, and the pointer and focus if they changed, and say
    /// whether there were any actions.
    fn acted(&mut self, actions: Vec<Action>) -> bool {
        let acted = !actions.is_empty();
        if acted {
            self.send(Msg::Apply(actions));
        }
        let pointer = self.pane.pointer();
        if pointer != self.told.pointer {
            self.told.pointer = pointer.clone();
            self.send(Msg::Pointer(pointer));
        }
        let edits = self.pane.ui.edits();
        if edits != self.told.edits {
            self.told.edits = edits;
            let focused = self.pane.ui.focused().map(|(id, edit)| (id, edit.clone()));
            self.send(Msg::Focus(edits, focused));
        }
        acted
    }

    /// Ask the app when it next wants a scene, because something it cannot
    /// see -- a host's automation, a preset -- may have changed.
    pub fn poll(&mut self) {
        self.send(Msg::Poll);
    }

    /// Build the scene again, as a frame asked for now would, for a host
    /// that wants frames of its own: a timing run, a count of frames.
    pub fn again(&mut self) {
        self.send(Msg::Again);
    }

    /// Ask the app to say where each scene's finishes were written, or to
    /// stop; see [`App::sources`].
    pub fn sources(&mut self, on: bool) {
        self.send(Msg::Sources(on));
    }

    /// Ask the app to make an edit to its source; see [`App::rewrite`].
    pub fn rewrite(&mut self, edit: SourceEdit) {
        self.rewrites += 1;
        self.send(Msg::Rewrite(edit));
    }

    /// Draw the scene last taken into `target`: see [`Pane::draw_sdr`].
    pub fn draw_sdr(&mut self, renderer: &mut Renderer, target: &Target, size: (u32, u32), t: f64, fit: Fit) -> bool {
        let scene = self.scene.as_ref().expect("a scene is taken before it is drawn");
        self.pane.draw_sdr(scene, renderer, target, size, t, fit)
    }

    fn send(&self, msg: Msg) {
        let to = self.to.as_ref().expect("sent to until dropped");
        // Gone is a panic on the build thread, which the next take reports.
        let _ = to.send(msg);
    }
}

impl Drop for Front {
    /// Stop the build thread and wait for it, so the app is dropped before
    /// whatever outlives the front.
    fn drop(&mut self) {
        self.to = None;
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
            && !std::thread::panicking()
        {
            panic!("the build thread panicked");
        }
    }
}

/// The build thread's half: the app, what it measures with, and what has
/// been built.
struct Back<A: App> {
    app: A,
    metrics: fairlightui_text::Shaper,
    built: Built,
    /// How many edits the app has been asked to make.
    rewrites: u64,
    start: Instant,
    pointer: (Option<Id>, Vec<Id>),
    focus: (u64, Option<(Id, TextEdit)>),
    shared: Arc<Shared>,
    wake: Rc<dyn Fn()>,
    say: Box<dyn Fn(&Notice)>,
}

impl<A: App> Back<A> {
    fn new(
        app: A,
        start: Instant,
        shared: Arc<Shared>,
        wake: Rc<dyn Fn()>,
        say: Box<dyn Fn(&Notice)>,
    ) -> Self {
        Back {
            app,
            metrics: fairlightui_text::bundled::shaper(),
            built: Built::default(),
            rewrites: 0,
            start,
            pointer: (None, Vec::new()),
            focus: (0, None),
            shared,
            wake,
            say,
        }
    }

    /// Build whenever something asks, until the front is dropped.
    ///
    /// Each turn takes every message waiting, builds if anything the scene
    /// is built from changed and the last scene was taken, and then waits:
    /// for a message, or for the time the app asked to be built at.
    fn serve(mut self, from: Receiver<Msg>) {
        loop {
            while let Ok(msg) = from.try_recv() {
                self.hear(msg);
            }
            let pending = self.shared.lock().fresh.is_some();
            if !pending {
                self.build();
            }
            let msg = match self.built.asked {
                // Nothing can be built until the frame thread takes the scene
                // waiting, which it says.
                _ if pending => from.recv().map_err(|_| RecvTimeoutError::Disconnected),
                Some(at) => {
                    let now = Instant::now();
                    match at.checked_duration_since(now) {
                        Some(wait) if !wait.is_zero() => from.recv_timeout(wait),
                        // Due already: built at the top of the next turn.
                        _ => continue,
                    }
                }
                None => from.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            match msg {
                Ok(msg) => self.hear(msg),
                Err(RecvTimeoutError::Timeout) => {
                    // An `After` come due. If the app has nothing new, it is
                    // put back by the same wait and nothing is built.
                    self.built.woken(&self.app, Instant::now());
                }
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    fn t(&self) -> f64 {
        self.start.elapsed().as_secs_f64()
    }

    fn hear(&mut self, msg: Msg) {
        match msg {
            Msg::Apply(actions) => {
                self.built.applied(&mut self.app, actions);
            }
            Msg::Pointer(pointer) => self.pointer = pointer,
            Msg::Focus(edits, focused) => self.focus = (edits, focused),
            Msg::Scheme(scheme) => {
                self.built.scheme(&mut self.app, scheme);
                self.say();
            }
            Msg::Window(window) => {
                self.built.window(&mut self.app, window);
            }
            Msg::Inset(inset) => {
                self.built.inset(&mut self.app, inset);
            }
            Msg::Again => self.built.ask(Instant::now()),
            Msg::Sources(on) => {
                self.app.sources(on);
                self.built.ask(Instant::now());
            }
            Msg::Rewrite(edit) => {
                self.rewrites += 1;
                self.app.rewrite(edit);
                self.built.ask(Instant::now());
            }
            Msg::Poll | Msg::Taken => {
                self.built.schedule(&self.app, self.t(), Instant::now());
            }
        }
    }

    /// Build if anything the scene is built from changed, publish it, and
    /// ask the app when it next wants one.
    fn build(&mut self) {
        let began = Instant::now();
        let t = self.t();
        let focused = self.focus.1.as_ref().map(|(id, edit)| (*id, edit));
        let Some(snap) =
            self.built.build(&mut self.app, &mut self.metrics, t, began, &self.pointer, (self.focus.0, focused))
        else {
            return;
        };
        let scene = self.built.scene.clone().expect("just built");
        let took = began.elapsed();
        // Said before it is drawn, so a frame is never ahead of its notices.
        self.say();
        self.shared.lock().fresh = Some(Fresh { scene, snap, took, rewrites: self.rewrites });
        self.shared.ready.notify_all();
        (self.wake)();
        self.built.schedule(&self.app, t, Instant::now());
    }

    fn say(&self) {
        for notice in self.app.notices() {
            (self.say)(&notice);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::NextFrame;
    use fairlightui_core::build::Builder;
    use fairlightui_core::window::DevicePoint;
    use fairlightui_core::interact::{Button, EventKind};
    use fairlightui_core::layout;
    use fairlightui_core::lighting::Lighting;
    use fairlightui_core::material::MaterialTable;
    use fairlightui_core::node::{Node, Style};
    use fairlightui_core::paint_kind::Albedo;
    use fairlightui_core::semantics::{Actions, Role, Semantics};
    use fairlightui_core::text::TextMeasure;
    use std::sync::atomic::{AtomicUsize, Ordering};

    const BUTTON: Id = Id::new("button");

    /// A button that counts its presses into its colour, and the scenes it
    /// built. Holds an `Rc`, so it can only be made where it is used.
    struct Counter {
        presses: u32,
        hovered: bool,
        built: Arc<AtomicUsize>,
        next: NextFrame,
        _local: Rc<()>,
    }

    impl App for Counter {
        fn scene(&self, _t: f64, metrics: &mut dyn TextMeasure) -> Scene {
            self.built.fetch_add(1, Ordering::SeqCst);
            let mut b = Builder::new();
            let shade = 0x101010 * (self.presses % 8) + if self.hovered { 0x080808 } else { 0 };
            let tree = b.build(Node::fill(Style::stack().fill(), Albedo::hex(0x343434)), |b| {
                b.leaf(
                    Node::rounded(Style::stack().at(0.0, 0.0).size(100.0, 100.0), Albedo::hex(shade), 8.0)
                        .id(BUTTON)
                        .semantics(Semantics::new(Role::Button).label("GO").actions(Actions::ACTIVATE)),
                );
            });
            let layout = layout::solve(tree, Size::new(200.0, 200.0), metrics);
            Scene::new(fairlightui_core::display::flatten(tree, &layout), MaterialTable::new(), Lighting::STUDIO)
        }

        fn apply(&mut self, action: Action) {
            if let Action::Activate { id: BUTTON } = action {
                self.presses += 1;
            }
        }

        fn pointer(&mut self, hover: Option<Id>, _pressed: &[Id]) {
            self.hovered = hover == Some(BUTTON);
        }

        fn scheme(&mut self, _scheme: Scheme) {}

        fn title(&self) -> &str {
            "counter"
        }

        fn next_frame(&self, _t: f64) -> NextFrame {
            self.next
        }
    }

    /// A front on a counter, woken through a channel the test reads.
    fn front(next: NextFrame) -> (Front, Arc<AtomicUsize>, Receiver<()>) {
        let built = Arc::new(AtomicUsize::new(0));
        let (woke, wakes) = mpsc::channel();
        let front = Front::spawn(
            {
                let built = built.clone();
                move || Counter { presses: 0, hovered: false, built, next, _local: Rc::new(()) }
            },
            Instant::now(),
            Scheme::Dark,
            // The test may be done listening.
            move || {
                let _ = woke.send(());
            },
            |_| {},
        );
        (front, built, wakes)
    }

    fn at(kind: EventKind) -> Event {
        Event::new(kind, DevicePoint::new(50.0, 50.0), 0.0)
    }

    const SOON: Duration = Duration::from_secs(5);

    #[test]
    fn an_app_that_cannot_move_is_made_on_its_thread_and_titled() {
        let (mut front, _, _) = front(NextFrame::Idle);
        assert_eq!(front.title(), "counter");
        assert!(front.wait().is_some());
        assert!(front.scene().is_some());
    }

    #[test]
    fn a_press_is_built_on_the_other_thread_and_woken_for() {
        let (mut front, built, wakes) = front(NextFrame::Idle);
        front.wait();
        wakes.recv_timeout(SOON).expect("woken for the first scene");
        assert_eq!(built.load(Ordering::SeqCst), 1);

        assert!(front.input(at(EventKind::PointerMove)).changed, "the hover changed nothing");
        wakes.recv_timeout(SOON).expect("woken for the hovered scene");
        assert!(front.take().is_some());
        assert!(front.input(at(EventKind::PointerDown(Button::Left))).changed);
        wakes.recv_timeout(SOON).expect("woken for the pressed scene");
        assert!(front.take().is_some());
        let up = front.input(at(EventKind::PointerUp(Button::Left)));
        assert!(up.changed && !up.redraw, "a press is not a scroll");
        wakes.recv_timeout(SOON).expect("woken for the activated scene");
        assert!(front.take().is_some());
        assert_eq!(built.load(Ordering::SeqCst), 4);
    }

    #[test]
    fn a_scene_asked_for_every_frame_is_built_once_a_frame() {
        let (mut front, built, wakes) = front(NextFrame::Now);
        front.wait();
        // Not taken: the build thread waits for it rather than building on.
        wakes.recv_timeout(SOON).expect("woken");
        wakes.recv_timeout(SOON).expect("woken for the second scene");
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(built.load(Ordering::SeqCst), 2, "built ahead of the frames taking them");
        for _ in 0..3 {
            assert!(front.take().is_some());
            wakes.recv_timeout(SOON).expect("woken");
        }
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(built.load(Ordering::SeqCst), 5);
    }

    fn edit() -> SourceEdit {
        SourceEdit { file: "none.fui".into(), start: 0, end: 0, was: "".into(), now: String::new() }
    }

    #[test]
    fn a_frame_after_an_edit_waits_for_the_scene_that_made_it() {
        let (mut front, built, wakes) = front(NextFrame::Idle);
        front.wait();
        wakes.recv_timeout(SOON).expect("woken for the first scene");
        assert_eq!(front.take_edited(Instant::now() + SOON).0, 0, "nothing to take and nothing to wait for");

        front.rewrite(edit());
        let (taken, _) = front.take_edited(Instant::now() + SOON);
        assert_eq!(taken, 1);
        assert_eq!(built.load(Ordering::SeqCst), 2);
    }

    /// A scene built before the edit and not yet taken is taken, and the
    /// one after it waited for, rather than drawing the one before.
    #[test]
    fn a_scene_from_before_the_edit_is_taken_and_the_next_waited_for() {
        let (mut front, built, wakes) = front(NextFrame::Idle);
        front.wait();
        wakes.recv_timeout(SOON).expect("woken for the first scene");
        assert!(front.input(at(EventKind::PointerMove)).changed);
        wakes.recv_timeout(SOON).expect("woken for the hovered scene");

        front.rewrite(edit());
        let (taken, _) = front.take_edited(Instant::now() + SOON);
        assert_eq!(taken, 2, "drew the scene from before the edit");
        assert_eq!(built.load(Ordering::SeqCst), 3);
    }

    #[test]
    fn a_frame_waits_no_longer_than_its_deadline() {
        let (mut front, _, wakes) = front(NextFrame::Idle);
        front.wait();
        wakes.recv_timeout(SOON).expect("woken for the first scene");
        assert!(front.input(at(EventKind::PointerMove)).changed);
        wakes.recv_timeout(SOON).expect("woken for the hovered scene");
        // The edit is sent after the deadline has passed, so the scene from
        // before it is all there is to take.
        front.rewrite(edit());
        assert_eq!(front.take_edited(Instant::now()).0, 1);
    }

    #[test]
    fn after_builds_when_its_time_comes() {
        let (mut front, built, wakes) = front(NextFrame::After(Duration::from_millis(30)));
        front.wait();
        wakes.recv_timeout(SOON).expect("woken");
        let began = std::time::Instant::now();
        wakes.recv_timeout(SOON).expect("woken when the time came");
        assert!(began.elapsed() >= Duration::from_millis(20), "built early, at {:?}", began.elapsed());
        assert_eq!(built.load(Ordering::SeqCst), 2);
        assert!(front.take().is_some());
    }
}
