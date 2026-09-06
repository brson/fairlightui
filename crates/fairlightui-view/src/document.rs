//! Hosting a `.fui` document as an [`App`](crate::App).
//!
//! The document itself lives in `fairlightui-lang`, which knows nothing about
//! windows. What is here is the reload loop: stat the file, reparse when it
//! moves, and keep drawing the last good scene when it does not parse.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::time::SystemTime;

use fairlightui_core::text::TextMeasure;
use fairlightui_core::ui::Action;
use fairlightui_lang::{Document, Hosted};

use crate::{App, Scene};

/// A document opened from a file, reloaded when the file changes.
pub struct DocumentApp {
    path: PathBuf,
    hosted: RefCell<Hosted>,
    mtime: Cell<Option<SystemTime>>,
    title: String,
    /// The last message printed, so a broken file reports once rather than
    /// sixty times a second.
    reported: RefCell<Option<String>>,
}

impl DocumentApp {
    /// Read `path` now, so a bad document fails before a window opens.
    pub fn open(path: impl Into<PathBuf>) -> DocumentApp {
        let path = path.into();
        let doc = Document::open(&path).unwrap_or_else(|e| {
            eprintln!("{e}");
            std::process::exit(1);
        });
        spill(&doc);
        let title = format!("fairlightui - {}", path.display());
        DocumentApp {
            mtime: Cell::new(mtime(&path)),
            hosted: RefCell::new(Hosted::new(doc)),
            path,
            title,
            reported: RefCell::new(None),
        }
    }

    /// Reparse if the file moved.
    ///
    /// Polled rather than watched: the host already runs a redraw loop, a
    /// `stat` is microseconds, and `notify` costs a dependency, a thread and
    /// the editor-writes-the-file-twice problem.
    fn reload_if_changed(&self) {
        let now = mtime(&self.path);
        if now == self.mtime.get() {
            return;
        }
        self.mtime.set(now);
        match Document::open(&self.path) {
            Ok(doc) => {
                spill(&doc);
                // A reload starts the model over, which is the honest reading
                // of an edited `model` block. Preserving values across a
                // reload would mean guessing which slots are "the same".
                *self.hosted.borrow_mut() = Hosted::new(doc);
                self.report(None);
            }
            // A syntax error mid-edit is a normal state, not an exception.
            // Keep the old document so the window stays live.
            Err(e) => self.report(Some(e)),
        }
    }

    fn report(&self, msg: Option<String>) {
        let mut last = self.reported.borrow_mut();
        if *last == msg {
            return;
        }
        match &msg {
            Some(e) => eprint!("{e}"),
            None => eprintln!("{}: reloaded", self.path.display()),
        }
        *last = msg;
    }
}

fn mtime(path: &PathBuf) -> Option<SystemTime> {
    std::fs::metadata(path).ok().and_then(|m| m.modified().ok())
}

/// Print whatever the document repaired for itself.
///
/// Unlike an error, a warning does not suppress the frame, so there is nothing
/// to hold it against; the document already drops each one after handing it
/// over, so this cannot repeat.
fn spill(doc: &Document) {
    for w in doc.take_warnings() {
        eprint!("{w}");
    }
}

impl App for DocumentApp {
    fn scene(&self, t: f32, metrics: &mut dyn TextMeasure) -> Scene {
        self.reload_if_changed();
        let hosted = self.hosted.borrow();
        let scene = hosted.frame(t, metrics);
        spill(&hosted.doc);
        self.report(hosted.error());
        scene
    }

    fn apply(&mut self, action: Action) {
        self.hosted.borrow_mut().doc.apply(action);
    }

    fn title(&self) -> &str {
        &self.title
    }
}
