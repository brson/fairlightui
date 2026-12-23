//! Hosting a `.fui` document as an [`App`], or as one view of one.
//!
//! The document itself lives in `fairlightui-lang`, which knows nothing about
//! windows. What is here is the reload loop -- stat the file, reparse when it
//! moves, and keep drawing the last good scene when it does not parse -- and
//! keeping the scene built while nothing it is built from changes:
//! [`DocumentView`], which [`DocumentApp`] is the `App` around, and which an
//! app of several views holds one of for each.
//!
//! A document can be fed from an audio thread, through the channels of
//! `fairlightui-rt`: [`DocumentView::listen`] takes a [`Feed`], which is
//! looked at every [`FEED_POLL`](crate::FEED_POLL), and what it holds is
//! offered to the controllers as a message from a `Link` is, before the
//! frame it is drawn in. The audio thread wakes no one; the poll finding
//! nothing builds nothing.

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use fairlightui_core::edit::TextEdit;
use fairlightui_core::geom::Size;
use fairlightui_core::node::{Edges, Id};
use fairlightui_core::source::Revision;
use fairlightui_core::text::TextMeasure;
use fairlightui_core::ui::Action;
use fairlightui_lang::{Document, Hosted, Notice, Scheme};
use fairlightui_rt::Feed;

use crate::{App, NextFrame, Scene};

/// A document drawn as a scene: on its own, or as one view of an app that
/// draws several.
///
/// [`Hosted`] -- the document and its controllers -- reloaded when a file it
/// was read from is saved, and the scene it last built, which
/// [`scene`](Self::scene) gives again while nothing it is built from has
/// changed: the model, by anyone's write, a reload, the window, the scheme,
/// the pointer and the field with the keyboard. That is what an app of
/// several [views](App::views) returns for a view that has not changed,
/// and what lets a host ask for every view whenever any may have.
pub struct DocumentView {
    hosted: Hosted,
    /// Whether a reload keeps every slot the old and new models share.
    carry: bool,
    /// What the router has under the pointer and holds down.
    pointer: (Option<Id>, Vec<Id>),
    /// The field with the keyboard and the edit it is in.
    focus: Option<(Id, TextEdit)>,
    /// The scene last built, and what it was built from.
    built: Option<(Built, Arc<Scene>)>,
    /// What the controllers are fed from, as from an audio thread.
    feeds: Vec<Box<dyn Feed>>,
    /// How many messages the feeds have dropped, until the notices are
    /// taken.
    dropped: u64,
}

/// Everything a document's scene is built from but the clock and the text
/// metrics, so two equal ones build the same scene of a document that does
/// not read the clock.
#[derive(Clone, PartialEq, Debug)]
struct Built {
    generation: u64,
    model: u64,
    window: Option<Size>,
    inset: Edges,
    scheme: Scheme,
    text_scale: f32,
    sources: bool,
    /// Whether the scene says everything, or only its text while the
    /// document is typed into; see [`Hosted::set_typing_pause`].
    explained: bool,
    pointer: (Option<Id>, Vec<Id>),
    focus: Option<(Id, TextEdit)>,
}

impl DocumentView {
    /// Draw `hosted`, its model started over by a reload.
    pub fn new(hosted: Hosted) -> DocumentView {
        DocumentView { hosted, carry: false, pointer: (None, Vec::new()), focus: None, built: None, feeds: Vec::new(), dropped: 0 }
    }

    /// Offer the controllers what `feed` holds before each frame, as
    /// messages, and look for it every [`FEED_POLL`](crate::FEED_POLL)
    /// while nothing else asks for a frame; see
    /// [`Controller::message`](fairlightui_lang::Controller::message).
    pub fn listen(&mut self, feed: impl Feed + 'static) {
        self.feeds.push(Box::new(feed));
    }

    /// Offer the controllers everything the feeds hold.
    fn hear_feeds(&mut self) {
        let hosted = &mut self.hosted;
        for feed in &mut self.feeds {
            feed.take(&mut |message| {
                hosted.message(&*message);
            });
            self.dropped += feed.dropped();
        }
    }

    /// What the feeds dropped since this was last asked, said once.
    pub fn take_notices(&mut self) -> Option<Notice> {
        match std::mem::take(&mut self.dropped) {
            0 => None,
            n => Some(Notice::Note(format!("{n} messages from the audio thread were dropped, since its ring was full\n"))),
        }
    }

    /// Keep, across a reload, every slot the old and new models share,
    /// rather than starting the model over: for a document whose model is
    /// state the user set, as a panel's width.
    pub fn carrying(mut self) -> DocumentView {
        self.carry = true;
        self
    }

    /// The document and its controllers.
    pub fn hosted(&self) -> &Hosted {
        &self.hosted
    }

    /// The document and its controllers, to tell or write into; a write
    /// that changes the model is seen by [`scene`](Self::scene).
    pub fn hosted_mut(&mut self) -> &mut Hosted {
        &mut self.hosted
    }

    /// Reload the document if a file it was read from has been saved
    /// since.
    pub fn refresh(&mut self) {
        match self.carry {
            true => self.hosted.reload_if_changed(|old, new| new.model.carry(&old.model)),
            false => self.hosted.reload_if_changed(|_, _| {}),
        }
    }

    /// A frame at `t`, built now; see [`Hosted::frame`].
    pub fn frame(&mut self, t: f64, metrics: &mut dyn TextMeasure) -> Scene {
        self.refresh();
        self.hear_feeds();
        self.build(t, metrics);
        (*self.built.as_ref().expect("just built").1).clone()
    }

    /// The scene at `t`: the one last built, the same `Arc`, unless what it
    /// is built from has changed since or it moves with the clock; see
    /// [`Hosted::reads_clock`].
    pub fn scene(&mut self, t: f64, metrics: &mut dyn TextMeasure) -> Arc<Scene> {
        self.refresh();
        self.hear_feeds();
        if self.stale() {
            self.build(t, metrics);
        }
        self.built.as_ref().expect("just built").1.clone()
    }

    /// Whether [`scene`](Self::scene) would build a scene other than the
    /// last, for a saved file and a fed message aside, which
    /// [`wake`](Self::wake) says.
    pub fn stale(&self) -> bool {
        self.hosted.reads_clock() || self.built.as_ref().is_none_or(|(was, _)| *was != self.inputs())
    }

    /// The scene last built, if one has been.
    pub fn last(&self) -> Option<&Arc<Scene>> {
        self.built.as_ref().map(|(_, scene)| scene)
    }

    fn inputs(&self) -> Built {
        let doc = &self.hosted.doc;
        Built {
            generation: self.hosted.generation(),
            model: doc.model.version(),
            window: doc.window(),
            inset: doc.inset(),
            scheme: doc.scheme(),
            text_scale: doc.text_scale(),
            sources: self.hosted.sources(),
            explained: self.hosted.explained_in().is_none_or(|left| left.is_zero()),
            pointer: self.pointer.clone(),
            focus: self.focus.clone(),
        }
    }

    /// Build, and note what from: after the frame, since its controllers may
    /// have written to the model building it, and the scene shows what they
    /// wrote.
    fn build(&mut self, t: f64, metrics: &mut dyn TextMeasure) {
        let scene = self.hosted.frame(t, metrics);
        self.built = Some((self.inputs(), Arc::new(scene)));
    }

    /// What the router has under the pointer and holds down, so a held
    /// switch sinks.
    pub fn pointer(&mut self, hover: Option<Id>, pressed: &[Id]) {
        self.hosted.doc.pointer(hover, pressed);
        self.pointer = (hover, pressed.to_vec());
    }

    /// The field with the keyboard and the edit it is in.
    pub fn focus(&mut self, focused: Option<(Id, &TextEdit)>) {
        self.hosted.doc.focus(focused);
        self.focus = focused.map(|(id, e)| (id, e.clone()));
    }

    /// When to build again unasked: at every refresh while the document
    /// reads the clock or a controller writes what moves with it, to look
    /// in the feeds while there are any, to look for a save while it can
    /// change, and otherwise not.
    ///
    /// And once the document has not been typed into for long enough that
    /// its scene says everything again, if that is sooner.
    pub fn next_frame(&self) -> NextFrame {
        let doc = &self.hosted.doc;
        let next = match (self.hosted.reads_clock(), !self.feeds.is_empty(), doc.can_change()) {
            (true, _, _) => NextFrame::Now,
            (false, true, _) => NextFrame::After(crate::FEED_POLL),
            (false, false, true) => NextFrame::After(crate::RELOAD_POLL),
            (false, false, false) => NextFrame::Idle,
        };
        match (next, self.hosted.explained_in()) {
            (NextFrame::Now, _) | (_, None) => next,
            (NextFrame::After(wait), Some(left)) => NextFrame::After(wait.min(left)),
            (NextFrame::Idle, Some(left)) => NextFrame::After(left),
        }
    }

    /// Whether a feed holds something, a file the document was read from
    /// has been saved since it was last read, or its scene is due to say
    /// everything again after it was typed into.
    pub fn wake(&self) -> bool {
        self.feeds.iter().any(|feed| feed.fresh()) || self.hosted.changed() || self.hosted.explained_in() == Some(Duration::ZERO)
    }
}

/// A document opened from a file, reloaded when the file changes.
///
/// The loop itself is [`Hosted`]'s, and keeping its scene a
/// [`DocumentView`]'s; this is the `App` around one, for a document on its
/// own or one with Rust behind it. Rust that belongs to one component is a
/// controller behind that component ([`Hosted::control`]), and Rust that
/// belongs to the whole app -- which screen is shown, what is saved, where
/// back goes -- a controller behind the document itself
/// ([`Hosted::control_root`]): set them on a `Hosted`, and host it with
/// [`DocumentApp::hosting`].
pub struct DocumentApp {
    view: RefCell<DocumentView>,
    title: String,
    /// What went wrong revising the document, until the notices are taken.
    said: RefCell<Vec<Notice>>,
}

impl DocumentApp {
    /// Read `path` now, so a bad document fails before a window opens.
    ///
    /// Leniently: a document is read to be edited, so what can be repaired
    /// is said and repaired rather than refused.
    pub fn open(path: impl Into<PathBuf>) -> Result<DocumentApp, String> {
        Ok(DocumentApp::new(Document::open(path.into())?))
    }

    /// Host a document already read.
    pub fn new(doc: Document) -> DocumentApp {
        DocumentApp::hosting(Hosted::new(doc))
    }

    /// Host a document with its controllers set, titled by its file.
    ///
    /// Its scenes say only their text while it is typed into, until
    /// [`TYPING_PAUSE`](crate::TYPING_PAUSE) has passed; see
    /// [`Hosted::set_typing_pause`].
    pub fn hosting(mut hosted: Hosted) -> DocumentApp {
        hosted.set_typing_pause(crate::TYPING_PAUSE);
        let title = format!("fairlightui - {}", hosted.doc.files().next().expect("a document is read from a file"));
        DocumentApp { view: RefCell::new(DocumentView::new(hosted)), title, said: RefCell::default() }
    }

    /// Title the window `title` rather than by the file.
    pub fn titled(mut self, title: impl Into<String>) -> DocumentApp {
        self.title = title.into();
        self
    }

    /// Say everything on each scene only once `pause` has passed since the
    /// document was last typed into, rather than [`TYPING_PAUSE`](crate::TYPING_PAUSE);
    /// none says everything on every scene.
    pub fn typing_pause(self, pause: Duration) -> DocumentApp {
        self.view.borrow_mut().hosted_mut().set_typing_pause(pause);
        self
    }

    /// Keep, across a reload, every slot the old and new models share; see
    /// [`DocumentView::carrying`].
    pub fn carrying(mut self) -> DocumentApp {
        self.view.get_mut().carry = true;
        self
    }

    /// Feed the controllers from `feed`, as from an audio thread; see
    /// [`DocumentView::listen`].
    pub fn listening(mut self, feed: impl Feed + 'static) -> DocumentApp {
        self.view.get_mut().listen(feed);
        self
    }

    /// The document and its controllers, for a test to look at.
    pub fn hosted(&self) -> std::cell::Ref<'_, Hosted> {
        std::cell::Ref::map(self.view.borrow(), DocumentView::hosted)
    }

    /// The same, for a test to write into; a write that changes the model
    /// is seen by the next frame.
    pub fn hosted_mut(&mut self) -> &mut Hosted {
        self.view.get_mut().hosted_mut()
    }
}

/// Everything wrong with the document at `path`, for `--check`: whatever
/// stops it loading, or else every warning loading it and building its first
/// frame raised, and that frame's error if it had one. Empty when it is fine.
///
/// The first frame and not only the load, because most of what a document
/// can get wrong -- a finish of the wrong kind, a component given a prop it
/// cannot use -- is found evaluating it. A first frame in every scheme, since
/// a palette entry for one is read only in it.
///
/// `mode` is how the document is loaded: a complete load says more, and
/// refuses at the first frame that repairs anything.
pub fn check(path: &std::path::Path, mode: fairlightui_lang::Mode) -> Vec<String> {
    match fairlightui_lang::files::standard() {
        Ok(files) => check_in(files, path, mode),
        Err(e) => vec![format!("the working directory: {e}")],
    }
}

/// The same, for the document at `path` in `files`.
pub fn check_in(files: fairlightui_lang::DynFs, path: &std::path::Path, mode: fairlightui_lang::Mode) -> Vec<String> {
    let opened = Document::open_with(files, path, mode);
    let doc = match opened {
        Ok(doc) => doc,
        Err(e) => return vec![e],
    };
    let mut said = doc.take_warnings();
    let mut hosted = Hosted::new(doc);
    for scheme in Scheme::ALL {
        if let Err(e) = hosted.doc.set_scheme(scheme) {
            said.push(e);
            continue;
        }
        hosted.frame(0.0, &mut fairlightui_text::bundled::shaper());
        said.extend(hosted.doc.take_warnings());
        said.extend(hosted.error());
    }
    said
}

impl App for DocumentApp {
    /// Every refresh while the document reads `t` or a controller ticks;
    /// otherwise often enough to find what its feeds hold, if it has any;
    /// otherwise only often enough to notice the file being saved, since
    /// nothing else about it changes without input; and never, for files
    /// that cannot be saved.
    fn next_frame(&self, _t: f64) -> NextFrame {
        self.view.borrow().next_frame()
    }

    fn wake(&self) -> bool {
        self.view.borrow().wake()
    }

    /// Built every time it is asked for: the host asks only when something
    /// it is built from may have changed.
    fn scene(&self, t: f64, metrics: &mut dyn TextMeasure) -> Scene {
        self.view.borrow_mut().frame(t, metrics)
    }

    fn apply(&mut self, action: Action) {
        self.view.get_mut().hosted_mut().apply(action);
    }

    fn pointer(&mut self, hover: Option<Id>, pressed: &[Id]) {
        self.view.get_mut().pointer(hover, pressed);
    }

    fn scheme(&mut self, scheme: Scheme) {
        self.view.get_mut().hosted_mut().set_scheme(scheme);
    }

    fn text_scale(&mut self, scale: f32) {
        self.view.get_mut().hosted_mut().set_text_scale(scale);
    }

    fn window(&mut self, window: Option<Size>) {
        self.view.get_mut().hosted_mut().set_window(window);
    }

    /// Whether the last frame read the window: it said `fill`.
    fn reads_window(&self) -> bool {
        self.view.borrow().hosted().reads_host()
    }

    fn focus(&mut self, focused: Option<(Id, &TextEdit)>) {
        self.view.get_mut().focus(focused);
    }

    fn back(&mut self) -> bool {
        self.view.get_mut().hosted_mut().back()
    }

    /// Offered to the controllers, and built again for if one heard it;
    /// see [`Controller::message`](fairlightui_lang::Controller::message).
    fn message(&mut self, message: crate::Message) -> bool {
        self.view.get_mut().hosted_mut().message(&*message)
    }

    fn inset(&mut self, inset: Edges) {
        self.view.get_mut().hosted_mut().set_inset(inset);
    }

    fn title(&self) -> &str {
        &self.title
    }

    fn generation(&self) -> u64 {
        self.view.borrow().hosted().generation()
    }

    fn notices(&self) -> Vec<Notice> {
        let mut said = std::mem::take(&mut *self.said.borrow_mut());
        let mut view = self.view.borrow_mut();
        said.extend(view.hosted_mut().take_notices());
        said.extend(view.take_notices());
        said
    }

    fn sources(&mut self, on: bool) {
        self.view.get_mut().hosted_mut().set_sources(on);
    }

    fn revise(&mut self, revision: Revision) {
        if let Err(e) = self.view.get_mut().hosted_mut().revise(revision) {
            self.said.get_mut().push(Notice::Fault(format!("{e}\n")));
        }
    }

    fn revise_all(&mut self, revisions: Vec<Revision>) {
        for e in self.view.get_mut().hosted_mut().revise_all(revisions) {
            self.said.get_mut().push(Notice::Fault(format!("{e}\n")));
        }
    }
}

/// Edits drafted and never committed are lost with the app, and said so,
/// there being no one left to take a notice.
impl Drop for DocumentApp {
    fn drop(&mut self) {
        let hosted = self.view.get_mut().hosted();
        let lost = hosted.uncommitted();
        if lost > 0 {
            eprintln!("{}: {lost} uncommitted edit step(s) not written", hosted.doc.files().next().expect("a document is read from a file"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fairlightui_lang::Value;
    use fairlightui_core::text::FixedMetrics;
    use std::path::Path;
    use std::time::{Duration, SystemTime};

    /// What the app has to say, as text.
    fn heard(app: &DocumentApp) -> Vec<String> {
        app.notices().into_iter().map(|n| n.text().to_string()).collect()
    }

    /// A document from a bundle has nothing to watch, so it asks for no
    /// frames until it reads the clock.
    /// A view gives the scene it last built, the same `Arc`, until
    /// something it is built from changes: a write that changes the model,
    /// whoever makes it, the pointer, the scheme, the text scale.
    #[test]
    fn a_view_keeps_its_scene_until_what_it_is_built_from_changes() {
        use fairlightui_lang::Bundle;
        let src = "model { n: number = 1 }\nscene { size = (20px, 20px); text { content = \"{model.n}\" } }";
        let doc = Document::parse_in(Bundle::new().fs(), "view.fui", src).unwrap();
        let mut view = DocumentView::new(Hosted::new(doc));
        let m = &mut FixedMetrics::default();
        let first = view.scene(0.0, m);
        assert!(Arc::ptr_eq(&first, &view.scene(0.0, m)), "built again with nothing changed");

        view.hosted_mut().doc.model.set("n", Value::num(1.0));
        assert!(!view.stale(), "a write of what was there changes nothing");
        view.hosted_mut().doc.model.set("n", Value::num(2.0));
        let written = view.scene(0.0, m);
        assert!(!Arc::ptr_eq(&first, &written), "the host's write was not seen");

        view.pointer(Some(Id::new("x")), &[]);
        let pointed = view.scene(0.0, m);
        assert!(!Arc::ptr_eq(&written, &pointed), "the pointer was not seen");

        view.hosted_mut().set_scheme(Scheme::Light);
        assert!(view.stale(), "the scheme was not seen");
        let schemed = view.scene(0.0, m);

        view.hosted_mut().set_text_scale(1.5);
        assert!(view.stale(), "the text scale was not seen");
        assert!(!Arc::ptr_eq(&schemed, &view.scene(0.0, m)));
    }

    #[test]
    fn a_bundled_document_waits_for_input() {
        use fairlightui_lang::Bundle;
        let still = Document::parse_in(Bundle::new().fs(), "still.fui", GOOD).unwrap();
        let app = DocumentApp::new(still);
        assert_eq!(app.title(), "fairlightui - still.fui");
        assert_eq!(app.next_frame(0.0), NextFrame::Idle);

        let ticking = "scene { size = (10px, 10px); stack { w = 4px + sin(t) * 1px } }";
        let ticking = Document::parse_in(Bundle::new().fs(), "ticking.fui", ticking).unwrap();
        let app = DocumentApp::new(ticking);
        app.scene(0.0, &mut FixedMetrics::default());
        assert_eq!(app.next_frame(0.0), NextFrame::Now);
    }

    /// A still document typed into is built once more when the typing
    /// pauses, to say everything again, and not before: sooner than it
    /// would look for a save.
    #[test]
    fn a_still_document_typed_into_is_built_again_when_the_typing_pauses() {
        use fairlightui_core::source::SourceEdit;
        let dir = std::env::temp_dir().join(format!("fairlightui-host-typed-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("typed.fui");
        std::fs::write(&path, GOOD).unwrap();
        let doc = Document::open(&path).unwrap();
        let mut view = DocumentView::new(Hosted::new(doc));
        let pause = Duration::from_millis(60);
        view.hosted_mut().set_typing_pause(pause);
        view.hosted_mut().set_sources(true);
        let m = &mut FixedMetrics::default();
        let first = view.scene(0.0, m);
        let file = first.sources.as_ref().unwrap().text.as_ref().expect("its text").file.clone();
        // A file that may be saved elsewhere is looked at now and then.
        assert_eq!(view.next_frame(), NextFrame::After(crate::RELOAD_POLL));

        let typed = SourceEdit { file, start: 0, end: 0, was: "".into(), now: "// typed\n".into() };
        view.hosted_mut().revise(Revision::Edit(typed)).unwrap();
        let scene = view.scene(0.0, m);
        assert!(!scene.sources.as_ref().unwrap().explained);
        assert!(matches!(view.next_frame(), NextFrame::After(left) if left <= pause), "{:?}", view.next_frame());
        assert!(!view.wake() && !view.stale());

        std::thread::sleep(pause);
        assert!(view.wake() && view.stale());
        assert!(view.scene(0.0, m).sources.as_ref().unwrap().explained);
        assert_eq!(view.next_frame(), NextFrame::After(crate::RELOAD_POLL));
        assert!(!view.wake());
    }

    /// A document with a controller of its own is hosted as any is, and
    /// back is the controllers'.
    #[test]
    fn a_hosted_document_goes_back_by_its_controller() {
        use fairlightui_lang::{Bundle, Controller, Scope, Value};

        struct Pages;
        impl Controller for Pages {
            fn start(&mut self, _: &mut Scope<'_>) {}
            fn back(&mut self, scope: &mut Scope<'_>) -> bool {
                let page = scope.get("page").as_num().expect("a number");
                scope.set("page", Value::num((page - 1.0).max(0.0)));
                page > 0.0
            }
        }
        let src = "model { page: number = 2 }\nscene { size = (10px, 10px); text { content = \"{model.page}\" } }";
        let mut hosted = Hosted::new(Document::parse_in(Bundle::new().fs(), "pages.fui", src).unwrap());
        hosted.control_root(|_| Box::new(Pages));
        let mut app = DocumentApp::hosting(hosted).titled("Pages");
        assert_eq!(app.title(), "Pages");
        app.scene(0.0, &mut FixedMetrics::default());
        assert!(app.back());
        assert!(app.back());
        assert!(!app.back(), "at the first page");
        assert_eq!(app.hosted().doc.model.get("page").and_then(Value::as_num), Some(0.0));
    }

    /// A number another thread sends, which the controller writes to `n`.
    #[derive(Clone, Copy)]
    struct Level(f32);

    struct Fed;

    impl fairlightui_lang::Controller for Fed {
        fn start(&mut self, _: &mut fairlightui_lang::Scope<'_>) {}

        fn message(&mut self, scope: &mut fairlightui_lang::Scope<'_>, message: &dyn std::any::Any) -> bool {
            let Some(Level(n)) = message.downcast_ref() else { return false };
            scope.set("n", Value::num(*n));
            true
        }
    }

    /// A document from a bundle, whose `n` the controller behind it is sent
    /// from another thread.
    fn fed() -> DocumentApp {
        DocumentApp::hosting(fed_hosted())
    }

    fn fed_hosted() -> Hosted {
        let src = "model { n: number = 0 }\nscene { size = (20px, 20px); text { content = \"{model.n}\" } }";
        let doc = Document::parse_in(fairlightui_lang::Bundle::new().fs(), "fed.fui", src).unwrap();
        let mut hosted = Hosted::new(doc);
        hosted.control_root(|_| Box::new(Fed));
        hosted
    }

    /// A message is offered to the controllers, and builds again where one
    /// heard it.
    #[test]
    fn a_message_is_heard_by_the_controller_that_knows_its_type() {
        let mut app = fed();
        app.scene(0.0, &mut FixedMetrics::default());
        assert!(app.message(Box::new(Level(5.0))));
        assert_eq!(app.hosted().doc.model.get("n").and_then(Value::as_num), Some(5.0));
        assert!(!app.message(Box::new("not a level")), "heard by none");
    }

    /// A thread with the link the app was made with sends, and the host,
    /// woken by the send alone, builds the scene that shows it; once the app
    /// is gone the link says so.
    #[test]
    fn a_message_from_another_thread_wakes_the_host_to_build() {
        use std::time::Instant;
        let soon = Duration::from_secs(5);
        let (linked, link) = std::sync::mpsc::channel();
        let (woke, wakes) = std::sync::mpsc::channel();
        let mut front = crate::Front::spawn(
            move |link| {
                linked.send(link).unwrap();
                fed()
            },
            Instant::now(),
            Scheme::Dark,
            1.0,
            move || {
                let _ = woke.send(());
            },
            |_| {},
        );
        let link: crate::Link = link.recv().unwrap();
        front.wait();
        wakes.recv_timeout(soon).expect("woken for the first scene");

        let sending = link.clone();
        std::thread::spawn(move || assert!(sending.send(Box::new(Level(5.0))))).join().unwrap();
        wakes.recv_timeout(soon).expect("woken for the scene the message asked for");
        assert!(front.take().is_some());

        drop(front);
        assert!(!link.send(Box::new(Level(6.0))), "the app is gone");
    }

    /// The text scale a front is spawned with is the first scene's, and one
    /// told after is the next.
    #[test]
    fn a_document_behind_a_front_is_drawn_at_the_text_scale_it_is_told() {
        use fairlightui_core::display::Cmd;
        use fairlightui_lang::Bundle;
        let src = "scene { size = (60px, 20px); text { content = \"A\"; size = 10px * text_scale } }";
        let size = |front: &crate::Front| {
            let scene = front.scene().expect("drawn");
            scene.display.cmds.iter().find_map(|c| match c {
                Cmd::Text { spec, .. } => Some(spec.font.size),
                _ => None,
            })
        };
        let mut front = crate::Front::spawn(
            move |_| DocumentApp::new(Document::parse_in(Bundle::new().fs(), "scaled.fui", src).unwrap()),
            crate::Instant::now(),
            Scheme::Dark,
            1.5,
            || {},
            |_| {},
        );
        front.wait();
        assert_eq!(size(&front), Some(15.0));
        assert!(front.text_scale(2.0));
        assert!(!front.text_scale(2.0), "the same again is not sent");
        front.settle();
        assert_eq!(size(&front), Some(20.0));
    }

    fn n(app: &DocumentApp) -> Option<f32> {
        app.hosted().doc.model.get("n").and_then(Value::as_num)
    }

    /// What a feed holds is offered to the controllers before the frame
    /// that draws it, and a feed holding nothing builds nothing.
    #[test]
    fn a_feed_is_heard_before_the_frame_it_is_drawn_in() {
        let (mut tap, levels) = fairlightui_rt::snapshot(Level(0.0));
        let app = fed().listening(levels);
        let m = &mut FixedMetrics::default();
        app.scene(0.0, m);
        assert_eq!(app.next_frame(0.0), NextFrame::After(crate::FEED_POLL));
        assert!(!app.wake(), "nothing published");

        tap.publish(Level(5.0));
        assert!(app.wake());
        app.scene(0.0, m);
        assert_eq!(n(&app), Some(5.0));
        assert!(!app.wake(), "taken");
    }

    /// A view built from a feed builds again only when what it was fed
    /// changed the model.
    #[test]
    fn a_view_fed_the_same_reading_keeps_its_scene() {
        let (mut tap, levels) = fairlightui_rt::snapshot(Level(0.0));
        let mut view = DocumentView::new(fed_hosted());
        view.listen(levels);
        let m = &mut FixedMetrics::default();
        tap.publish(Level(3.0));
        let first = view.scene(0.0, m);
        tap.publish(Level(3.0));
        assert!(Arc::ptr_eq(&first, &view.scene(0.0, m)), "built again for the same reading");
        tap.publish(Level(4.0));
        assert!(!Arc::ptr_eq(&first, &view.scene(0.0, m)), "the new reading was not drawn");
    }

    /// Events dropped by a full ring are said, once.
    #[test]
    fn what_a_feed_drops_is_said() {
        let (mut tx, levels) = fairlightui_rt::events(1);
        let app = fed().listening(levels);
        tx.send(Level(1.0));
        tx.send(Level(2.0));
        tx.send(Level(3.0));
        app.scene(0.0, &mut FixedMetrics::default());
        assert_eq!(n(&app), Some(1.0));
        let said = heard(&app);
        assert!(said.iter().any(|s| s.starts_with("2 messages from the audio thread were dropped")), "{said:?}");
        assert!(heard(&app).is_empty(), "said twice");
    }

    /// Spawn `make` on a build thread of its own, as every host does, and
    /// give back its front, its link, and its wakes, the first taken.
    fn spawned(make: impl FnOnce() -> DocumentApp + Send + 'static) -> (crate::Front, crate::Link, std::sync::mpsc::Receiver<()>) {
        use std::time::Instant;
        let (linked, link) = std::sync::mpsc::channel();
        let (woke, wakes) = std::sync::mpsc::channel();
        let mut front = crate::Front::spawn(
            move |link| {
                linked.send(link).unwrap();
                make()
            },
            Instant::now(),
            Scheme::Dark,
            1.0,
            move || {
                let _ = woke.send(());
            },
            |_| {},
        );
        let link = link.recv().unwrap();
        front.wait();
        wakes.recv_timeout(Duration::from_secs(5)).expect("woken for the first scene");
        front.take();
        (front, link, wakes)
    }

    /// A thread that only publishes, waking no one, has the host build the
    /// scene that shows it: the build thread finds it at its next poll.
    #[test]
    fn a_publish_has_the_host_build_with_no_send() {
        let (tap, levels) = fairlightui_rt::snapshot(Level(0.0));
        let (front, _link, wakes) = spawned(move || fed().listening(levels));
        let audio = std::thread::spawn(move || {
            let mut tap = tap;
            tap.publish(Level(7.0));
            tap
        });
        let _tap = audio.join().unwrap();
        wakes.recv_timeout(Duration::from_secs(5)).expect("not built for the publish");
        drop(front);
    }

    /// A courier woken by its bell, as a plugin's main thread is by the
    /// host it asked to call back, sends what the audio thread published
    /// on the app's link, which wakes the host whether or not it polls.
    #[test]
    fn a_courier_sends_what_its_bell_was_rung_for() {
        let (front, link, wakes) = spawned(fed);
        let (call_back, called) = std::sync::mpsc::channel::<()>();
        let call_back = std::sync::Mutex::new(call_back);
        // A channel's send stands in for `request_callback`; it is not
        // something an audio thread may do.
        let bell = fairlightui_rt::Bell::new(move || call_back.lock().unwrap().send(()).unwrap());
        let (tap, levels) = fairlightui_rt::snapshot(Level(0.0));
        let mut tap = tap.with_bell(bell.clone());
        let mut courier = fairlightui_rt::Courier::new(bell).carry(levels);
        let main = std::thread::spawn(move || {
            called.recv().unwrap();
            courier.deliver(|message| assert!(link.send(message)));
        });
        std::thread::spawn(move || tap.publish(Level(9.0))).join().unwrap();
        main.join().unwrap();
        wakes.recv_timeout(Duration::from_secs(5)).expect("not built for the message the courier sent");
        drop(front);
    }

    /// Write `src`, and stamp the file so its mtime is certainly different.
    ///
    /// Two writes inside one filesystem tick can share an mtime, and the reload
    /// loop is looking at exactly that. Stamping makes the test about the loop
    /// rather than about the clock.
    fn write_at(path: &Path, src: &str, secs: u64) {
        std::fs::write(path, src).expect("write");
        std::fs::OpenOptions::new()
            .write(true)
            .open(path)
            .expect("open")
            .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(secs))
            .expect("stamp");
    }

    const GOOD: &str = "scene { size = (20px, 20px); finish = theme.bg_panel }";

    fn open_at(dir: &Path, src: &str) -> (PathBuf, DocumentApp) {
        let path = dir.join("doc.fui");
        write_at(&path, src, 1);
        let app = DocumentApp::open(&path).expect("the document opens");
        heard(&app);
        (path, app)
    }

    #[test]
    fn a_reload_is_a_new_generation_and_a_failed_one_is_not() {
        let dir = rmx::tempfile::tempdir().expect("a temporary directory");
        let (path, app) = open_at(dir.path(), GOOD);
        assert_eq!(app.generation(), 0);
        write_at(&path, "scene { size = (20px, 20px); finish = theme.bg_inset }", 2);
        app.view.borrow_mut().refresh();
        assert_eq!(app.generation(), 1);
        write_at(&path, "scene { size = ", 3);
        app.view.borrow_mut().refresh();
        assert_eq!(app.generation(), 1, "the old document is still the one drawn");
    }

    #[test]
    fn saving_a_component_reloads_the_document_that_uses_it() {
        let dir = rmx::tempfile::tempdir().expect("a temporary directory");
        let part = dir.path().join("part.fui");
        write_at(&part, "scene { size = (1px, 1px); stack { } }", 1);
        let (_path, app) = open_at(dir.path(), "use \"part.fui\" as part\nscene { size = (20px, 20px); part { } }");

        write_at(&part, "scene { size = (1px, 1px); column { } }", 2);
        app.view.borrow_mut().refresh();
        let said = heard(&app);
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].ends_with(": reloaded\n"), "{:?}", said[0]);

        app.view.borrow_mut().refresh();
        assert!(heard(&app).is_empty(), "nothing changed since");
    }

    #[test]
    fn a_reload_keeps_the_scheme_the_host_asked_for() {
        let dir = rmx::tempfile::tempdir().expect("a temporary directory");
        let (path, mut app) = open_at(dir.path(), GOOD);
        app.scheme(Scheme::Light);
        assert_eq!(app.hosted().doc.scheme(), Scheme::Light);

        write_at(&path, &GOOD.replace("20px", "21px"), 2);
        app.view.borrow_mut().refresh();
        heard(&app);
        assert_eq!(app.hosted().doc.scheme(), Scheme::Light, "the reload went back to dark");
    }

    #[test]
    fn check_reports_a_mistake_in_the_scheme_not_in_force() {
        // The light palette's entry is a length, which nothing drawn dark
        // reads.
        let dir = rmx::tempfile::tempdir().expect("a temporary directory");
        let path = dir.path().join("doc.fui");
        std::fs::write(
            &path,
            "palette { face = { albedo = #303030 } }\npalette light { face = 4px }\n\
             scene { size = (20px, 20px); finish = face }",
        )
        .unwrap();
        let said = check(&path, fairlightui_lang::Mode::Strict);
        assert!(!said.is_empty(), "the light scheme's mistake went unsaid");
    }

    /// The reported bug: saving a file that was already fine said nothing.
    ///
    /// The reload notice went through `report`, which compares against the last
    /// thing said so that a broken document does not print sixty times a
    /// second. A working document's reload compares equal to the working
    /// document before it, so the one case the line exists for was the one case
    /// it was swallowed in.
    #[test]
    fn a_reload_says_so_every_time_it_happens() {
        let dir = rmx::tempfile::tempdir().expect("a temporary directory");
        let (path, app) = open_at(dir.path(), GOOD);

        for (tick, size) in [(2u64, "21px"), (3, "22px"), (4, "23px")] {
            write_at(&path, &GOOD.replace("20px", size), tick);
            app.view.borrow_mut().refresh();
            let said = heard(&app);
            assert_eq!(said.len(), 1, "one save, one line: {said:?}");
            assert!(said[0].ends_with(": reloaded\n"), "{:?}", said[0]);
            assert!(said[0].contains("doc.fui"), "{:?}", said[0]);
        }

        // And a frame that changed nothing says nothing, which is the property
        // the deduplication was there for.
        app.view.borrow_mut().refresh();
        assert!(heard(&app).is_empty(), "the file did not move");
    }

    /// A save that does not parse says the save landed, and says so again if
    /// the next one fails the same way.
    #[test]
    fn a_reload_that_will_not_parse_says_so_and_keeps_the_last_document() {
        let dir = rmx::tempfile::tempdir().expect("a temporary directory");
        let (path, app) = open_at(dir.path(), GOOD);

        for tick in [2u64, 3] {
            // Two members on one line with nothing between them, which is a
            // parse failure rather than something the reader recovers from.
            write_at(&path, "scene { size = (20px, 20px); stack { w = 1px h = 2px } }", tick);
            app.view.borrow_mut().refresh();
            let said = heard(&app);
            assert!(
                said.iter().any(|s| s.contains("changed, and will not parse")),
                "{said:?}"
            );
            assert!(said.iter().any(|s| s.contains("ends here")), "{said:?}");
        }

        // The window stays live on the document that did parse -- and drawing
        // it is not a recovery, because nothing about the drawing changed. The
        // two states used to share a slot, so a broken save was followed
        // straight away by "drawing again" while the file was still broken.
        let mut m = FixedMetrics::default();
        let scene = App::scene(&app, 0.0, &mut m);
        assert_eq!(scene.display.viewport.w, 20.0, "the last good document");
        let _ = app.view.borrow_mut().hosted_mut().frame(0.0, &mut FixedMetrics::default());
        assert!(
            heard(&app).is_empty(),
            "a frame of the old document is not a recovery"
        );

        // And fixing it says so.
        write_at(&path, GOOD, 4);
        app.view.borrow_mut().refresh();
        let said = heard(&app);
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].ends_with(": reloaded\n"), "{:?}", said[0]);
    }

    /// A frame that fails and then does not is not a reload.
    ///
    /// `report`'s recovery branch used to print "reloaded", which a document
    /// whose failure comes and goes with the clock could say without anything
    /// having been reloaded at all.
    #[test]
    fn a_frame_that_recovers_does_not_claim_a_reload() {
        let dir = rmx::tempfile::tempdir().expect("a temporary directory");
        // Runs off the end of its list at t=9 and comes back at t=1: a genuine
        // mid-frame failure rather than a simulated one.
        let (_path, app) = open_at(
            dir.path(),
            "let xs = [20px, 24px]\nscene { size = (xs[floor(t)], 20px) }",
        );
        let mut m = FixedMetrics::default();

        let say = |t: f64| {
            let _ = app.view.borrow_mut().hosted_mut().frame(t, &mut FixedMetrics::default());
            heard(&app)
        };

        let _ = App::scene(&app, 0.0, &mut m);
        assert!(say(9.0).iter().any(|s| s.contains("past the end")), "should fail");
        let back = say(1.0);
        assert_eq!(back.len(), 1, "{back:?}");
        assert!(back[0].ends_with(": drawing again\n"), "{:?}", back[0]);
        assert!(!back[0].contains("reloaded"), "nothing was reloaded: {:?}", back[0]);
    }

    /// The deduplication still does its job: a broken frame says it once.
    #[test]
    fn a_frame_that_keeps_failing_says_so_once() {
        let dir = rmx::tempfile::tempdir().expect("a temporary directory");
        let (_path, app) = open_at(
            dir.path(),
            "let xs = [20px]\nscene { size = (xs[floor(t)], 20px) }",
        );
        let mut m = FixedMetrics::default();

        let _ = App::scene(&app, 0.0, &mut m);
        heard(&app);
        let mut lines = 0;
        for _ in 0..5 {
            let _ = app.view.borrow_mut().hosted_mut().frame(9.0, &mut FixedMetrics::default());
            lines += heard(&app).len();
        }
        assert_eq!(lines, 1, "five broken frames, one complaint");
    }
}
