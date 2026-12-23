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
//!
//! An app that draws several [views](App::views) has a front for each, which
//! a host places, routes to and draws as it would fronts of apps of their
//! own. They share the one build thread: what is sent through any of them
//! goes to the one app, and the scenes built in one turn are published
//! together.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use web_time::Instant;

use fairlightui_core::edit::TextEdit;
use fairlightui_core::fit::Fit;
use fairlightui_core::geom::{Point, Size};
use fairlightui_core::interact::{Event, KeyPress};
use fairlightui_core::node::{Edges, Id};
use fairlightui_core::source::Revision;
use fairlightui_core::ui::{Action, Clipboard, LocalClipboard};
use fairlightui_core::window::DevicePoint;
use fairlightui_gpu::{Renderer, Target};

use crate::layout::Anchor;
use crate::{App, Built, Message, Notice, Pane, Scene, Scheme, seen};

/// The frame thread's half of an app built on a thread of its own.
///
/// Fed input like an [`Editor`](crate::Editor), told the scheme, window and
/// insets like one, and asked to [`take`](Self::take) the newest scene
/// before each frame. Dropping it stops the build thread, and the app with
/// it.
pub struct Front {
    /// Which of the app's views this is.
    view: usize,
    pub pane: Pane,
    /// Where cut and copied text goes and pasted text comes from. One of the
    /// front's own until a host gives it the system's.
    pub clipboard: Box<dyn Clipboard>,
    scene: Option<Arc<Scene>>,
    /// Where the scene taken last asked to go.
    anchor: Anchor,
    title: String,
    run: Arc<Running>,
    /// How many messages have been sent to the build thread, from every
    /// front of the app and through every [`Link`] to it.
    sent: Arc<AtomicU64>,
    /// Who may take the clicks on this app's scene, and whether each is
    /// taking them now; see [`capture`](Self::capture).
    captures: Vec<(Arc<AtomicBool>, Link)>,
    shared: Arc<Shared>,
    told: Told,
    /// How many messages the build thread had heard when it built the
    /// scene taken last.
    drawn_heard: u64,
}

/// The build thread, for as long as any front of the app holds it.
struct Running {
    to: Sender<Msg>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Running {
    /// Stop the build thread and wait for it, so the app is dropped before
    /// whatever outlives its fronts.
    fn drop(&mut self) {
        // Said rather than left to the channel closing, since other apps
        // may hold links to it. Gone is a panic, which the join reports.
        let _ = self.to.send(Msg::Stop);
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
            && !std::thread::panicking()
        {
            panic!("the build thread panicked");
        }
    }
}

/// What the build thread was last told, so as not to tell it again.
#[derive(Default)]
struct Told {
    pointer: (Option<Id>, Vec<Id>),
    edits: u64,
    scheme: Option<Scheme>,
    text_scale: Option<f32>,
    window: Option<Size>,
    inset: Edges,
}

/// What the frame thread tells the build thread.
enum Msg {
    /// What one input event came to, in one message, so the build thread
    /// never builds from half of it: the intents, and the pointer and the
    /// focus if they changed.
    Input {
        view: usize,
        actions: Vec<Action>,
        pointer: Option<(Option<Id>, Vec<Id>)>,
        focus: Option<(u64, Option<(Id, TextEdit)>)>,
    },
    Scheme(Scheme),
    TextScale(f32),
    Window(Size),
    Inset(Edges),
    /// Build again, as a frame asked for now would.
    Again,
    /// Ask the app when it next wants a frame: something woke the window.
    Poll,
    /// A scene published was taken, so another can be built once every
    /// one is.
    Taken,
    Sources(bool),
    Revise(Revision),
    Message(Message),
    /// The system asked to go back; see [`App::back`].
    Back,
    /// Send the holder of this link every scene of the view built from now
    /// on, and the last one built.
    Watch(usize, Link),
    /// The front is going: stop, whoever else holds a link.
    Stop,
}

/// A scene built and not yet taken.
struct Fresh {
    scene: Arc<Scene>,
    /// Of a new generation, which the animator snaps to.
    snap: bool,
    /// How long it took to build.
    took: Duration,
    /// How many messages the build thread had heard before it was built.
    heard: u64,
    anchor: Anchor,
}

/// The slot scenes are published to, one for each view.
#[derive(Default)]
struct Slot {
    fresh: Vec<Option<Fresh>>,
    /// How many messages the build thread had heard when it last found
    /// nothing more to build: everything they changed is in the newest
    /// scene published or taken.
    settled: u64,
    /// What the app asked of the host, until the front takes it.
    outbox: Vec<Message>,
    /// The furthest [`Fence`] the front is waiting for, which the build
    /// thread wakes it for when it settles past.
    awaited: Option<u64>,
    /// The furthest message another app sent with [`Link::ask`], until the
    /// front takes it as a fence.
    asked: Option<u64>,
    /// The build thread has stopped, which with the front still holding it
    /// is a panic.
    gone: bool,
    /// The app was asked to go back and went nowhere, until the front takes
    /// it: the host's to let go of it.
    declined_back: bool,
}

#[derive(Default)]
struct Shared {
    slot: Mutex<Slot>,
    ready: Condvar,
}

impl Slot {
    /// Have the build thread wake the front when it settles past `at`,
    /// unless it has already.
    fn await_fence(&mut self, at: u64) {
        // Settled past it already, the build thread will not settle past it
        // again to say so; the host sees it is reached when it asks.
        if self.settled < at {
            self.awaited = Some(self.awaited.map_or(at, |a| a.max(at)));
        }
    }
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

/// The right to send an app messages, from any thread: handed to the app's
/// maker for its own threads, and by a host to another app it means to talk
/// to that one, from [`Front::link`].
///
/// A message goes straight to the app's build thread, without passing
/// through the host's, and wakes it: what another thread has for an app
/// whose state lives on that thread, as a document's model does, it sends
/// here. Holding a link is all it takes, so a host hands one only to an app
/// it means to talk to that one; an app holds no other way to reach
/// another.
#[derive(Clone)]
pub struct Link {
    to: Sender<Msg>,
    sent: Arc<AtomicU64>,
    shared: Arc<Shared>,
}

impl Link {
    /// Send the app a message, and say whether it is still there to hear
    /// it: `false` once it has stopped, which is when a thread that does
    /// nothing but send should stop too. See [`App::message`].
    pub fn send(&self, message: Message) -> bool {
        self.deliver(Msg::Message(message), false)
    }

    /// Send the app a message, and ask the host to hold the frame until the
    /// app has answered it, so whatever the sender drew of it and the
    /// answer are drawn together; see [`Front::asked`].
    pub fn ask(&self, message: Message) {
        self.deliver(Msg::Message(message), true);
    }

    /// A link to no app, for a host that makes one with no build thread to
    /// hear it, as a picture of its first frame does: every send says the
    /// app is not there.
    pub fn unheard() -> Link {
        Link { to: mpsc::channel().0, sent: Arc::default(), shared: Arc::default() }
    }

    fn deliver(&self, msg: Msg, ask: bool) -> bool {
        let at = self.sent.fetch_add(1, Ordering::SeqCst) + 1;
        let there = self.to.send(msg).is_ok();
        if ask {
            let mut slot = self.shared.lock();
            slot.asked = Some(slot.asked.map_or(at, |a| a.max(at)));
            slot.await_fence(at);
        }
        there
    }
}

/// The right to edit an app's source, which a host grants another app by
/// handing it one: from [`Front::rewriter`]. Narrower than a [`Link`], which
/// it is not.
#[derive(Clone)]
pub struct Rewriter(Link);

impl Rewriter {
    /// Ask the app to revise its source, and the host to hold the frame
    /// until it is drawn; see [`App::revise`].
    pub fn revise(&self, revision: Revision) {
        self.0.deliver(Msg::Revise(revision), true);
    }

    /// Ask the app to revise its source, holding no frame for it: for an
    /// editor that draws what was typed where it was typed, which should
    /// not wait on the app reading its source again and drawing it.
    pub fn send(&self, revision: Revision) {
        self.0.deliver(Msg::Revise(revision), false);
    }
}

/// A scene another app built, sent to an app granted it by
/// [`Front::watch`].
pub struct Watched(pub Arc<Scene>);

/// The right to take the clicks on another app's scene, which a host grants
/// an app by handing it one: from [`Front::capture`]. Its holder says when
/// it is taking them, and is sent each as [`Clicked`] by the link it was
/// granted for.
pub struct Capture(Arc<AtomicBool>);

impl Capture {
    /// Take the clicks from now on, or stop.
    pub fn take(&self, on: bool) {
        self.0.store(on, Ordering::SeqCst);
    }
}

/// A click on another app's scene, where it fell in that scene's units,
/// sent to an app taking its clicks; see [`Capture`].
pub struct Clicked(pub Point);

/// A point in what has been sent to an app; see [`Front::fence`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Fence(u64);

/// A fence at `at`, for tests of what holds frames for fences.
#[cfg(test)]
pub(crate) fn fence_for_test(at: u64) -> Fence {
    Fence(at)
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
    /// `make` is given a [`Link`] to the thread, for the app's other threads
    /// to send it what they have for it.
    ///
    /// `start` is the clock both threads count `t` from, and `scheme` and
    /// `text_scale` what the app is told before its first scene. `wake` is called on
    /// the build thread whenever a scene is ready to take, and must ask the
    /// window system for a frame; `say` hears each notice the app has, on
    /// the build thread, after each scene built and each change of scheme.
    pub fn spawn<A: App + 'static>(
        make: impl FnOnce(Link) -> A + Send + 'static,
        start: Instant,
        scheme: Scheme,
        text_scale: f32,
        wake: impl Fn() + Send + 'static,
        say: impl Fn(&Notice) + Send + 'static,
    ) -> Front {
        Front::try_spawn(move |link| Ok(make(link)), start, scheme, text_scale, wake, say).expect("made without fail")
    }

    /// [`spawn`](Self::spawn), for an app that can fail to be made: an
    /// error from `make` stops the thread and is returned.
    pub fn try_spawn<A: App + 'static>(
        make: impl FnOnce(Link) -> Result<A, String> + Send + 'static,
        start: Instant,
        scheme: Scheme,
        text_scale: f32,
        wake: impl Fn() + Send + 'static,
        say: impl Fn(&Notice) + Send + 'static,
    ) -> Result<Front, String> {
        let mut fronts = Front::try_spawn_views(make, start, scheme, text_scale, wake, say)?;
        assert_eq!(fronts.len(), 1, "an app of several views has a front for each");
        Ok(fronts.pop().expect("one"))
    }

    /// [`try_spawn`](Self::try_spawn), for an app of any number of
    /// [views](App::views): a front for each, in order.
    pub fn try_spawn_views<A: App + 'static>(
        make: impl FnOnce(Link) -> Result<A, String> + Send + 'static,
        start: Instant,
        scheme: Scheme,
        text_scale: f32,
        wake: impl Fn() + Send + 'static,
        say: impl Fn(&Notice) + Send + 'static,
    ) -> Result<Vec<Front>, String> {
        let shared = Arc::new(Shared::default());
        let (to, from) = mpsc::channel();
        let sent = Arc::<AtomicU64>::default();
        let link = Link { to: to.clone(), sent: sent.clone(), shared: shared.clone() };
        let (made, title) = mpsc::sync_channel(0);
        let thread = std::thread::Builder::new()
            .name("fairlightui build".into())
            .spawn({
                let shared = shared.clone();
                move || {
                    let _leaving = Leaving { shared: shared.clone(), wake: Rc::new(wake) };
                    let app = match make(link) {
                        Ok(app) => app,
                        Err(e) => {
                            made.send(Err(e)).expect("the front waits for the title");
                            return;
                        }
                    };
                    let views = app.views();
                    shared.lock().fresh = (0..views).map(|_| None).collect();
                    made.send(Ok((app.title().to_string(), views))).expect("the front waits for the title");
                    let mut back = Back::new(app, start, shared, _leaving.wake.clone(), Box::new(say));
                    // Told directly rather than as a message, which the front
                    // did not send and so does not count.
                    back.built.scheme(&mut back.app, scheme);
                    back.built.text_scale(&mut back.app, text_scale);
                    back.say();
                    back.serve(from);
                }
            })
            .expect("spawn the build thread");
        let (title, views) = match title.recv().expect("the app was not made") {
            Ok(made) => made,
            Err(e) => {
                thread.join().expect("the build thread stopped");
                return Err(e);
            }
        };
        let run = Arc::new(Running { to, thread: Some(thread) });
        Ok((0..views)
            .map(|view| Front {
                view,
                pane: Pane::new(),
                clipboard: Box::new(LocalClipboard::default()),
                scene: None,
                anchor: Anchor::Canvas,
                title: title.clone(),
                run: run.clone(),
                sent: sent.clone(),
                captures: Vec::new(),
                shared: shared.clone(),
                told: Told { scheme: Some(scheme), text_scale: Some(text_scale), ..Told::default() },
                drawn_heard: 0,
            })
            .collect())
    }

    /// The app's title, as it was when it was made.
    pub fn title(&self) -> &str {
        &self.title
    }

    /// The scene taken last, once there is one.
    pub fn scene(&self) -> Option<&Scene> {
        self.scene.as_deref()
    }

    /// The scene taken last, to hand to another thread.
    pub fn shared_scene(&self) -> Option<Arc<Scene>> {
        self.scene.clone()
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
            let fresh = slot.fresh[self.view].take();
            assert!(!slot.gone || fresh.is_some(), "the build thread stopped");
            fresh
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
                .wait_while(slot, |s| s.fresh[self.view].is_none() && !s.gone)
                .expect("the scene slot");
            slot.fresh[self.view].take().expect("the build thread stopped before its first scene")
        };
        Some(self.adopt(fresh))
    }

    /// Wait for a scene built after everything sent to the app so far was
    /// heard, and take it, unless the scene taken already is one.
    ///
    /// For a frame that must not show the app as it was before what it was
    /// told: the first, which shows the window.
    pub fn settle(&mut self) {
        let fence = self.fence();
        while !self.shows(&self.shared.lock(), fence) {
            let fresh = {
                let slot = self.shared.lock();
                let mut slot = self
                    .shared
                    .ready
                    .wait_while(slot, |s| s.fresh[self.view].is_none() && s.settled < fence.0 && !s.gone)
                    .expect("the scene slot");
                match slot.fresh[self.view].take() {
                    Some(fresh) => fresh,
                    None if slot.settled >= fence.0 => return,
                    None => panic!("the build thread stopped"),
                }
            };
            self.adopt(fresh);
        }
    }

    /// A fence after everything sent to the app so far, for a host that
    /// holds a frame until the app has answered it.
    ///
    /// The build thread wakes the host when the fence is
    /// [`reached`](Self::reached), so nothing has to wait on this thread:
    /// the host holds the frame, goes on taking input, and draws when woken
    /// or when it runs out of patience.
    pub fn fence(&mut self) -> Fence {
        let at = self.sent.load(Ordering::SeqCst);
        self.shared.lock().await_fence(at);
        Fence(at)
    }

    /// Whether the scene taken last shows everything sent before `fence`,
    /// and so does every other view's: it was built after the app heard all
    /// of it, or the app has heard all of it since and found nothing more
    /// to build; and no other view has a scene waiting to be taken.
    ///
    /// A host takes every view's scene each frame, so a view with one
    /// waiting would be drawn a frame behind this one: what the app built
    /// in one turn is drawn together.
    pub fn reached(&self, fence: Fence) -> bool {
        let slot = self.shared.lock();
        let others = slot.fresh.iter().enumerate().all(|(view, fresh)| view == self.view || fresh.is_none());
        others && self.shows(&slot, fence)
    }

    /// Whether this view's scene taken last shows everything sent before
    /// `fence`, whatever the other views have waiting.
    fn shows(&self, slot: &Slot, fence: Fence) -> bool {
        self.drawn_heard >= fence.0 || slot.fresh[self.view].is_none() && slot.settled >= fence.0
    }

    /// A fence after the last message another app sent this one with
    /// [`Link::ask`] since the host last asked, if any: the host should hold
    /// the frame until it is reached, so what that app did and this one's
    /// answer to it are drawn together.
    pub fn asked(&mut self) -> Option<Fence> {
        self.shared.lock().asked.take().map(Fence)
    }

    /// A link to this app, to grant another app the right to send it
    /// messages; see [`Link`].
    pub fn link(&self) -> Link {
        Link { to: self.run.to.clone(), sent: self.sent.clone(), shared: self.shared.clone() }
    }

    /// The right to edit this app's source, to grant another app; see
    /// [`Rewriter`].
    pub fn rewriter(&self) -> Rewriter {
        Rewriter(self.link())
    }

    /// Grant whoever holds `link` every scene of this view the app builds
    /// from now on, starting with the last built, as a [`Watched`] message.
    ///
    /// A watcher that falls behind hears only the newest: of the scenes
    /// waiting for it when it next takes its messages, the others are
    /// dropped. So a watcher watches one view, since the scenes do not say
    /// which they are of.
    pub fn watch(&mut self, link: Link) {
        self.send(Msg::Watch(self.view, link));
    }

    /// Grant whoever holds `link` the right to take the clicks on this app's
    /// scene in place of the app, whenever it says it is taking them; see
    /// [`Capture`].
    pub fn capture(&mut self, link: Link) -> Capture {
        let on = Arc::new(AtomicBool::new(false));
        self.captures.push((on.clone(), link));
        Capture(on)
    }

    /// Whether another app is taking the clicks on this one's scene, so a
    /// host gives them to [`click`](Self::click) rather than the router.
    pub fn captured(&self) -> bool {
        self.captures.iter().any(|(on, _)| on.load(Ordering::SeqCst))
    }

    /// A click at `at`, in the window's pixels, for whoever is taking this
    /// app's clicks: each is sent where it fell in the scene's units, as
    /// [`Clicked`], and the host asked to hold the frame until it answers.
    pub fn click(&mut self, at: DevicePoint) {
        let at = self.pane.ui.fit().unpoint(at);
        for (on, link) in &self.captures {
            if on.load(Ordering::SeqCst) {
                link.ask(Box::new(Clicked(at)));
            }
        }
    }

    /// Where the scene taken last asked to go.
    pub fn anchor(&self) -> Anchor {
        self.anchor
    }

    /// Send the app a message; see [`App::message`].
    pub fn message(&mut self, message: Message) {
        self.send(Msg::Message(message));
    }

    /// The system asked to go back: ask the app; see [`App::back`]. If it
    /// goes nowhere, the host is woken, and [`declined_back`](Self::declined_back)
    /// says so.
    pub fn back(&mut self) {
        self.send(Msg::Back);
    }

    /// Whether the app was asked to go back and went nowhere since this was
    /// last asked, which is the host's to act on as the system would.
    pub fn declined_back(&mut self) -> bool {
        std::mem::take(&mut self.shared.lock().declined_back)
    }

    /// Take what the app has asked of the host since last time; see
    /// [`App::outbox`].
    pub fn outbox(&mut self) -> Vec<Message> {
        std::mem::take(&mut self.shared.lock().outbox)
    }

    fn adopt(&mut self, fresh: Fresh) -> Duration {
        if fresh.snap {
            self.pane.animator.snap_next();
        }
        self.drawn_heard = fresh.heard;
        self.anchor = fresh.anchor;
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

    /// Tell the app how much larger than written its reader wants text, if
    /// that is not what it was last told, and say whether it was.
    pub fn text_scale(&mut self, scale: f32) -> bool {
        if self.told.text_scale == Some(scale) {
            return false;
        }
        self.told.text_scale = Some(scale);
        self.send(Msg::TextScale(scale));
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

    /// Let the keyboard go, for a press on another front's scene, and say
    /// whether anything changed.
    pub fn let_go_of_keyboard(&mut self) -> bool {
        if !self.typing() {
            return false;
        }
        let actions = self.pane.ui.let_go_of_keyboard();
        self.acted(actions);
        true
    }

    /// Whether a text field, or a control that takes the keys itself, has
    /// the keyboard, so a host knows whether keys are the app's or its own.
    pub fn typing(&self) -> bool {
        self.pane.ui.focused().is_some() || self.pane.ui.keyed().is_some()
    }

    /// Send `actions`, and the pointer and focus if they changed, and say
    /// whether there were any actions.
    fn acted(&mut self, actions: Vec<Action>) -> bool {
        let acted = !actions.is_empty();
        let pointer = self.pane.pointer();
        let pointer = (pointer != self.told.pointer).then(|| {
            self.told.pointer = pointer.clone();
            pointer
        });
        let edits = self.pane.ui.edits();
        let focus = (edits != self.told.edits).then(|| {
            self.told.edits = edits;
            (edits, self.pane.ui.focused().map(|(id, edit)| (id, edit.clone())))
        });
        if acted || pointer.is_some() || focus.is_some() {
            self.send(Msg::Input { view: self.view, actions, pointer, focus });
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

    /// Ask the app to revise its source; see [`App::revise`].
    pub fn revise(&mut self, revision: Revision) {
        self.send(Msg::Revise(revision));
    }

    /// Draw the scene last taken into `target`: see [`Pane::draw_sdr`].
    pub fn draw_sdr(&mut self, renderer: &mut Renderer, target: &Target, size: (u32, u32), t: f64, fit: Fit) -> bool {
        let scene = self.scene.as_ref().expect("a scene is taken before it is drawn");
        self.pane.draw_sdr(scene, renderer, target, size, t, fit)
    }

    fn send(&mut self, msg: Msg) {
        self.sent.fetch_add(1, Ordering::SeqCst);
        // Gone is a panic on the build thread, which the next take reports.
        let _ = self.run.to.send(msg);
    }
}

/// The build thread's half: the app, what it measures with, and what has
/// been built.
struct Back<A: App> {
    app: A,
    metrics: fairlightui_text::Shaper,
    built: Built,
    /// How many messages have been heard.
    heard: u64,
    /// Who is sent every scene of a view built, with which view.
    watchers: Vec<(usize, Link)>,
    /// The front said to stop.
    stopping: bool,
    start: Instant,
    /// Each view's pointer and focus, as its router last said.
    pointer: Vec<(Option<Id>, Vec<Id>)>,
    focus: Vec<(u64, Option<(Id, TextEdit)>)>,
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
        let views = app.views();
        Back {
            app,
            metrics: fairlightui_text::bundled::shaper(),
            built: Built::new(views),
            heard: 0,
            watchers: Vec::new(),
            stopping: false,
            start,
            pointer: vec![(None, Vec::new()); views],
            focus: vec![(0, None); views],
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
        // The message a wait was ended by, heard with those behind it.
        let mut woken = None;
        loop {
            self.hear_all(woken.take().into_iter().chain(from.try_iter()).collect());
            if self.stopping {
                return;
            }
            // Built ahead of no view: an app of one view builds once its
            // scene is taken, and one of several once any is, replacing a
            // scene not yet taken with a newer, since the fronts take theirs
            // one at a time and a front settling waits for builds while the
            // others' scenes wait for it.
            let pending = self.shared.lock().fresh.iter().all(Option::is_some);
            if !pending {
                self.build();
                let reached = {
                    let mut slot = self.shared.lock();
                    slot.settled = self.heard;
                    let reached = slot.awaited.is_some_and(|at| self.heard >= at);
                    if reached {
                        slot.awaited = None;
                    }
                    reached
                };
                self.shared.ready.notify_all();
                if reached {
                    (self.wake)();
                }
            }
            self.post();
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
                Ok(msg) => woken = Some(msg),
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

    /// Hear `msgs` in order, each run of revisions in them made together,
    /// which an app may do for the cost of one: an edit's document is read
    /// again once for every edit waiting, rather than once each.
    ///
    /// Of the scenes watched among them, only the newest is heard. A scene
    /// is sent for every one the watched app builds, and one watcher slower
    /// to hear a scene than the other is to build one would fall further
    /// behind with each, never to catch up while the other went on
    /// building: as a window is resized, say. The rest are counted as
    /// heard, since what they would have told is in the newest.
    fn hear_all(&mut self, msgs: Vec<Msg>) {
        let watched = |m: &Msg| matches!(m, Msg::Message(m) if m.is::<Watched>());
        let newest = msgs.iter().rposition(watched);
        let all = msgs.len();
        let msgs: Vec<Msg> = msgs.into_iter().enumerate().filter(|(i, m)| Some(*i) == newest || !watched(m)).map(|(_, m)| m).collect();
        self.heard += (all - msgs.len()) as u64;
        let mut revisions = Vec::new();
        for msg in msgs {
            match msg {
                Msg::Revise(revision) => revisions.push(revision),
                msg => {
                    self.revise(std::mem::take(&mut revisions));
                    self.hear(msg);
                }
            }
        }
        self.revise(revisions);
    }

    fn revise(&mut self, revisions: Vec<Revision>) {
        if revisions.is_empty() {
            return;
        }
        self.heard += revisions.len() as u64;
        self.app.revise_all(revisions);
        self.built.ask(Instant::now());
    }

    fn hear(&mut self, msg: Msg) {
        self.heard += 1;
        match msg {
            Msg::Input { view, actions, pointer, focus } => {
                self.built.applied(&mut self.app, view, actions);
                if let Some(pointer) = pointer {
                    self.pointer[view] = pointer;
                }
                if let Some(focus) = focus {
                    self.focus[view] = focus;
                }
            }
            Msg::Scheme(scheme) => {
                self.built.scheme(&mut self.app, scheme);
                self.say();
            }
            Msg::TextScale(scale) => {
                self.built.text_scale(&mut self.app, scale);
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
            Msg::Revise(_) => unreachable!("revisions are heard together, by `hear_all`"),
            Msg::Message(message) => {
                if self.app.message(message) {
                    self.built.ask(Instant::now());
                }
            }
            Msg::Back => {
                if !self.built.back(&mut self.app) {
                    self.shared.lock().declined_back = true;
                    (self.wake)();
                }
            }
            Msg::Watch(view, link) => {
                if let Some(scene) = self.built.views[view].scene.as_ref() {
                    link.send(Box::new(Watched(scene.clone())));
                }
                self.watchers.push((view, link));
            }
            Msg::Stop => self.stopping = true,
            Msg::Poll | Msg::Taken => {
                self.built.schedule(&self.app, self.t(), Instant::now());
            }
        }
    }

    /// Hand over what the app has asked of the host, and wake the host if it
    /// asked anything.
    fn post(&mut self) {
        let out = self.app.outbox();
        if out.is_empty() {
            return;
        }
        self.shared.lock().outbox.extend(out);
        (self.wake)();
    }

    /// Build each view whose scene is built from something that changed,
    /// publish the new scenes together, and ask the app when it next wants
    /// one.
    fn build(&mut self) {
        let began = Instant::now();
        let t = self.t();
        let seen: Vec<_> = self
            .pointer
            .iter()
            .zip(&self.focus)
            .map(|(pointer, (edits, focused))| (pointer, (*edits, focused.as_ref().map(|(id, edit)| (*id, edit)))))
            .collect();
        let Some((new, snap)) = self.built.build(&mut self.app, &mut self.metrics, t, began, &seen) else {
            return;
        };
        let took = began.elapsed();
        // Said before it is drawn, so a frame is never ahead of its notices.
        self.say();
        let fresh: Vec<_> = new
            .into_iter()
            .map(|view| {
                let scene = self.built.views[view].scene.clone().expect("just built");
                for (_, watcher) in self.watchers.iter().filter(|(v, _)| *v == view) {
                    watcher.send(Box::new(Watched(scene.clone())));
                }
                let anchor = self.app.view_anchor(view);
                (view, Fresh { scene, snap, took, heard: self.heard, anchor })
            })
            .collect();
        {
            let mut slot = self.shared.lock();
            for (view, mut fresh) in fresh {
                // A new generation snaps whichever scene of it is drawn.
                if let Some(was) = slot.fresh[view].take() {
                    fresh.snap |= was.snap;
                }
                slot.fresh[view] = Some(fresh);
            }
        }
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
    use fairlightui_core::source::SourceEdit;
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
        /// What it was told by message, answered doubled.
        answers: Vec<u32>,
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

        fn text_scale(&mut self, _scale: f32) {}

        fn title(&self) -> &str {
            "counter"
        }

        fn next_frame(&self, _t: f64) -> NextFrame {
            self.next
        }

        /// A number sets the presses, and is answered doubled; a scene
        /// watched is answered with a thousand.
        fn message(&mut self, message: Message) -> bool {
            match message.downcast::<u32>() {
                Ok(n) => {
                    self.presses = *n;
                    self.answers.push(2 * *n);
                    true
                }
                Err(message) => match message.downcast::<Clicked>() {
                    // Answered with where it fell, packed into one number.
                    Ok(clicked) => {
                        self.answers.push(2000 + 100 * clicked.0.x as u32 + clicked.0.y as u32);
                        false
                    }
                    Err(message) => {
                        message.downcast::<Watched>().expect("a number, a click or a scene");
                        self.answers.push(1000);
                        false
                    }
                },
            }
        }

        fn outbox(&mut self) -> Vec<Message> {
            self.answers.drain(..).map(|n| Box::new(n) as Message).collect()
        }

        /// Back a press, until there are none.
        fn back(&mut self) -> bool {
            let went = self.presses > 0;
            self.presses = self.presses.saturating_sub(1);
            went
        }

        /// Docked right, as wide as it has been pressed.
        fn anchor(&self) -> Anchor {
            Anchor::Dock(crate::layout::Dock {
                edge: crate::layout::Edge::Right,
                scale: 1.0,
                across: self.presses as f32,
                takes: 0.0,
            })
        }
    }

    /// A front on a counter, woken through a channel the test reads.
    fn front(next: NextFrame) -> (Front, Arc<AtomicUsize>, Receiver<()>) {
        let built = Arc::new(AtomicUsize::new(0));
        let (woke, wakes) = mpsc::channel();
        let front = Front::spawn(
            {
                let built = built.clone();
                move |_| Counter { presses: 0, answers: Vec::new(), hovered: false, built, next, _local: Rc::new(()) }
            },
            Instant::now(),
            Scheme::Dark,
            1.0,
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

    #[test]
    fn a_message_is_heard_answered_and_settled_on() {
        let (mut front, built, wakes) = front(NextFrame::Idle);
        front.wait();
        let across = |front: &Front| match front.anchor() {
            Anchor::Dock(dock) => dock.across,
            Anchor::Canvas => panic!("docked"),
        };
        assert_eq!(across(&front), 0.0);
        for n in 1..=3u32 {
            front.message(Box::new(n));
        }
        // Settled on a scene built after all three, whatever was built
        // between.
        front.settle();
        assert_eq!(across(&front), 3.0, "the scene settled on is from before the messages");
        let mut answers = Vec::new();
        while answers.len() < 3 {
            wakes.recv_timeout(SOON).expect("woken for the answers");
            answers.extend(front.outbox().into_iter().map(|m| *m.downcast::<u32>().unwrap()));
        }
        assert_eq!(answers, [2, 4, 6]);
        // Settled already: nothing more is waited for or built.
        let before = built.load(Ordering::SeqCst);
        front.settle();
        assert_eq!(built.load(Ordering::SeqCst), before);
    }

    #[test]
    fn back_is_built_for_or_left_to_the_host() {
        let (mut front, _, wakes) = front(NextFrame::Idle);
        front.wait();
        let across = |front: &Front| match front.anchor() {
            Anchor::Dock(dock) => dock.across,
            Anchor::Canvas => panic!("docked"),
        };
        front.message(Box::new(2u32));
        front.back();
        front.settle();
        assert_eq!(across(&front), 1.0, "went back, and built for it");
        assert!(!front.declined_back());

        front.back();
        front.back();
        front.settle();
        assert_eq!(across(&front), 0.0);
        while !front.declined_back() {
            wakes.recv_timeout(SOON).expect("woken for the back it went nowhere for");
        }
        assert!(!front.declined_back(), "said once");
    }

    /// What `front` has answered, waiting for `n` answers.
    fn answers(front: &mut Front, wakes: &Receiver<()>, n: usize) -> Vec<u32> {
        let mut answers = Vec::new();
        while answers.len() < n {
            answers.extend(front.outbox().into_iter().map(|m| *m.downcast::<u32>().unwrap()));
            if answers.len() < n {
                wakes.recv_timeout(SOON).expect("woken for the answers");
            }
        }
        answers
    }

    /// Take scenes until `fence` is reached, waiting to be woken only when
    /// there is nothing to take.
    fn until_reached(front: &mut Front, wakes: &Receiver<()>, fence: Fence) {
        loop {
            front.take();
            if front.reached(fence) {
                return;
            }
            wakes.recv_timeout(SOON).expect("woken for the fence");
        }
    }

    #[test]
    fn a_revision_holds_a_frame_unless_it_is_sent() {
        let (mut front, _, wakes) = front(NextFrame::Idle);
        front.wait();
        front.rewriter().send(Revision::Close);
        let fence = front.fence();
        until_reached(&mut front, &wakes, fence);
        assert!(front.asked().is_none(), "typing holds no frame");
        front.rewriter().revise(Revision::Close);
        assert!(front.asked().is_some(), "a slider's edit is drawn with its knob");
    }

    #[test]
    fn a_link_reaches_the_app_without_its_front_and_is_fenced_for() {
        let (mut front, _, wakes) = front(NextFrame::Idle);
        front.wait();
        let link = front.link();
        // From another thread, as another app's would be.
        std::thread::spawn(move || link.send(Box::new(7u32))).join().unwrap();
        // The front sent nothing, but a fence counts what the link did.
        let fence = front.fence();
        assert_eq!(answers(&mut front, &wakes, 1), [14]);
        until_reached(&mut front, &wakes, fence);
        assert!(front.asked().is_none(), "a send asks for nothing");

        front.link().ask(Box::new(8u32));
        let asked = front.asked().expect("an ask is a fence for the host");
        until_reached(&mut front, &wakes, asked);
        let across = match front.anchor() {
            Anchor::Dock(dock) => dock.across,
            Anchor::Canvas => panic!("docked"),
        };
        assert_eq!(across, 8.0, "the fence was reached on a scene from before the ask");
    }

    #[test]
    fn a_watcher_is_sent_the_last_scene_and_every_one_after() {
        let (mut watched, _, watched_wakes) = front(NextFrame::Idle);
        let (mut watcher, _, wakes) = front(NextFrame::Idle);
        watched.wait();
        watcher.wait();
        watched.watch(watcher.link());
        assert_eq!(answers(&mut watcher, &wakes, 1), [1000], "not sent the last scene");
        watched.message(Box::new(1u32));
        watched_wakes.recv_timeout(SOON).expect("woken");
        assert_eq!(answers(&mut watcher, &wakes, 1), [1000], "not sent the next");
    }

    /// A watcher behind hears the newest scene waiting and not the rest,
    /// which are counted heard all the same, so a fence after them is
    /// reached.
    #[test]
    fn a_watcher_behind_hears_only_the_newest_scene() {
        let counter = || Counter {
            presses: 0,
            answers: Vec::new(),
            hovered: false,
            built: Arc::default(),
            next: NextFrame::Idle,
            _local: Rc::new(()),
        };
        let scene = Arc::new(counter().scene(0.0, &mut fairlightui_text::bundled::shaper()));
        let mut back = Back::new(counter(), Instant::now(), Arc::default(), Rc::new(|| {}), Box::new(|_| {}));
        let watched = || Msg::Message(Box::new(Watched(scene.clone())));
        back.hear_all(vec![watched(), Msg::Message(Box::new(5u32)), watched(), watched()]);
        assert_eq!(back.app.answers, [10, 1000], "the number, then the one scene");
        assert_eq!(back.heard, 4);
    }

    #[test]
    fn a_click_goes_to_whoever_is_taking_it_in_the_scenes_units() {
        let (mut taken, _, _) = front(NextFrame::Idle);
        let (mut taker, _, wakes) = front(NextFrame::Idle);
        taken.wait();
        taker.wait();
        let capture = taken.capture(taker.link());
        assert!(!taken.captured(), "taking nothing until it says so");
        capture.take(true);
        assert!(taken.captured());
        taken.pane.ui.set_fit(Fit { scale: 2.0, dx: 10.0, dy: 20.0 });
        taken.click(DevicePoint::new(30.0, 34.0));
        assert_eq!(answers(&mut taker, &wakes, 1), [2000 + 100 * 10 + 7]);
        assert!(taker.asked().is_some(), "a click asks to be answered in the frame");
        capture.take(false);
        assert!(!taken.captured());
    }

    #[test]
    fn a_front_stops_its_app_whoever_holds_a_link() {
        let (mut front, _, _) = front(NextFrame::Idle);
        front.wait();
        let link = front.link();
        drop(front);
        // Sent to an app that has stopped, which the sender need not mind.
        link.send(Box::new(1u32));
    }

    #[test]
    fn an_app_that_will_not_be_made_says_why() {
        let made = Front::try_spawn(
            |_| Err::<Counter, _>("no document".to_string()),
            Instant::now(),
            Scheme::Dark,
            1.0,
            || {},
            |_| {},
        );
        assert_eq!(made.err(), Some("no document".to_string()));
    }

    fn edit() -> Revision {
        Revision::Edit(SourceEdit { file: "none.fui".into(), start: 0, end: 0, was: "".into(), now: String::new() })
    }

    /// A message the app answers by building nothing reaches the fence
    /// after it all the same, and wakes the host for it.
    #[test]
    fn a_message_that_changes_nothing_reaches_its_fence() {
        let (mut front, built, wakes) = front(NextFrame::Idle);
        front.wait();
        wakes.recv_timeout(SOON).expect("woken for the first scene");
        // Nothing the scene is built from has changed.
        front.poll();
        let fence = front.fence();
        if !front.reached(fence) {
            wakes.recv_timeout(SOON).expect("woken for the fence");
            assert!(front.reached(fence));
        }
        assert!(front.take().is_none());
        assert_eq!(built.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn an_edit_is_outstanding_until_a_scene_built_after_it_is_taken() {
        let (mut front, built, wakes) = front(NextFrame::Idle);
        front.wait();
        wakes.recv_timeout(SOON).expect("woken for the first scene");
        // Nothing but the taking of the first scene, which the build thread
        // hears and builds nothing for.
        let nothing = front.fence();
        if !front.reached(nothing) {
            wakes.recv_timeout(SOON).expect("woken for the fence");
            assert!(front.reached(nothing));
        }

        front.revise(edit());
        let fence = front.fence();
        assert!(!front.reached(fence));
        wakes.recv_timeout(SOON).expect("woken for the edited scene");
        assert!(front.take().is_some());
        assert!(front.reached(fence));
        assert_eq!(built.load(Ordering::SeqCst), 2);
    }

    /// An app that keeps how many revisions it was given at a time.
    struct Revising {
        batches: Vec<usize>,
    }

    impl App for Revising {
        fn scene(&self, _t: f64, _metrics: &mut dyn TextMeasure) -> Scene {
            Scene::new(fairlightui_core::display::DisplayList::default(), MaterialTable::new(), Lighting::STUDIO)
        }

        fn scheme(&mut self, _scheme: Scheme) {}

        fn text_scale(&mut self, _scale: f32) {}

        fn revise_all(&mut self, revisions: Vec<Revision>) {
            self.batches.push(revisions.len());
        }
    }

    /// Revisions waiting together are made together, each run of them
    /// between other messages apart from the next, and each is heard.
    #[test]
    fn revisions_waiting_together_are_made_together() {
        let mut back = Back::new(
            Revising { batches: Vec::new() },
            Instant::now(),
            Arc::new(Shared::default()),
            Rc::new(|| {}),
            Box::new(|_| {}),
        );
        let msgs = vec![
            Msg::Revise(edit()),
            Msg::Revise(edit()),
            Msg::Revise(Revision::Close),
            Msg::Poll,
            Msg::Revise(edit()),
        ];
        back.hear_all(msgs);
        assert_eq!(back.app.batches, [3, 1]);
        assert_eq!(back.heard, 5);
    }

    /// A scene built before the edit and not yet taken leaves the edit
    /// outstanding, and the one after it is built once it is taken.
    #[test]
    fn a_scene_from_before_the_edit_leaves_it_outstanding() {
        let (mut front, built, wakes) = front(NextFrame::Idle);
        front.wait();
        wakes.recv_timeout(SOON).expect("woken for the first scene");
        assert!(front.input(at(EventKind::PointerMove)).changed);
        wakes.recv_timeout(SOON).expect("woken for the hovered scene");

        front.revise(edit());
        let fence = front.fence();
        assert!(front.take().is_some());
        assert!(!front.reached(fence), "took the scene from before the edit");
        wakes.recv_timeout(SOON).expect("woken for the edited scene");
        assert!(front.take().is_some());
        assert!(front.reached(fence));
        assert_eq!(built.load(Ordering::SeqCst), 3);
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

    /// Two views of one count: a button that counts its presses and shows
    /// its hover, and a swatch that shows only the count, each kept until
    /// what it shows changes, and counting the scenes each built.
    struct Pair {
        presses: u32,
        hovered: bool,
        kept: std::cell::RefCell<[Option<((u32, bool), Arc<Scene>)>; 2]>,
        built: [Arc<AtomicUsize>; 2],
    }

    impl Pair {
        fn square(shade: u32, metrics: &mut dyn TextMeasure) -> Scene {
            let mut b = Builder::new();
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
    }

    impl App for Pair {
        fn scene(&self, _t: f64, _metrics: &mut dyn TextMeasure) -> Scene {
            unreachable!("built by view")
        }

        fn scheme(&mut self, _scheme: Scheme) {}

        fn text_scale(&mut self, _scale: f32) {}

        fn next_frame(&self, _t: f64) -> NextFrame {
            NextFrame::Idle
        }

        fn views(&self) -> usize {
            2
        }

        fn view_scene(&self, view: usize, _t: f64, metrics: &mut dyn TextMeasure) -> Arc<Scene> {
            let shows = (self.presses, view == 0 && self.hovered);
            let mut kept = self.kept.borrow_mut();
            if let Some((was, scene)) = &kept[view]
                && *was == shows
            {
                return scene.clone();
            }
            self.built[view].fetch_add(1, Ordering::SeqCst);
            let scene = Arc::new(Pair::square(0x101010 * (shows.0 % 8) + if shows.1 { 0x080808 } else { 0 }, metrics));
            kept[view] = Some((shows, scene.clone()));
            scene
        }

        fn view_apply(&mut self, view: usize, action: Action) {
            assert_eq!(view, 0, "only the button acts");
            if let Action::Activate { id: BUTTON } = action {
                self.presses += 1;
            }
        }

        fn view_pointer(&mut self, view: usize, hover: Option<Id>, _pressed: &[Id]) {
            if view == 0 {
                self.hovered = hover == Some(BUTTON);
            }
        }

        fn view_anchor(&self, view: usize) -> Anchor {
            match view {
                0 => Anchor::Dock(crate::layout::Dock {
                    edge: crate::layout::Edge::Left,
                    scale: 1.0,
                    across: 100.0,
                    takes: 100.0,
                }),
                _ => Anchor::Canvas,
            }
        }
    }

    #[test]
    fn the_views_of_one_app_are_built_together_and_only_when_they_change() {
        let built = [Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0))];
        let (woke, wakes) = mpsc::channel();
        let mut fronts = Front::try_spawn_views(
            {
                let built = built.clone();
                move |_| Ok(Pair { presses: 0, hovered: false, kept: Default::default(), built })
            },
            Instant::now(),
            Scheme::Dark,
            1.0,
            move || {
                let _ = woke.send(());
            },
            |_| {},
        )
        .expect("made");
        assert_eq!(fronts.len(), 2);
        let [button, swatch] = &mut fronts[..] else { unreachable!() };
        button.wait();
        swatch.wait();
        assert!(matches!(button.anchor(), Anchor::Dock(_)));
        assert_eq!(swatch.anchor(), Anchor::Canvas);
        let count = |v: usize| built[v].load(Ordering::SeqCst);
        assert_eq!((count(0), count(1)), (1, 1));

        // The hover is the button's alone: the swatch is not built again,
        // nor published.
        assert!(button.input(at(EventKind::PointerMove)).changed);
        let fence = button.fence();
        until_reached(button, &wakes, fence);
        assert!(swatch.take().is_none());
        assert_eq!((count(0), count(1)), (2, 1));

        // A press in the button changes what both show, and both are
        // published in one turn. Neither is reached while the other's scene
        // waits to be taken, or it would be drawn a frame behind.
        button.input(at(EventKind::PointerDown(Button::Left)));
        button.input(at(EventKind::PointerUp(Button::Left)));
        let fence = button.fence();
        let took = loop {
            if swatch.take().is_some() {
                assert!(!swatch.reached(fence), "reached with the button's scene waiting");
                assert!(button.take().is_some(), "the button's scene was not published with the swatch's");
                break true;
            }
            wakes.recv_timeout(SOON).expect("woken for the press");
        };
        assert!(took && swatch.reached(fence) && button.reached(fence));
        assert_eq!((count(0), count(1)), (3, 2));
    }

    /// Each view settles in turn, as a host's first frame does, though the
    /// others' scenes wait untaken while it does.
    #[test]
    fn the_views_of_one_app_settle_one_after_another() {
        let built = [Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0))];
        let mut fronts = Front::try_spawn_views(
            move |_| Ok(Pair { presses: 0, hovered: false, kept: Default::default(), built }),
            Instant::now(),
            Scheme::Dark,
            1.0,
            || {},
            |_| {},
        )
        .expect("made");
        // Heard after the first scenes were built, maybe: settling has to
        // wait for a build while the other view's first scene is untaken.
        for front in &mut fronts {
            front.window(Size::new(300.0, 200.0));
        }
        let fence = fronts[0].fence();
        for front in &mut fronts {
            front.settle();
        }
        assert!(fronts.iter().all(|f| f.scene().is_some() && f.reached(fence)));
    }
}
