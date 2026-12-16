//! The browser's selection, outlined over the viewed scene.
//!
//! `mark.fui` is drawn in the viewed scene's own units and placed with the
//! canvas's fit, so it pans and zooms with the scene in the frame the scene
//! does. It is told the selected element's box and how many of the scene's
//! units make a logical pixel, so its outline keeps its width on screen.

use std::sync::Arc;

use fairlightui_core::display::DisplayList;
use fairlightui_core::geom::Rect;
use fairlightui_core::scene::Scene;
use fairlightui_core::text::TextMeasure;
use fairlightui_lang::{Document, Hosted, Notice, Scheme, Value};

use crate::panel;

/// The outline: its document, what it is told, and the scene last built.
pub struct Mark {
    hosted: Hosted,
    /// The selected element's box, in the viewed scene's units.
    pub rect: Option<Rect>,
    /// The viewed scene's units per logical pixel where it is drawn.
    pub px: f32,
    /// The scene last built, and what it was built from: the box, the
    /// width, and which reload of the document and which scheme.
    built: Option<(Built, Arc<Scene>)>,
}

type Built = (Option<Rect>, f32, u64, Scheme);

impl Mark {
    /// The outline, with nothing selected.
    pub fn open() -> Result<Mark, String> {
        let hosted = Hosted::new(Document::open_in(panel::files()?, panel::path("mark.fui"))?);
        Ok(Mark { hosted, rect: None, px: 1.0, built: None })
    }

    /// The outline, or nothing drawn when nothing is selected: the scene
    /// last built, unless what it shows has changed since.
    pub fn scene(&mut self, metrics: &mut dyn TextMeasure) -> Arc<Scene> {
        let shows = (self.rect, self.px, self.hosted.generation(), self.hosted.doc.scheme());
        if let Some((was, scene)) = &self.built
            && *was == shows
        {
            return scene.clone();
        }
        let scene = Arc::new(self.build(metrics));
        self.built = Some((shows, scene.clone()));
        scene
    }

    fn build(&mut self, metrics: &mut dyn TextMeasure) -> Scene {
        let Some(rect) = self.rect else {
            let doc = &self.hosted.doc;
            return Scene::new(DisplayList::default(), doc.materials().clone(), *doc.lighting());
        };
        let m = &mut self.hosted.doc.model;
        m.set("on", Value::Bool(true));
        m.set("x", Value::num(rect.x));
        m.set("y", Value::num(rect.y));
        m.set("w", Value::num(rect.w));
        m.set("h", Value::num(rect.h));
        m.set("px", Value::num(self.px));
        self.hosted.frame(0.0, metrics)
    }

    /// Reload the document if it has been saved since, keeping the one it
    /// had if the new one will not load.
    pub fn refresh(&mut self) {
        self.hosted.reload_if_changed(|_, _| {});
    }

    /// How many times the document has been reloaded.
    pub fn generation(&self) -> u64 {
        self.hosted.generation()
    }

    /// What the outline has to say: reloads, and frames that failed.
    pub fn take_notices(&mut self) -> Vec<Notice> {
        self.hosted.take_notices()
    }

    /// Whether a file the document was read from has been saved since it
    /// was last looked at.
    pub fn saved(&self) -> bool {
        self.hosted.changed()
    }

    /// Draw in `scheme`, as the scene beneath it is.
    pub fn scheme(&mut self, scheme: Scheme) {
        self.hosted.set_scheme(scheme);
    }
}
