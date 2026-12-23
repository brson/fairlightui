//! What every fairlightui host shares.
//!
//! A host is a window around an [`App`]. `fairlightui-desktop` owns its window
//! and runs winit's event loop; `fairlightui-baseview` is handed a window by a
//! plugin host and is driven by baseview's callbacks; `fairlightui-web` draws
//! into a page's canvas and is driven by the browser's animation frames. What
//! happens between an event arriving and a display list being drawn is the
//! same in all three, and it is here:
//!
//! - [`App`], the application a host runs.
//! - [`Editor`], which routes input to the app, applies the intents, and
//!   builds the app's scene only when something it is built from has changed:
//!   an intent, the pointer, the scheme, or a frame the app asked for.
//! - [`Front`], in [`worker`], the same editor cut in two: the app on a
//!   thread of its own, where its scenes are built, and the router, the
//!   animator and the drawing on the window's thread, so a slow build does
//!   not stop a transition or a scroll. An app of several
//!   [views](App::views) has a front for each. The viewer, the plugin
//!   window and Android run apps through it; the web page, with no
//!   threads, through [`Editor`].
//! - [`Pane`], the router, the animator and the glyphs for one scene drawn
//!   frame after frame. An editor has one, and so does a front.
//! - [`Held`], the mouse buttons down, so a drag outlives the pointer
//!   leaving the window.
//! - [`layout`], where a scene goes in a window that shows several: docked
//!   against an edge, or over the canvas in the units of the scene there.
//! - [`layers`], apps over the one a window shows: placed, hit-tested,
//!   drawn and routed to without knowing which is which.
//! - [`hold`], holding a frame until a scene answers what another asked.
//! - [`chrome`], what a host draws around the app it shows -- a viewer's
//!   panels -- and the say it has in where the app's scene goes.
//! - [`text`], the glyph atlas.
//! - [`document`], with the `document` feature: a `.fui` file as an app.
//!
//! What is not here is everything about the window: creating it, turning its
//! events into [`Event`]s, the swapchain, and when to ask the window system
//! for a frame.

pub mod chrome;
#[cfg(feature = "document")]
pub mod document;
pub mod held;
pub mod hold;
pub mod layers;
pub mod layout;
pub mod text;
pub mod worker;

use std::borrow::Cow;
use std::sync::Arc;
use std::time::Duration;

use web_time::Instant;

use fairlightui_core::display::DisplayList;
use fairlightui_core::fit::Fit;
use fairlightui_core::geom::Size;
use fairlightui_core::edit::TextEdit;
use fairlightui_core::interact::{Event, KeyPress};
use fairlightui_core::motion::Animator;
use fairlightui_core::node::{Edges, Id};
use fairlightui_core::source::Revision;
use fairlightui_core::output::{OOTF_UNITY, OutputTransform};
use fairlightui_core::text::TextMeasure;
use fairlightui_core::ui::{Action, Clipboard, LocalClipboard, Ui};
use fairlightui_gpu::{Frame, Magnify, Renderer, Target};
use fairlightui_text::Shaper;

pub use fairlightui_core::ui::{NextFrame, Notice, Scheme};
pub use fairlightui_core::scene::Scene;
pub use held::Held;
pub use worker::{Capture, Clicked, Fence, Front, Link, Rewriter, Routed, Watched};

/// Something sent to an app, or by one, that the toolkit carries without
/// reading: whatever the two ends agree it is.
///
/// For apps that work together in one window -- a panel told what the app
/// beside it drew, and asking the window for something in return -- where
/// what they have to say is theirs, not the toolkit's.
pub type Message = Box<dyn std::any::Any + Send>;

/// An application a host can run.
///
/// [`scene`](App::scene) takes `&self`: a frame is a pure function of the
/// application's state, and the toolkit has no reactive graph that would let
/// it be anything else. Mutation happens in [`apply`](App::apply), from the
/// intents the user's gestures produced, and nowhere else.
///
/// Because it is pure, a host builds it only when something it can see has
/// changed: an intent applied, the pointer's hover or press, the scheme, or a
/// frame asked for by [`next_frame`](App::next_frame). Every other frame -- an
/// expose, a resize, a transition on its way, the viewer's pan or zoom --
/// draws the scene already built. State that changes behind the host's back,
/// such as a model an audio thread writes, has to ask for its frames there.
pub trait App {
    /// Build the frame for time `t`, in seconds since the host started.
    ///
    /// Measure with `metrics` rather than a shaper of your own: layout is
    /// computed from font metrics, so measuring with one font and drawing with
    /// another puts the text somewhere other than the box reserved for it.
    /// The host passes the same face it will render with.
    fn scene(&self, t: f64, metrics: &mut dyn TextMeasure) -> Scene;

    /// Apply one intent. The toolkit never touches application state itself.
    ///
    /// The default ignores them, which is what a scene with no controls wants.
    fn apply(&mut self, action: Action) {
        let _ = action;
    }

    /// What the pointer is over and what it holds down, before each scene
    /// built.
    ///
    /// For drawing a control as hovered or pressed, which is the router's
    /// knowledge and not the application's state: nothing writes it, nothing
    /// undoes it. `pressed` is every control held down: a button while the
    /// pointer holding it is over it, a control being dragged wherever its
    /// pointer is, one for each finger. The default ignores them.
    fn pointer(&mut self, hover: Option<Id>, pressed: &[Id]) {
        let _ = (hover, pressed);
    }

    /// The text field that has the keyboard and the edit it is in, before
    /// each scene built while either has changed.
    ///
    /// For drawing the field holding what is being typed, with its selection
    /// and its caret: the router's, like the pointer, until it writes
    /// [`Action::SetText`]. The default ignores it.
    fn focus(&mut self, focused: Option<(Id, &TextEdit)>) {
        let _ = focused;
    }

    /// Draw in `scheme` from the next frame on.
    ///
    /// Told once before the first frame and again whenever it changes. The
    /// viewer passes what the window system asked for, unless `--scheme` or
    /// the sidebar said otherwise; a plugin host passes what it was opened
    /// with, since neither CLAP nor baseview reports one. No default, because
    /// one that ignored it is how six document hosts came to stay dark
    /// whatever the sidebar said: an application with a single look says so.
    fn scheme(&mut self, scheme: Scheme);

    /// How much larger than written the reader wants text, from the next
    /// frame on: the system's text size, or what its user picked.
    ///
    /// Told once before the first frame and again whenever it changes. A
    /// document hands it to what it multiplies `text_scale` into; an app
    /// that builds its scene in Rust multiplies its type sizes by it. No
    /// default, for the reason [`scheme`](Self::scheme) has none: an app
    /// whose type is not for reading, or that is drawn only at one size,
    /// says so.
    fn text_scale(&mut self, scale: f32);

    /// The area the scene is drawn in, from the next frame on, in the
    /// scene's pixels: logical pixels on a desktop, dp on a phone. `None` is
    /// no window, as for a PNG.
    ///
    /// Told before the first frame and whenever it changes. A scene with a
    /// size of its own is scaled to fit it whatever the app does with it,
    /// so the default ignores it; a document that says `fill` is laid out in
    /// it.
    fn window(&mut self, window: Option<Size>) {
        let _ = window;
    }

    /// How far in from each edge of the window the system draws over it,
    /// from the next frame on, in the same pixels as
    /// [`window`](App::window): on a phone, the status and navigation bars
    /// and a camera's cutout.
    ///
    /// Told before the first frame by a host that knows, and whenever they
    /// change; a host whose window is all its own never tells, and they are
    /// nothing. The default ignores them; a document that says `fill` reads
    /// them as `window.inset`.
    fn inset(&mut self, inset: Edges) {
        let _ = inset;
    }

    /// Whether the scenes last built could look different in a window of
    /// another size, or with other insets, with nothing else changed: so
    /// whether a resize is built for, or the scenes last built are drawn
    /// again, scaled.
    ///
    /// Told of the window all the same, which the next scene built for
    /// anything else is built in. The default says they could; a document
    /// of a size of its own says they could not.
    fn reads_window(&self) -> bool {
        true
    }

    /// The window title, where the host owns the window. A plugin's belongs
    /// to its host, which does not ask.
    fn title(&self) -> &str {
        "fairlightui"
    }

    /// When the application next needs a scene built that nothing else will
    /// ask for.
    ///
    /// Asked after every frame drawn, at the time it was drawn for, and a
    /// frame asked for here builds the scene again. An answer never puts off
    /// an earlier one: a transition drawing every refresh does not keep
    /// pushing an `After` back. Input that applies an intent or moves the
    /// hover is drawn regardless.
    ///
    /// The default is [`NextFrame::Now`], a frame at every refresh, which is
    /// correct for anything and wasteful for a scene that is standing still.
    /// A plugin whose meters move ten times a second should answer `After` a
    /// tenth of a second while they move and [`NextFrame::Idle`] once they
    /// rest, and leave the GPU to the audio thread it shares a machine with.
    fn next_frame(&self, t: f64) -> NextFrame {
        let _ = t;
        NextFrame::Now
    }

    /// How many times the application has started over, asked after each
    /// scene is built.
    ///
    /// A scene from a new generation is drawn as it is, with nothing
    /// arriving and nothing leaving: a document reloaded may have moved every
    /// key, and the frame after a save is not every element appearing at
    /// once. The default never starts over.
    fn generation(&self) -> u64 {
        0
    }

    /// Whether a frame asked for by [`NextFrame::After`] has anything new to
    /// show, asked when its time comes.
    ///
    /// `false` skips it and asks again after the same wait, which is how a
    /// host watching a file for edits costs a file's timestamp rather than a
    /// frame. The default is `true`.
    ///
    /// Every host asks: a timed frame is kept by the [`Front`]'s build
    /// thread, which asks this when its time comes.
    fn wake(&self) -> bool {
        true
    }

    /// What the application has to say since it was last asked, taken after
    /// each scene is built and each change of scheme.
    ///
    /// The viewer prints them, and `--check` fails if any is a fault; the
    /// plugin host sends them to its log. A document host hands over its
    /// `Hosted::take_notices` here rather than printing them itself. The
    /// default has nothing to say.
    fn notices(&self) -> Vec<Notice> {
        Vec::new()
    }

    /// Say on each scene from the next on where its finishes were written,
    /// as [`Scene::sources`], or stop.
    ///
    /// For an editor that picks a surface and changes it in the file. The
    /// default knows nothing of where its finishes come from, and says
    /// nothing.
    fn sources(&mut self, on: bool) {
        let _ = on;
    }

    /// Make a revision of the source a scene's
    /// [`Sources`](fairlightui_core::source::Sources) described -- an edit,
    /// an undo, a commit -- and draw what it makes from the next scene on,
    /// or say why not in the notices. The default has no source to revise.
    fn revise(&mut self, revision: Revision) {
        let _ = revision;
    }

    /// Make several revisions in order, as [`revise`](Self::revise) each
    /// would: what the host does with those waiting together, so an app
    /// may make them for the cost of one.
    fn revise_all(&mut self, revisions: Vec<Revision>) {
        for revision in revisions {
            self.revise(revision);
        }
    }

    /// Hear a message from the host, or from another app by way of it, and
    /// say whether the scene has to be built again for it.
    ///
    /// The default takes none: a message sent to an app that does not
    /// expect them is a mistake in whoever sent it.
    fn message(&mut self, message: Message) -> bool {
        let _ = message;
        panic!("this app takes no messages");
    }

    /// What the app has to ask of the host since it was last asked, taken
    /// after each message and intent it hears and each scene it builds. The
    /// default asks nothing.
    fn outbox(&mut self) -> Vec<Message> {
        Vec::new()
    }

    /// The system asked to go back, as Android's back button and gesture
    /// do: go back somewhere, and say whether it did, which builds the scene
    /// again.
    ///
    /// One that did not is at its start, and the host does what the system
    /// would: Android's puts it in the background. The default goes nowhere.
    fn back(&mut self) -> bool {
        false
    }

    /// Where the scene goes in a window that shows several, asked with each
    /// scene built. The default is the canvas, which is where an app on its
    /// own is drawn.
    fn anchor(&self) -> layout::Anchor {
        layout::Anchor::Canvas
    }

    /// How many views the app draws, asked once, when it is made.
    ///
    /// A view is a scene of its own, placed by its own anchor and routed by
    /// its own router. An app whose parts go to different places in a window
    /// -- a panel against each edge, an outline over the canvas -- draws a
    /// view for each, all from its one state: they are built on one thread,
    /// and those built together are published together, so no view is ever
    /// drawn a build behind another. The methods that take a view are about
    /// one of them; the rest are the app's. The default is one view, whose
    /// methods are those without.
    fn views(&self) -> usize {
        1
    }

    /// Build view `view`'s scene; see [`scene`](App::scene).
    ///
    /// The scene returned last for the view, the same `Arc`, says it has not
    /// changed, and is not drawn again. Every view is asked whenever anything
    /// of the app's own might have changed it -- an intent applied in any
    /// view, a message, the scheme -- so an app keeps a view's scene for as
    /// long as what it shows has not changed. The default is the one view's.
    fn view_scene(&self, view: usize, t: f64, metrics: &mut dyn TextMeasure) -> Arc<Scene> {
        assert_eq!(view, 0, "an app of one view");
        Arc::new(self.scene(t, metrics))
    }

    /// Apply an intent from a control in `view`; see [`apply`](App::apply).
    fn view_apply(&mut self, view: usize, action: Action) {
        assert_eq!(view, 0, "an app of one view");
        self.apply(action)
    }

    /// What the pointer is over and holds down in `view`; see
    /// [`pointer`](App::pointer).
    fn view_pointer(&mut self, view: usize, hover: Option<Id>, pressed: &[Id]) {
        assert_eq!(view, 0, "an app of one view");
        self.pointer(hover, pressed)
    }

    /// The text field in `view` that has the keyboard; see
    /// [`focus`](App::focus).
    fn view_focus(&mut self, view: usize, focused: Option<(Id, &TextEdit)>) {
        assert_eq!(view, 0, "an app of one view");
        self.focus(focused)
    }

    /// Where `view` goes; see [`anchor`](App::anchor).
    fn view_anchor(&self, view: usize) -> layout::Anchor {
        assert_eq!(view, 0, "an app of one view");
        self.anchor()
    }
}

/// So a host can hold whichever app it was given as `Box<dyn App>`.
impl<A: App + ?Sized> App for Box<A> {
    fn scene(&self, t: f64, metrics: &mut dyn TextMeasure) -> Scene {
        (**self).scene(t, metrics)
    }

    fn apply(&mut self, action: Action) {
        (**self).apply(action)
    }

    fn pointer(&mut self, hover: Option<Id>, pressed: &[Id]) {
        (**self).pointer(hover, pressed)
    }

    fn focus(&mut self, focused: Option<(Id, &TextEdit)>) {
        (**self).focus(focused)
    }

    fn scheme(&mut self, scheme: Scheme) {
        (**self).scheme(scheme)
    }

    fn text_scale(&mut self, scale: f32) {
        (**self).text_scale(scale)
    }

    fn window(&mut self, window: Option<Size>) {
        (**self).window(window)
    }

    fn inset(&mut self, inset: Edges) {
        (**self).inset(inset)
    }

    fn reads_window(&self) -> bool {
        (**self).reads_window()
    }

    fn title(&self) -> &str {
        (**self).title()
    }

    fn next_frame(&self, t: f64) -> NextFrame {
        (**self).next_frame(t)
    }

    fn generation(&self) -> u64 {
        (**self).generation()
    }

    fn wake(&self) -> bool {
        (**self).wake()
    }

    fn message(&mut self, message: Message) -> bool {
        (**self).message(message)
    }

    fn outbox(&mut self) -> Vec<Message> {
        (**self).outbox()
    }

    fn back(&mut self) -> bool {
        (**self).back()
    }

    fn anchor(&self) -> layout::Anchor {
        (**self).anchor()
    }

    fn notices(&self) -> Vec<Notice> {
        (**self).notices()
    }

    fn sources(&mut self, on: bool) {
        (**self).sources(on)
    }

    fn revise(&mut self, revision: Revision) {
        (**self).revise(revision)
    }

    fn revise_all(&mut self, revisions: Vec<Revision>) {
        (**self).revise_all(revisions)
    }

    fn views(&self) -> usize {
        (**self).views()
    }

    fn view_scene(&self, view: usize, t: f64, metrics: &mut dyn TextMeasure) -> Arc<Scene> {
        (**self).view_scene(view, t, metrics)
    }

    fn view_apply(&mut self, view: usize, action: Action) {
        (**self).view_apply(view, action)
    }

    fn view_pointer(&mut self, view: usize, hover: Option<Id>, pressed: &[Id]) {
        (**self).view_pointer(view, hover, pressed)
    }

    fn view_focus(&mut self, view: usize, focused: Option<(Id, &TextEdit)>) {
        (**self).view_focus(view, focused)
    }

    fn view_anchor(&self, view: usize) -> layout::Anchor {
        (**self).view_anchor(view)
    }
}

/// What `--check` says about a host's own scene: everything `app` said
/// building a first frame in each scheme.
///
/// A host's scene has nothing to load, so this is the whole of checking it,
/// as building a first frame in each scheme is for a `.fui`.
pub fn check(app: &mut (impl App + ?Sized), metrics: &mut dyn TextMeasure) -> Vec<Notice> {
    let mut said = Vec::new();
    for scheme in Scheme::ALL {
        app.scheme(scheme);
        app.scene(0.0, metrics);
        said.extend(app.notices());
    }
    said
}

/// How often a host whose scene is standing still looks at the file it came
/// from, so an edit is drawn without anything else waking the window.
pub const RELOAD_POLL: Duration = Duration::from_millis(250);

/// How often a document fed from an audio thread looks for something new
/// in its feeds: about a refresh, since a meter moves at the display's
/// rate. Looking costs an atomic load a feed, and finding nothing builds
/// nothing.
pub const FEED_POLL: Duration = Duration::from_micros(16_667);

/// How long after the last keystroke in a document's text a
/// [`DocumentApp`]'s scenes say again where everything was written, while
/// an inspector asks: a little longer than the gap between keys in a word,
/// so a word typed costs a keystroke's frame a key and that only once.
pub const TYPING_PAUSE: Duration = Duration::from_millis(250);

/// The router, the animator and the glyphs for one scene drawn frame after
/// frame.
///
/// Hit-testing reads the scene as built, which is where things are going,
/// scrolled where the router has scrolled it; the animator says where they
/// are drawn on the way, and the glyphs are placed for the list as drawn.
pub struct Pane {
    pub ui: Ui,
    pub animator: Animator,
    pub glyphs: text::Glyphs,
}

impl Pane {
    pub fn new() -> Self {
        Pane { ui: Ui::new(), animator: Animator::new(), glyphs: text::Glyphs::new() }
    }

    /// What the router has hovered and held.
    pub fn pointer(&self) -> (Option<Id>, Vec<Id>) {
        (self.ui.hover(), self.ui.pressed())
    }

    /// `list` as drawn at `t`: on its way, and scrolled.
    ///
    /// Scrolled after the animator, so content moving with a scroll is not
    /// a change it springs after.
    pub fn shown<'a>(&mut self, list: &'a DisplayList, t: f64) -> Cow<'a, DisplayList> {
        self.ui.advance(t);
        match self.animator.present(list, t) {
            Cow::Borrowed(list) => self.ui.scrolled(list),
            Cow::Owned(list) => Cow::Owned(self.ui.scrolled(&list).into_owned()),
        }
    }

    /// Whether what is drawn moves with nothing built: a transition on its
    /// way, or a scroll coasting. Either wants another frame.
    pub fn moving(&self) -> bool {
        self.animator.moving() || self.ui.coasting()
    }

    /// Draw `scene` into `target`, `width` by `height`, at `t`, placed by
    /// `fit`, and say whether it is still moving, which wants another frame.
    ///
    /// SDR, at a white scale of one and no OOTF: how a host draws that asks
    /// the display nothing, which the plugin, phone and web hosts do.
    ///
    /// Through pixel mode at 1:1, as the desktop viewer draws: a swapchain's
    /// image holds nothing of the last frame, so the frame is kept in a
    /// texture of the renderer's and copied out, and only what changed since
    /// the last is drawn again into it. Most frames change a control or
    /// nothing, and cost that rather than the window.
    pub fn draw_sdr(
        &mut self,
        scene: &Scene,
        renderer: &mut Renderer,
        target: &Target,
        (width, height): (u32, u32),
        t: f64,
        fit: Fit,
    ) -> bool {
        let display = self.shown(&scene.display, t).fitted(fit);
        let frame = Frame {
            display: &display,
            materials: &scene.materials,
            lighting: scene.lighting.scaled(fit.scale),
            transform: OutputTransform::Sdr,
            white_scale: 1.0,
            gamma: OOTF_UNITY,
            glyphs: self.glyphs.update(&display),
            view: fairlightui_gpu::View::Lit,
        };
        renderer.render_magnified(
            &frame,
            (width, height),
            Magnify { scale: 1.0, origin: (0, 0) },
            &target.view,
            target.format,
        );
        self.moving()
    }
}

impl Default for Pane {
    fn default() -> Self {
        Pane::new()
    }
}

/// An app, its last scene, and the [`Pane`] that routes input to it and draws
/// it.
///
/// A host feeds it events with [`input`](Self::input), asks it to
/// [`build`](Self::build) before each frame, which does nothing unless
/// something the scene is built from has changed, and asks it when the next
/// frame is wanted with [`schedule`](Self::schedule). How a host gets that
/// frame from its window system is its own business.
pub struct Editor<A: App> {
    pub app: A,
    /// The shaper the app measures with. One for the life of the editor: it
    /// caches measurements, and some of the win is across frames.
    pub metrics: Shaper,
    pub pane: Pane,
    /// Where cut and copied text goes and pasted text comes from. One of the
    /// editor's own until a host gives it the system's.
    pub clipboard: Box<dyn Clipboard>,
    built: Built,
}

impl<A: App> Editor<A> {
    pub fn new(app: A) -> Self {
        Editor::with_metrics(app, fairlightui_text::bundled::shaper())
    }

    /// The same, measuring with a shaper already warmed by frames built
    /// before there was a window.
    pub fn with_metrics(app: A, metrics: Shaper) -> Self {
        Editor { app, metrics, pane: Pane::new(), clipboard: Box::new(LocalClipboard::default()), built: Built::new(1) }
    }

    /// The scene as last built, once there is one.
    pub fn scene(&self) -> Option<&Scene> {
        self.built.views[0].scene.as_deref()
    }

    /// The scene as last built and the pane that draws it, apart, so the
    /// pane can draw the scene.
    pub fn drawing(&mut self) -> (Option<&Scene>, &mut Pane) {
        (self.built.views[0].scene.as_deref(), &mut self.pane)
    }

    /// Tell the app which scheme to draw in, if that is not what it was last
    /// told, and say whether it was.
    pub fn scheme(&mut self, scheme: Scheme) -> bool {
        self.built.scheme(&mut self.app, scheme)
    }

    /// Tell the app how much larger than written its reader wants text, if
    /// that is not what it was last told, and say whether it was.
    pub fn text_scale(&mut self, scale: f32) -> bool {
        self.built.text_scale(&mut self.app, scale)
    }

    /// Tell the app the area the scene is drawn in, in the scene's pixels,
    /// if that is not what it was last told, and say whether the scene is
    /// built again for it: it is not where it could not look different in
    /// it ([`App::reads_window`]).
    ///
    /// A host calls it before each build with its drawable area divided by
    /// the display's scale: a scene that fills the window is then laid out
    /// at its size, and drawn one scene pixel to one logical pixel.
    pub fn window(&mut self, window: Size) -> bool {
        self.built.window(&mut self.app, window)
    }

    /// Tell the app the window's insets, in the scene's pixels, if they are
    /// not what it was last told, and say whether the scene is built again
    /// for them, as [`window`](Self::window) does.
    pub fn inset(&mut self, inset: Edges) -> bool {
        self.built.inset(&mut self.app, inset)
    }

    /// Route one input event and apply whatever intents it produced.
    ///
    /// Returns whether it changed anything drawn: an intent applied, what
    /// is hovered or held, a scroll, or a text field's focus or caret. A
    /// pointer moving over a control it was already over changes none of
    /// them. A scroll draws the scene built; the rest build it again.
    pub fn input(&mut self, event: Event) -> bool {
        // Nothing has been drawn, so there is nothing to hit. Not an error: a
        // pointer can be inside the window before the first frame.
        let Some(scene) = self.built.views[0].scene.as_ref() else { return false };
        let before = seen(&self.pane.ui);
        let actions = self.pane.ui.event(event, &scene.display);
        self.built.applied(&mut self.app, 0, actions) || seen(&self.pane.ui) != before
    }

    /// A key pressed, for the text field that has the keyboard, and say
    /// whether it changed anything drawn. What the key types comes to
    /// [`text`](Self::text).
    pub fn key(&mut self, press: KeyPress) -> bool {
        let Some(scene) = self.built.views[0].scene.as_ref() else { return false };
        let before = self.pane.ui.edits();
        let actions = self.pane.ui.key(press, &scene.display, &mut *self.clipboard);
        self.built.applied(&mut self.app, 0, actions) || self.pane.ui.edits() != before
    }

    /// Text typed into the field that has the keyboard, and say whether it
    /// changed anything drawn.
    pub fn text(&mut self, text: &str) -> bool {
        let before = self.pane.ui.edits();
        let actions = self.pane.ui.text(text);
        self.built.applied(&mut self.app, 0, actions) || self.pane.ui.edits() != before
    }

    /// Whether a text field, or a control that takes the keys itself, has
    /// the keyboard, so a host knows whether keys are the app's or its own.
    pub fn typing(&self) -> bool {
        self.pane.ui.focused().is_some() || self.pane.ui.keyed().is_some()
    }

    /// The system asked to go back: ask the app, and say whether it went
    /// somewhere; see [`App::back`]. One that did not is the host's to let
    /// go of.
    pub fn back(&mut self) -> bool {
        self.built.back(&mut self.app)
    }

    /// Build the scene for `t`, at `now`, if anything it is built from has
    /// changed, and say whether it did.
    ///
    /// A new generation snaps the animator, so the scene is drawn as it is.
    pub fn build(&mut self, t: f64, now: Instant) -> bool {
        let pointer = self.pane.pointer();
        let ui = &self.pane.ui;
        match self.built.build(&mut self.app, &mut self.metrics, t, now, &[(&pointer, (ui.edits(), ui.focused()))]) {
            None => false,
            Some((_, snap)) => {
                if snap {
                    self.pane.animator.snap_next();
                }
                true
            }
        }
    }

    /// Ask the app when it next wants a scene built, as of `t` and `now`, and
    /// say when the earliest frame asked for and not yet built is due.
    ///
    /// Asked after every frame drawn, and whenever something wakes the
    /// window. A later answer never puts off an earlier one, so a transition
    /// asking every refresh does not keep pushing an `After` back. A time at
    /// or before `now` is a frame wanted at once.
    pub fn schedule(&mut self, t: f64, now: Instant) -> Option<Instant> {
        self.built.schedule(&self.app, t, now)
    }

    /// Build the scene again for a frame at `at`, as an answer from
    /// [`App::next_frame`] would, for a host that wants frames of its own.
    pub fn ask(&mut self, at: Instant) {
        self.built.ask(at);
    }

    /// Draw the scene as last built into `target`, `width` by `height`, at
    /// `t`, placed by `fit`, and say whether it is still moving, which wants
    /// another frame: see [`Pane::moving`].
    ///
    /// SDR, at a white scale of one and no OOTF: how a host draws that asks
    /// the display nothing, which the plugin and web hosts do. The viewer
    /// queries the display and draws for itself. Hit-testing reads the scene
    /// as built, which is where things are going; this draws where they are
    /// on the way.
    pub fn draw_sdr(&mut self, renderer: &mut Renderer, target: &Target, size: (u32, u32), t: f64, fit: Fit) -> bool {
        let scene = self.built.views[0].scene.as_ref().expect("a scene is built before it is drawn");
        self.pane.draw_sdr(scene, renderer, target, size, t, fit)
    }

    /// The time a scheduled frame was due has come, at `now`: say whether to
    /// draw it, or when to look again because [`App::wake`] said there is
    /// nothing new.
    pub fn woken(&mut self, now: Instant) -> Option<Instant> {
        self.built.woken(&self.app, now)
    }
}

/// What a router has that the app is told of or draws: the hover, the press,
/// a scroll, and a text field's edits.
fn seen(ui: &Ui) -> (Option<Id>, Vec<Id>, u64, u64) {
    (ui.hover(), ui.pressed(), ui.scroll_moves(), ui.edits())
}

/// The app's last scenes, one for each view, and whether each is still
/// what the app would build.
///
/// A scene is built from the app's state, the clock, the pointer and the
/// scheme, and from nothing else. Everything after it -- the fit, the
/// viewer's pan and zoom and rig, the window's size -- is the host's, and
/// changing any of it draws this scene again rather than building another.
struct Built {
    views: Vec<Shown>,
    /// The scheme as the app was last told it.
    scheme: Option<Scheme>,
    text_scale: Option<f32>,
    /// The window as the app was last told it.
    window: Option<Size>,
    /// The insets as the app was last told them, nothing until it is.
    inset: Edges,
    /// The app's generation when its scenes were last built.
    generation: u64,
    /// The earliest time the app asked for a scene to be built at, until a
    /// scene is built at or after it.
    ///
    /// The app is asked after every frame drawn, and a transition or a
    /// pointer moving draws frames of their own. Were each answer of `After`
    /// measured afresh from the frame that asked, those frames would put it
    /// off for as long as they kept coming.
    asked: Option<Instant>,
    /// The wait the app last asked for, for a timed wake that found nothing
    /// new and has to be put back.
    wait: Option<Duration>,
}

/// One view's last scene, and what it was built from of the router's.
#[derive(Default)]
struct Shown {
    scene: Option<Arc<Scene>>,
    /// Something of the app's changed since `scene` was built: an intent
    /// applied, the scheme, a message.
    stale: bool,
    /// The pointer as the app was last told it.
    pointer: (Option<Id>, Vec<Id>),
    /// The router's count of edits when the app was last told the focus.
    edits: u64,
}

/// What a view's router has that its scene is built from: the pointer, and
/// its count of edits and the text field that has the keyboard.
type Seen<'a> = (&'a (Option<Id>, Vec<Id>), (u64, Option<(Id, &'a TextEdit)>));

impl Built {
    fn new(views: usize) -> Built {
        Built {
            views: (0..views).map(|_| Shown::default()).collect(),
            scheme: None,
            text_scale: None,
            window: None,
            inset: Edges::default(),
            generation: 0,
            asked: None,
            wait: None,
        }
    }

    /// Every view has to be asked for its scene again.
    fn stale(&mut self) {
        for view in &mut self.views {
            view.stale = true;
        }
    }

    fn scheme(&mut self, app: &mut (impl App + ?Sized), scheme: Scheme) -> bool {
        if self.scheme == Some(scheme) {
            return false;
        }
        self.scheme = Some(scheme);
        self.stale();
        app.scheme(scheme);
        true
    }

    fn text_scale(&mut self, app: &mut (impl App + ?Sized), scale: f32) -> bool {
        if self.text_scale == Some(scale) {
            return false;
        }
        self.text_scale = Some(scale);
        self.stale();
        app.text_scale(scale);
        true
    }

    /// Tell `app` the window, and say whether its scenes are to be built
    /// again for it: not where they could not look different in it.
    fn window(&mut self, app: &mut (impl App + ?Sized), window: Size) -> bool {
        if self.window == Some(window) {
            return false;
        }
        self.window = Some(window);
        let reads = app.reads_window();
        if reads {
            self.stale();
        }
        app.window(Some(window));
        reads
    }

    /// Tell `app` the insets, and say whether its scenes are to be built
    /// again for them, as [`window`](Self::window) does.
    fn inset(&mut self, app: &mut (impl App + ?Sized), inset: Edges) -> bool {
        if self.inset == inset {
            return false;
        }
        self.inset = inset;
        let reads = app.reads_window();
        if reads {
            self.stale();
        }
        app.inset(inset);
        reads
    }

    /// Ask `app` to go back, and build again if it went somewhere.
    fn back(&mut self, app: &mut (impl App + ?Sized)) -> bool {
        let went = app.back();
        if went {
            self.stale();
        }
        went
    }

    /// Apply `actions` from `view`'s controls and say whether there were
    /// any.
    fn applied(&mut self, app: &mut (impl App + ?Sized), view: usize, actions: Vec<Action>) -> bool {
        let acted = !actions.is_empty();
        for action in actions {
            app.view_apply(view, action);
        }
        if acted {
            self.stale();
        }
        acted
    }

    /// Build the scene of each view for `t`, at `now`, if anything it is
    /// built from has changed, with each view's router as it is now in
    /// `seen`.
    ///
    /// `None` if no view has a new scene; otherwise which do, and whether
    /// they are of a new generation, which the animator snaps to.
    fn build(
        &mut self,
        app: &mut (impl App + ?Sized),
        metrics: &mut Shaper,
        t: f64,
        now: Instant,
        seen: &[Seen<'_>],
    ) -> Option<(Vec<usize>, bool)> {
        assert_eq!(seen.len(), self.views.len(), "a router for each view");
        if self.asked.is_some_and(|at| at <= now) {
            self.asked = None;
            self.stale();
        }
        let mut new = Vec::new();
        for (i, (view, &(pointer, (edits, focused)))) in self.views.iter_mut().zip(seen).enumerate() {
            if view.scene.is_some() && !view.stale && *pointer == view.pointer && edits == view.edits {
                continue;
            }
            if *pointer != view.pointer {
                app.view_pointer(i, pointer.0, &pointer.1);
                view.pointer = pointer.clone();
            }
            if edits != view.edits {
                app.view_focus(i, focused);
                view.edits = edits;
            }
            let scene = app.view_scene(i, t, metrics);
            view.stale = false;
            if view.scene.as_ref().is_some_and(|was| Arc::ptr_eq(was, &scene)) {
                continue;
            }
            view.scene = Some(scene);
            new.push(i);
        }
        if new.is_empty() {
            return None;
        }
        let generation = app.generation();
        let snap = generation != self.generation;
        self.generation = generation;
        Some((new, snap))
    }

    fn schedule(&mut self, app: &(impl App + ?Sized), t: f64, now: Instant) -> Option<Instant> {
        let at = match app.next_frame(t) {
            NextFrame::Now => Some(now),
            NextFrame::After(wait) => {
                self.wait = Some(wait);
                // Too far off to represent is never.
                now.checked_add(wait)
            }
            NextFrame::Idle => None,
        };
        if let Some(at) = at {
            self.ask(at);
        }
        self.asked
    }

    fn ask(&mut self, at: Instant) {
        self.asked = Some(self.asked.map_or(at, |asked| asked.min(at)));
    }

    fn woken(&mut self, app: &(impl App + ?Sized), now: Instant) -> Option<Instant> {
        if app.wake() {
            return None;
        }
        let wait = self.wait.expect("a frame asked for by time was asked for with `After`");
        let at = now + wait;
        self.asked = Some(at);
        Some(at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fairlightui_core::build::Builder;
    use fairlightui_core::geom::Size;
    use fairlightui_core::window::DevicePoint;
    use fairlightui_core::interact::{Button, EventKind};
    use fairlightui_core::layout;
    use fairlightui_core::lighting::Lighting;
    use fairlightui_core::material::MaterialTable;
    use fairlightui_core::motion::{Motion, Spring};
    use fairlightui_core::node::{Node, Style};
    use fairlightui_core::paint_kind::Albedo;
    use fairlightui_core::semantics::{Actions, Role, Semantics};
    use std::cell::Cell;

    const BUTTON: Id = Id::new("button");

    /// A button that springs to `x`, and a record of what it was told.
    #[derive(Default)]
    struct Springy {
        x: f32,
        generation: u64,
        pointers: Vec<(Option<Id>, Vec<Id>)>,
        schemes: Vec<Scheme>,
        text_scales: Vec<f32>,
        windows: Vec<Option<Size>>,
        insets: Vec<Edges>,
        built: Cell<usize>,
        applied: Vec<Action>,
        next: Option<NextFrame>,
        fresh: Cell<bool>,
        /// Of a size of its own, so the same in a window of any size.
        fixed: bool,
    }

    impl App for Springy {
        fn scene(&self, _t: f64, metrics: &mut dyn TextMeasure) -> Scene {
            self.built.set(self.built.get() + 1);
            let mut b = Builder::new();
            let tree = b.build(Node::fill(Style::stack().fill(), Albedo::hex(0x343434)), |b| {
                b.leaf(
                    Node::rounded(Style::stack().at(self.x, 50.0).size(100.0, 100.0), Albedo::hex(0x424648), 8.0)
                        .id(BUTTON)
                        .motion(Motion::Spring(Spring::new(0.3, 0.0)))
                        .semantics(Semantics::new(Role::Button).label("GO").actions(Actions::ACTIVATE)),
                );
            });
            let layout = layout::solve(tree, Size::new(400.0, 200.0), metrics);
            Scene::new(fairlightui_core::display::flatten(tree, &layout), MaterialTable::new(), Lighting::STUDIO)
        }

        fn apply(&mut self, action: Action) {
            self.applied.push(action);
        }

        fn pointer(&mut self, hover: Option<Id>, pressed: &[Id]) {
            self.pointers.push((hover, pressed.to_vec()));
        }

        fn scheme(&mut self, scheme: Scheme) {
            self.schemes.push(scheme);
        }

        fn text_scale(&mut self, scale: f32) {
            self.text_scales.push(scale);
        }

        fn window(&mut self, window: Option<Size>) {
            self.windows.push(window);
        }

        fn reads_window(&self) -> bool {
            !self.fixed
        }

        fn inset(&mut self, inset: Edges) {
            self.insets.push(inset);
        }

        fn next_frame(&self, _t: f64) -> NextFrame {
            self.next.unwrap_or(NextFrame::Idle)
        }

        fn generation(&self) -> u64 {
            self.generation
        }

        fn wake(&self) -> bool {
            self.fresh.get()
        }

        /// Back to where it started, from anywhere else.
        fn back(&mut self) -> bool {
            let went = self.x != 0.0;
            self.x = 0.0;
            went
        }
    }

    fn at(kind: EventKind, x: f32, y: f32) -> Event {
        Event::new(kind, DevicePoint::new(x, y), 0.0)
    }

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn back_builds_again_only_where_the_app_went_somewhere() {
        let mut ed = Editor::new(Springy { x: 100.0, ..Springy::default() });
        let now = Instant::now();
        assert!(ed.build(0.0, now));
        assert!(ed.back());
        assert!(ed.build(0.0, now), "built for where it went");
        assert!(!ed.back(), "at its start");
        assert!(!ed.build(0.0, now), "not built for going nowhere");
    }

    #[test]
    fn a_new_window_is_told_once_and_builds_the_scene_again() {
        let mut ed = Editor::new(Springy::default());
        let now = Instant::now();
        ed.window(Size::new(400.0, 200.0));
        assert!(ed.build(0.0, now));
        assert!(!ed.window(Size::new(400.0, 200.0)), "the same window again");
        assert!(!ed.build(0.0, now), "built again for a window that did not change");
        assert!(ed.window(Size::new(200.0, 400.0)));
        assert!(ed.build(0.0, now), "not built for a turned window");
        assert_eq!(ed.app.windows, [Some(Size::new(400.0, 200.0)), Some(Size::new(200.0, 400.0))]);
    }

    /// An app the same in a window of any size is told a new window and
    /// new insets, and drawn again as it was, not built again.
    #[test]
    fn a_new_window_builds_nothing_for_an_app_that_does_not_read_it() {
        let mut ed = Editor::new(Springy { fixed: true, ..Springy::default() });
        let now = Instant::now();
        ed.window(Size::new(400.0, 200.0));
        assert!(ed.build(0.0, now), "the first scene");
        assert!(!ed.window(Size::new(200.0, 400.0)));
        assert!(!ed.inset(Edges { left: 0.0, top: 24.0, right: 0.0, bottom: 0.0 }));
        assert!(!ed.build(0.0, now), "built for a window it does not read");
        assert_eq!(ed.app.windows, [Some(Size::new(400.0, 200.0)), Some(Size::new(200.0, 400.0))]);
        assert_eq!(ed.app.insets.len(), 1, "told the insets all the same");
    }

    #[test]
    fn new_insets_are_told_once_and_build_the_scene_again() {
        let mut ed = Editor::new(Springy::default());
        let now = Instant::now();
        assert!(!ed.inset(Edges::ZERO), "nothing, which it was until told");
        assert!(ed.build(0.0, now));
        let bars = Edges { left: 0.0, top: 24.0, right: 0.0, bottom: 48.0 };
        assert!(ed.inset(bars));
        assert!(!ed.inset(bars), "the same insets again");
        assert!(ed.build(0.0, now), "not built for new insets");
        assert_eq!(ed.app.insets, [bars]);
    }

    #[test]
    fn hover_and_press_reach_the_app_before_the_scene_is_built() {
        let now = Instant::now();
        let mut ed = Editor::new(Springy::default());
        assert!(ed.build(0.0, now));

        assert!(ed.input(at(EventKind::PointerMove, 50.0, 100.0)), "hovering changed nothing");
        assert!(ed.build(0.1, now));
        assert_eq!(ed.app.pointers, [(Some(BUTTON), vec![])]);

        assert!(ed.input(at(EventKind::PointerDown(Button::Left), 50.0, 100.0)));
        assert!(ed.build(0.2, now));
        assert_eq!(ed.app.pointers.last(), Some(&(Some(BUTTON), vec![BUTTON])));

        assert!(ed.input(at(EventKind::PointerUp(Button::Left), 50.0, 100.0)));
        assert_eq!(ed.app.applied, [Action::Activate { id: BUTTON }]);
        assert!(ed.build(0.3, now));
        assert_eq!(ed.app.pointers.last(), Some(&(Some(BUTTON), vec![])));

        assert!(ed.input(at(EventKind::PointerLeave, 50.0, 100.0)));
        assert!(ed.build(0.4, now));
        assert_eq!(ed.app.pointers.last(), Some(&(None, vec![])));
        assert_eq!(ed.app.built.get(), 5);
    }

    #[test]
    fn a_pointer_that_changes_nothing_builds_nothing() {
        let now = Instant::now();
        let mut ed = Editor::new(Springy::default());
        ed.build(0.0, now);
        ed.input(at(EventKind::PointerMove, 50.0, 100.0));
        ed.build(0.1, now);
        assert!(!ed.input(at(EventKind::PointerMove, 60.0, 105.0)), "moved within the same control");
        assert!(!ed.build(0.2, now));
        assert!(ed.input(at(EventKind::PointerMove, 300.0, 10.0)), "moved off the control");
        assert!(ed.build(0.3, now));
        assert_eq!(ed.app.pointers, [(Some(BUTTON), vec![]), (None, vec![])]);
    }

    #[test]
    fn a_text_scale_is_told_once_and_builds_again() {
        let now = Instant::now();
        let mut ed = Editor::new(Springy::default());
        assert!(ed.text_scale(1.0));
        ed.build(0.0, now);
        assert!(!ed.text_scale(1.0), "the same text scale again");
        assert!(!ed.build(0.1, now));
        assert!(ed.text_scale(1.5));
        assert!(ed.build(0.2, now));
        assert_eq!(ed.app.text_scales, [1.0, 1.5]);
    }

    #[test]
    fn a_scheme_is_told_once_and_builds_again() {
        let now = Instant::now();
        let mut ed = Editor::new(Springy::default());
        assert!(ed.scheme(Scheme::Dark));
        ed.build(0.0, now);
        assert!(!ed.scheme(Scheme::Dark), "the same scheme again");
        assert!(!ed.build(0.1, now));
        assert!(ed.scheme(Scheme::Light));
        assert!(ed.build(0.2, now));
        assert_eq!(ed.app.schemes, [Scheme::Dark, Scheme::Light]);
    }

    #[test]
    fn a_change_springs_and_a_new_generation_snaps() {
        let now = Instant::now();
        let mut ed = Editor::new(Springy::default());
        ed.build(0.0, now);
        ed.pane.animator.present(&ed.built.views[0].scene.as_ref().unwrap().display, 0.0);

        ed.app.x = 200.0;
        ed.built.views[0].stale = true;
        ed.build(1.0, now);
        ed.pane.animator.present(&ed.built.views[0].scene.as_ref().unwrap().display, 1.0);
        assert!(ed.pane.animator.moving(), "a change of the same generation did not move");

        ed.app.x = 0.0;
        ed.app.generation = 1;
        ed.built.views[0].stale = true;
        ed.build(1.05, now);
        ed.pane.animator.present(&ed.built.views[0].scene.as_ref().unwrap().display, 1.05);
        assert!(!ed.pane.animator.moving(), "a new generation moved");
    }

    #[test]
    fn a_frame_asked_for_is_not_put_off_by_the_frames_before_it() {
        let t0 = Instant::now();
        let mut ed = Editor::new(Springy { next: Some(NextFrame::After(ms(1000))), ..Springy::default() });
        ed.build(0.0, t0);
        assert_eq!(ed.schedule(0.0, t0), Some(t0 + ms(1000)));
        // A transition's frames, each answered `After` a second again.
        for n in [16, 33, 50, 500, 900] {
            let now = t0 + ms(n);
            assert!(!ed.build(0.0, now), "built early, at {n}ms");
            assert_eq!(ed.schedule(0.0, now), Some(t0 + ms(1000)), "put off by the frame at {n}ms");
        }
        assert!(ed.build(0.0, t0 + ms(1000)), "the frame asked for built nothing");
        assert_eq!(ed.app.built.get(), 2);
    }

    #[test]
    fn something_sooner_is_taken_and_idle_keeps_what_was_asked() {
        let t0 = Instant::now();
        let mut ed = Editor::new(Springy { next: Some(NextFrame::After(ms(1000))), ..Springy::default() });
        ed.schedule(0.0, t0);
        ed.app.next = Some(NextFrame::After(ms(100)));
        assert_eq!(ed.schedule(0.0, t0), Some(t0 + ms(100)));
        ed.app.next = Some(NextFrame::Idle);
        assert_eq!(ed.schedule(0.0, t0 + ms(50)), Some(t0 + ms(100)), "idle forgot the frame asked for");
        ed.build(0.0, t0 + ms(100));
        assert_eq!(ed.schedule(0.0, t0 + ms(100)), None);
    }

    #[test]
    fn a_wake_with_nothing_new_is_put_back_by_the_same_wait() {
        let t0 = Instant::now();
        let mut ed = Editor::new(Springy { next: Some(NextFrame::After(ms(250))), ..Springy::default() });
        ed.build(0.0, t0);
        ed.schedule(0.0, t0);
        let woke = t0 + ms(250);
        assert_eq!(ed.woken(woke), Some(woke + ms(250)));
        assert!(!ed.build(0.0, woke), "a wake with nothing new built");
        ed.app.fresh.set(true);
        assert_eq!(ed.woken(woke + ms(250)), None);
        assert!(ed.build(0.0, woke + ms(250)));
    }
}
