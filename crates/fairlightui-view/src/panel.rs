//! What the viewer's two panels, the sidebar and the browser, have in common:
//! a document beside its source, reloaded when it is saved, written into
//! from Rust and drawn at the same scale.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::SystemTime;

use fairlightui_core::text::Str;
use fairlightui_lang::{Document, Scheme, Value};

/// How much larger than its own units a panel's document is drawn at a UI
/// scale of one.
///
/// The uilib controls are written against a seven-pixel label and the
/// panels' labels are ten, so the documents are written at seven tenths of
/// their size on screen and drawn up to it, `--ui-scale` on top.
pub const SCALE: f32 = 10.0 / 7.0;

/// Logical pixels per unit of a panel's document at UI scale `ui`.
pub fn scale(ui: f32) -> f32 {
    SCALE * ui
}

/// The panels' documents, embedded, as `crates/fairlightui-view/src/<name>`.
pub static FILES: fairlightui_vio::Table = include!(concat!(env!("OUT_DIR"), "/panels.rs"));

/// Where a panel's document is: beside this file, among the resources.
pub fn path(file: &str) -> PathBuf {
    PathBuf::from("@res/crates/fairlightui-view/src").join(file)
}

/// The files a panel is read from: the standard ones, with the panels among
/// the resources.
pub fn files() -> Result<fairlightui_vio::DynFs, String> {
    fairlightui_lang::files::standard_with(&[FILES]).map_err(|e| format!("the working directory: {e}"))
}

/// A panel's document, reloaded when any file it was read from is saved.
pub struct PanelDoc {
    pub doc: Document,
    /// What the panel is called in what it says.
    name: &'static str,
    path: PathBuf,
    stamp: Vec<Option<SystemTime>>,
    /// The last complaint about an edit that would not load, so it is said
    /// once rather than every frame.
    reported: Option<String>,
}

/// What [`PanelDoc::refresh`] found.
#[derive(Debug, PartialEq)]
pub enum Refresh {
    /// Nothing saved, or a complaint already made.
    Unchanged,
    /// A new document is in place, and this says so.
    Reloaded(String),
    /// The saved document will not load, and the old one is kept.
    Refused(String),
}

impl PanelDoc {
    pub fn open(name: &'static str, path: PathBuf) -> Result<PanelDoc, String> {
        let doc = Document::open_in(files()?, &path)?;
        let stamp = doc.stamp();
        Ok(PanelDoc { doc, name, path, stamp, reported: None })
    }

    /// Reload the document if a file it was read from has been saved since,
    /// keeping the one it had if the new one will not load or will not draw
    /// in the scheme the old one was in.
    pub fn refresh(&mut self) -> Refresh {
        if self.doc.stamp() == self.stamp {
            return Refresh::Unchanged;
        }
        self.stamp = self.doc.stamp();
        let name = self.name;
        let fresh = files().and_then(|fs| Document::open_in(fs, &self.path)).and_then(|mut fresh| {
            let scheme = self.doc.scheme();
            fresh.set_scheme(scheme).map_err(|e| format!("will not draw {scheme}\n{e}"))?;
            Ok(fresh)
        });
        match fresh {
            Ok(fresh) => {
                self.doc = fresh;
                self.reported = None;
                Refresh::Reloaded(format!("{name}: reloaded\n"))
            }
            Err(e) if self.reported.as_ref() != Some(&e) => {
                let said = format!("{name}: changed, and will not load\n{e}\n");
                self.reported = Some(e);
                Refresh::Refused(said)
            }
            Err(_) => Refresh::Unchanged,
        }
    }

    /// Draw in `scheme`, as the scene beside it is.
    pub fn scheme(&mut self, scheme: Scheme) -> Result<(), String> {
        self.doc.set_scheme(scheme)
    }

    /// Whether a file the document was read from has been saved since it
    /// was last looked at, which is all [`refresh`](Self::refresh) does
    /// when it has not.
    pub fn saved(&self) -> bool {
        self.doc.stamp() != self.stamp
    }
}

/// A record value of `fields`, for a model slot.
pub fn record(fields: &[(&str, Value)]) -> Value {
    let fields: Vec<(String, Value)> = fields.iter().map(|(k, v)| (k.to_string(), v.clone())).collect();
    Value::Record(Arc::from(fields))
}

/// A text value, for a model slot.
pub fn text(s: &str) -> Value {
    Value::Str(Str::from(s.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = "model { n: number = 1 }\nscene { size = (10px, 10px) }\n";

    fn write(path: &std::path::Path, src: &str) {
        std::fs::write(path, src).unwrap();
        // A stamp only moves when the clock does, and two writes inside one
        // tick of a coarse filesystem clock look like one.
        let later = SystemTime::now() + std::time::Duration::from_secs(2);
        std::fs::File::options().write(true).open(path).unwrap().set_modified(later).unwrap();
    }

    #[test]
    fn a_saved_panel_is_reloaded_and_a_broken_one_said_once_and_kept() {
        let dir = rmx::tempfile::tempdir().unwrap();
        let path = dir.path().join("panel.fui");
        std::fs::write(&path, GOOD).unwrap();
        let mut p = PanelDoc::open("panel", path.clone()).unwrap();
        assert_eq!(p.refresh(), Refresh::Unchanged);

        write(&path, "scene {");
        let Refresh::Refused(said) = p.refresh() else { panic!("a broken save was not refused") };
        assert!(said.starts_with("panel: changed, and will not load\n"), "{said}");
        assert_eq!(p.doc.model.get("n").and_then(Value::as_num), Some(1.0), "the old document was not kept");

        // The same breakage saved again is not said again.
        write(&path, "scene {");
        assert_eq!(p.refresh(), Refresh::Unchanged);

        write(&path, &GOOD.replace("n: number = 1", "n: number = 2"));
        assert_eq!(p.refresh(), Refresh::Reloaded("panel: reloaded\n".into()));
        assert_eq!(p.doc.model.get("n").and_then(Value::as_num), Some(2.0));
    }
}
