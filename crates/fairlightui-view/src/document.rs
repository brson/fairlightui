//! Hosting a `.fui` document as an [`App`](crate::App).
//!
//! The document itself lives in `fairlightui-lang`, which knows nothing about
//! windows. What is here is the reload loop: stat the file, reparse when it
//! moves, and keep drawing the last good scene when it does not parse.

use std::cell::RefCell;
use std::path::PathBuf;
use std::time::SystemTime;

use fairlightui_core::node::Id;
use fairlightui_core::text::TextMeasure;
use fairlightui_core::ui::Action;
use fairlightui_lang::{Document, Hosted, Scheme};

use crate::{App, NextFrame, Scene};

/// A document opened from a file, reloaded when the file changes.
pub struct DocumentApp {
    path: PathBuf,
    hosted: RefCell<Hosted>,
    /// When every file the document was read from was last saved: the
    /// document itself and every component it uses.
    stamp: RefCell<Vec<Option<SystemTime>>>,
    title: String,
    /// The last diagnostic said, so a broken file reports once rather than
    /// sixty times a second.
    reported: RefCell<Option<String>>,
    /// What to print, raised where it is decided and drained by `scene`.
    ///
    /// The shape `Document::take_warnings` already uses, for the reason it uses
    /// it: whether a thing is worth saying is known where it happens, and
    /// printing is the host's business. It also makes the reload loop's whole
    /// observable behaviour -- which line, and how often -- something a test
    /// can read without a window or a captured stderr.
    notices: RefCell<Vec<String>>,
    /// How many times the document has been replaced by a reload.
    generation: std::cell::Cell<u64>,
}

impl DocumentApp {
    /// Read `path` now, so a bad document fails before a window opens.
    pub fn open(path: impl Into<PathBuf>) -> DocumentApp {
        let path = path.into();
        let doc = Document::open(&path).unwrap_or_else(|e| {
            eprintln!("{e}");
            std::process::exit(1);
        });
        let title = format!("fairlightui - {}", path.display());
        let app = DocumentApp {
            stamp: RefCell::new(doc.stamp()),
            hosted: RefCell::new(Hosted::new(doc)),
            path,
            title,
            reported: RefCell::new(None),
            notices: RefCell::new(Vec::new()),
            generation: std::cell::Cell::new(0),
        };
        app.spill();
        app.flush();
        app
    }

    /// Hold a line to print. Each carries its own newline, because a rendered
    /// diagnostic already ends how it means to.
    fn say(&self, line: String) {
        self.notices.borrow_mut().push(line);
    }

    /// Everything raised since the last call.
    fn take_notices(&self) -> Vec<String> {
        std::mem::take(&mut self.notices.borrow_mut())
    }

    /// Print what is held. The one place this type touches the terminal.
    ///
    /// Stderr rather than stdout, like every other diagnostic here and because
    /// `--png` and `--dump` report on stdout: a notice landing in a redirected
    /// scene would be worse than no notice at all.
    fn flush(&self) {
        for n in self.take_notices() {
            eprint!("{n}");
        }
    }

    /// Reparse if the file moved.
    ///
    /// Polled rather than watched: the host already runs a redraw loop, a
    /// `stat` is microseconds, and `notify` costs a dependency, a thread and
    /// the editor-writes-the-file-twice problem.
    fn reload_if_changed(&self) {
        let now = self.hosted.borrow().doc.stamp();
        if now == *self.stamp.borrow() {
            return;
        }
        *self.stamp.borrow_mut() = now;

        // **A reload is an event, not a state, so it is said every time** --
        // and it is said here rather than through `report`, which is what used
        // to happen and which swallowed exactly the case the line exists for.
        // `report` compares against the last thing said, because the frame loop
        // hands it the same error sixty times a second; a file that was fine,
        // was saved, and was still fine compares equal to itself and said
        // nothing at all.
        //
        // The two must not share the slot for a second reason. A parse failure
        // is not a *frame* failure: the old document keeps drawing, perfectly
        // well, so the very next frame reported a recovery and the log read
        // "will not parse" followed immediately by "drawing again" while the
        // file was still broken.
        match Document::open(&self.path) {
            Ok(doc) => {
                // A reload starts the model over, which is the honest reading
                // of an edited `model` block. Preserving values across a
                // reload would mean guessing which slots are "the same".
                // What it uses now, which an edit may have changed.
                *self.stamp.borrow_mut() = doc.stamp();
                if let Err(e) = self.hosted.borrow_mut().reload(doc) {
                    let scheme = self.hosted.borrow().doc.scheme();
                    self.say(format!("{}: changed, and will not draw {scheme}\n", self.path.display()));
                    self.say(e);
                    return;
                }
                // A new document's frame errors start from nothing.
                *self.reported.borrow_mut() = None;
                self.generation.set(self.generation.get() + 1);
                self.say(format!("{}: reloaded\n", self.path.display()));
                self.spill();
            }
            // A syntax error mid-edit is a normal state, not an exception.
            // Keep the old document so the window stays live, and say the whole
            // thing every time: the save is new even when the complaint is not.
            Err(e) => {
                self.say(format!(
                    "{}: changed, and will not parse\n",
                    self.path.display()
                ));
                self.say(e);
            }
        }
    }

    /// Say what the frame said, if it is not what was said last.
    ///
    /// The comparison is the whole of it: `scene` calls this every frame with
    /// whatever that frame failed at, and a document that is broken while it is
    /// being edited is the normal case rather than the exception.
    fn report(&self, msg: Option<String>) {
        let mut last = self.reported.borrow_mut();
        if *last == msg {
            return;
        }
        match &msg {
            Some(e) => self.say(e.clone()),
            // Reaching here means the last thing said was a complaint: a frame
            // failed, and then one did not. Nothing was reloaded -- that line
            // belongs to the reloader, and claiming it here was a lie a
            // document whose failure comes and goes with `t` could tell on its
            // own -- but a window quietly coming back with a diagnostic as the
            // most recent thing on screen is worth one line.
            None => self.say(format!("{}: drawing again\n", self.path.display())),
        }
        *last = msg;
    }

    /// Hold whatever the document repaired for itself.
    ///
    /// Unlike an error, a warning does not suppress the frame, so there is
    /// nothing to hold it against; the document already drops each one after
    /// handing it over, so this cannot repeat.
    fn spill(&self) {
        for w in self.hosted.borrow().doc.take_warnings() {
            self.say(w);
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
pub fn check(path: &std::path::Path) -> Vec<String> {
    let doc = match Document::open(path) {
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
    /// changes without input.
    fn next_frame(&self, _t: f64) -> NextFrame {
        match self.hosted.borrow().doc.reads_clock() {
            true => NextFrame::Now,
            false => NextFrame::After(crate::RELOAD_POLL),
        }
    }

    fn wake(&self) -> bool {
        self.hosted.borrow().doc.stamp() != *self.stamp.borrow()
    }

    fn scene(&self, t: f64, metrics: &mut dyn TextMeasure) -> Scene {
        self.reload_if_changed();
        let scene = {
            let mut hosted = self.hosted.borrow_mut();
            let scene = hosted.frame(t, metrics);
            self.report(hosted.error());
            scene
        };
        self.spill();
        self.flush();
        scene
    }

    fn apply(&mut self, action: Action) {
        self.hosted.borrow_mut().apply(action);
    }

    fn pointer(&mut self, hover: Option<Id>, pressed: Option<Id>) {
        self.hosted.borrow().doc.pointer(hover, pressed);
    }

    fn scheme(&mut self, scheme: Scheme) {
        if let Err(e) = self.hosted.borrow_mut().doc.set_scheme(scheme) {
            self.say(format!("{}: will not draw {scheme}\n", self.path.display()));
            self.say(e);
        }
        self.flush();
    }

    fn title(&self) -> &str {
        &self.title
    }

    fn generation(&self) -> u64 {
        self.generation.get()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fairlightui_core::text::FixedMetrics;
    use std::path::Path;
    use std::time::Duration;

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
        let app = DocumentApp::open(&path);
        app.take_notices();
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
        let said = app.take_notices();
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].ends_with(": reloaded\n"), "{:?}", said[0]);

        app.reload_if_changed();
        assert!(app.take_notices().is_empty(), "nothing changed since");
    }

    #[test]
    fn a_reload_keeps_the_scheme_the_host_asked_for() {
        let dir = rmx::tempfile::tempdir().expect("a temporary directory");
        let (path, mut app) = open_at(dir.path(), GOOD);
        app.scheme(Scheme::Light);
        assert_eq!(app.hosted.borrow().doc.scheme(), Scheme::Light);

        write_at(&path, &GOOD.replace("20px", "21px"), 2);
        app.reload_if_changed();
        app.take_notices();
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
        let said = check(&path);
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
            let said = app.take_notices();
            assert_eq!(said.len(), 1, "one save, one line: {said:?}");
            assert!(said[0].ends_with(": reloaded\n"), "{:?}", said[0]);
            assert!(said[0].contains("doc.fui"), "{:?}", said[0]);
        }

        // And a frame that changed nothing says nothing, which is the property
        // the deduplication was there for.
        app.reload_if_changed();
        assert!(app.take_notices().is_empty(), "the file did not move");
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
            let said = app.take_notices();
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
        {
            let mut hosted = app.hosted.borrow_mut();
            let _ = hosted.frame(0.0, &mut FixedMetrics::default());
            app.report(hosted.error());
        }
        assert!(
            app.take_notices().is_empty(),
            "a frame of the old document is not a recovery"
        );

        // And fixing it says so.
        write_at(&path, GOOD, 4);
        app.reload_if_changed();
        let said = app.take_notices();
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
            let mut hosted = app.hosted.borrow_mut();
            let _ = hosted.frame(t, &mut FixedMetrics::default());
            app.report(hosted.error());
            drop(hosted);
            app.take_notices()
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
        app.take_notices();
        let mut lines = 0;
        for _ in 0..5 {
            let mut hosted = app.hosted.borrow_mut();
            let _ = hosted.frame(9.0, &mut FixedMetrics::default());
            app.report(hosted.error());
            drop(hosted);
            lines += app.take_notices().len();
        }
        assert_eq!(lines, 1, "five broken frames, one complaint");
    }
}
