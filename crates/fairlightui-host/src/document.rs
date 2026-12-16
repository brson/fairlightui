//! Hosting a `.fui` document as an [`App`].
//!
//! The document itself lives in `fairlightui-lang`, which knows nothing about
//! windows. What is here is the reload loop: stat the file, reparse when it
//! moves, and keep drawing the last good scene when it does not parse.

use std::cell::RefCell;
use std::path::PathBuf;

use fairlightui_core::edit::TextEdit;
use fairlightui_core::geom::Size;
use fairlightui_core::node::{Edges, Id};
use fairlightui_core::source::Revision;
use fairlightui_core::text::TextMeasure;
use fairlightui_core::ui::Action;
use fairlightui_lang::{Document, Hosted, Notice, Scheme};

use crate::{App, NextFrame, Scene};

/// A document opened from a file, reloaded when the file changes.
///
/// The loop itself is [`Hosted`]'s; this is the `App` around it, for a
/// document on its own or one with Rust behind it. Rust that belongs to one
/// component is a controller behind that component
/// ([`Hosted::control`]), and Rust that belongs to the whole app -- which
/// screen is shown, what is saved, where back goes -- a controller behind
/// the document itself ([`Hosted::control_root`]): set them on a `Hosted`,
/// and host it with [`DocumentApp::hosting`].
pub struct DocumentApp {
    hosted: RefCell<Hosted>,
    title: String,
    /// Whether a reload keeps every slot the old and new models share.
    carry: bool,
    /// What went wrong revising the document, until the notices are taken.
    said: RefCell<Vec<Notice>>,
}

impl DocumentApp {
    /// Read `path` now, so a bad document fails before a window opens.
    ///
    /// The error is the diagnostic, rendered. A viewer prints it and exits;
    /// a plugin cannot exit the host it is loaded into, so it is a `Result`.
    pub fn open(path: impl Into<PathBuf>) -> Result<DocumentApp, String> {
        Ok(DocumentApp::new(Document::open(path.into())?))
    }

    /// A document already read, from wherever it was read: a host with no
    /// file system reads it from a [`Bundle`](fairlightui_lang::Bundle).
    pub fn new(doc: Document) -> DocumentApp {
        DocumentApp::hosting(Hosted::new(doc))
    }

    /// A document already hosted, with the controllers set on it.
    pub fn hosting(hosted: Hosted) -> DocumentApp {
        let title = format!("fairlightui - {}", hosted.doc.files().next().expect("a document is read from a file"));
        DocumentApp { hosted: RefCell::new(hosted), title, carry: false, said: RefCell::default() }
    }

    /// Titled `title` where the host owns the window.
    pub fn titled(mut self, title: impl Into<String>) -> DocumentApp {
        self.title = title.into();
        self
    }

    /// Keep every slot the old and new models share across a reload, as an
    /// app whose controllers write only some of the model wants: a pen
    /// chosen stays chosen when the file is saved.
    pub fn carrying(mut self) -> DocumentApp {
        self.carry = true;
        self
    }

    /// The document hosted, and its controllers, for a test to look at.
    pub fn hosted(&self) -> std::cell::Ref<'_, Hosted> {
        self.hosted.borrow()
    }

    /// Reparse if a file the document was read from moved. A reload starts
    /// the model over, which is the honest reading of an edited `model`
    /// block, unless the app says to carry it: keeping values means guessing
    /// that slots of one name are the same. Controllers write their own
    /// again either way.
    fn reload_if_changed(&self) {
        match self.carry {
            true => self.hosted.borrow_mut().reload_if_changed(|old, new| new.model.carry(&old.model)),
            false => self.hosted.borrow_mut().reload_if_changed(|_, _| {}),
        }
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
    /// Every refresh while the document reads `t`; otherwise only often
    /// enough to notice the file being saved, since nothing else about it
    /// changes without input; and never, for files that cannot be saved.
    fn next_frame(&self, _t: f64) -> NextFrame {
        let hosted = self.hosted.borrow();
        match (hosted.doc.reads_clock(), hosted.doc.can_change()) {
            (true, _) => NextFrame::Now,
            (false, true) => NextFrame::After(crate::RELOAD_POLL),
            (false, false) => NextFrame::Idle,
        }
    }

    fn wake(&self) -> bool {
        self.hosted.borrow().changed()
    }

    fn scene(&self, t: f64, metrics: &mut dyn TextMeasure) -> Scene {
        self.reload_if_changed();
        self.hosted.borrow_mut().frame(t, metrics)
    }

    fn apply(&mut self, action: Action) {
        self.hosted.borrow_mut().apply(action);
    }

    fn pointer(&mut self, hover: Option<Id>, pressed: &[Id]) {
        self.hosted.borrow().doc.pointer(hover, pressed);
    }

    fn scheme(&mut self, scheme: Scheme) {
        self.hosted.get_mut().set_scheme(scheme);
    }

    fn window(&mut self, window: Option<Size>) {
        self.hosted.get_mut().set_window(window);
    }

    fn focus(&mut self, focused: Option<(Id, &TextEdit)>) {
        self.hosted.borrow().doc.focus(focused);
    }

    fn back(&mut self) -> bool {
        self.hosted.get_mut().back()
    }

    fn inset(&mut self, inset: Edges) {
        self.hosted.get_mut().set_inset(inset);
    }

    fn title(&self) -> &str {
        &self.title
    }

    fn generation(&self) -> u64 {
        self.hosted.borrow().generation()
    }

    fn notices(&self) -> Vec<Notice> {
        let mut said = std::mem::take(&mut *self.said.borrow_mut());
        said.extend(self.hosted.borrow_mut().take_notices());
        said
    }

    fn sources(&mut self, on: bool) {
        self.hosted.get_mut().set_sources(on);
    }

    fn revise(&mut self, revision: Revision) {
        if let Err(e) = self.hosted.get_mut().revise(revision) {
            self.said.get_mut().push(Notice::Fault(format!("{e}\n")));
        }
    }

    fn revise_all(&mut self, revisions: Vec<Revision>) {
        for e in self.hosted.get_mut().revise_all(revisions) {
            self.said.get_mut().push(Notice::Fault(format!("{e}\n")));
        }
    }
}

/// Edits drafted and never committed are lost with the app, and said so,
/// there being no one left to take a notice.
impl Drop for DocumentApp {
    fn drop(&mut self) {
        let hosted = self.hosted.get_mut();
        let lost = hosted.uncommitted();
        if lost > 0 {
            eprintln!("{}: {lost} uncommitted edit step(s) not written", hosted.doc.files().next().expect("a document is read from a file"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fairlightui_core::text::FixedMetrics;
    use std::path::Path;
    use std::time::{Duration, SystemTime};

    /// What the app has to say, as text.
    fn heard(app: &DocumentApp) -> Vec<String> {
        app.notices().into_iter().map(|n| n.text().to_string()).collect()
    }

    /// A document from a bundle has nothing to watch, so it asks for no
    /// frames until it reads the clock.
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
        app.reload_if_changed();
        assert_eq!(app.generation(), 1);
        write_at(&path, "scene { size = ", 3);
        app.reload_if_changed();
        assert_eq!(app.generation(), 1, "the old document is still the one drawn");
    }

    #[test]
    fn saving_a_component_reloads_the_document_that_uses_it() {
        let dir = rmx::tempfile::tempdir().expect("a temporary directory");
        let part = dir.path().join("part.fui");
        write_at(&part, "scene { size = (1px, 1px); stack { } }", 1);
        let (_path, app) = open_at(dir.path(), "use \"part.fui\" as part\nscene { size = (20px, 20px); part { } }");

        write_at(&part, "scene { size = (1px, 1px); column { } }", 2);
        app.reload_if_changed();
        let said = heard(&app);
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].ends_with(": reloaded\n"), "{:?}", said[0]);

        app.reload_if_changed();
        assert!(heard(&app).is_empty(), "nothing changed since");
    }

    #[test]
    fn a_reload_keeps_the_scheme_the_host_asked_for() {
        let dir = rmx::tempfile::tempdir().expect("a temporary directory");
        let (path, mut app) = open_at(dir.path(), GOOD);
        app.scheme(Scheme::Light);
        assert_eq!(app.hosted.borrow().doc.scheme(), Scheme::Light);

        write_at(&path, &GOOD.replace("20px", "21px"), 2);
        app.reload_if_changed();
        heard(&app);
        assert_eq!(app.hosted.borrow().doc.scheme(), Scheme::Light, "the reload went back to dark");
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
            app.reload_if_changed();
            let said = heard(&app);
            assert_eq!(said.len(), 1, "one save, one line: {said:?}");
            assert!(said[0].ends_with(": reloaded\n"), "{:?}", said[0]);
            assert!(said[0].contains("doc.fui"), "{:?}", said[0]);
        }

        // And a frame that changed nothing says nothing, which is the property
        // the deduplication was there for.
        app.reload_if_changed();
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
            app.reload_if_changed();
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
        let _ = app.hosted.borrow_mut().frame(0.0, &mut FixedMetrics::default());
        assert!(
            heard(&app).is_empty(),
            "a frame of the old document is not a recovery"
        );

        // And fixing it says so.
        write_at(&path, GOOD, 4);
        app.reload_if_changed();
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
            let _ = app.hosted.borrow_mut().frame(t, &mut FixedMetrics::default());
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
            let _ = app.hosted.borrow_mut().frame(9.0, &mut FixedMetrics::default());
            lines += heard(&app).len();
        }
        assert_eq!(lines, 1, "five broken frames, one complaint");
    }
}
